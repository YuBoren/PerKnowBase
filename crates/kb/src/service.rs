//! `KnowledgeBaseService` 实现（`contracts/interface-contracts.md` §3.1）。
//!
//! Phase-1 / W1 范围：
//! - 已实现：`list` / `create`（后台复制 → 建库 → 注册 → 解析/分块/BM25 索引 → 事件）/ `open` /
//!   `close` / `switch` / `delete`（后台删副本 + 注册表）。
//! - `create`/`delete` 是长任务（§1.3）：**立即返回 `OperationHandle`**，工作在线程里做，结束时发
//!   `kb://op-done`（成功/部分失败/失败）。完成前不写注册表，失败只留/清理 `.tmp`。
//! - `create` 的入库由 `ingest.rs` 编排；未装配解析器时退化为“复制/建库/注册”（测试与只读场景）。
//! - 未实现：`import`/`export`（W2）、`merge`/`rebuild`（W3）、`exclude_globs`（随解析管线）。
//! - 未做：`locks/kb.lock` 文件锁（需要 flock 能力，见 STATUS §5）。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, AppSettings, CreateKbRequest, ErrorCode, Event, ExportRequest,
    ImportKbRequest, KbChangeKind, KbChangedEvent, KbMetaRow, KbOpDoneEvent, KbSettings, KbStats,
    KbStatus, KbSummary, KnowledgeBase, MergeRequest, MineruMode, OpKind, OpStatus,
    OperationHandle, RebuildPlan, CONTRACT_VERSION, SCHEMA_VERSION,
};
use perknow_core::{
    io_error, new_kb_id, new_op_id, now_ms, now_rfc3339_ms, to_rfc3339_ms, EventSink,
};
use perknow_index::IndexService;
use perknow_pipeline::{Chunker, DocumentParser};
use perknow_settings::{default_kb_settings, SettingsService, APP_VERSION};
use perknow_storage::{AppRepo, MetadataRepo, SqliteKbRepo};

use crate::ingest::ingest_files;

/// 知识库服务端口（`contracts/interface-contracts.md` §3.1）。
#[async_trait]
pub trait KnowledgeBaseService: Send + Sync {
    /// 列出已注册的知识库（`last_opened_at` 降序，未打开按 name）。
    async fn list(&self) -> AppResult<Vec<KbSummary>>;
    /// 从目录建库：立即返回句柄；复制/建库/注册在线程里完成，结束时发 `kb://op-done`。
    async fn create(&self, request: CreateKbRequest) -> AppResult<OperationHandle>;
    /// 打开已注册库（校验 schema、更新最近打开时间）。
    async fn open(&self, kb_id: &str) -> AppResult<KnowledgeBase>;
    /// 关闭；未打开时幂等返回 `Ok`。
    async fn close(&self, kb_id: &str) -> AppResult<()>;
    /// 切换当前库；新库打开失败时恢复旧库。
    async fn switch(&self, kb_id: &str) -> AppResult<KnowledgeBase>;
    /// 删除（后台删副本 + 注册表，结束时发 `kb://op-done`）；`keep_export` 的导出段落在 W2。
    async fn delete(&self, kb_id: &str, keep_export: Option<bool>) -> AppResult<OperationHandle>;
    /// 导入 ZIP（W2）。
    async fn import(&self, request: ImportKbRequest) -> AppResult<OperationHandle>;
    /// 导出 ZIP（W2）。
    async fn export(&self, request: ExportRequest) -> AppResult<OperationHandle>;
    /// 融合（W3）。
    async fn merge(&self, request: MergeRequest) -> AppResult<OperationHandle>;
    /// 重建（W3）。
    async fn rebuild(&self, plan: RebuildPlan) -> AppResult<OperationHandle>;
    /// 取消长任务（W1 无取消点，幂等返回 `Ok`）。
    async fn cancel(&self, op_id: &str) -> AppResult<()>;
}

struct OpenedKb {
    knowledge_base: KnowledgeBase,
    /// 保持连接存活；检索（W1-B3）与同步（W2）通过 `current_repo` 共享同一连接。
    repo: Arc<SqliteKbRepo>,
}

