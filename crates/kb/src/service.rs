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

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, AppSettings, CreateKbRequest, ErrorCode, Event, ExportRequest,
    ImportKbRequest, IndexState, IndexStatusEvent, KbChangeKind, KbChangedEvent, KbMetaRow,
    KbOpDoneEvent, KbOpProgressEvent, KbSettings, KbStats, KbStatus, KbSummary, KnowledgeBase,
    MergeRequest, MineruMode, OpKind, OpStatus, OperationHandle, RebuildPlan, RebuildReason,
    RebuildStep, CONTRACT_VERSION, SCHEMA_VERSION,
};
use perknow_core::{
    io_error, new_kb_id, new_op_id, now_ms, now_rfc3339_ms, to_rfc3339_ms, CancelToken, EventSink,
};
use perknow_index::IndexService;
use perknow_pipeline::{Chunker, DocumentParser, Embedder};
use perknow_settings::{default_kb_settings, SettingsService, APP_VERSION};
use perknow_storage::{AppRepo, MetadataRepo, SqliteKbRepo};

use crate::archive::{export_kb, import_kb};
use crate::ingest::ingest_files;
use crate::merge::{run_merge, MergeDeps};
use crate::rebuild::{run_rebuild, RebuildDeps};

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
    /// 嵌入器（W2-B4）：`None` 时入库只建 BM25（明确降级）。
    pub embedder: Option<Arc<dyn Embedder>>,
}

/// 在途操作（供 `kb_list.in_flight_op` 与 `kb_cancel_op` 使用）。
struct OpEntry {
    handle: OperationHandle,
    cancel: CancelToken,
}

/// 知识库服务实现。
pub struct KbServiceImpl {
    app: Arc<dyn AppRepo>,
    settings: Arc<dyn SettingsService>,
    events: Arc<dyn EventSink>,
    storage_root: PathBuf,
    opened: Mutex<Option<OpenedKb>>,
    ingest: Option<Arc<IngestDeps>>,
    /// 在途长任务（create/import/export/delete）：只保存句柄与取消令牌。
    ops: Arc<Mutex<HashMap<String, OpEntry>>>,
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
            ops: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// 登记在途操作，返回可共享的取消令牌。
    fn begin_op(&self, handle: &OperationHandle) -> CancelToken {
        let cancel = CancelToken::new();
        if let Ok(mut ops) = self.ops.lock() {
            ops.insert(
                handle.op_id.clone(),
                OpEntry {
                    handle: handle.clone(),
                    cancel: cancel.clone(),
                },
            );
        }
        cancel
    }

    /// 是否有某类在途操作（W6：建库全局串行——双击/重复提交不应产生两份副本）。
    fn has_op_of_kind(&self, kind: OpKind) -> bool {
        self.ops
            .lock()
            .map(|ops| ops.values().any(|entry| entry.handle.kind == kind))
            .unwrap_or(false)
    }

