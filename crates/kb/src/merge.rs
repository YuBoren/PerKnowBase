//! W3-A1 `kb_merge` 初版：把源库 `files/**` 复制到目标库（可选自动删源），带 `merge_op`/`merge_journal` 与失败回滚。
//!
//! 语义（见 DEC-20261220-48）：
//! - `copy` 保留源库；`move` 全部条目成功提交后删除源库（目录 + 注册表行）。
//! - 冲突：`skip` 跳过；`overwrite` 覆盖（覆盖前备份目标文件，回滚时恢复并重建该文件索引）；
//!   `rename` 追加 ` (2)`、` (3)`…（默认）。
//! - 每个落盘文件在目标库里走与建库相同的解析/分块/嵌入/索引口径（`ingest_paths`）。
//! - 失败/取消：按 journal 逆序回滚——删新建文件、恢复被覆盖文件与索引、恢复目标库元数据；
//!   目标库状态 `rolled_back`（全部回滚成功）或 `failed`（回滚有残留）。
//! - `move` 的删源发生在 `committed` 之后：删源失败不回滚已提交的融合。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use perknow_contracts::{
    AppError, AppResult, ErrorCode, MergeConflict, MergeJournalAction, MergeJournalEntry,
    MergeJournalEntryStatus, MergeJournalStatus, MergeMode, MergeOpRow, MergeRequest,
};
use perknow_core::{io_error, now_ms, now_rfc3339_ms, CancelToken, EventSink};
use perknow_index::IndexService;
use perknow_pipeline::{Chunker, DocumentParser, Embedder};
use perknow_storage::{AppRepo, MetadataRepo, SqliteKbRepo};

use crate::ingest::ingest_paths;

/// 融合所需的端口依赖（由 `KbServiceImpl` 注入）。
#[derive(Clone)]
pub struct MergeDeps<'a> {
    /// 应用注册表。
    pub app: &'a Arc<dyn AppRepo>,
    /// 事件出口。
    pub events: &'a Arc<dyn EventSink>,
    /// 解析器。
    pub parser: &'a dyn DocumentParser,
    /// 分块器。
    pub chunker: &'a dyn Chunker,
    /// 索引服务。
    pub index: &'a dyn IndexService,
    /// 嵌入器（可空 = 仅 BM25）。
    pub embedder: Option<&'a dyn Embedder>,
}

/// 融合结果摘要（写入 `kb://op-done.result`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MergeOutcome {
    /// journal 条目总数（含 `delete_source`）。
    pub entries: u32,
    /// 复制/移动的文件数。
    pub copied: u32,
    /// 其中覆盖目标已有文件的数。
    pub overwritten: u32,
    /// 因 `skip` 策略跳过的冲突数。
    pub skipped: u32,
    /// `move` 模式是否成功删除源库。
    pub source_deleted: bool,
}

struct Planned {
    seq: u32,
    source_rel: String,
    dest_rel: String,
    overwrite: bool,
}

struct MergeCtx<'a> {
    deps: &'a MergeDeps<'a>,
    target_kb_id: &'a str,
    source_files_root: PathBuf,
    target_files_root: PathBuf,
    target_root: PathBuf,
    backup_root: PathBuf,
    plan: &'a [Planned],
    cancel: &'a CancelToken,
    progress: &'a dyn Fn(&str, u32, u32),
}

/// 规整 `target_rel_dir`：统一 `/`，去掉首尾 `/` 与 `.`；拒绝绝对路径与 `..`。
pub fn normalize_target_dir(raw: &str) -> AppResult<String> {
    let text = raw.trim().replace('\\', "/");
    let text = text.trim_matches('/');
    if text.is_empty() || text == "." {
        return Ok(String::new());
    }
    if text.contains(':') {
        return Err(AppError::new(
            ErrorCode::PathOutsideKb,
            "target_rel_dir must be a relative path",
        ));
    }
    let mut parts = Vec::new();
    for part in text.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(AppError::new(
                ErrorCode::PathOutsideKb,
                "target_rel_dir must not contain '..'",
            ));
        }
        parts.push(part);
    }
    Ok(parts.join("/"))
}

