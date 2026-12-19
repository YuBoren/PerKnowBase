//! `FileSystemService` 实现（`contracts/interface-contracts.md` §3.4）。
//!
//! 口径：
//!
//! - **先落磁盘、再写 `file_node`、最后发 `SyncEvent{source: Active}`**；解析/索引由 `sync` 消费事件完成。
//! - 路径安全一律走 `perknow-core::path`（validate + canonicalize + 前缀校验，BAN-12）。
//! - 重名不覆盖：`add_files`/`add_folder` 同内容（hash 相同）计 skipped，其余记 `failed[PATH_CONFLICT]`。
//! - 失败明细里的 `source` 可以是绝对路径（契约 `AddFailure.source` 明确给调用方诊断用），
//!   `message` 不含绝对路径（BAN-16）。
//! - `fs_open` 的 `at`（行/页提示）在 W2 不传给系统默认应用，只作提示参数接收。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use perknow_contracts::{
    AddFailure, AddResult, AppError, AppResult, ChildPage, ErrorCode, MoveFailure, MoveOp,
    MoveResult, OpKind, OperationHandle, Page, RemoveFailure, RemoveResult, SourceLocation,
    SyncEvent, SyncEventKind, SyncScope, SyncSource,
};
use perknow_core::{
    io_error, kind_name, new_id, now_rfc3339_ms, resolve_existing, resolve_for_create, sha256_file,
    validate_rel_path,
};
use perknow_storage::{MetadataRepo, SqliteKbRepo};

use crate::ports::{FileSystemService, KbHandle, KbLocator, RefreshScheduler, SyncEventSink};
use crate::system;
use crate::tree;

/// 单个文件的添加结果（内部）。
enum AddOutcome {
    Added,
    Skipped,
    Failed(AddFailure),
}

/// `FileSystemService` 实现。依赖全部由外壳注入（见 `ports.rs`）。
pub struct FsServiceImpl {
    locator: Arc<dyn KbLocator>,
    sync_events: Arc<dyn SyncEventSink>,
    refresh_scheduler: Arc<dyn RefreshScheduler>,
}

impl FsServiceImpl {
    /// 构造。
    pub fn new(
        locator: Arc<dyn KbLocator>,
        sync_events: Arc<dyn SyncEventSink>,
        refresh_scheduler: Arc<dyn RefreshScheduler>,
    ) -> Self {
        Self {
            locator,
            sync_events,
            refresh_scheduler,
        }
    }

    fn handle(&self, kb_id: &str) -> AppResult<KbHandle> {
        let handle = self.locator.locate(kb_id)?;
        if !handle.files_root.is_dir() {
            return Err(AppError::new(
                ErrorCode::KbNotFound,
                "knowledge base directory is missing",
            ));
        }
        Ok(handle)
    }

    fn emit(&self, event: SyncEvent) {
        self.sync_events.submit(event);
    }