/// 建库后的解析/分块/索引依赖（W1-A4）；未装配时 `create` 只做复制/建库/注册。
#[derive(Clone)]
pub struct IngestDeps {
    /// 文档解析器（C）。
    pub parser: Arc<dyn DocumentParser>,
    /// 分块器（C）。
    pub chunker: Arc<dyn Chunker>,
    /// 索引服务（B）。
    pub index: Arc<dyn IndexService>,
}

/// 知识库服务实现。
pub struct KbServiceImpl {
    app: Arc<dyn AppRepo>,
    settings: Arc<dyn SettingsService>,
    events: Arc<dyn EventSink>,
    storage_root: PathBuf,
    opened: Mutex<Option<OpenedKb>>,
    ingest: Option<Arc<IngestDeps>>,
}

impl KbServiceImpl {
    /// 构造：`storage_root` 是知识库目录的父目录（`AppSettings.storage.storage_root`）。
    pub fn new(
        app: Arc<dyn AppRepo>,
        settings: Arc<dyn SettingsService>,
        events: Arc<dyn EventSink>,
        storage_root: PathBuf,
    ) -> Self {
        Self {
            app,
            settings,
            events,
            storage_root,
            opened: Mutex::new(None),
            ingest: None,
        }
    }

    /// 装配解析/分块/索引（W1-A4）；不装配时 `create` 只复制/建库/注册。
    pub fn with_ingest(
        mut self,
        parser: Arc<dyn DocumentParser>,
        chunker: Arc<dyn Chunker>,
        index: Arc<dyn IndexService>,
    ) -> Self {
        self.ingest = Some(Arc::new(IngestDeps {
            parser,
            chunker,
            index,
        }));
        self
    }

    /// 当前打开的知识库（供检索/同步编排读取）。
    pub fn current(&self) -> Option<KnowledgeBase> {
        self.opened
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|opened| opened.knowledge_base.clone()))
    }

    /// 当前打开库的元数据连接（只读/受控写；供 W1 检索命令复用）。
    pub fn current_repo(&self) -> Option<Arc<SqliteKbRepo>> {
        self.opened
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|opened| Arc::clone(&opened.repo)))
    }

    fn take_opened(&self) -> Option<OpenedKb> {
        self.opened.lock().ok().and_then(|mut guard| guard.take())
    }

    fn store_opened(&self, opened: OpenedKb) {
        if let Ok(mut guard) = self.opened.lock() {
            *guard = Some(opened);
        }
    }

    fn emit_kb_changed(&self, kb_id: &str, what: KbChangeKind) {
        self.events.emit(Event::kb_changed(&KbChangedEvent {
            kb_id: kb_id.to_owned(),
            what,
        }));
    }

    fn open_kb(&self, kb_id: &str) -> AppResult<KnowledgeBase> {
        let summary = self.app.registry_get(kb_id)?.ok_or_else(|| {
            AppError::new(ErrorCode::KbNotFound, "knowledge base is not registered")
        })?;

        let root_dir = PathBuf::from(&summary.root_dir);
        if !root_dir.is_dir() {
            // 目录被移走/删除：状态可自愈，但打开必须失败。
            let _ = self.app.registry_set_status(kb_id, KbStatus::Missing);
            return Err(AppError::new(
                ErrorCode::KbNotFound,
                "knowledge base directory is missing",
            ));
        }

        let repo = SqliteKbRepo::open(kb_id, &root_dir.join("kb.sqlite3"))?;
        let meta = repo.kb_meta_get(kb_id)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::KbCorrupted,
                "kb_meta row is missing (knowledge base was not initialised)",
            )
        })?;
        let settings = repo.settings_get()?;
        let knowledge_base = knowledge_base_from(&meta, &settings, &root_dir);

        self.app.registry_touch_opened(kb_id)?;
        self.store_opened(OpenedKb {
            knowledge_base: knowledge_base.clone(),
            repo: Arc::new(repo),
        });
        self.emit_kb_changed(kb_id, KbChangeKind::Meta);
        Ok(knowledge_base)
    }
}

#[async_trait]
impl KnowledgeBaseService for KbServiceImpl {
    async fn list(&self) -> AppResult<Vec<KbSummary>> {
        let mut summaries = self.app.registry_list()?;
        for summary in &mut summaries {
            if !Path::new(&summary.root_dir).is_dir() {
                summary.status = KbStatus::Missing;
            }
        }
        Ok(summaries)
    }