/// 融合入口（在后台线程的 tokio 运行时里 `block_on`）。
pub async fn run_merge(
    request: &MergeRequest,
    op_id: &str,
    deps: &MergeDeps<'_>,
    cancel: &CancelToken,
    progress: &dyn Fn(&str, u32, u32),
) -> AppResult<MergeOutcome> {
    let source = deps
        .app
        .registry_get(&request.source_kb_id)?
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::KbNotFound,
                "source knowledge base is not registered",
            )
        })?;
    let target = deps
        .app
        .registry_get(&request.target_kb_id)?
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::KbNotFound,
                "target knowledge base is not registered",
            )
        })?;
    let source_root = PathBuf::from(&source.root_dir);
    let target_root = PathBuf::from(&target.root_dir);
    let source_files_root = source_root.join("files");
    let target_files_root = target_root.join("files");
    if !source_files_root.is_dir() {
        return Err(AppError::new(
            ErrorCode::KbNotFound,
            "source knowledge base directory is missing",
        ));
    }
    if !target_files_root.is_dir() {
        return Err(AppError::new(
            ErrorCode::KbNotFound,
            "target knowledge base directory is missing",
        ));
    }
    let target_dir = normalize_target_dir(&request.target_rel_dir)?;

    let mut rels = Vec::new();
    collect_source_files(&source_files_root, &source_files_root, &mut rels)?;
    rels.sort();

    let mut target_repo =
        SqliteKbRepo::open(&request.target_kb_id, &target_root.join("kb.sqlite3"))?;

    // ── 计划：冲突策略在写任何文件前一次算好 ──
    progress("planning", 0, rels.len() as u32);
    let mut plan: Vec<Planned> = Vec::new();
    let mut skipped = 0u32;
    let mut seq = 0u32;
    for rel in rels {
        cancel.check()?;
        let mut dest = if target_dir.is_empty() {
            rel.clone()
        } else {
            format!("{target_dir}/{rel}")
        };
        let exists = target_files_root.join(&dest).exists()
            || target_repo
                .file_get(&request.target_kb_id, &dest)?
                .is_some();
        let mut overwrite = false;
        if exists {
            match request.conflict {
                MergeConflict::Skip => {
                    skipped += 1;
                    continue;
                }
                MergeConflict::Overwrite => overwrite = true,
                MergeConflict::Rename => {
                    dest = unique_dest(
                        &target_repo,
                        &request.target_kb_id,
                        &target_files_root,
                        &dest,
                    )?;
                }
            }
        }
        seq += 1;
        plan.push(Planned {
            seq,
            source_rel: rel,
            dest_rel: dest,
            overwrite,
        });
    }

    let move_source = request.mode == MergeMode::Move;
    let entry_count = plan.len() as u32 + u32::from(move_source);
    let created_at = now_rfc3339_ms();
    let mut op_row = MergeOpRow {
        op_id: op_id.to_owned(),
        source_kb_id: request.source_kb_id.clone(),
        target_kb_id: request.target_kb_id.clone(),
        target_rel_dir: target_dir,
        mode: request.mode,
        conflict: request.conflict,
        status: MergeJournalStatus::Planned,
        entry_count,
        done_count: 0,
        error: None,
        created_at: now_ms(),
        finished_at: None,
    };
    target_repo.merge_op_put(&op_row)?;

    let file_action = if move_source {
        MergeJournalAction::MoveFile
    } else {
        MergeJournalAction::CopyFile
    };
    let mut entries: Vec<MergeJournalEntry> = Vec::new();
    for planned in &plan {
        let entry = MergeJournalEntry {
            entry_id: format!("{op_id}-{:04}", planned.seq),
            op_id: op_id.to_owned(),
            seq: planned.seq,
            action: file_action,
            source_path: Some(planned.source_rel.clone()),
            target_path: Some(planned.dest_rel.clone()),
            status: MergeJournalEntryStatus::Planned,
            created_at: created_at.clone(),
        };
        target_repo.journal_append(&entry)?;
        entries.push(entry);
    }
    let mut delete_entry_index: Option<usize> = None;
    if move_source {
        let seq = plan.len() as u32 + 1;
        let entry = MergeJournalEntry {
            entry_id: format!("{op_id}-{seq:04}"),
            op_id: op_id.to_owned(),
            seq,
            action: MergeJournalAction::DeleteSource,
            source_path: Some(request.source_kb_id.clone()),
            target_path: None,
            status: MergeJournalEntryStatus::Planned,
            created_at: created_at.clone(),
        };
        target_repo.journal_append(&entry)?;
        delete_entry_index = Some(entries.len());
        entries.push(entry);
    }

    op_row.status = MergeJournalStatus::Copying;
    target_repo.merge_op_put(&op_row)?;

    let ctx = MergeCtx {
        deps,
        target_kb_id: &request.target_kb_id,
        source_files_root,
        target_files_root,
        target_root: target_root.clone(),
        backup_root: target_root.join(".merge-backup").join(op_id),
        plan: &plan,
        cancel,
        progress,
    };
    let mut backups: Vec<Option<PathBuf>> = Vec::new();

    if let Err(error) = ctx
        .execute(&mut target_repo, &mut op_row, &mut entries, &mut backups)
        .await
    {
        ctx.rollback(&target_repo, &mut op_row, &mut entries, &backups, &error)
            .await;
        return Err(error);
    }

    // ── 提交点：之后不再回滚 ──
    op_row.status = MergeJournalStatus::Committed;
    op_row.finished_at = Some(now_ms());
    target_repo.merge_op_put(&op_row)?;

    let mut source_deleted = false;
    if let Some(index) = delete_entry_index {
        let dir_removed = match fs::remove_dir_all(&source_root) {
            Ok(()) => true,
            Err(_) => !source_root.exists(),
        };
        let registry_removed = deps.app.registry_delete(&request.source_kb_id).is_ok();
        if dir_removed && registry_removed {
            source_deleted = true;
            entries[index].status = MergeJournalEntryStatus::Done;
            target_repo.journal_append(&entries[index])?;
            op_row.done_count = entries.len() as u32;
            target_repo.merge_op_put(&op_row)?;
        }
    }
    let _ = fs::remove_dir_all(&ctx.backup_root);

    Ok(MergeOutcome {
        entries: entry_count,
        copied: plan.len() as u32,
        overwritten: plan.iter().filter(|entry| entry.overwrite).count() as u32,
        skipped,
        source_deleted,
    })
}