    /// 复制一个外部文件到 `rel_path`（`add_files`/`add_folder` 共用）。
    ///
    /// 返回 `Ok(AddOutcome)`：单文件冲突/复制失败是“结果”，不是整条命令的 `Err`。
    fn add_one(
        &self,
        handle: &KbHandle,
        source: &Path,
        rel_path: &str,
        metadata: &std::fs::Metadata,
    ) -> AppResult<AddOutcome> {
        let kb_id = handle.kb_id.as_str();
        let repo: &SqliteKbRepo = handle.repo.as_ref();
        let source_label = source.to_string_lossy().to_string();

        let target_abs = match resolve_for_create(&handle.files_root, rel_path) {
            Ok(path) => path,
            Err(_) => {
                return Ok(AddOutcome::Failed(AddFailure {
                    source: source_label,
                    code: ErrorCode::PathOutsideKb.as_str().to_owned(),
                    message: "target path is not inside the knowledge base".to_owned(),
                }))
            }
        };
        let existing = repo.file_get(kb_id, rel_path)?;
        let destination_exists = target_abs.exists();
        if destination_exists || existing.is_some() {
            let same_content = if destination_exists && existing.is_some() {
                match (sha256_file(&target_abs), sha256_file(source)) {
                    (Ok(left), Ok(right)) => left == right,
                    _ => false,
                }
            } else {
                false
            };
            if same_content {
                return Ok(AddOutcome::Skipped);
            }
            return Ok(AddOutcome::Failed(AddFailure {
                source: source_label,
                code: ErrorCode::PathConflict.as_str().to_owned(),
                message: "target path already exists".to_owned(),
            }));
        }
        if let Err(error) = std::fs::copy(source, &target_abs) {
            let code = if error.kind() == std::io::ErrorKind::PermissionDenied {
                ErrorCode::FileLocked
            } else {
                ErrorCode::IoError
            };
            return Ok(AddOutcome::Failed(AddFailure {
                source: source_label,
                code: code.as_str().to_owned(),
                message: format!("cannot copy the source file: {}", kind_name(error.kind())),
            }));
        }
        let content_hash = match sha256_file(&target_abs) {
            Ok(hash) => hash,
            Err(error) => {
                let _ = std::fs::remove_file(&target_abs);
                return Ok(AddOutcome::Failed(AddFailure {
                    source: source_label,
                    code: ErrorCode::IoError.as_str().to_owned(),
                    message: format!("cannot hash the copied file: {}", kind_name(error.kind())),
                }));
            }
        };
        let parent_id =
            tree::ensure_dir_node(repo, kb_id, &handle.files_root, tree::parent_of(rel_path))?;
        let now = now_rfc3339_ms();
        let node =
            tree::pending_file_node(kb_id, rel_path, parent_id, metadata, content_hash, &now);
        repo.file_upsert(std::slice::from_ref(&node))?;
        self.emit(active_event(
            kb_id,
            SyncEventKind::Create,
            rel_path,
            None,
            false,
        ));
        Ok(AddOutcome::Added)
    }
}

#[async_trait]
impl FileSystemService for FsServiceImpl {
    async fn list_children(&self, kb_id: &str, rel_dir: &str, p: Page) -> AppResult<ChildPage> {
        let handle = self.handle(kb_id)?;
        let directory = resolve_existing(&handle.files_root, rel_dir)?;
        if !directory.is_dir() {
            return Err(AppError::new(
                ErrorCode::PathNotFound,
                "rel_dir is not a directory",
            ));
        }
        let repo: &SqliteKbRepo = handle.repo.as_ref();
        // 按 rel_path 的父目录分组（而不是只信 parent_id 链）：W1 遗留的扁平节点（parent_id 全为
        // null）也能按路径列到；W2 写入的目录节点/父指针保持正确。
        let all: Vec<perknow_contracts::FileNode> = tree::all_nodes(repo, kb_id)?
            .into_iter()
            .filter(|node| tree::parent_of(&node.rel_path) == rel_dir)
            .collect();
        let total = all.len() as u32;
        let limit = if p.limit == 0 { 200 } else { p.limit.min(200) } as usize;
        let start = (p.offset as usize).min(all.len());
        let end = start.saturating_add(limit).min(all.len());
        let items = all
            .get(start..end)
            .map(|slice| slice.to_vec())
            .unwrap_or_default();
        Ok(ChildPage {
            items,
            total,
            has_more: (end as u64) < (all.len() as u64),
        })
    }