    async fn create(&self, request: CreateKbRequest) -> AppResult<OperationHandle> {
        let name = request.name.trim().to_owned();
        if name.is_empty() {
            return Err(AppError::new(
                ErrorCode::SettingsInvalid,
                "knowledge base name must not be empty",
            ));
        }
        let source = PathBuf::from(&request.source_dir);
        if !source.is_dir() {
            return Err(AppError::new(
                ErrorCode::PathNotFound,
                "source directory does not exist",
            ));
        }
        let parse_mode = match request.options {
            Some(options) => {
                if !options.exclude_globs.is_empty() {
                    return Err(AppError::new(
                        ErrorCode::Internal,
                        "exclude_globs is not implemented yet (lands with the parser pipeline, W2)",
                    ));
                }
                options.parse_mode
            }
            None => None,
        };

        // 先把设置读出来（异步），线程里只做纯同步的复制/建库；不在 command 里等待复制完成（§1.3）。
        let app_settings = self.settings.get_app().await?;
        let kb_id = new_kb_id();
        let op_id = new_op_id();
        let started_at = now_rfc3339_ms();
        let handle = OperationHandle {
            op_id: op_id.clone(),
            kb_id: kb_id.clone(),
            kind: OpKind::KbCreate,
            started_at,
        };

        let app = self.app.clone();
        let events = self.events.clone();
        let storage_root = self.storage_root.clone();
        let ingest = self.ingest.clone();
        let worker_name = name.clone();
        let worker_kb_id = kb_id.clone();
        let worker_op_id = op_id.clone();
        let _ = std::thread::spawn(move || {
            let outcome = run_create(
                &storage_root,
                &app,
                &app_settings,
                &worker_kb_id,
                &worker_name,
                &source,
                parse_mode.as_deref(),
            );
            match outcome {
                Ok((copied_files, copied_bytes)) => {
                    let mut status = OpStatus::Succeeded;
                    let mut result = serde_json::json!({
                        "files": copied_files,
                        "bytes": copied_bytes,
                    });
                    if let Some(ingest) = ingest.as_ref() {
                        let root = storage_root.join(&worker_kb_id);
                        let runtime = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build();
                        match runtime {
                            Ok(runtime) => {
                                let summary = runtime.block_on(ingest_files(
                                    &worker_kb_id,
                                    &root,
                                    ingest.parser.as_ref(),
                                    ingest.chunker.as_ref(),
                                    ingest.index.as_ref(),
                                ));
                                match summary {
                                    Ok(summary) => {
                                        if summary.failed > 0 {
                                            status = OpStatus::PartialFailed;
                                        }
                                        result["indexed"] = serde_json::json!(summary.indexed);
                                        result["skipped"] = serde_json::json!(summary.skipped);
                                        result["failed"] = serde_json::json!(summary.failed);
                                    }
                                    Err(error) => {
                                        status = OpStatus::PartialFailed;
                                        result["indexing_error"] = serde_json::json!(error.message);
                                    }
                                }
                            }
                            Err(error) => {
                                status = OpStatus::PartialFailed;
                                result["indexing_error"] =
                                    serde_json::json!(format!("runtime: {error}"));
                            }
                        }
                    }
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_op_id,
                        kb_id: worker_kb_id.clone(),
                        kind: OpKind::KbCreate,
                        status,
                        result: Some(result),
                        error: None,
                    }));
                    events.emit(Event::kb_changed(&KbChangedEvent {
                        kb_id: worker_kb_id,
                        what: KbChangeKind::Files,
                    }));
                }
                Err(error) => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_op_id,
                        kb_id: worker_kb_id,
                        kind: OpKind::KbCreate,
                        status: OpStatus::Failed,
                        result: None,
                        error: Some(error),
                    }));
                }
            }
        });

        Ok(handle)
    }

    async fn open(&self, kb_id: &str) -> AppResult<KnowledgeBase> {
        if let Some(current) = self.current() {
            if current.kb_id == kb_id {
                return Err(AppError::new(
                    ErrorCode::KbAlreadyOpen,
                    "knowledge base is already open",
                ));
            }
        }
        self.open_kb(kb_id)
    }

    async fn close(&self, kb_id: &str) -> AppResult<()> {
        let is_current = self
            .current()
            .map(|knowledge_base| knowledge_base.kb_id == kb_id)
            .unwrap_or(false);
        if is_current {
            let _ = self.take_opened();
        }
        Ok(())
    }

    async fn switch(&self, kb_id: &str) -> AppResult<KnowledgeBase> {
        if let Some(current) = self.current() {
            if current.kb_id == kb_id {
                return Ok(current);
            }
        }
        let previous = self.take_opened();
        match self.open_kb(kb_id) {
            Ok(knowledge_base) => Ok(knowledge_base),
            Err(error) => {
                if let Some(previous) = previous {
                    self.store_opened(previous);
                }
                Err(error)
            }
        }
    }

    async fn delete(&self, kb_id: &str, keep_export: Option<bool>) -> AppResult<OperationHandle> {
        if keep_export == Some(true) {
            return Err(AppError::new(
                ErrorCode::Internal,
                "export-before-delete is not implemented yet (W2)",
            ));
        }
        let summary = self.app.registry_get(kb_id)?.ok_or_else(|| {
            AppError::new(ErrorCode::KbNotFound, "knowledge base is not registered")
        })?;
        // 先关掉（同步、快），再在线程里删目录与注册表。
        self.close(kb_id).await?;

        let op_id = new_op_id();
        let started_at = now_rfc3339_ms();
        let handle = OperationHandle {
            op_id: op_id.clone(),
            kb_id: kb_id.to_owned(),
            kind: OpKind::KbDelete,
            started_at,
        };

        let app = self.app.clone();
        let events = self.events.clone();
        let worker_kb_id = kb_id.to_owned();
        let root_dir = PathBuf::from(&summary.root_dir);
        let _ = std::thread::spawn(move || {
            let outcome = run_delete(&app, &worker_kb_id, &root_dir);
            match outcome {
                Ok(()) => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id,
                        kb_id: worker_kb_id,
                        kind: OpKind::KbDelete,
                        status: OpStatus::Succeeded,
                        result: Some(serde_json::json!({})),
                        error: None,
                    }));
                }
                Err(error) => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id,
                        kb_id: worker_kb_id,
                        kind: OpKind::KbDelete,
                        status: OpStatus::Failed,
                        result: None,
                        error: Some(error),
                    }));
                }
            }
        });

        Ok(handle)
    }

    async fn import(&self, _request: ImportKbRequest) -> AppResult<OperationHandle> {
        Err(pending("import", "W2"))
    }

    async fn export(&self, _request: ExportRequest) -> AppResult<OperationHandle> {
        Err(pending("export", "W2"))
    }

    async fn merge(&self, _request: MergeRequest) -> AppResult<OperationHandle> {
        Err(pending("merge", "W3"))
    }

    async fn rebuild(&self, _plan: RebuildPlan) -> AppResult<OperationHandle> {
        Err(pending("rebuild", "W3"))
    }

    async fn cancel(&self, _op_id: &str) -> AppResult<()> {
        // W1 没有可取消的检查点（复制/删除的取消随 W2 的任务队列一起做）；按契约幂等返回 Ok。
        Ok(())
    }
}