    /// 某个库是否有在途操作（导入/融合/重构等排他操作的 `KB_BUSY` 判据）。
    fn has_op_for(&self, kb_id: &str) -> bool {
        self.ops
            .lock()
            .map(|ops| ops.values().any(|entry| entry.handle.kb_id == kb_id))
            .unwrap_or(false)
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
            embedder: None,
        }));
        self
    }

    /// 装配嵌入器（W2-B4）：入库时算向量写 Qdrant；不装配则 `vector=[]` 只建 BM25。
    ///
    /// 必须在 [`Self::with_ingest`] 之后调用。
    pub fn with_embedder(mut self, embedder: Arc<dyn Embedder>) -> Self {
        if let Some(deps) = self.ingest.as_ref() {
            self.ingest = Some(Arc::new(IngestDeps {
                parser: deps.parser.clone(),
                chunker: deps.chunker.clone(),
                index: deps.index.clone(),
                embedder: Some(embedder),
            }));
        }
        self
    }

    /// `kb_rebuild {kb_id}` 的入口：按“当前库级设置 vs `kb_meta.settings_snapshot`”的差异生成计划，
    /// 再交给 `KnowledgeBaseService::rebuild(plan)`（契约 §4 的命令只带 kb_id）。
    pub async fn rebuild_for_kb(&self, kb_id: &str) -> AppResult<OperationHandle> {
        let summary = self.app.registry_get(kb_id)?.ok_or_else(|| {
            AppError::new(ErrorCode::KbNotFound, "knowledge base is not registered")
        })?;
        let root = PathBuf::from(&summary.root_dir);
        if !root.is_dir() {
            return Err(AppError::new(
                ErrorCode::KbNotFound,
                "knowledge base directory is missing",
            ));
        }
        let (meta, current) = {
            let repo = SqliteKbRepo::open_existing(kb_id, &root.join("kb.sqlite3"))?;
            let meta = repo
                .kb_meta_get(kb_id)?
                .ok_or_else(|| AppError::new(ErrorCode::KbCorrupted, "kb_meta row is missing"))?;
            let current = repo.settings_get()?;
            (meta, current)
        };
        let reasons_detail =
            perknow_settings::patch::collect_rebuild_reasons(&meta.settings_snapshot, &current);
        let reason = if reasons_detail.iter().any(|d| d.field.starts_with("chunk.")) {
            RebuildReason::ChunkStrategy
        } else if reasons_detail
            .iter()
            .any(|d| d.field.starts_with("embedding."))
        {
            RebuildReason::EmbeddingModel
        } else if reasons_detail.iter().any(|d| d.field.starts_with("parse.")) {
            RebuildReason::ParseMode
        } else {
            RebuildReason::Manual
        };
        let plan = RebuildPlan {
            kb_id: kb_id.to_owned(),
            op_id: new_op_id(),
            reason,
            reasons_detail,
            steps: vec![
                RebuildStep::ClearCache,
                RebuildStep::Reparse,
                RebuildStep::Rechunk,
                RebuildStep::Reembed,
                RebuildStep::Reindex,
                RebuildStep::Verify,
            ],
            affected_files: summary.stats.files.min(u64::from(u32::MAX)) as u32,
            eta_ms: None,
            requires_confirm: true,
        };
        self.rebuild(plan).await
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
            } else if let Ok(repo) = SqliteKbRepo::open_existing(
                &summary.kb_id,
                &Path::new(&summary.root_dir).join("kb.sqlite3"),
            ) {
                // 注册表里的 stats_* 只是缓存；同步/入库完成后 kb_meta 才是权威值。
                // 每次 list 回读（不写注册表），避免 UI 长期显示“向量 0”。
                if let Ok(Some(meta)) = repo.kb_meta_get(&summary.kb_id) {
                    summary.stats.files = meta.stats_files;
                    summary.stats.chunks = meta.stats_chunks;
                    summary.stats.vectors = meta.stats_vectors;
                    summary.stats.fail_count = meta.stats_failed;
                    summary.schema_version = meta.schema_version;
                }
            }
        }
        // 在途任务以内存表为准（§1.3：事件只是通知，`kb_list` 是权威进度来源）。
        if let Ok(ops) = self.ops.lock() {
            for summary in &mut summaries {
                if let Some(entry) = ops
                    .values()
                    .find(|entry| entry.handle.kb_id == summary.kb_id)
                {
                    summary.in_flight_op = Some(entry.handle.clone());
                }
            }
        }
        Ok(summaries)
    }

    async fn create(&self, request: CreateKbRequest) -> AppResult<OperationHandle> {
        // W6 修复：同一时间只允许一个建库任务（UI 已禁用按钮，这里兜底防双击/多入口重复提交）。
        if self.has_op_of_kind(OpKind::KbCreate) {
            return Err(AppError::new(
                ErrorCode::KbBusy,
                "another knowledge base create is already in progress",
            ));
        }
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
        let ops = self.ops.clone();
        let cancel = self.begin_op(&handle);
        let worker_name = name.clone();
        let worker_kb_id = kb_id.clone();
        let worker_handle = handle.clone();
        let worker_cancel = cancel.clone();
        let _ = std::thread::spawn(move || {
            let progress = |phase: &str, done: u32, total: u32| {
                events.emit(Event::kb_op_progress(&KbOpProgressEvent {
                    op_id: worker_handle.op_id.clone(),
                    kb_id: worker_handle.kb_id.clone(),
                    kind: OpKind::KbCreate,
                    phase: phase.to_owned(),
                    done,
                    total,
                    message: None,
                }));
            };
            let outcome = run_create(
                &storage_root,
                &app,
                &app_settings,
                &worker_kb_id,
                &worker_name,
                &source,
                parse_mode.as_deref(),
                &worker_cancel,
                &progress,
            );
            match outcome {
                Ok((copied_files, copied_bytes)) => {
                    let root = storage_root.join(&worker_kb_id);
                    let mut status = OpStatus::Succeeded;
                    let mut result = serde_json::json!({
                        "files": copied_files,
                        "bytes": copied_bytes,
                    });
                    let mut cancelled = false;
                    let ingest_progress = |done: u32, total: u32| {
                        progress("indexing", done, total);
                        // W6：建库入库期间实时推送 index://status（状态栏“索引中”/进度），刷新旧版一直“就绪”。
                        let _ = events.emit(Event::index_status(&IndexStatusEvent {
                            kb_id: worker_kb_id.clone(),
                            indexed: u64::from(done),
                            total: u64::from(total),
                            failed: 0,
                            state: IndexState::Indexing,
                            last_error: None,
                        }));
                    };
                    if let Some(deps) = ingest.as_ref() {
                        progress("indexing", 0, 0);
                        let _ = events.emit(Event::index_status(&IndexStatusEvent {
                            kb_id: worker_kb_id.clone(),
                            indexed: 0,
                            total: copied_files,
                            failed: 0,
                            state: IndexState::Indexing,
                            last_error: None,
                        }));
                        let runtime = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build();
                        match runtime {
                            Ok(runtime) => match runtime.block_on(ingest_files(
                                &worker_kb_id,
                                &root,
                                deps.parser.as_ref(),
                                deps.chunker.as_ref(),
                                deps.index.as_ref(),
                                deps.embedder.as_deref(),
                                &worker_cancel,
                                &ingest_progress,
                            )) {
                                Ok(summary) => {
                                    if summary.failed > 0 {
                                        status = OpStatus::PartialFailed;
                                    }
                                    result["indexed"] = serde_json::json!(summary.indexed);
                                    result["skipped"] = serde_json::json!(summary.skipped);
                                    result["failed"] = serde_json::json!(summary.failed);
                                }
                                Err(error) if error.code == ErrorCode::Cancelled => {
                                    cancelled = true;
                                    result["indexing_error"] = serde_json::json!(error.message);
                                }
                                Err(error) => {
                                    status = OpStatus::PartialFailed;
                                    result["indexing_error"] = serde_json::json!(error.message);
                                }
                            },
                            Err(error) => {
                                status = OpStatus::PartialFailed;
                                result["indexing_error"] =
                                    serde_json::json!(format!("runtime: {error}"));
                            }
                        }
                    }
                    // 建库入库结束：推送最终 index://status（成功=Idle；有失败=Stale；无 ingest 数据=跳过）。
                    if result.get("indexed").is_some() {
                        let indexed_final = result["indexed"].as_u64().unwrap_or(0);
                        let failed_final = result["failed"].as_u64().unwrap_or(0) as u32;
                        let skipped_final = result["skipped"].as_u64().unwrap_or(0);
                        let final_state = if status == OpStatus::Succeeded
                            || cancelled
                            || worker_cancel.is_cancelled()
                        {
                            IndexState::Idle
                        } else {
                            IndexState::Stale
                        };
                        let _ = events.emit(Event::index_status(&IndexStatusEvent {
                            kb_id: worker_kb_id.clone(),
                            indexed: indexed_final,
                            total: indexed_final + u64::from(failed_final) + skipped_final,
                            failed: failed_final,
                            state: final_state,
                            last_error: None,
                        }));
                    }
                    if cancelled || worker_cancel.is_cancelled() {
                        cleanup_cancelled(&app, &worker_kb_id, &root);
                        events.emit(Event::kb_op_done(&KbOpDoneEvent {
                            op_id: worker_handle.op_id.clone(),
                            kb_id: worker_kb_id.clone(),
                            kind: OpKind::KbCreate,
                            status: OpStatus::Cancelled,
                            result: Some(result),
                            error: Some(AppError::cancelled()),
                        }));
                    } else {
                        let _ = refresh_registry(&app, &worker_kb_id, &root);
                        events.emit(Event::kb_op_done(&KbOpDoneEvent {
                            op_id: worker_handle.op_id.clone(),
                            kb_id: worker_kb_id.clone(),
                            kind: OpKind::KbCreate,
                            status,
                            result: Some(result),
                            error: None,
                        }));
                        events.emit(Event::kb_changed(&KbChangedEvent {
                            kb_id: worker_kb_id.clone(),
                            what: KbChangeKind::Files,
                        }));
                    }
                }
                Err(error) if error.code == ErrorCode::Cancelled => {
                    let root = storage_root.join(&worker_kb_id);
                    cleanup_cancelled(&app, &worker_kb_id, &root);
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_kb_id.clone(),
                        kind: OpKind::KbCreate,
                        status: OpStatus::Cancelled,
                        result: None,
                        error: Some(error),
                    }));
                }
                Err(error) => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_kb_id.clone(),
                        kind: OpKind::KbCreate,
                        status: OpStatus::Failed,
                        result: None,
                        error: Some(error),
                    }));
                }
            }
            if let Ok(mut ops) = ops.lock() {
                ops.remove(&worker_handle.op_id);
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
        let ops = self.ops.clone();
        let cancel = self.begin_op(&handle);
        let worker_handle = handle.clone();
        let worker_kb_id = kb_id.to_owned();
        let root_dir = PathBuf::from(&summary.root_dir);
        let _ = std::thread::spawn(move || {
            if cancel.is_cancelled() {
                events.emit(Event::kb_op_done(&KbOpDoneEvent {
                    op_id: worker_handle.op_id.clone(),
                    kb_id: worker_kb_id.clone(),
                    kind: OpKind::KbDelete,
                    status: OpStatus::Cancelled,
                    result: None,
                    error: Some(AppError::cancelled()),
                }));
                if let Ok(mut ops) = ops.lock() {
                    ops.remove(&worker_handle.op_id);
                }
                return;
            }
            let outcome = run_delete(&app, &worker_kb_id, &root_dir);
            match outcome {
                Ok(()) => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_kb_id.clone(),
                        kind: OpKind::KbDelete,
                        status: OpStatus::Succeeded,
                        result: Some(serde_json::json!({})),
                        error: None,
                    }));
                }
                Err(error) => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_kb_id.clone(),
                        kind: OpKind::KbDelete,
                        status: OpStatus::Failed,
                        result: None,
                        error: Some(error),
                    }));
                }
            }
            if let Ok(mut ops) = ops.lock() {
                ops.remove(&worker_handle.op_id);
            }
        });

        Ok(handle)
    }

    async fn import(&self, request: ImportKbRequest) -> AppResult<OperationHandle> {
        let zip = PathBuf::from(request.zip_path.trim());
        if !zip.is_file() {
            return Err(AppError::new(
                ErrorCode::PathNotFound,
                "export zip does not exist",
            ));
        }
        let storage_root = request
            .target_storage_root
            .as_deref()
            .map(str::trim)
            .filter(|root| !root.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.storage_root.clone());

        let kb_id = new_kb_id();
        let handle = OperationHandle {
            op_id: new_op_id(),
            kb_id: kb_id.clone(),
            kind: OpKind::KbImport,
            started_at: now_rfc3339_ms(),
        };
        let cancel = self.begin_op(&handle);
        let worker_handle = handle.clone();
        let worker_cancel = cancel.clone();
        let worker_kb_id = kb_id.clone();
        let worker_name = request.target_name.clone();
        let app = self.app.clone();
        let events = self.events.clone();
        let ops = self.ops.clone();
        let ingest = self.ingest.clone();

        let _ = std::thread::spawn(move || {
            let progress = |phase: &str, done: u32, total: u32| {
                events.emit(Event::kb_op_progress(&KbOpProgressEvent {
                    op_id: worker_handle.op_id.clone(),
                    kb_id: worker_handle.kb_id.clone(),
                    kind: OpKind::KbImport,
                    phase: phase.to_owned(),
                    done,
                    total,
                    message: None,
                }));
            };
            let finish =
                |status: OpStatus, result: Option<serde_json::Value>, error: Option<AppError>| {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_kb_id.clone(),
                        kind: OpKind::KbImport,
                        status,
                        result,
                        error,
                    }));
                };

            match import_kb(
                &zip,
                &storage_root,
                &worker_kb_id,
                worker_name.as_deref(),
                &worker_cancel,
                &progress,
            ) {
                Ok(imported) => {
                    let prepared = (|| -> AppResult<KbMetaRow> {
                        let repo = SqliteKbRepo::open(
                            &imported.kb_id,
                            &imported.root_dir.join("kb.sqlite3"),
                        )?;
                        repo.kb_meta_get(&imported.kb_id)?.ok_or_else(|| {
                            AppError::new(ErrorCode::KbCorrupted, "imported kb_meta row is missing")
                        })
                    })();
                    let meta = match prepared {
                        Ok(meta) => meta,
                        Err(error) => {
                            let _ = std::fs::remove_dir_all(&imported.root_dir);
                            finish(OpStatus::Failed, None, Some(error));
                            if let Ok(mut ops) = ops.lock() {
                                ops.remove(&worker_handle.op_id);
                            }
                            return;
                        }
                    };
                    let summary = summary_from_meta(&meta, &imported.root_dir, imported.size_bytes);
                    if let Err(error) = app.registry_put(&summary) {
                        let _ = std::fs::remove_dir_all(&imported.root_dir);
                        finish(OpStatus::Failed, None, Some(error));
                        if let Ok(mut ops) = ops.lock() {
                            ops.remove(&worker_handle.op_id);
                        }
                        return;
                    }

                    let mut status = OpStatus::Succeeded;
                    let mut result = serde_json::json!({
                        "files": imported.files,
                        "bytes": imported.size_bytes,
                        "index_restored": false,
                        "rebuilt": false,
                    });
                    let mut cancelled = false;

                    // 1) W4-A1：包里有索引快照 → 交给 IndexService::restore（内部负责 kb_id rekey）。
                    let mut restore_failed = false;
                    if imported.has_index {
                        if let Some(deps) = ingest.as_ref() {
                            progress("restoring_index", 0, 0);
                            match tokio::runtime::Builder::new_current_thread()
                                .enable_all()
                                .build()
                            {
                                Ok(runtime) => match runtime.block_on(
                                    deps.index
                                        .restore(&imported.kb_id, &imported.root_dir.join("index")),
                                ) {
                                    Ok(()) => {
                                        result["index_restored"] = serde_json::json!(true);
                                    }
                                    Err(error) => {
                                        restore_failed = true;
                                        result["index_restore_error"] = serde_json::json!(format!(
                                            "{}: {}",
                                            error.code.as_str(),
                                            error.message
                                        ));
                                    }
                                },
                                Err(error) => {
                                    restore_failed = true;
                                    result["index_restore_error"] =
                                        serde_json::json!(format!("runtime: {error}"));
                                }
                            }
                        } else {
                            restore_failed = true;
                            result["index_restore_error"] =
                                serde_json::json!("ingest pipeline is not assembled");
                        }
                    }

                    // 2) 无快照 / 恢复失败 → 先标 stale，再清空旧 file/chunk 行并整库重建索引。
                    let needs_rebuild = !imported.has_index || restore_failed;
                    if needs_rebuild {
                        if restore_failed {
                            if let Ok(repo) = SqliteKbRepo::open(
                                &imported.kb_id,
                                &imported.root_dir.join("kb.sqlite3"),
                            ) {
                                let _ = repo.mark_index_stale();
                            }
                        }
                        let reset = SqliteKbRepo::open(
                            &imported.kb_id,
                            &imported.root_dir.join("kb.sqlite3"),
                        )
                        .and_then(|repo| repo.reset_files());
                        if let Err(error) = reset {
                            finish(OpStatus::Failed, Some(result), Some(error));
                            if let Ok(mut ops) = ops.lock() {
                                ops.remove(&worker_handle.op_id);
                            }
                            return;
                        }
                        result["rebuilt"] = serde_json::json!(true);
                        let ingest_progress = |done: u32, total: u32| {
                            progress("indexing", done, total);
                        };
                        if let Some(deps) = ingest.as_ref() {
                            progress("indexing", 0, 0);
                            match tokio::runtime::Builder::new_current_thread()
                                .enable_all()
                                .build()
                            {
                                Ok(runtime) => match runtime.block_on(ingest_files(
                                    &imported.kb_id,
                                    &imported.root_dir,
                                    deps.parser.as_ref(),
                                    deps.chunker.as_ref(),
                                    deps.index.as_ref(),
                                    deps.embedder.as_deref(),
                                    &worker_cancel,
                                    &ingest_progress,
                                )) {
                                    Ok(summary) => {
                                        if summary.failed > 0 {
                                            status = OpStatus::PartialFailed;
                                        }
                                        result["indexed"] = serde_json::json!(summary.indexed);
                                        result["skipped"] = serde_json::json!(summary.skipped);
                                        result["failed"] = serde_json::json!(summary.failed);
                                    }
                                    Err(error) if error.code == ErrorCode::Cancelled => {
                                        cancelled = true;
                                        result["indexing_error"] = serde_json::json!(error.message);
                                    }
                                    Err(error) => {
                                        status = OpStatus::PartialFailed;
                                        result["indexing_error"] = serde_json::json!(error.message);
                                    }
                                },
                                Err(error) => {
                                    status = OpStatus::PartialFailed;
                                    result["indexing_error"] =
                                        serde_json::json!(format!("runtime: {error}"));
                                }
                            }
                        }
                    }
                    if cancelled || worker_cancel.is_cancelled() {
                        cleanup_cancelled(&app, &imported.kb_id, &imported.root_dir);
                        finish(
                            OpStatus::Cancelled,
                            Some(result),
                            Some(AppError::cancelled()),
                        );
                    } else {
                        if needs_rebuild {
                            let _ = refresh_registry(&app, &imported.kb_id, &imported.root_dir);
                        }
                        finish(status, Some(result), None);
                        events.emit(Event::kb_changed(&KbChangedEvent {
                            kb_id: imported.kb_id.clone(),
                            what: KbChangeKind::Files,
                        }));
                    }
                }
                Err(error) if error.code == ErrorCode::Cancelled => {
                    finish(OpStatus::Cancelled, None, Some(error));
                }
                Err(error) => {
                    finish(OpStatus::Failed, None, Some(error));
                }
            }
            if let Ok(mut ops) = ops.lock() {
                ops.remove(&worker_handle.op_id);
            }
        });

        Ok(handle)
    }

    async fn export(&self, request: ExportRequest) -> AppResult<OperationHandle> {
        let kb = self.current().ok_or_else(|| {
            AppError::new(
                ErrorCode::KbNotFound,
                "no knowledge base is open (kb_export exports the open knowledge base)",
            )
        })?;
        if self.has_op_for(&kb.kb_id) {
            return Err(AppError::new(
                ErrorCode::KbBusy,
                "knowledge base has an operation in flight",
            ));
        }
        let handle = OperationHandle {
            op_id: new_op_id(),
            kb_id: kb.kb_id.clone(),
            kind: OpKind::KbExport,
            started_at: now_rfc3339_ms(),
        };
        let cancel = self.begin_op(&handle);
        let worker_handle = handle.clone();
        let worker_cancel = cancel.clone();
        let root = PathBuf::from(&kb.root_dir);
        let previous_status = kb.status;
        let app = self.app.clone();
        let events = self.events.clone();
        let ops = self.ops.clone();
        let ingest = self.ingest.clone();
        let storage_root = self.storage_root.clone();

        // 导出期间持“忙”：UI 显示进度，且该库的写操作会被 `KB_BUSY` 挡住（§6）。
        app.registry_set_status(&worker_handle.kb_id, KbStatus::Busy)?;

        let _ = std::thread::spawn(move || {
            let progress = |phase: &str, done: u32, total: u32| {
                events.emit(Event::kb_op_progress(&KbOpProgressEvent {
                    op_id: worker_handle.op_id.clone(),
                    kb_id: worker_handle.kb_id.clone(),
                    kind: OpKind::KbExport,
                    phase: phase.to_owned(),
                    done,
                    total,
                    message: None,
                }));
            };
            // W4-A1：导出索引快照到临时目录，再交给 archive 打进 kb/index/**。
            // 快照失败不阻断导出：降级为「不含索引」，导入时整库重建（结果里带 index_warning）。
            let mut snapshot_dir: Option<PathBuf> = None;
            let mut index_warning: Option<String> = None;
            if request.include_index {
                if let Some(deps) = ingest.as_ref() {
                    let dir = storage_root.join(".export-tmp").join(&worker_handle.op_id);
                    let _ = std::fs::remove_dir_all(&dir);
                    let snapshot = match std::fs::create_dir_all(&dir) {
                        Err(error) => Err(perknow_core::io_error(
                            "create export snapshot directory",
                            &error,
                        )),
                        Ok(()) => match tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                        {
                            Ok(runtime) => {
                                runtime.block_on(deps.index.snapshot(&worker_handle.kb_id, &dir))
                            }
                            Err(error) => Err(AppError::new(
                                ErrorCode::Internal,
                                format!("export snapshot runtime: {error}"),
                            )),
                        },
                    };
                    match snapshot {
                        Ok(()) => snapshot_dir = Some(dir),
                        Err(error) => {
                            let _ = std::fs::remove_dir_all(&dir);
                            index_warning =
                                Some(format!("{}: {}", error.code.as_str(), error.message));
                        }
                    }
                }
            }
            let outcome = (|| -> AppResult<crate::archive::ExportOutcome> {
                let repo =
                    SqliteKbRepo::open_existing(&worker_handle.kb_id, &root.join("kb.sqlite3"))?;
                export_kb(
                    &worker_handle.kb_id,
                    &root,
                    &repo,
                    &request,
                    snapshot_dir.as_deref(),
                    &worker_cancel,
                    &progress,
                )
            })();
            if let Some(dir) = snapshot_dir.as_ref() {
                let _ = std::fs::remove_dir_all(dir);
            }
            // W5-B1：`.export-tmp` 父目录在空时一并清理（不残留空目录）。
            let _ = std::fs::remove_dir(storage_root.join(".export-tmp"));
            let _ = app.registry_set_status(&worker_handle.kb_id, previous_status);
            match outcome {
                Ok(outcome) => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_handle.kb_id.clone(),
                        kind: OpKind::KbExport,
                        status: OpStatus::Succeeded,
                        result: Some(serde_json::json!({
                            "zip_path": request.zip_path,
                            "files": outcome.files,
                            "bytes": outcome.bytes,
                            "chunks": outcome.chunks,
                            "index_included": outcome.index_included,
                            "index_warning": index_warning,
                        })),
                        error: None,
                    }));
                }
                Err(error) if error.code == ErrorCode::Cancelled => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_handle.kb_id.clone(),
                        kind: OpKind::KbExport,
                        status: OpStatus::Cancelled,
                        result: None,
                        error: Some(error),
                    }));
                }
                Err(error) => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_handle.kb_id.clone(),
                        kind: OpKind::KbExport,
                        status: OpStatus::Failed,
                        result: None,
                        error: Some(error),
                    }));
                }
            }
            if let Ok(mut ops) = ops.lock() {
                ops.remove(&worker_handle.op_id);
            }
        });

        Ok(handle)
    }

    async fn merge(&self, request: MergeRequest) -> AppResult<OperationHandle> {
        if request.source_kb_id == request.target_kb_id {
            return Err(AppError::new(
                ErrorCode::PathConflict,
                "source and target knowledge bases must differ",
            ));
        }
        let source = self
            .app
            .registry_get(&request.source_kb_id)?
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::KbNotFound,
                    "source knowledge base is not registered",
                )
            })?;
        let target = self
            .app
            .registry_get(&request.target_kb_id)?
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::KbNotFound,
                    "target knowledge base is not registered",
                )
            })?;
        if self.has_op_for(&request.source_kb_id) || self.has_op_for(&request.target_kb_id) {
            return Err(AppError::new(
                ErrorCode::KbBusy,
                "knowledge base has an operation in flight",
            ));
        }
        let deps = self.ingest.clone().ok_or_else(|| {
            AppError::new(
                ErrorCode::Internal,
                "merge requires the ingest pipeline (parser/chunker/index)",
            )
        })?;
        // 两库都按写锁处理：若恰好打开着其中之一，先关闭（与 delete 同口径），合并后可重新打开。
        if let Some(current) = self.current() {
            if current.kb_id == request.source_kb_id || current.kb_id == request.target_kb_id {
                let _ = self.take_opened();
            }
        }

        let handle = OperationHandle {
            op_id: new_op_id(),
            kb_id: request.target_kb_id.clone(),
            kind: OpKind::KbMerge,
            started_at: now_rfc3339_ms(),
        };
        let cancel = self.begin_op(&handle);
        let worker_handle = handle.clone();
        let worker_cancel = cancel.clone();
        let app = self.app.clone();
        let events = self.events.clone();
        let ops = self.ops.clone();
        let worker_request = request.clone();
        let source_status = source.status;
        let target_status = target.status;
        let restore = |status: KbStatus| {
            if status == KbStatus::Busy {
                KbStatus::Ready
            } else {
                status
            }
        };
        // 写锁语义：融合期间两库都是 busy；结束（成功/失败/取消）后恢复原状态。
        app.registry_set_status(&request.source_kb_id, KbStatus::Busy)?;
        app.registry_set_status(&request.target_kb_id, KbStatus::Busy)?;

        let _ = std::thread::spawn(move || {
            let progress = |phase: &str, done: u32, total: u32| {
                events.emit(Event::kb_op_progress(&KbOpProgressEvent {
                    op_id: worker_handle.op_id.clone(),
                    kb_id: worker_handle.kb_id.clone(),
                    kind: OpKind::KbMerge,
                    phase: phase.to_owned(),
                    done,
                    total,
                    message: None,
                }));
            };
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let outcome = match runtime {
                Ok(runtime) => {
                    let merge_deps = MergeDeps {
                        app: &app,
                        events: &events,
                        parser: deps.parser.as_ref(),
                        chunker: deps.chunker.as_ref(),
                        index: deps.index.as_ref(),
                        embedder: deps.embedder.as_deref(),
                    };
                    runtime.block_on(run_merge(
                        &worker_request,
                        &worker_handle.op_id,
                        &merge_deps,
                        &worker_cancel,
                        &progress,
                    ))
                }
                Err(error) => Err(AppError::new(
                    ErrorCode::Internal,
                    format!("merge runtime: {error}"),
                )),
            };
            // move 成功后源库已删除 → 恢复状态会 KB_NOT_FOUND，忽略即可。
            let _ = app.registry_set_status(&worker_request.target_kb_id, restore(target_status));
            let _ = app.registry_set_status(&worker_request.source_kb_id, restore(source_status));

            match outcome {
                Ok(result) => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_handle.kb_id.clone(),
                        kind: OpKind::KbMerge,
                        status: OpStatus::Succeeded,
                        result: Some(serde_json::json!({
                            "entries": result.entries,
                            "copied": result.copied,
                            "overwritten": result.overwritten,
                            "skipped": result.skipped,
                            "source_deleted": result.source_deleted,
                        })),
                        error: None,
                    }));
                    events.emit(Event::kb_changed(&KbChangedEvent {
                        kb_id: worker_request.target_kb_id.clone(),
                        what: KbChangeKind::Files,
                    }));
                    if result.source_deleted {
                        events.emit(Event::kb_changed(&KbChangedEvent {
                            kb_id: worker_request.source_kb_id.clone(),
                            what: KbChangeKind::Meta,
                        }));
                    }
                }
                Err(error) if error.code == ErrorCode::Cancelled => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_handle.kb_id.clone(),
                        kind: OpKind::KbMerge,
                        status: OpStatus::Cancelled,
                        result: None,
                        error: Some(error),
                    }));
                }
                Err(error) => {
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_handle.kb_id.clone(),
                        kind: OpKind::KbMerge,
                        status: OpStatus::Failed,
                        result: None,
                        error: Some(error),
                    }));
                }
            }
            if let Ok(mut ops) = ops.lock() {
                ops.remove(&worker_handle.op_id);
            }
        });

        Ok(handle)
    }

    async fn rebuild(&self, plan: RebuildPlan) -> AppResult<OperationHandle> {
        let kb_id = plan.kb_id.clone();
        if kb_id.trim().is_empty() {
            return Err(AppError::new(
                ErrorCode::SettingsInvalid,
                "rebuild plan has an empty kb_id",
            ));
        }
        let summary = self.app.registry_get(&kb_id)?.ok_or_else(|| {
            AppError::new(ErrorCode::KbNotFound, "knowledge base is not registered")
        })?;
        let root = PathBuf::from(&summary.root_dir);
        if !root.is_dir() {
            return Err(AppError::new(
                ErrorCode::KbNotFound,
                "knowledge base directory is missing",
            ));
        }
        if self.has_op_for(&kb_id) {
            return Err(AppError::new(
                ErrorCode::KbBusy,
                "knowledge base has an operation in flight",
            ));
        }
        let deps = self.ingest.clone().ok_or_else(|| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "rebuild requires the parse/embedding pipeline and models",
            )
        })?;
        if self.current().map(|kb| kb.kb_id == kb_id).unwrap_or(false) {
            let _ = self.take_opened();
        }

        let op_id = if plan.op_id.trim().is_empty() {
            new_op_id()
        } else {
            plan.op_id.clone()
        };
        let worker_plan = RebuildPlan {
            op_id: op_id.clone(),
            ..plan
        };
        let handle = OperationHandle {
            op_id,
            kb_id: kb_id.clone(),
            kind: OpKind::KbRebuild,
            started_at: now_rfc3339_ms(),
        };
        let cancel = self.begin_op(&handle);
        let worker_handle = handle.clone();
        let worker_cancel = cancel.clone();
        let app = self.app.clone();
        let events = self.events.clone();
        let ops = self.ops.clone();
        let previous_status = summary.status;
        let restore_status = if previous_status == KbStatus::Busy {
            KbStatus::Ready
        } else {
            previous_status
        };
        app.registry_set_status(&kb_id, KbStatus::Busy)?;

        let _ = std::thread::spawn(move || {
            let progress = |phase: &str, done: u32, total: u32| {
                events.emit(Event::kb_op_progress(&KbOpProgressEvent {
                    op_id: worker_handle.op_id.clone(),
                    kb_id: worker_handle.kb_id.clone(),
                    kind: OpKind::KbRebuild,
                    phase: phase.to_owned(),
                    done,
                    total,
                    message: None,
                }));
            };
            // W6：重建期间向状态栏推送 index://status（indexing → idle/stale），之前没有任何发送方。
            let _ = events.emit(Event::index_status(&IndexStatusEvent {
                kb_id: worker_handle.kb_id.clone(),
                indexed: 0,
                total: u64::from(worker_plan.affected_files),
                failed: 0,
                state: IndexState::Indexing,
                last_error: None,
            }));
            let outcome = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => {
                    let rebuild_deps = RebuildDeps {
                        parser: deps.parser.as_ref(),
                        chunker: deps.chunker.as_ref(),
                        index: deps.index.as_ref(),
                        embedder: deps.embedder.as_deref(),
                    };
                    runtime.block_on(run_rebuild(
                        &worker_plan,
                        &root,
                        &rebuild_deps,
                        &worker_cancel,
                        &progress,
                    ))
                }
                Err(error) => Err(AppError::new(
                    ErrorCode::Internal,
                    format!("rebuild runtime: {error}"),
                )),
            };
            let _ = app.registry_set_status(&kb_id, restore_status);
            match outcome {
                Ok(result) => {
                    let _ = refresh_registry(&app, &kb_id, &root);
                    let status = if result.failed > 0 || result.warnings > 0 {
                        OpStatus::PartialFailed
                    } else {
                        OpStatus::Succeeded
                    };
                    let _ = events.emit(Event::index_status(&IndexStatusEvent {
                        kb_id: worker_handle.kb_id.clone(),
                        indexed: u64::from(result.files),
                        total: u64::from(result.files + result.failed + result.skipped),
                        failed: result.failed,
                        state: if result.failed > 0 || result.warnings > 0 {
                            IndexState::Stale
                        } else {
                            IndexState::Idle
                        },
                        last_error: None,
                    }));
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_handle.kb_id.clone(),
                        kind: OpKind::KbRebuild,
                        status,
                        result: Some(serde_json::json!({
                            "files": result.files,
                            "failed": result.failed,
                            "skipped": result.skipped,
                            "warnings": result.warnings,
                        })),
                        error: None,
                    }));
                    events.emit(Event::kb_changed(&KbChangedEvent {
                        kb_id: worker_handle.kb_id.clone(),
                        what: KbChangeKind::Index,
                    }));
                }
                Err(error) if error.code == ErrorCode::Cancelled => {
                    // 取消：旧索引仍在，回到就绪。
                    let _ = events.emit(Event::index_status(&IndexStatusEvent {
                        kb_id: worker_handle.kb_id.clone(),
                        indexed: 0,
                        total: 0,
                        failed: 0,
                        state: IndexState::Idle,
                        last_error: None,
                    }));
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_handle.kb_id.clone(),
                        kind: OpKind::KbRebuild,
                        status: OpStatus::Cancelled,
                        result: None,
                        error: Some(error),
                    }));
                }
                Err(error) => {
                    let _ = events.emit(Event::index_status(&IndexStatusEvent {
                        kb_id: worker_handle.kb_id.clone(),
                        indexed: 0,
                        total: 0,
                        failed: 0,
                        state: IndexState::Stale,
                        last_error: Some(error.code.as_str().to_owned()),
                    }));
                    events.emit(Event::kb_op_done(&KbOpDoneEvent {
                        op_id: worker_handle.op_id.clone(),
                        kb_id: worker_handle.kb_id.clone(),
                        kind: OpKind::KbRebuild,
                        status: OpStatus::Failed,
                        result: None,
                        error: Some(error),
                    }));
                }
            }
            if let Ok(mut ops) = ops.lock() {
                ops.remove(&worker_handle.op_id);
            }
        });

        Ok(handle)
    }

    async fn cancel(&self, op_id: &str) -> AppResult<()> {
        // 契约：幂等；未知/已完成 → Ok；已知在途 → 触发取消并把清理交给工作线程。
        let token = self
            .ops
            .lock()
            .ok()
            .and_then(|ops| ops.get(op_id).map(|entry| entry.cancel.clone()));
        if let Some(token) = token {
            token.cancel();
        }
        Ok(())
    }
}