impl MergeCtx<'_> {
    async fn execute(
        &self,
        repo: &mut SqliteKbRepo,
        op_row: &mut MergeOpRow,
        entries: &mut [MergeJournalEntry],
        backups: &mut Vec<Option<PathBuf>>,
    ) -> AppResult<()> {
        for (index, planned) in self.plan.iter().enumerate() {
            self.cancel.check()?;
            let source_abs = self.source_files_root.join(&planned.source_rel);
            let dest_abs = self.target_files_root.join(&planned.dest_rel);
            if let Some(parent) = dest_abs.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| io_error("create merge destination directory", &error))?;
            }
            let backup = if planned.overwrite {
                let path = self.backup_root.join(format!("{:04}.bin", planned.seq));
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|error| io_error("create merge backup directory", &error))?;
                }
                fs::copy(&dest_abs, &path)
                    .map_err(|error| io_error("back up overwritten file", &error))?;
                Some(path)
            } else {
                None
            };
            backups.push(backup);
            fs::copy(&source_abs, &dest_abs)
                .map_err(|error| io_error("copy file during merge", &error))?;

            let rel = planned.dest_rel.clone();
            let ingest_progress = |done: u32, total: u32| (self.progress)("indexing", done, total);
            let summary = ingest_paths(
                self.target_kb_id,
                &self.target_root,
                std::slice::from_ref(&rel),
                self.deps.parser,
                self.deps.chunker,
                self.deps.index,
                self.deps.embedder,
                self.cancel,
                &ingest_progress,
            )
            .await?;
            if summary.failed > 0 {
                return Err(AppError::new(
                    ErrorCode::Internal,
                    format!("merge: '{}' failed to parse or index", planned.dest_rel),
                ));
            }
            entries[index].status = MergeJournalEntryStatus::Done;
            repo.journal_append(&entries[index])?;
            op_row.done_count = planned.seq;
            repo.merge_op_put(op_row)?;
            (self.progress)("copying", planned.seq, self.plan.len() as u32);
        }
        Ok(())
    }

    async fn rollback(
        &self,
        repo: &SqliteKbRepo,
        op_row: &mut MergeOpRow,
        entries: &mut [MergeJournalEntry],
        backups: &[Option<PathBuf>],
        cause: &AppError,
    ) {
        (self.progress)("rolling_back", 0, self.plan.len() as u32);
        op_row.status = MergeJournalStatus::RollingBack;
        op_row.error = Some(serde_json::json!({
            "code": cause.code.as_str(),
            "message": cause.message,
        }));
        let _ = repo.merge_op_put(op_row);

        let mut clean = true;
        for index in (0..self.plan.len()).rev() {
            let planned = &self.plan[index];
            // backups.len() 是“已开始处理”的条目数；未开始的条目无需回滚。
            if index >= backups.len() {
                continue;
            }
            let dest_abs = self.target_files_root.join(&planned.dest_rel);
            let _ = fs::remove_file(&dest_abs);
            match backups[index].as_ref() {
                Some(backup) => {
                    if backup.is_file() {
                        if let Some(parent) = dest_abs.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        if fs::copy(backup, &dest_abs).is_ok() {
                            let rel = planned.dest_rel.clone();
                            let quiet = |_: u32, _: u32| {};
                            match ingest_paths(
                                self.target_kb_id,
                                &self.target_root,
                                std::slice::from_ref(&rel),
                                self.deps.parser,
                                self.deps.chunker,
                                self.deps.index,
                                self.deps.embedder,
                                &CancelToken::new(),
                                &quiet,
                            )
                            .await
                            {
                                Ok(summary) if summary.failed == 0 => {}
                                _ => clean = false,
                            }
                        } else {
                            clean = false;
                        }
                    } else {
                        clean = false;
                    }
                }
                None => {
                    // 新建的文件：删元数据行并清掉索引里对应的块（尽力而为）。
                    if let Ok(Some(existing)) = repo.file_get(self.target_kb_id, &planned.dest_rel)
                    {
                        if let Ok(ids) =
                            repo.chunk_ids_by_file(self.target_kb_id, &existing.file_id)
                        {
                            if !ids.is_empty() {
                                let _ = self.deps.index.delete(self.target_kb_id, &ids).await;
                            }
                        }
                    }
                    if repo
                        .file_delete(self.target_kb_id, std::slice::from_ref(&planned.dest_rel))
                        .is_err()
                    {
                        clean = false;
                    }
                }
            }
            entries[index].status = MergeJournalEntryStatus::RolledBack;
            let _ = repo.journal_append(&entries[index]);
        }

        op_row.status = if clean {
            MergeJournalStatus::RolledBack
        } else {
            MergeJournalStatus::Failed
        };
        op_row.finished_at = Some(now_ms());
        let _ = repo.merge_op_put(op_row);
        let _ = fs::remove_dir_all(&self.backup_root);
    }
}