/// 线程里的建库：复制 → 建库 → rename → 注册；任一步失败清理暂存/成品目录。
fn run_create(
    storage_root: &Path,
    app: &Arc<dyn AppRepo>,
    app_settings: &AppSettings,
    kb_id: &str,
    name: &str,
    source: &Path,
    parse_mode: Option<&str>,
) -> AppResult<(u64, u64)> {
    let staging = storage_root.join(format!("{kb_id}.tmp"));
    let final_dir = storage_root.join(kb_id);

    std::fs::create_dir_all(&staging)
        .map_err(|error| io_error("create staging directory", &error))?;

    let mut copied_files = 0u64;
    let mut copied_bytes = 0u64;
    let prepared = copy_tree(
        source,
        &staging.join("files"),
        &mut copied_files,
        &mut copied_bytes,
    )
    .and_then(|()| {
        create_database(kb_id, name, &staging, &final_dir, app_settings, parse_mode)?;
        Ok(())
    });
    if let Err(error) = prepared {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error);
    }

    if let Err(error) = std::fs::rename(&staging, &final_dir) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(io_error("move staging directory into place", &error));
    }

    // 完成前不写注册表（§3.1）：只有 rename 成功后才登记；登记失败则删掉成品目录，避免孤儿库。
    let summary = KbSummary {
        kb_id: kb_id.to_owned(),
        name: name.to_owned(),
        root_dir: final_dir.to_string_lossy().to_string(),
        status: KbStatus::Ready,
        last_opened_at: None,
        stats: KbStats {
            files: 0,
            chunks: 0,
            vectors: 0,
            fail_count: 0,
            size_bytes: copied_bytes,
        },
        app_version: APP_VERSION.to_owned(),
        schema_version: SCHEMA_VERSION,
        in_flight_op: None,
    };
    if let Err(error) = app.registry_put(&summary) {
        let _ = std::fs::remove_dir_all(&final_dir);
        return Err(error);
    }
    Ok((copied_files, copied_bytes))
}