/// 线程里的建库：复制 → 建库 → rename → 注册；任一步失败清理暂存/成品目录。
#[allow(clippy::too_many_arguments)] // 线程入口：参数即一次建库的全部输入，拆结构体反而更难读
fn run_create(
    storage_root: &Path,
    app: &Arc<dyn AppRepo>,
    app_settings: &AppSettings,
    kb_id: &str,
    name: &str,
    source: &Path,
    parse_mode: Option<&str>,
    cancel: &CancelToken,
    progress: &dyn Fn(&str, u32, u32),
) -> AppResult<(u64, u64)> {
    let staging = storage_root.join(format!("{kb_id}.tmp"));
    let final_dir = storage_root.join(kb_id);
    cancel.check()?;
    // 先预算文件数（源目录不可读时不应留下 .tmp）。
    let (total_files, _) = count_tree(source, cancel)?;

    std::fs::create_dir_all(&staging)
        .map_err(|error| io_error("create staging directory", &error))?;
    let mut copied_files = 0u64;
    let mut copied_bytes = 0u64;
    let prepared = copy_tree(
        source,
        &staging.join("files"),
        &mut copied_files,
        &mut copied_bytes,
        total_files,
        cancel,
        progress,
    )
    .and_then(|()| {
        cancel.check()?;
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

/// 取消后的清理：删半成品目录与注册表行（失败忽略，留给启动清理兜底）。
fn cleanup_cancelled(app: &Arc<dyn AppRepo>, kb_id: &str, root: &Path) {
    let _ = std::fs::remove_dir_all(root);
    let _ = app.registry_delete(kb_id);
}

/// 按 `kb_meta` 的真实统计刷新注册表（入库/导入收尾调用）。
fn refresh_registry(app: &Arc<dyn AppRepo>, kb_id: &str, root: &Path) -> AppResult<KbSummary> {
    let repo = SqliteKbRepo::open_existing(kb_id, &root.join("kb.sqlite3"))?;
    repo.stats_refresh()?;
    let meta = repo.kb_meta_get(kb_id)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::KbCorrupted,
            "kb_meta row is missing (knowledge base is not initialised)",
        )
    })?;
    let mut summary = app
        .registry_get(kb_id)?
        .unwrap_or_else(|| summary_from_meta(&meta, root, 0));
    summary.name = meta.name.clone();
    summary.root_dir = meta.root_dir.clone();
    summary.status = KbStatus::Ready;
    summary.app_version = meta.app_version.clone();
    summary.schema_version = meta.schema_version;
    summary.stats.files = meta.stats_files;
    summary.stats.chunks = meta.stats_chunks;
    summary.stats.vectors = meta.stats_vectors;
    summary.stats.fail_count = meta.stats_failed;
    summary.in_flight_op = None;
    app.registry_put(&summary)?;
    Ok(summary)
}