fn collect_source_files(base: &Path, dir: &Path, out: &mut Vec<String>) -> AppResult<()> {
    let entries = fs::read_dir(dir).map_err(|error| io_error("read merge source", &error))?;
    for entry in entries {
        let entry = entry.map_err(|error| io_error("read merge source entry", &error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| io_error("inspect merge source entry", &error))?;
        let path = entry.path();
        if file_type.is_dir() {
            collect_source_files(base, &path, out)?;
        } else if file_type.is_file() {
            let rel = path.strip_prefix(base).map_err(|_| {
                perknow_core::internal_error("merge source path escaped files root")
            })?;
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

fn unique_dest(
    repo: &SqliteKbRepo,
    kb_id: &str,
    files_root: &Path,
    dest: &str,
) -> AppResult<String> {
    let (dir, name) = match dest.rsplit_once('/') {
        Some((dir, name)) => (dir.to_owned(), name.to_owned()),
        None => (String::new(), dest.to_owned()),
    };
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem.to_owned(), format!(".{ext}")),
        _ => (name.clone(), String::new()),
    };
    for counter in 2..10_000 {
        let candidate_name = format!("{stem} ({counter}){ext}");
        let candidate = if dir.is_empty() {
            candidate_name
        } else {
            format!("{dir}/{candidate_name}")
        };
        if !files_root.join(&candidate).exists() && repo.file_get(kb_id, &candidate)?.is_none() {
            return Ok(candidate);
        }
    }
    Err(AppError::new(
        ErrorCode::PathConflict,
        "cannot find a free name for the renamed conflict",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use perknow_contracts::{
        Block, BlockType, FileKind, FileRef, KbMetaRow, KbStats, KbStatus, KbSummary,
        MergeConflict, MergeJournalEntryStatus, MergeJournalStatus, MergeMode, ParseOptions,
        ParsedDocument, ParserHealth, ParserInfo, SourceLocation, CONTRACT_VERSION, SCHEMA_VERSION,
    };
    use perknow_core::NoopEventSink;
    use perknow_index::IndexStore;
    use perknow_pipeline::RecursiveChunker;
    use perknow_settings::{default_app_settings, default_kb_settings, APP_VERSION};
    use perknow_storage::SqliteAppRepo;

    struct FakeParser {
        fail_on: Option<&'static str>,
    }

    #[async_trait]
    impl DocumentParser for FakeParser {
        async fn parse(
            &self,
            file: FileRef,
            _opts: ParseOptions,
            _cancel: CancelToken,
        ) -> AppResult<ParsedDocument> {
            if self.fail_on == Some(file.rel_path.as_str()) {
                return Err(AppError::new(ErrorCode::ParseFailed, "fake parser failure"));
            }
            Ok(ParsedDocument {
                file_id: file.file_id,
                rel_path: file.rel_path,
                kind: file.kind,
                parser: ParserInfo {
                    name: "fake".to_owned(),
                    version: "1".to_owned(),
                    mode: "raw".to_owned(),
                },
                blocks: vec![Block {
                    block_id: "b0".to_owned(),
                    order: 0,
                    block_type: BlockType::Text,
                    text: Some("hello merge world".to_owned()),
                    source_location: SourceLocation::Text {
                        line_start: 1,
                        line_end: 1,
                        col_start: 0,
                        col_end: 0,
                    },
                    level: None,
                    table: None,
                    image: None,
                    metadata: None,
                }],
                warnings: Vec::new(),
                page_count: None,
                cache_path: None,
                parsed_at: perknow_core::now_rfc3339_ms(),
                elapsed_ms: 0,
            })
        }

        fn supports(&self, kind: FileKind, _ext: &str) -> bool {
            kind == FileKind::Markdown
        }

        async fn health(&self) -> AppResult<ParserHealth> {
            Err(AppError::new(
                ErrorCode::ParserUnavailable,
                "fake parser is not a process",
            ))
        }
    }

    struct Fixture {
        root: PathBuf,
        storage_root: PathBuf,
        app: Arc<dyn AppRepo>,
        events: Arc<dyn EventSink>,
    }

    fn fixture(label: &str) -> Fixture {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("merge-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let storage_root = root.join("kbs");
        fs::create_dir_all(&storage_root).expect("create storage root");
        let app: Arc<dyn AppRepo> =
            Arc::new(SqliteAppRepo::open(&root.join("app.sqlite3")).expect("open app db"));
        Fixture {
            events: Arc::new(NoopEventSink),
            root,
            storage_root,
            app,
        }
    }

    fn make_kb(fixture: &Fixture, kb_id: &str, name: &str, files: &[(&str, &str)]) {
        let kb_root = fixture.storage_root.join(kb_id);
        let files_root = kb_root.join("files");
        fs::create_dir_all(&files_root).expect("create files root");
        for (rel, content) in files {
            let path = files_root.join(rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create parent dir");
            }
            fs::write(&path, content).expect("write fixture file");
        }
        let settings = default_kb_settings(&default_app_settings(&fixture.storage_root));
        let repo = SqliteKbRepo::open(kb_id, &kb_root.join("kb.sqlite3")).expect("open kb");
        repo.meta_put(&KbMetaRow {
            kb_id: kb_id.to_owned(),
            name: name.to_owned(),
            root_dir: kb_root.to_string_lossy().to_string(),
            status: KbStatus::Ready,
            created_at: now_ms(),
            updated_at: now_ms(),
            schema_version: SCHEMA_VERSION,
            contract_version: CONTRACT_VERSION.to_owned(),
            app_version: APP_VERSION.to_owned(),
            index_version: 0,
            vector_model: settings.embedding.model_id.clone(),
            vector_dim: settings.embedding.dim,
            settings_snapshot: settings.clone(),
            stats_files: 0,
            stats_chunks: 0,
            stats_vectors: 0,
            stats_failed: 0,
        })
        .expect("put meta");
        repo.settings_put(&settings).expect("put settings");
        drop(repo);
        fixture
            .app
            .registry_put(&KbSummary {
                kb_id: kb_id.to_owned(),
                name: name.to_owned(),
                root_dir: kb_root.to_string_lossy().to_string(),
                status: KbStatus::Ready,
                last_opened_at: None,
                stats: KbStats::default(),
                app_version: APP_VERSION.to_owned(),
                schema_version: SCHEMA_VERSION,
                in_flight_op: None,
            })
            .expect("register kb");
    }

    async fn run(
        fixture: &Fixture,
        parser: &FakeParser,
        index: &IndexStore,
        request: &MergeRequest,
        op_id: &str,
    ) -> AppResult<MergeOutcome> {
        let deps = MergeDeps {
            app: &fixture.app,
            events: &fixture.events,
            parser,
            chunker: &RecursiveChunker,
            index,
            embedder: None,
        };
        run_merge(request, op_id, &deps, &CancelToken::new(), &|_, _, _| {}).await
    }

    fn request(
        source: &str,
        target: &str,
        dir: &str,
        mode: MergeMode,
        conflict: MergeConflict,
    ) -> MergeRequest {
        MergeRequest {
            source_kb_id: source.to_owned(),
            target_kb_id: target.to_owned(),
            target_rel_dir: dir.to_owned(),
            mode,
            conflict,
        }
    }

    #[tokio::test]
    async fn copy_merge_renames_conflict_and_commits() {
        let f = fixture("copy");
        make_kb(
            &f,
            "kb-src",
            "源库",
            &[("a.md", "alpha"), ("nested/b.md", "beta")],
        );
        make_kb(&f, "kb-dst", "目标库", &[("inbox/a.md", "existing")]);
        let index = IndexStore::bm25_only(f.root.join("tantivy"));
        let parser = FakeParser { fail_on: None };

        let outcome = run(
            &f,
            &parser,
            &index,
            &request(
                "kb-src",
                "kb-dst",
                "inbox",
                MergeMode::Copy,
                MergeConflict::Rename,
            ),
            "op-copy",
        )
        .await
        .expect("merge");
        assert_eq!(outcome.copied, 2);
        assert_eq!(outcome.overwritten, 0);
        assert_eq!(outcome.skipped, 0);
        assert!(!outcome.source_deleted);

        let dst_root = f.storage_root.join("kb-dst");
        assert!(dst_root.join("files/inbox/a.md").is_file());
        assert!(dst_root.join("files/inbox/a (2).md").is_file());
        assert!(dst_root.join("files/inbox/nested/b.md").is_file());
        assert!(
            f.storage_root.join("kb-src/files/a.md").is_file(),
            "copy keeps source"
        );

        let repo = SqliteKbRepo::open("kb-dst", &dst_root.join("kb.sqlite3")).expect("open");
        let node = repo
            .file_get("kb-dst", "inbox/a (2).md")
            .expect("get")
            .expect("node");
        assert_eq!(node.parse_status, perknow_contracts::ParseStatus::Parsed);
        let op_row = repo.merge_op_get("op-copy").expect("op").expect("row");
        assert_eq!(op_row.status, MergeJournalStatus::Committed);
        assert_eq!(op_row.entry_count, 2);
        assert_eq!(op_row.done_count, 2);
        let entries = repo.journal_entries("op-copy").expect("journal");
        assert_eq!(entries.len(), 2);
        assert!(entries
            .iter()
            .all(|entry| entry.status == MergeJournalEntryStatus::Done));
    }

    #[tokio::test]
    async fn move_merge_deletes_source_after_commit() {
        let f = fixture("move");
        make_kb(&f, "kb-src2", "源库", &[("x.md", "x")]);
        make_kb(&f, "kb-dst2", "目标库", &[]);
        let index = IndexStore::bm25_only(f.root.join("tantivy"));
        let parser = FakeParser { fail_on: None };

        let outcome = run(
            &f,
            &parser,
            &index,
            &request(
                "kb-src2",
                "kb-dst2",
                "",
                MergeMode::Move,
                MergeConflict::Rename,
            ),
            "op-move",
        )
        .await
        .expect("merge");
        assert!(outcome.source_deleted);
        assert!(!f.storage_root.join("kb-src2").exists());
        assert!(f.app.registry_get("kb-src2").expect("registry").is_none());
        assert!(f.storage_root.join("kb-dst2/files/x.md").is_file());
        let repo = SqliteKbRepo::open("kb-dst2", &f.storage_root.join("kb-dst2/kb.sqlite3"))
            .expect("open");
        let entries = repo.journal_entries("op-move").expect("journal");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].action, MergeJournalAction::DeleteSource);
        assert_eq!(entries[1].status, MergeJournalEntryStatus::Done);
    }

    #[tokio::test]
    async fn failed_index_rolls_back_copied_files_and_metadata() {
        let f = fixture("rollback");
        make_kb(
            &f,
            "kb-src3",
            "源库",
            &[("good.md", "good"), ("bad.md", "bad")],
        );
        make_kb(&f, "kb-dst3", "目标库", &[]);
        let index = IndexStore::bm25_only(f.root.join("tantivy"));
        let parser = FakeParser {
            fail_on: Some("bad.md"),
        };

        let error = run(
            &f,
            &parser,
            &index,
            &request(
                "kb-src3",
                "kb-dst3",
                "",
                MergeMode::Copy,
                MergeConflict::Rename,
            ),
            "op-bad",
        )
        .await
        .expect_err("second file fails to index");
        assert_eq!(error.code, ErrorCode::Internal);

        let dst_root = f.storage_root.join("kb-dst3");
        assert!(!dst_root.join("files/good.md").exists());
        assert!(!dst_root.join("files/bad.md").exists());
        let repo = SqliteKbRepo::open("kb-dst3", &dst_root.join("kb.sqlite3")).expect("open");
        assert!(repo.file_get("kb-dst3", "good.md").expect("get").is_none());
        let op_row = repo.merge_op_get("op-bad").expect("op").expect("row");
        assert_eq!(op_row.status, MergeJournalStatus::RolledBack);
        let entries = repo.journal_entries("op-bad").expect("journal");
        // 计划按 rel_path 排序：bad.md 先执行并失败 → 它被回滚；good.md 从未开始，保持 planned。
        assert_eq!(entries[0].status, MergeJournalEntryStatus::RolledBack);
        assert_eq!(entries[1].status, MergeJournalEntryStatus::Planned);
        assert_eq!(entries[0].target_path.as_deref(), Some("bad.md"));
        assert!(
            f.storage_root.join("kb-src3/files/good.md").is_file(),
            "source intact"
        );
    }

    #[tokio::test]
    async fn skip_and_overwrite_follow_conflict_policy() {
        let f = fixture("conflict");
        make_kb(&f, "kb-src4", "源库", &[("a.md", "src-a")]);
        make_kb(&f, "kb-dst4", "目标库", &[("a.md", "keep-a")]);
        let index = IndexStore::bm25_only(f.root.join("tantivy"));
        let parser = FakeParser { fail_on: None };

        let outcome = run(
            &f,
            &parser,
            &index,
            &request(
                "kb-src4",
                "kb-dst4",
                "",
                MergeMode::Copy,
                MergeConflict::Skip,
            ),
            "op-skip",
        )
        .await
        .expect("skip merge");
        assert_eq!(outcome.copied, 0);
        assert_eq!(outcome.skipped, 1);
        let dest = f.storage_root.join("kb-dst4/files/a.md");
        assert_eq!(fs::read_to_string(&dest).expect("read"), "keep-a");

        let outcome = run(
            &f,
            &parser,
            &index,
            &request(
                "kb-src4",
                "kb-dst4",
                "",
                MergeMode::Copy,
                MergeConflict::Overwrite,
            ),
            "op-over",
        )
        .await
        .expect("overwrite merge");
        assert_eq!(outcome.copied, 1);
        assert_eq!(outcome.overwritten, 1);
        assert_eq!(fs::read_to_string(&dest).expect("read"), "src-a");
        let repo = SqliteKbRepo::open("kb-dst4", &f.storage_root.join("kb-dst4/kb.sqlite3"))
            .expect("open");
        assert!(repo.file_get("kb-dst4", "a.md").expect("get").is_some());
    }

    #[tokio::test]
    async fn cancelled_merge_leaves_target_untouched() {
        let f = fixture("cancel");
        make_kb(&f, "kb-src5", "源库", &[("a.md", "alpha")]);
        make_kb(&f, "kb-dst5", "目标库", &[]);
        let index = IndexStore::bm25_only(f.root.join("tantivy"));
        let parser = FakeParser { fail_on: None };
        let cancel = CancelToken::new();
        cancel.cancel();
        let deps = MergeDeps {
            app: &f.app,
            events: &f.events,
            parser: &parser,
            chunker: &RecursiveChunker,
            index: &index,
            embedder: None,
        };
        let error = run_merge(
            &request(
                "kb-src5",
                "kb-dst5",
                "",
                MergeMode::Copy,
                MergeConflict::Rename,
            ),
            "op-cancel",
            &deps,
            &cancel,
            &|_, _, _| {},
        )
        .await
        .expect_err("cancelled merge must fail");
        assert_eq!(error.code, ErrorCode::Cancelled);
        assert!(!f.storage_root.join("kb-dst5/files/a.md").exists());
        let repo = SqliteKbRepo::open("kb-dst5", &f.storage_root.join("kb-dst5/kb.sqlite3"))
            .expect("open");
        assert!(repo.merge_op_get("op-cancel").expect("op").is_none());
    }
}