/// 线程里的删除：删目录 → 删注册表。
fn run_delete(app: &Arc<dyn AppRepo>, kb_id: &str, root_dir: &Path) -> AppResult<()> {
    if root_dir.exists() {
        std::fs::remove_dir_all(root_dir)
            .map_err(|error| io_error("delete knowledge base directory", &error))?;
    }
    app.registry_delete(kb_id)?;
    Ok(())
}

/// 在暂存目录 `db_root` 里建 `kb.sqlite3`，但把 `root_dir`（rename 后的最终目录）写进 `kb_meta`。
fn create_database(
    kb_id: &str,
    name: &str,
    db_root: &Path,
    root_dir: &Path,
    app_settings: &AppSettings,
    parse_mode: Option<&str>,
) -> AppResult<()> {
    let repo = SqliteKbRepo::open(kb_id, &db_root.join("kb.sqlite3"))?;
    let mut kb_settings = default_kb_settings(app_settings);
    if let Some(mode) = parse_mode {
        kb_settings.parse.mineru_mode = parse_mineru_mode(mode)?;
    }
    let meta = KbMetaRow {
        kb_id: kb_id.to_owned(),
        name: name.to_owned(),
        root_dir: root_dir.to_string_lossy().to_string(),
        status: KbStatus::Ready,
        created_at: now_ms(),
        updated_at: now_ms(),
        schema_version: SCHEMA_VERSION,
        contract_version: CONTRACT_VERSION.to_owned(),
        app_version: APP_VERSION.to_owned(),
        index_version: 0,
        vector_model: kb_settings.embedding.model_id.clone(),
        vector_dim: kb_settings.embedding.dim,
        settings_snapshot: kb_settings.clone(),
        stats_files: 0,
        stats_chunks: 0,
        stats_vectors: 0,
        stats_failed: 0,
    };
    repo.meta_put(&meta)?;
    repo.settings_put(&kb_settings)?;
    // rename 前必须释放连接（Windows 上移动打开中的数据库文件会失败）。
    drop(repo);
    Ok(())
}

fn parse_mineru_mode(value: &str) -> AppResult<MineruMode> {
    match value {
        "flash" => Ok(MineruMode::Flash),
        "basic" => Ok(MineruMode::Basic),
        "standard" => Ok(MineruMode::Standard),
        "advanced" => Ok(MineruMode::Advanced),
        other => Err(AppError::new(
            ErrorCode::SettingsInvalid,
            format!("unknown parse_mode '{other}'"),
        )),
    }
}

/// 递归复制源目录到副本根；跳过符号链接（避免把库外内容带进知识库）。
fn copy_tree(source: &Path, target: &Path, files: &mut u64, bytes: &mut u64) -> AppResult<()> {
    std::fs::create_dir_all(target)
        .map_err(|error| io_error("create destination directory", &error))?;
    let entries =
        std::fs::read_dir(source).map_err(|error| io_error("read source directory", &error))?;
    for entry in entries {
        let entry = entry.map_err(|error| io_error("read source entry", &error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| io_error("inspect source entry", &error))?;
        let destination = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_tree(&entry.path(), &destination, files, bytes)?;
        } else if file_type.is_file() {
            std::fs::copy(entry.path(), &destination)
                .map_err(|error| io_error("copy file into knowledge base", &error))?;
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            *files += 1;
            *bytes += size;
        }
    }
    Ok(())
}