    async fn add_files(
        &self,
        kb_id: &str,
        target_rel_dir: &str,
        sources: &[PathBuf],
    ) -> AppResult<AddResult> {
        let handle = self.handle(kb_id)?;
        let target_abs = resolve_existing(&handle.files_root, target_rel_dir)?;
        if !target_abs.is_dir() {
            return Err(AppError::new(
                ErrorCode::PathNotFound,
                "target directory does not exist",
            ));
        }
        let mut result = AddResult {
            added: 0,
            skipped: 0,
            failed: Vec::new(),
        };
        for source in sources {
            let Some(name) = source
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| !name.is_empty())
                .map(|name| name.to_owned())
            else {
                result.failed.push(AddFailure {
                    source: source.to_string_lossy().to_string(),
                    code: ErrorCode::PathNotFound.as_str().to_owned(),
                    message: "source path has no usable file name".to_owned(),
                });
                continue;
            };
            let metadata = match std::fs::metadata(source) {
                Ok(metadata) => metadata,
                Err(error) => {
                    result.failed.push(AddFailure {
                        source: source.to_string_lossy().to_string(),
                        code: ErrorCode::PathNotFound.as_str().to_owned(),
                        message: format!(
                            "cannot read the source file: {}",
                            kind_name(error.kind())
                        ),
                    });
                    continue;
                }
            };
            if !metadata.is_file() {
                result.failed.push(AddFailure {
                    source: source.to_string_lossy().to_string(),
                    code: ErrorCode::PathNotFound.as_str().to_owned(),
                    message: "source is not a regular file".to_owned(),
                });
                continue;
            }
            let rel_path = tree::join_rel(target_rel_dir, &name);
            if let Err(error) = validate_rel_path(&rel_path) {
                result.failed.push(AddFailure {
                    source: source.to_string_lossy().to_string(),
                    code: error.code.as_str().to_owned(),
                    message: error.message,
                });
                continue;
            }
            match self.add_one(&handle, source, &rel_path, &metadata)? {
                AddOutcome::Added => result.added += 1,
                AddOutcome::Skipped => result.skipped += 1,
                AddOutcome::Failed(failure) => result.failed.push(failure),
            }
        }
        Ok(result)
    }

    async fn add_folder(
        &self,
        kb_id: &str,
        target_rel_dir: &str,
        source: &Path,
    ) -> AppResult<AddResult> {
        let handle = self.handle(kb_id)?;
        let target_abs = resolve_existing(&handle.files_root, target_rel_dir)?;
        if !target_abs.is_dir() {
            return Err(AppError::new(
                ErrorCode::PathNotFound,
                "target directory does not exist",
            ));
        }
        let source_meta =
            std::fs::metadata(source).map_err(|error| io_error("read source folder", &error))?;
        if !source_meta.is_dir() {
            return Err(AppError::new(
                ErrorCode::PathNotFound,
                "source is not a directory",
            ));
        }
        let Some(folder_name) = source
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .map(|name| name.to_owned())
        else {
            return Err(AppError::new(
                ErrorCode::PathNotFound,
                "source folder has no usable name",
            ));
        };
        let root_rel = tree::join_rel(target_rel_dir, &folder_name);
        validate_rel_path(&root_rel)?;

        let mut result = AddResult {
            added: 0,
            skipped: 0,
            failed: Vec::new(),
        };
        let repo_arc = handle.repo.clone();
        let repo: &SqliteKbRepo = repo_arc.as_ref();
        let dest_root = handle.files_root.join(&root_rel);
        if dest_root.exists() {
            if !dest_root.is_dir() {
                result.failed.push(AddFailure {
                    source: source.to_string_lossy().to_string(),
                    code: ErrorCode::PathConflict.as_str().to_owned(),
                    message: "target folder name is already used by a file".to_owned(),
                });
                return Ok(result);
            }
        } else if let Err(error) = std::fs::create_dir_all(&dest_root) {
            result.failed.push(AddFailure {
                source: source.to_string_lossy().to_string(),
                code: ErrorCode::IoError.as_str().to_owned(),
                message: format!(
                    "cannot create the target folder: {}",
                    kind_name(error.kind())
                ),
            });
            return Ok(result);
        }
        tree::ensure_dir_node(repo, kb_id, &handle.files_root, &root_rel)?;

        let mut stack: Vec<(PathBuf, String)> = vec![(source.to_path_buf(), root_rel)];
        while let Some((dir_abs, rel_dir)) = stack.pop() {
            let mut entries = match std::fs::read_dir(&dir_abs) {
                Ok(entries) => entries.flatten().collect::<Vec<_>>(),
                Err(error) => {
                    result.failed.push(AddFailure {
                        source: dir_abs.to_string_lossy().to_string(),
                        code: ErrorCode::IoError.as_str().to_owned(),
                        message: format!(
                            "cannot read the source folder: {}",
                            kind_name(error.kind())
                        ),
                    });
                    continue;
                }
            };
            entries.sort_by_key(|entry| entry.file_name());
            for entry in entries {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                let rel = tree::join_rel(&rel_dir, &name);
                if let Err(error) = validate_rel_path(&rel) {
                    result.failed.push(AddFailure {
                        source: path.to_string_lossy().to_string(),
                        code: error.code.as_str().to_owned(),
                        message: error.message,
                    });
                    continue;
                }
                let file_type = match entry.file_type() {
                    Ok(file_type) => file_type,
                    Err(error) => {
                        result.failed.push(AddFailure {
                            source: path.to_string_lossy().to_string(),
                            code: ErrorCode::IoError.as_str().to_owned(),
                            message: format!(
                                "cannot inspect the source entry: {}",
                                kind_name(error.kind())
                            ),
                        });
                        continue;
                    }
                };
                if file_type.is_symlink() {
                    continue;
                }
                if file_type.is_dir() {
                    let dest = handle.files_root.join(&rel);
                    if dest.exists() && !dest.is_dir() {
                        result.failed.push(AddFailure {
                            source: path.to_string_lossy().to_string(),
                            code: ErrorCode::PathConflict.as_str().to_owned(),
                            message: "target already exists and is not a directory".to_owned(),
                        });
                        continue;
                    }
                    if !dest.exists() {
                        if let Err(error) = std::fs::create_dir_all(&dest) {
                            result.failed.push(AddFailure {
                                source: path.to_string_lossy().to_string(),
                                code: ErrorCode::IoError.as_str().to_owned(),
                                message: format!(
                                    "cannot create the target folder: {}",
                                    kind_name(error.kind())
                                ),
                            });
                            continue;
                        }
                    }
                    if let Err(error) = tree::ensure_dir_node(repo, kb_id, &handle.files_root, &rel)
                    {
                        result.failed.push(AddFailure {
                            source: path.to_string_lossy().to_string(),
                            code: error.code.as_str().to_owned(),
                            message: error.message,
                        });
                        continue;
                    }
                    stack.push((path, rel));
                } else if file_type.is_file() {
                    let metadata = match std::fs::metadata(&path) {
                        Ok(metadata) => metadata,
                        Err(error) => {
                            result.failed.push(AddFailure {
                                source: path.to_string_lossy().to_string(),
                                code: ErrorCode::IoError.as_str().to_owned(),
                                message: format!(
                                    "cannot read the source file: {}",
                                    kind_name(error.kind())
                                ),
                            });
                            continue;
                        }
                    };
                    match self.add_one(&handle, &path, &rel, &metadata)? {
                        AddOutcome::Added => result.added += 1,
                        AddOutcome::Skipped => result.skipped += 1,
                        AddOutcome::Failed(failure) => result.failed.push(failure),
                    }
                }
            }
        }
        Ok(result)
    }

    async fn remove(&self, kb_id: &str, rel_paths: &[String]) -> AppResult<RemoveResult> {
        let handle = self.handle(kb_id)?;
        let mut result = RemoveResult {
            removed: 0,
            failed: Vec::new(),
        };
        for rel_path in rel_paths {
            if rel_path.is_empty() {
                result.failed.push(RemoveFailure {
                    rel_path: rel_path.clone(),
                    code: ErrorCode::PathOutsideKb.as_str().to_owned(),
                    message: "cannot remove the knowledge base root".to_owned(),
                });
                continue;
            }
            let absolute = match resolve_existing(&handle.files_root, rel_path) {
                Ok(path) => path,
                Err(error) => {
                    result.failed.push(RemoveFailure {
                        rel_path: rel_path.clone(),
                        code: error.code.as_str().to_owned(),
                        message: error.message,
                    });
                    continue;
                }
            };
            let is_dir = absolute.is_dir();
            let outcome = if is_dir {
                std::fs::remove_dir_all(&absolute)
            } else {
                std::fs::remove_file(&absolute)
            };
            match outcome {
                Ok(()) => {
                    result.removed += 1;
                    self.emit(active_event(
                        kb_id,
                        SyncEventKind::Delete,
                        rel_path,
                        None,
                        is_dir,
                    ));
                }
                Err(error) => {
                    let code = if error.kind() == std::io::ErrorKind::PermissionDenied {
                        ErrorCode::FileLocked
                    } else {
                        ErrorCode::IoError
                    };
                    result.failed.push(RemoveFailure {
                        rel_path: rel_path.clone(),
                        code: code.as_str().to_owned(),
                        message: format!("cannot remove the entry: {}", kind_name(error.kind())),
                    });
                }
            }
        }
        Ok(result)
    }

    async fn move_entries(&self, kb_id: &str, ops: &[MoveOp]) -> AppResult<MoveResult> {
        let handle = self.handle(kb_id)?;
        let mut result = MoveResult {
            moved: 0,
            failed: Vec::new(),
        };
        for op in ops {
            let fail = |code: ErrorCode, message: &str| MoveFailure {
                from: op.from.clone(),
                code: code.as_str().to_owned(),
                message: message.to_owned(),
            };
            if op.from.is_empty() {
                result.failed.push(fail(
                    ErrorCode::PathOutsideKb,
                    "cannot move the knowledge base root",
                ));
                continue;
            }
            let source_abs = match resolve_existing(&handle.files_root, &op.from) {
                Ok(path) => path,
                Err(error) => {
                    result.failed.push(MoveFailure {
                        from: op.from.clone(),
                        code: error.code.as_str().to_owned(),
                        message: error.message,
                    });
                    continue;
                }
            };
            let parent_abs = match resolve_existing(&handle.files_root, &op.to_parent) {
                Ok(path) => path,
                Err(_) => {
                    result.failed.push(fail(
                        ErrorCode::PathNotFound,
                        "target parent directory does not exist",
                    ));
                    continue;
                }
            };
            if !parent_abs.is_dir() {
                result.failed.push(fail(
                    ErrorCode::PathNotFound,
                    "target parent is not a directory",
                ));
                continue;
            }
            let name = tree::name_of(&op.from).to_owned();
            let new_rel = tree::join_rel(&op.to_parent, &name);
            if let Err(error) = validate_rel_path(&new_rel) {
                result.failed.push(fail(error.code, &error.message));
                continue;
            }
            if new_rel == op.from {
                result.failed.push(fail(
                    ErrorCode::PathConflict,
                    "source and target are the same path",
                ));
                continue;
            }
            let is_dir = source_abs.is_dir();
            if is_dir
                && (op.to_parent == op.from || tree::is_strictly_under(&op.to_parent, &op.from))
            {
                result.failed.push(fail(
                    ErrorCode::PathConflict,
                    "cannot move a directory into itself",
                ));
                continue;
            }
            let dest_abs = handle.files_root.join(&new_rel);
            if dest_abs.exists() {
                result
                    .failed
                    .push(fail(ErrorCode::PathConflict, "target path already exists"));
                continue;
            }
            match std::fs::rename(&source_abs, &dest_abs) {
                Ok(()) => {
                    result.moved += 1;
                    self.emit(active_event(
                        kb_id,
                        SyncEventKind::Move,
                        &new_rel,
                        Some(op.from.clone()),
                        is_dir,
                    ));
                }
                Err(error) => {
                    let code = if error.kind() == std::io::ErrorKind::PermissionDenied {
                        ErrorCode::FileLocked
                    } else {
                        ErrorCode::IoError
                    };
                    result.failed.push(fail(
                        code,
                        &format!("cannot move the entry: {}", kind_name(error.kind())),
                    ));
                }
            }
        }
        Ok(result)
    }

    async fn open_external(
        &self,
        kb_id: &str,
        rel_path: &str,
        at: Option<SourceLocation>,
    ) -> AppResult<()> {
        let _ = at;
        let handle = self.handle(kb_id)?;
        let absolute = resolve_existing(&handle.files_root, rel_path)?;
        if !absolute.is_file() {
            return Err(AppError::new(
                ErrorCode::PathNotFound,
                "rel_path is not a file",
            ));
        }
        system::open_default(&absolute)
    }

    async fn reveal(&self, kb_id: &str, rel_paths: &[String]) -> AppResult<()> {
        let handle = self.handle(kb_id)?;
        if rel_paths.is_empty() {
            return Err(AppError::new(ErrorCode::PathNotFound, "no path to reveal"));
        }
        let mut resolved = Vec::with_capacity(rel_paths.len());
        for rel_path in rel_paths {
            resolved.push(resolve_existing(&handle.files_root, rel_path)?);
        }
        let first = resolved
            .first()
            .ok_or_else(|| AppError::new(ErrorCode::PathNotFound, "no path to reveal"))?;
        system::reveal(first)
    }

    async fn read_text(
        &self,
        kb_id: &str,
        rel_path: &str,
        max_bytes: u32,
    ) -> AppResult<perknow_contracts::TextPreview> {
        use std::io::Read;
        let handle = self.handle(kb_id)?;
        let absolute = resolve_existing(&handle.files_root, rel_path)?;
        if !absolute.is_file() {
            return Err(AppError::new(
                ErrorCode::PathNotFound,
                "rel_path is not a file",
            ));
        }
        let size = std::fs::metadata(&absolute)
            .map_err(|error| perknow_core::io_error("read file metadata", &error))?
            .len();
        let limit = (max_bytes as usize).clamp(1, 2 * 1024 * 1024);
        let file = std::fs::File::open(&absolute)
            .map_err(|error| perknow_core::io_error("open file for preview", &error))?;
        let mut bytes = Vec::new();
        file.take(limit as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| perknow_core::io_error("read file for preview", &error))?;
        let truncated = size > bytes.len() as u64;
        Ok(perknow_contracts::TextPreview {
            content: String::from_utf8_lossy(&bytes).into_owned(),
            size,
            truncated,
        })
    }

    async fn refresh(&self, kb_id: &str, rel_dir: Option<String>) -> AppResult<OperationHandle> {
        let handle = self.handle(kb_id)?;
        let rel_dir = rel_dir.filter(|dir| !dir.is_empty());
        if let Some(dir) = &rel_dir {
            let absolute = resolve_existing(&handle.files_root, dir)?;
            if !absolute.is_dir() {
                return Err(AppError::new(
                    ErrorCode::PathNotFound,
                    "rel_dir is not a directory",
                ));
            }
        }
        let scope = match &rel_dir {
            None => SyncScope::All,
            Some(dir) => SyncScope::Paths {
                rel_paths: vec![dir.clone()],
            },
        };
        let task = self.refresh_scheduler.schedule(kb_id, scope).await?;
        Ok(OperationHandle {
            op_id: task.task_id,
            kb_id: kb_id.to_owned(),
            kind: OpKind::FsRefresh,
            started_at: task.created_at,
        })
    }
}

/// 构造一条 `source=Active` 的同步事件（`event_id` 为新的 UUIDv7）。
fn active_event(
    kb_id: &str,
    kind: SyncEventKind,
    rel_path: &str,
    old_rel_path: Option<String>,
    is_dir: bool,
) -> SyncEvent {
    SyncEvent {
        event_id: new_id(),
        kb_id: kb_id.to_owned(),
        rel_path: rel_path.to_owned(),
        kind,
        old_rel_path,
        is_dir,
        detected_at: now_rfc3339_ms(),
        source: SyncSource::Active,
    }
}