/// 由 `kb_meta` 组装注册表行（新建/导入共用）。
fn summary_from_meta(meta: &KbMetaRow, root: &Path, size_bytes: u64) -> KbSummary {
    KbSummary {
        kb_id: meta.kb_id.clone(),
        name: meta.name.clone(),
        root_dir: root.to_string_lossy().to_string(),
        status: KbStatus::Ready,
        last_opened_at: None,
        stats: KbStats {
            files: meta.stats_files,
            chunks: meta.stats_chunks,
            vectors: meta.stats_vectors,
            fail_count: meta.stats_failed,
            size_bytes,
        },
        app_version: meta.app_version.clone(),
        schema_version: meta.schema_version,
        in_flight_op: None,
    }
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
fn copy_tree(
    source: &Path,
    target: &Path,
    files: &mut u64,
    bytes: &mut u64,
    total_files: u64,
    cancel: &CancelToken,
    progress: &dyn Fn(&str, u32, u32),
) -> AppResult<()> {
    std::fs::create_dir_all(target)
        .map_err(|error| io_error("create destination directory", &error))?;
    let entries =
        std::fs::read_dir(source).map_err(|error| io_error("read source directory", &error))?;
    for entry in entries {
        cancel.check()?;
        let entry = entry.map_err(|error| io_error("read source entry", &error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| io_error("inspect source entry", &error))?;
        let destination = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_tree(
                &entry.path(),
                &destination,
                files,
                bytes,
                total_files,
                cancel,
                progress,
            )?;
        } else if file_type.is_file() {
            std::fs::copy(entry.path(), &destination)
                .map_err(|error| io_error("copy file into knowledge base", &error))?;
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            *files += 1;
            *bytes += size;
            progress(
                "copying",
                (*files).min(u64::from(u32::MAX)) as u32,
                total_files.min(u64::from(u32::MAX)) as u32,
            );
        }
    }
    Ok(())
}

/// 预算源目录文件数（进度总数；不预读内容）。
fn count_tree(source: &Path, cancel: &CancelToken) -> AppResult<(u64, u64)> {
    cancel.check()?;
    let mut files = 0u64;
    let mut bytes = 0u64;
    let entries =
        std::fs::read_dir(source).map_err(|error| io_error("read source directory", &error))?;
    for entry in entries {
        cancel.check()?;
        let entry = entry.map_err(|error| io_error("read source entry", &error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| io_error("inspect source entry", &error))?;
        if file_type.is_dir() {
            let (nested_files, nested_bytes) = count_tree(&entry.path(), cancel)?;
            files += nested_files;
            bytes += nested_bytes;
        } else if file_type.is_file() {
            files += 1;
            bytes += entry.metadata().map(|meta| meta.len()).unwrap_or(0);
        }
    }
    Ok((files, bytes))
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

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use perknow_contracts::{
        Block, BlockType, Bm25Query, ExportManifest, FileKind, FileRef, ParseOptions,
        ParsedDocument, ParserHealth, ParserInfo, SourceLocation,
    };
    use perknow_index::IndexStore;
    use perknow_pipeline::RecursiveChunker;
    use perknow_settings::default_app_settings;
    use perknow_storage::SqliteAppRepo;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// 临时目录：用纳秒时间戳保证唯一，测试结束删除。
    ///
    /// 优先 `PERKNOW_TEST_TMP`（受限环境里 `%TEMP%` 不可写时显式指定），
    /// 否则回退到 `<cwd>/.tmp/test-tmp`，保证本机与 CI 都能跑。
    fn temp_root(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let name = format!("perknow-{label}-{nanos}");
        let mut base = std::env::var_os("PERKNOW_TEST_TMP")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let mut path = base.join(&name);
        if std::fs::create_dir_all(&path).is_err() {
            base = std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(".tmp")
                .join("test-tmp");
            path = base.join(&name);
            std::fs::create_dir_all(&path).expect("create local temp root");
        }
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
            &CancelToken::new(),
            &|_, _, _| {},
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
                &CancelToken::new(),
                &|_, _, _| {},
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
            &CancelToken::new(),
            &|_, _, _| {},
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
            &CancelToken::new(),
            &|_, _, _| {},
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

    /// W2-A1：导出→导入回到新库，清单/校验和/主键重写都走通。
    #[test]
    fn export_then_import_roundtrip() {
        let storage_root = temp_root("kb-export");
        let source = temp_root("kb-export-src");
        std::fs::write(source.join("a.md"), b"# hello\n").expect("write source file");
        let app: std::sync::Arc<dyn AppRepo> = std::sync::Arc::new(
            SqliteAppRepo::open(&storage_root.join("app.sqlite3")).expect("open app db"),
        );
        let app_settings = default_app_settings(&storage_root);
        run_create(
            &storage_root,
            &app,
            &app_settings,
            "0199export",
            "导出测试",
            &source,
            None,
            &CancelToken::new(),
            &|_, _, _| {},
        )
        .expect("create knowledge base");

        let zip_path = storage_root.join("kb-export.zip");
        let request = ExportRequest {
            zip_path: zip_path.to_string_lossy().to_string(),
            include_cache: false,
            include_index: false,
        };
        let root = storage_root.join("0199export");
        let cancel = CancelToken::new();
        let repo =
            SqliteKbRepo::open_existing("0199export", &root.join("kb.sqlite3")).expect("open kb");
        let outcome = export_kb(
            "0199export",
            &root,
            &repo,
            &request,
            None,
            &cancel,
            &|_, _, _| {},
        )
        .expect("export");
        assert_eq!(outcome.files, 2, "kb.sqlite3 + a.md");
        drop(repo);

        let imported = import_kb(
            &zip_path,
            &storage_root,
            "0199import",
            None,
            &cancel,
            &|_, _, _| {},
        )
        .expect("import");
        assert_eq!(imported.kb_id, "0199import");
        assert_eq!(imported.files, 1);
        assert!(imported.root_dir.join("kb.sqlite3").is_file());
        assert!(imported.root_dir.join("files").join("a.md").is_file());

        let repo = SqliteKbRepo::open("0199import", &imported.root_dir.join("kb.sqlite3"))
            .expect("open imported kb");
        let meta = repo
            .kb_meta_get("0199import")
            .expect("read meta")
            .expect("meta row");
        assert_eq!(meta.name, "导出测试");
        assert_eq!(
            meta.root_dir,
            imported.root_dir.to_string_lossy().to_string()
        );
        drop(repo);

        let _ = std::fs::remove_dir_all(&storage_root);
        let _ = std::fs::remove_dir_all(&source);
    }

    struct IndexTestParser;

    #[async_trait]
    impl DocumentParser for IndexTestParser {
        async fn parse(
            &self,
            file: FileRef,
            _opts: ParseOptions,
            _cancel: CancelToken,
        ) -> AppResult<ParsedDocument> {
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
                    text: Some("hello index snapshot body".to_owned()),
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
                parsed_at: now_rfc3339_ms(),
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

    async fn wait_for_op(service: &KbServiceImpl, kb_id: &str) {
        for _ in 0..400 {
            if !service.has_op_for(kb_id) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("operation for {kb_id} did not finish in time");
    }

    /// W4-A1：导出带索引快照（kb/index/** + manifest.index.tantivy=true），导入为新库恢复索引后可检索。
    #[tokio::test]
    async fn export_import_restores_index_snapshot() {
        let storage_root = temp_root("kb-idx-export");
        let source = temp_root("kb-idx-export-src");
        std::fs::write(source.join("note.md"), b"# hello\n\nindex snapshot body")
            .expect("write source");
        let app: std::sync::Arc<dyn AppRepo> = std::sync::Arc::new(
            SqliteAppRepo::open(&storage_root.join("app.sqlite3")).expect("open app db"),
        );
        let app_settings = default_app_settings(&storage_root);
        run_create(
            &storage_root,
            &app,
            &app_settings,
            "0199idx",
            "索引导出",
            &source,
            None,
            &CancelToken::new(),
            &|_, _, _| {},
        )
        .expect("create knowledge base");
        let root = storage_root.join("0199idx");
        let tantivy_root = storage_root.join("tantivy-root");
        let index: std::sync::Arc<dyn IndexService> =
            std::sync::Arc::new(IndexStore::bm25_only(tantivy_root.clone()));
        let ingest_summary = ingest_files(
            "0199idx",
            &root,
            &IndexTestParser,
            &RecursiveChunker,
            index.as_ref(),
            None,
            &CancelToken::new(),
            &|_, _| {},
        )
        .await
        .expect("ingest");
        assert_eq!(ingest_summary.indexed, 1);

        let events: std::sync::Arc<dyn EventSink> =
            std::sync::Arc::new(perknow_core::NoopEventSink);
        let settings = std::sync::Arc::new(perknow_settings::SettingsServiceImpl::new(
            app.clone(),
            storage_root.clone(),
            events.clone(),
        ));
        let service = KbServiceImpl::new(app.clone(), settings, events, storage_root.clone())
            .with_ingest(
                std::sync::Arc::new(IndexTestParser),
                std::sync::Arc::new(RecursiveChunker),
                index.clone(),
            );
        let _opened = service.open_kb("0199idx").expect("open kb");

        let zip = storage_root.join(".exports").join("idx.zip");
        service
            .export(ExportRequest {
                zip_path: zip.to_string_lossy().to_string(),
                include_cache: false,
                include_index: true,
            })
            .await
            .expect("start export");
        wait_for_op(&service, "0199idx").await;
        assert!(zip.is_file(), "export zip missing");
        assert!(
            !storage_root.join(".export-tmp").join("leftover").exists(),
            "snapshot temp dir must be cleaned"
        );

        let file = std::fs::File::open(&zip).expect("open zip");
        let mut archive = zip::ZipArchive::new(file).expect("zip archive");
        let names: Vec<String> = (0..archive.len())
            .filter_map(|i| archive.by_index(i).ok().map(|e| e.name().to_owned()))
            .collect();
        assert!(
            names
                .iter()
                .any(|name| name == "kb/index/tantivy/meta.json"),
            "index snapshot missing from zip: {names:?}"
        );
        let mut manifest_text = String::new();
        std::io::Read::read_to_string(
            &mut archive.by_name("manifest.json").expect("manifest entry"),
            &mut manifest_text,
        )
        .expect("read manifest");
        let manifest: ExportManifest =
            serde_json::from_str(&manifest_text).expect("parse manifest");
        assert!(
            manifest.index.tantivy,
            "manifest.index.tantivy must be true"
        );

        let import_handle = service
            .import(ImportKbRequest {
                zip_path: zip.to_string_lossy().to_string(),
                target_name: Some("导入索引库".to_owned()),
                target_storage_root: None,
            })
            .await
            .expect("start import");
        let new_id = import_handle.kb_id.clone();
        assert_ne!(new_id, "0199idx");
        wait_for_op(&service, &new_id).await;
        let new_kb = app
            .registry_get(&new_id)
            .expect("registry")
            .expect("imported kb registered");
        assert_eq!(new_kb.name, "导入索引库");

        let probe = IndexStore::bm25_only(tantivy_root.clone());
        let hits = probe
            .search_bm25(
                &new_id,
                &Bm25Query {
                    query: "snapshot".to_owned(),
                    top_k: 5,
                    filters: None,
                },
            )
            .await
            .expect("search imported index");
        assert!(
            !hits.is_empty(),
            "restored index must return hits for new kb_id"
        );

        drop(probe);
        drop(service);
        drop(index);
        let _ = std::fs::remove_dir_all(&storage_root);
        let _ = std::fs::remove_dir_all(&source);
    }

    /// W4-A2：kb_rebuild 按当前设置整库重建；成功后清断点并把 settings_snapshot 对齐到当前设置。
    #[tokio::test]
    async fn rebuild_for_kb_rebuilds_index_and_aligns_snapshot() {
        let storage_root = temp_root("kb-rebuild");
        let source = temp_root("kb-rebuild-src");
        std::fs::write(source.join("note.md"), b"# hello\n\nrebuild body").expect("write source");
        let app: std::sync::Arc<dyn AppRepo> = std::sync::Arc::new(
            SqliteAppRepo::open(&storage_root.join("app.sqlite3")).expect("open app db"),
        );
        let app_settings = default_app_settings(&storage_root);
        run_create(
            &storage_root,
            &app,
            &app_settings,
            "0199rebuild",
            "重建测试",
            &source,
            None,
            &CancelToken::new(),
            &|_, _, _| {},
        )
        .expect("create knowledge base");
        let root = storage_root.join("0199rebuild");
        let tantivy_root = storage_root.join("tantivy-rebuild");
        let index: std::sync::Arc<dyn IndexService> =
            std::sync::Arc::new(IndexStore::bm25_only(tantivy_root.clone()));
        ingest_files(
            "0199rebuild",
            &root,
            &IndexTestParser,
            &RecursiveChunker,
            index.as_ref(),
            None,
            &CancelToken::new(),
            &|_, _| {},
        )
        .await
        .expect("ingest");

        // 改库级设置（触发 requires_rebuild 的字段），模拟“设置已改、待用户确认重建”。
        let mut settings = {
            let repo = SqliteKbRepo::open_existing("0199rebuild", &root.join("kb.sqlite3"))
                .expect("open kb");
            repo.settings_get().expect("settings")
        };
        settings.chunk.max_chars += 100;
        {
            let repo = SqliteKbRepo::open_existing("0199rebuild", &root.join("kb.sqlite3"))
                .expect("open kb");
            repo.settings_put(&settings).expect("put settings");
        }

        let events: std::sync::Arc<dyn EventSink> =
            std::sync::Arc::new(perknow_core::NoopEventSink);
        let svc_settings = std::sync::Arc::new(perknow_settings::SettingsServiceImpl::new(
            app.clone(),
            storage_root.clone(),
            events.clone(),
        ));
        let service = KbServiceImpl::new(app.clone(), svc_settings, events, storage_root.clone())
            .with_ingest(
                std::sync::Arc::new(IndexTestParser),
                std::sync::Arc::new(RecursiveChunker),
                index.clone(),
            );

        service
            .rebuild_for_kb("0199rebuild")
            .await
            .expect("start rebuild");
        wait_for_op(&service, "0199rebuild").await;

        let repo =
            SqliteKbRepo::open_existing("0199rebuild", &root.join("kb.sqlite3")).expect("open kb");
        let meta = repo
            .kb_meta_get("0199rebuild")
            .expect("meta")
            .expect("meta row");
        assert_eq!(
            meta.settings_snapshot.chunk.max_chars,
            settings.chunk.max_chars
        );
        assert_eq!(meta.stats_files, 1);
        assert!(
            repo.rebuild_state_get("0199rebuild")
                .expect("state")
                .is_none(),
            "successful rebuild clears the checkpoint row"
        );
        drop(repo);

        let probe = IndexStore::bm25_only(tantivy_root.clone());
        let hits = probe
            .search_bm25(
                "0199rebuild",
                &Bm25Query {
                    query: "snapshot".to_owned(),
                    top_k: 5,
                    filters: None,
                },
            )
            .await
            .expect("search rebuilt");
        assert!(!hits.is_empty(), "rebuilt index must be searchable");

        drop(probe);
        drop(service);
        drop(index);
        let _ = std::fs::remove_dir_all(&storage_root);
        let _ = std::fs::remove_dir_all(&source);
    }
}