fn knowledge_base_from(meta: &KbMetaRow, settings: &KbSettings, root: &Path) -> KnowledgeBase {
    KnowledgeBase {
        kb_id: meta.kb_id.clone(),
        name: meta.name.clone(),
        root_dir: meta.root_dir.clone(),
        files_root: root.join("files").to_string_lossy().to_string(),
        status: meta.status,
        created_at: to_rfc3339_ms(meta.created_at),
        updated_at: to_rfc3339_ms(meta.updated_at),
        schema_version: meta.schema_version,
        contract_version: meta.contract_version.clone(),
        app_version: meta.app_version.clone(),
        index_version: meta.index_version,
        settings_snapshot: settings.clone(),
        stats: KbStats {
            files: meta.stats_files,
            chunks: meta.stats_chunks,
            vectors: meta.stats_vectors,
            fail_count: meta.stats_failed,
            size_bytes: 0,
        },
    }
}

fn pending(operation: &str, milestone: &str) -> AppError {
    AppError::new(
        ErrorCode::Internal,
        format!("KnowledgeBaseService::{operation} lands in {milestone}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use perknow_settings::default_app_settings;
    use perknow_storage::SqliteAppRepo;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// 临时目录：用纳秒时间戳保证唯一，测试结束删除。
    fn temp_root(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("perknow-{label}-{nanos}"));
        std::fs::create_dir_all(&path).expect("create temp root");
        path
    }

    /// `run_create` 的 W1 验收：复制源目录、建库、注册表可见；随后 `run_delete` 清理。
    #[test]
    fn create_then_delete_roundtrip() {
        let storage_root = temp_root("kb-storage");
        let source = temp_root("kb-source");
        std::fs::write(source.join("note.md"), b"# hello").expect("write source file");
        std::fs::create_dir_all(source.join("nested")).expect("create source dir");
        std::fs::write(source.join("nested").join("a.txt"), b"abc").expect("write nested file");

        let app: std::sync::Arc<dyn AppRepo> = std::sync::Arc::new(
            SqliteAppRepo::open(&storage_root.join("app.sqlite3")).expect("open app db"),
        );
        let app_settings = default_app_settings(&storage_root);
        let kb_id = "0199test-kb";
        let name = "测试知识库";

        run_create(
            &storage_root,
            &app,
            &app_settings,
            kb_id,
            name,
            &source,
            None,
        )
        .expect("create knowledge base");

        // 副本目录与数据库都在，注册表可见。
        let kb_root = storage_root.join(kb_id);
        assert!(kb_root.join("kb.sqlite3").is_file(), "kb database missing");
        assert!(
            kb_root.join("files").join("note.md").is_file(),
            "copied file missing"
        );
        assert!(
            kb_root.join("files").join("nested").join("a.txt").is_file(),
            "copied nested file missing"
        );
        // kb_meta.root_dir 必须指向 rename 后的最终目录，而不是暂存目录（回归：曾误写 .tmp 路径）。
        let repo = SqliteKbRepo::open(kb_id, &kb_root.join("kb.sqlite3")).expect("open kb db");
        let meta = repo
            .kb_meta_get(kb_id)
            .expect("read kb_meta")
            .expect("kb_meta row");
        assert_eq!(
            meta.root_dir,
            kb_root.to_string_lossy().to_string(),
            "kb_meta.root_dir must be the final directory"
        );
        drop(repo);

        let summary = app
            .registry_get(kb_id)
            .expect("query registry")
            .expect("registered");
        assert_eq!(summary.name, name);
        assert_eq!(summary.status, KbStatus::Ready);

        run_delete(&app, kb_id, &kb_root).expect("delete knowledge base");
        assert!(app.registry_get(kb_id).expect("query registry").is_none());
        assert!(!kb_root.exists(), "kb directory should be removed");

        let _ = std::fs::remove_dir_all(&storage_root);
        let _ = std::fs::remove_dir_all(&source);
    }

    /// 重启后注册表仍在、库文件可再次打开（W1-A1 的“重启后可列出/打开”）。
    #[test]
    fn registry_survives_reopen() {
        let storage_root = temp_root("kb-reopen");
        let source = temp_root("kb-reopen-src");
        std::fs::write(source.join("a.md"), b"x").expect("write source file");
        let app_settings = default_app_settings(&storage_root);
        {
            let app: std::sync::Arc<dyn AppRepo> = std::sync::Arc::new(
                SqliteAppRepo::open(&storage_root.join("app.sqlite3")).expect("open app db"),
            );
            run_create(
                &storage_root,
                &app,
                &app_settings,
                "0199reopen",
                "重开测试",
                &source,
                None,
            )
            .expect("create knowledge base");
        }

        // 重新打开应用库（等价于应用重启），注册表与库文件都应还在。
        let app_again =
            SqliteAppRepo::open(&storage_root.join("app.sqlite3")).expect("reopen app db");
        let summary = app_again
            .registry_get("0199reopen")
            .expect("query registry")
            .expect("registered after reopen");
        assert_eq!(summary.name, "重开测试");
        let kb_root = storage_root.join("0199reopen");
        assert!(kb_root.join("kb.sqlite3").is_file());
        let repo =
            SqliteKbRepo::open("0199reopen", &kb_root.join("kb.sqlite3")).expect("reopen kb db");
        assert!(repo.kb_meta_get("0199reopen").expect("read meta").is_some());

        let _ = std::fs::remove_dir_all(&storage_root);
        let _ = std::fs::remove_dir_all(&source);
    }

    /// 建库失败（源目录不存在）时不得留下暂存目录或注册表行。
    #[test]
    fn failed_create_leaves_no_registry_row() {
        let storage_root = temp_root("kb-fail-storage");
        let missing_source = storage_root.join("does-not-exist");
        let app: std::sync::Arc<dyn AppRepo> = std::sync::Arc::new(
            SqliteAppRepo::open(&storage_root.join("app.sqlite3")).expect("open app db"),
        );
        let app_settings = default_app_settings(&storage_root);

        let result = run_create(
            &storage_root,
            &app,
            &app_settings,
            "0199test-fail",
            "失败知识库",
            &missing_source,
            None,
        );
        assert!(result.is_err());
        assert!(app
            .registry_get("0199test-fail")
            .expect("query registry")
            .is_none());
        assert!(!storage_root.join("0199test-fail.tmp").exists());

        let _ = std::fs::remove_dir_all(&storage_root);
    }

    /// 打开已注册库：返回 KnowledgeBase（files_root/名称/统计），并写入“当前打开”。
    #[test]
    fn open_registered_returns_knowledge_base() {
        let storage_root = temp_root("kb-open");
        let source = temp_root("kb-open-src");
        std::fs::write(source.join("a.md"), b"x").expect("write source file");
        let app_settings = default_app_settings(&storage_root);
        let app: std::sync::Arc<dyn AppRepo> = std::sync::Arc::new(
            SqliteAppRepo::open(&storage_root.join("app.sqlite3")).expect("open app db"),
        );
        run_create(
            &storage_root,
            &app,
            &app_settings,
            "0199open",
            "打开测试",
            &source,
            None,
        )
        .expect("create knowledge base");

        let events: std::sync::Arc<dyn EventSink> =
            std::sync::Arc::new(perknow_core::NoopEventSink);
        let settings = std::sync::Arc::new(perknow_settings::SettingsServiceImpl::new(
            app.clone(),
            storage_root.clone(),
            events.clone(),
        ));
        let service = KbServiceImpl::new(app, settings, events, storage_root.clone());

        let kb = service.open_kb("0199open").expect("open knowledge base");
        assert_eq!(kb.kb_id, "0199open");
        assert_eq!(kb.name, "打开测试");
        assert_eq!(kb.status, KbStatus::Ready);
        assert!(kb.files_root.ends_with("files"));
        assert_eq!(service.current().expect("current kb").kb_id, "0199open");

        // 释放连接后才能删目录（Windows 上打开中的数据库文件无法删除）。
        drop(service);
        let _ = std::fs::remove_dir_all(&storage_root);
        let _ = std::fs::remove_dir_all(&source);
    }
}
