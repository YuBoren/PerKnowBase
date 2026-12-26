//! 同步任务执行层：增量处理（解析缓存复用 + 四类事件路由）与手动对账。
//!
//! 所有执行都遵循：
//!
//! - **create/modify**：`process_file`（hash 未变且已入库 → 直接跳过，不调 parser；否则 parse → chunk → embed → index → meta）；
//! - **delete**：先删索引点，再删元数据（`file_node` 级联 `chunk`/`file_hash`）；
//! - **move**：只改元数据路径 + `index.update_path`（不解析、不嵌入）；
//! - 单文件失败记进 `task.errors`（≤100 条）并继续，任务终态 `partial_failed`；致命错误 → `failed`。
//! - 进度经 `sync://progress`（节流 ≥200ms，按任务合并）；phase 取值 `scanning / indexing / done`。

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use perknow_contracts::{
    AppError, AppResult, ChunkOptions, ChunkStrategy, ChunkType, Distance, DocumentChunk,
    ErrorCode, Event, FileError, FileKind, FileNode, FileRef, ImageRef, IndexItem, IndexStatus,
    MineruMode, ParseOptions, ParseStatus, PathUpdate, SourceLocation, SyncError, SyncEvent,
    SyncProgressEvent, SyncScope, SyncTask, SyncTaskStatus, VectorCfg,
};
use perknow_core::{
    internal_error, new_file_id, now_rfc3339_ms, sha256_file, CancelToken, EventSink,
};
use perknow_fs::tree;
use perknow_fs::KbHandle;
use perknow_storage::{HashRecord, MetadataRepo, SqliteKbRepo};

use crate::router::route_event;
use crate::service::{forget_task, locate_kb, lock_state, maybe_start_next, record_finish, Shared};

/// 任务里实际要处理的条目。
enum WorkItem {
    /// create/modify：解析（或 no-op 跳过）→ 分块 → 嵌入 → 索引 → 元数据。
    Process(String),
    /// delete：删索引点 → 删元数据。
    Delete(String),
}

/// 事件进度上报器：节流 ≥200ms（force 时绕过），每任务一个。
pub(crate) struct ProgressEmitter {
    events: Arc<dyn EventSink>,
    kb_id: String,
    task_id: String,
    last_emit: Option<Instant>,
}

impl ProgressEmitter {
    fn new(events: Arc<dyn EventSink>, kb_id: &str, task_id: &str) -> Self {
        Self {
            events,
            kb_id: kb_id.to_owned(),
            task_id: task_id.to_owned(),
            last_emit: None,
        }
    }

    fn report(
        &mut self,
        phase: &str,
        done: u32,
        total: u32,
        current_path: Option<&str>,
        force: bool,
    ) {
        let now = Instant::now();
        if !force {
            if let Some(last) = self.last_emit {
                if now.duration_since(last) < Duration::from_millis(200) {
                    return;
                }
            }
        }
        self.last_emit = Some(now);
        self.events.emit(Event::sync_progress(&SyncProgressEvent {
            kb_id: self.kb_id.clone(),
            task_id: self.task_id.clone(),
            phase: phase.to_owned(),
            done,
            total,
            current_path: current_path.map(|path| path.to_owned()),
        }));
    }
}

/// 尽力把任务写入 `sync_task` 表；storage 尚未实现（返回 `INTERNAL`）时只记 debug，不阻断同步。
pub(crate) fn persist_task(repo: &SqliteKbRepo, task: &SyncTask, create: bool) {
    let result = if create {
        repo.sync_task_create(task)
    } else {
        repo.sync_task_update(task)
    };
    if let Err(error) = result {
        tracing::debug!(
            target: "perknow_sync",
            code = error.code.as_str(),
            "sync_task persistence is not available yet"
        );
    }
}

/// 按 `scope` 对账的任务（`manual` 手动触发与 `watch` 周期兜底共用）。
pub(crate) async fn run_manual_task(
    shared: Arc<Shared>,
    handle: KbHandle,
    mut task: SyncTask,
    cancel: CancelToken,
) {
    task.status = SyncTaskStatus::Running;
    task.started_at = Some(now_rfc3339_ms());
    persist_task(handle.repo.as_ref(), &task, false);
    let mut progress = ProgressEmitter::new(shared.events.clone(), &handle.kb_id, &task.task_id);
    progress.report("scanning", 0, 0, None, true);
    let scope = task.scope.clone();
    let outcome = match ensure_index(&shared, &handle).await {
        Ok(()) => {
            if cancel.is_cancelled() {
                Err(AppError::cancelled())
            } else {
                execute_scope(&shared, &handle, &scope, &mut task, &mut progress, &cancel).await
            }
        }
        Err(error) => Err(error),
    };
    finalize(&shared, &handle, task, outcome, &mut progress);
}

/// 幂等确保索引 collection 就绪（Tantivy 目录 + 已安装时的 Qdrant collection）。
async fn ensure_index(shared: &Arc<Shared>, handle: &KbHandle) -> AppResult<()> {
    let settings = handle.repo.settings_get()?;
    let cfg = VectorCfg {
        collection: perknow_index::collection_name(&handle.kb_id),
        dim: settings.embedding.dim,
        distance: Distance::Cosine,
        on_disk: true,
    };
    shared.index.ensure_collection(&handle.kb_id, &cfg).await
}

/// 事件批次任务（active/passive）：逐条事件按路由处理（W3 起 passive 与 active 同一执行器）。
pub(crate) async fn run_event_task(
    shared: Arc<Shared>,
    mut task: SyncTask,
    events: Vec<SyncEvent>,
    cancel: CancelToken,
) {
    let handle = match locate_kb(&shared, &task.kb_id) {
        Ok(handle) => handle,
        Err(error) => {
            abort_task(&shared, task, &error);
            return;
        }
    };
    task.status = SyncTaskStatus::Running;
    task.started_at = Some(now_rfc3339_ms());
    persist_task(handle.repo.as_ref(), &task, true);
    let mut progress = ProgressEmitter::new(shared.events.clone(), &handle.kb_id, &task.task_id);
    progress.report("scanning", 0, 0, None, true);
    if let Err(error) = ensure_index(&shared, &handle).await {
        finalize(&shared, &handle, task, Err(error), &mut progress);
        return;
    }
    let mut outcome: AppResult<()> = Ok(());
    for (index, event) in events.iter().enumerate() {
        if cancel.is_cancelled() {
            requeue_events(&shared, &task.kb_id, &events[index..]);
            outcome = Err(AppError::cancelled());
            break;
        }
        match apply_event(&shared, &handle, &mut task, event, &mut progress, &cancel).await {
            Ok(_) => {}
            Err(error) if error.code == ErrorCode::Cancelled => {
                // 取消事件批次：当前事件（可能部分完成，重放幂等）与后续事件放回队首；
                // 不自动重启（finalize 对 cancelled 不调用 maybe_start_next），等下一次触发/周期兜底。
                requeue_events(&shared, &task.kb_id, &events[index..]);
                outcome = Err(error);
                break;
            }
            Err(error) => record_failure(&mut task, &event.rel_path, &error),
        }
    }
    finalize(&shared, &handle, task, outcome, &mut progress);
}

/// 取消事件批次时，把尚未处理（含当前）的事件放回队首（保持原顺序）。
fn requeue_events(shared: &Shared, kb_id: &str, events: &[SyncEvent]) {
    if events.is_empty() {
        return;
    }
    let mut state = lock_state(shared);
    let runtime = state.entry(kb_id.to_owned()).or_default();
    for event in events.iter().rev() {
        runtime.queue.push_front(event.clone());
    }
}

/// 手动任务收尾：决定终态、落盘（尽力）、发最终进度、释放占位并消费排队事件。
fn finalize(
    shared: &Arc<Shared>,
    handle: &KbHandle,
    mut task: SyncTask,
    outcome: AppResult<()>,
    progress: &mut ProgressEmitter,
) {
    let now = now_rfc3339_ms();
    let mut success_at: Option<String> = None;
    let mut last_error: Option<String> = None;
    match outcome {
        Ok(()) => {
            if task.failed > 0 {
                task.status = SyncTaskStatus::PartialFailed;
                last_error = Some(format!("{} item(s) failed", task.failed));
            } else {
                task.status = SyncTaskStatus::Succeeded;
                success_at = Some(now.clone());
            }
        }
        Err(error) if error.code == ErrorCode::Cancelled => {
            // 取消不是错误：终态以 task.status=cancelled 表达；last_error 不记（避免 UI 误报失败）。
            task.status = SyncTaskStatus::Cancelled;
            let _ = error;
        }
        Err(error) => {
            task.status = SyncTaskStatus::Failed;
            record_failure(&mut task, "", &error);
            last_error = Some(error.message.clone());
        }
    }
    task.finished_at = Some(now);
    if matches!(
        task.status,
        SyncTaskStatus::Succeeded | SyncTaskStatus::PartialFailed
    ) {
        let _ = handle.repo.stats_refresh();
    }
    let cancelled = task.status == SyncTaskStatus::Cancelled;
    persist_task(handle.repo.as_ref(), &task, false);
    forget_task(shared, &task.task_id);
    // 先释放运行占位并更新快照，再发终态帧：订阅方收到 done 后立刻查 sync_status 不会还看到本任务 running。
    record_finish(shared, &handle.kb_id, success_at, last_error);
    progress.report("done", task.done, task.total, None, true);
    if !cancelled {
        maybe_start_next(shared, &handle.kb_id);
    }
}

/// 定位失败的 active 任务：无 repo 可写，只更新内存与事件。
fn abort_task(shared: &Arc<Shared>, mut task: SyncTask, error: &AppError) {
    task.status = SyncTaskStatus::Failed;
    record_failure(&mut task, "", error);
    task.finished_at = Some(now_rfc3339_ms());
    let mut progress = ProgressEmitter::new(shared.events.clone(), &task.kb_id, &task.task_id);
    forget_task(shared, &task.task_id);
    record_finish(shared, &task.kb_id, None, Some(error.message.clone()));
    progress.report("done", task.done, task.total, None, true);
    maybe_start_next(shared, &task.kb_id);
}

fn record_failure(task: &mut SyncTask, rel_path: &str, error: &AppError) {
    task.failed = task.failed.saturating_add(1);
    if task.errors.len() < 100 {
        task.errors.push(SyncError {
            rel_path: rel_path.to_owned(),
            code: error.code.as_str().to_owned(),
            message: error.message.clone(),
        });
    }
}

fn finish_item(task: &mut SyncTask, rel_path: &str, result: AppResult<bool>) -> bool {
    match result {
        Ok(changed) => changed,
        Err(error) => {
            record_failure(task, rel_path, &error);
            false
        }
    }
}

/// 手动触发：按 scope 生成工作清单后逐项执行。
async fn execute_scope(
    shared: &Arc<Shared>,
    handle: &KbHandle,
    scope: &SyncScope,
    task: &mut SyncTask,
    progress: &mut ProgressEmitter,
    cancel: &CancelToken,
) -> AppResult<()> {
    let items = match scope {
        SyncScope::All => reconcile_all(handle)?,
        SyncScope::Paths { rel_paths } => reconcile_paths(handle, rel_paths, task)?,
    };
    task.total = task.total.saturating_add(items.len() as u32);
    let mut changed_any = false;
    for item in items {
        cancel.check()?;
        let (rel, changed) = match item {
            WorkItem::Process(rel) => {
                let result = process_file(shared, handle, &rel, cancel).await;
                let changed = finish_item(task, &rel, result);
                (rel, changed)
            }
            WorkItem::Delete(rel) => {
                let result = delete_node(shared, handle, &rel).await;
                let changed = finish_item(task, &rel, result);
                (rel, changed)
            }
        };
        changed_any = changed_any || changed;
        task.done = task.done.saturating_add(1);
        progress.report("indexing", task.done, task.total, Some(&rel), false);
    }
    if changed_any {
        let _ = handle.repo.kb_meta_incr_index_version(&handle.kb_id);
    }
    Ok(())
}

/// 全量对账清单：磁盘上没有的 DB 节点 → 删除；磁盘文件 → 处理（内部判 no-op）。
fn reconcile_all(handle: &KbHandle) -> AppResult<Vec<WorkItem>> {
    let repo = handle.repo.as_ref();
    let kb_id = handle.kb_id.as_str();
    let disk_files = tree::walk_files(&handle.files_root, "")?;
    let disk_dirs = tree::walk_dirs(&handle.files_root, "")?;
    let file_set: HashSet<&str> = disk_files.iter().map(String::as_str).collect();
    let dir_set: HashSet<&str> = disk_dirs.iter().map(String::as_str).collect();
    let db_nodes = tree::all_nodes(repo, kb_id)?;
    let mut items = Vec::new();

    // 1) 磁盘上已经不存在的节点 → 删除（最深路径优先）
    let mut missing: Vec<String> = db_nodes
        .iter()
        .filter(|node| {
            let rel = node.rel_path.as_str();
            if file_set.contains(rel) || dir_set.contains(rel) {
                return false;
            }
            // 仍被磁盘文件当作祖先目录的节点保留（防御：磁盘目录列表缺失时不误删）
            !disk_files
                .iter()
                .any(|file| tree::is_strictly_under(file, rel))
                && !disk_dirs
                    .iter()
                    .any(|dir| tree::is_strictly_under(dir, rel))
        })
        .map(|node| node.rel_path.clone())
        .collect();
    missing.sort_by(|left, right| right.len().cmp(&left.len()).then(left.cmp(right)));
    for rel in missing {
        items.push(WorkItem::Delete(rel));
    }

    // 2) 磁盘上存在的目录：缺节点就补（含空目录）
    for dir in &disk_dirs {
        if repo.file_get(kb_id, dir)?.is_none() {
            let _ = tree::ensure_dir_node(repo, kb_id, &handle.files_root, dir)?;
        }
    }

    // 3) 磁盘文件
    for rel in disk_files {
        items.push(WorkItem::Process(rel));
    }
    Ok(items)
}

/// 按路径对账：文件 → 处理；目录 → 其下所有文件（并删除已消失的节点）；不存在 → 按 DB 删除。
fn reconcile_paths(
    handle: &KbHandle,
    rel_paths: &[String],
    task: &mut SyncTask,
) -> AppResult<Vec<WorkItem>> {
    let repo = handle.repo.as_ref();
    let kb_id = handle.kb_id.as_str();
    let mut items: Vec<WorkItem> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |items: &mut Vec<WorkItem>, item: WorkItem| {
        let key = match &item {
            WorkItem::Process(rel) => format!("P:{rel}"),
            WorkItem::Delete(rel) => format!("D:{rel}"),
        };
        if seen.insert(key) {
            items.push(item);
        }
    };

    for raw in rel_paths {
        let rel = raw.trim_end_matches('/').to_owned();
        if let Err(error) = perknow_core::validate_rel_path(&rel) {
            record_failure(task, raw, &error);
            task.done = task.done.saturating_add(1);
            continue;
        }
        if rel.is_empty() {
            for item in reconcile_all(handle)? {
                push(&mut items, item);
            }
            continue;
        }
        let abs = handle.files_root.join(&rel);
        if abs.is_dir() {
            let files = tree::walk_files(&handle.files_root, &rel)?;
            let dirs = tree::walk_dirs(&handle.files_root, &rel)?;
            let file_set: HashSet<&str> = files.iter().map(String::as_str).collect();
            let dir_set: HashSet<&str> = dirs.iter().map(String::as_str).collect();
            let nodes = tree::db_nodes_under(repo, kb_id, &rel)?;
            let mut missing: Vec<String> = nodes
                .iter()
                .filter(|node| {
                    let path = node.rel_path.as_str();
                    if file_set.contains(path) || dir_set.contains(path) {
                        return false;
                    }
                    !files.iter().any(|file| tree::is_strictly_under(file, path))
                        && !dirs.iter().any(|dir| tree::is_strictly_under(dir, path))
                })
                .map(|node| node.rel_path.clone())
                .collect();
            missing.sort_by(|left, right| right.len().cmp(&left.len()).then(left.cmp(right)));
            for path in missing {
                push(&mut items, WorkItem::Delete(path));
            }
            for dir in &dirs {
                if repo.file_get(kb_id, dir)?.is_none() {
                    let _ = tree::ensure_dir_node(repo, kb_id, &handle.files_root, dir)?;
                }
            }
            for file in files {
                push(&mut items, WorkItem::Process(file));
            }
        } else if abs.is_file() {
            push(&mut items, WorkItem::Process(rel));
        } else {
            let nodes = tree::db_nodes_under(repo, kb_id, &rel)?;
            let mut paths: Vec<String> = nodes.into_iter().map(|node| node.rel_path).collect();
            paths.sort_by(|left, right| right.len().cmp(&left.len()).then(left.cmp(right)));
            for path in paths {
                push(&mut items, WorkItem::Delete(path));
            }
        }
    }
    Ok(items)
}

/// 按 active 事件执行：路由（`route_event`）决定动作分支；目录事件递归展开。
async fn apply_event(
    shared: &Arc<Shared>,
    handle: &KbHandle,
    task: &mut SyncTask,
    event: &SyncEvent,
    progress: &mut ProgressEmitter,
    cancel: &CancelToken,
) -> AppResult<bool> {
    cancel.check()?;
    let actions = route_event(event)?;
    let deletes = actions
        .iter()
        .any(|action| action.kind == perknow_contracts::SyncActionKind::MetaDelete);
    let path_update = actions
        .iter()
        .any(|action| action.kind == perknow_contracts::SyncActionKind::IndexPathUpdate);
    if deletes {
        return event_delete(shared, handle, task, event, progress, cancel).await;
    }
    if path_update {
        let old_rel = event
            .old_rel_path
            .clone()
            .ok_or_else(|| internal_error("MOVE SyncEvent requires old_rel_path"))?;
        task.total = task.total.saturating_add(1);
        let result = move_node(
            shared,
            handle,
            &old_rel,
            &event.rel_path,
            event.is_dir,
            cancel,
        )
        .await;
        let changed = finish_item(task, &event.rel_path, result);
        task.done = task.done.saturating_add(1);
        progress.report(
            "indexing",
            task.done,
            task.total,
            Some(&event.rel_path),
            false,
        );
        return Ok(changed);
    }
    // create / modify：文件或目录递归
    let files = if event.is_dir {
        tree::walk_files(&handle.files_root, &event.rel_path)?
    } else {
        vec![event.rel_path.clone()]
    };
    task.total = task.total.saturating_add(files.len() as u32);
    let mut changed_any = false;
    for rel in files {
        cancel.check()?;
        let result = process_file(shared, handle, &rel, cancel).await;
        let changed = finish_item(task, &rel, result);
        changed_any = changed_any || changed;
        task.done = task.done.saturating_add(1);
        progress.report("indexing", task.done, task.total, Some(&rel), false);
    }
    if changed_any {
        let _ = handle.repo.kb_meta_incr_index_version(&handle.kb_id);
    }
    Ok(changed_any)
}

/// 删除事件：文件 → 自身；目录 → 递归展开 DB 中其下所有节点（最深优先）。
async fn event_delete(
    shared: &Arc<Shared>,
    handle: &KbHandle,
    task: &mut SyncTask,
    event: &SyncEvent,
    progress: &mut ProgressEmitter,
    cancel: &CancelToken,
) -> AppResult<bool> {
    let repo = handle.repo.as_ref();
    let mut targets: Vec<String> = if event.is_dir {
        tree::db_nodes_under(repo, &handle.kb_id, &event.rel_path)?
            .into_iter()
            .map(|node| node.rel_path)
            .collect()
    } else {
        vec![event.rel_path.clone()]
    };
    targets.sort_by(|left, right| right.len().cmp(&left.len()).then(left.cmp(right)));
    task.total = task.total.saturating_add(targets.len() as u32);
    let mut changed_any = false;
    for rel in targets {
        cancel.check()?;
        let result = delete_node(shared, handle, &rel).await;
        let changed = finish_item(task, &rel, result);
        changed_any = changed_any || changed;
        task.done = task.done.saturating_add(1);
        progress.report("indexing", task.done, task.total, Some(&rel), false);
    }
    if changed_any {
        let _ = repo.kb_meta_incr_index_version(&handle.kb_id);
    }
    Ok(changed_any)
}

/// 删除单个节点（索引点 → 元数据；`file_node` 级联 `chunk`/`file_hash`）。不存在 → `Ok(false)`。
async fn delete_node(shared: &Arc<Shared>, handle: &KbHandle, rel_path: &str) -> AppResult<bool> {
    let repo = handle.repo.as_ref();
    let Some(node) = repo.file_get(&handle.kb_id, rel_path)? else {
        return Ok(false);
    };
    let chunk_ids = repo.chunk_ids_by_file(&handle.kb_id, &node.file_id)?;
    let mut index_error = None;
    if !chunk_ids.is_empty() {
        // 索引是派生物：删除索引失败不能阻止磁盘/元数据删除，否则用户看到的是“删了还在”。
        // 残留向量点在检索时会被 `chunk_get` 过滤；失败仍上报为 partial_failed。
        // W5-C1：删除索引点同样走有限重试（与 process_file 的写入同一口径；并发下 Tantivy 锁抖动）。
        if let Err(error) =
            index_write_with_retry(|| shared.index.delete(&handle.kb_id, &chunk_ids)).await
        {
            index_error = Some(error);
        }
    }
    repo.file_delete(&handle.kb_id, &[rel_path.to_owned()])?;
    if let Some(error) = index_error {
        return Err(error);
    }
    Ok(true)
}

/// 解析选项（与建库入库同口径）。
fn parse_options(settings: &perknow_contracts::KbSettings) -> ParseOptions {
    ParseOptions {
        mineru_mode: match settings.parse.mineru_mode {
            MineruMode::Flash => "flash",
            MineruMode::Basic => "basic",
            MineruMode::Standard => "standard",
            MineruMode::Advanced => "advanced",
        }
        .to_owned(),
        cache_enabled: settings.parse.cache_enabled,
        ocr: false,
        page_range: None,
    }
}

/// 分块选项（与建库入库同口径）。
fn chunk_options(settings: &perknow_contracts::KbSettings) -> ChunkOptions {
    ChunkOptions {
        strategy: match settings.chunk.strategy {
            ChunkStrategy::Recursive => "recursive",
            ChunkStrategy::Semantic => "semantic",
            ChunkStrategy::ParentChild => "parent_child",
            ChunkStrategy::Ast => "ast",
        }
        .to_owned(),
        max_chars: settings.chunk.max_chars,
        overlap_chars: settings.chunk.overlap_chars,
        code_aware: settings.chunk.code_aware,
    }
}

fn mark_failed(repo: &SqliteKbRepo, node: &mut FileNode, error: &AppError) -> AppResult<()> {
    node.parse_status = ParseStatus::Failed;
    node.index_status = IndexStatus::Failed;
    node.error = Some(FileError {
        code: error.code.as_str().to_owned(),
        message: error.message.clone(),
    });
    node.updated_at = now_rfc3339_ms();
    repo.file_upsert(std::slice::from_ref(node))?;
    Ok(())
}

/// 取消时的文件状态：不算失败（不写 error），回退为 pending 让下一次对账重试；
/// 旧索引点/旧块尚未被替换（索引写开始后不再响应取消），不会留下半截索引。
fn mark_cancelled(repo: &SqliteKbRepo, node: &mut FileNode) -> AppResult<()> {
    node.parse_status = ParseStatus::Pending;
    node.index_status = IndexStatus::Pending;
    node.error = None;
    node.updated_at = now_rfc3339_ms();
    repo.file_upsert(std::slice::from_ref(node))?;
    Ok(())
}

fn mark_index_stale(repo: &SqliteKbRepo, node: &mut FileNode, error: &AppError) -> AppResult<()> {
    // 解析/分块/嵌入已完成，只是索引写失败：parse_status 应为 parsed，index_status=stale（§3.7/§5.2）。
    node.parse_status = ParseStatus::Parsed;
    node.index_status = IndexStatus::Stale;
    node.error = Some(FileError {
        code: error.code.as_str().to_owned(),
        message: error.message.clone(),
    });
    node.updated_at = now_rfc3339_ms();
    repo.file_upsert(std::slice::from_ref(node))?;
    Ok(())
}

/// 索引写操作（`delete`/`upsert`）在并发下可能因 Tantivy 锁/IO 抖动瞬时失败
/// （`INDEX_UNAVAILABLE`，retryable）。两者契约均幂等，这里对 retryable 错误做有限次重试，
/// 避免把瞬时抖动误判成 `Stale`（W3 竞态修复）。
const INDEX_WRITE_RETRIES: u32 = 3;
const INDEX_WRITE_RETRY_DELAY: Duration = Duration::from_millis(50);

async fn index_write_with_retry<F, Fut>(mut op: F) -> AppResult<()>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = AppResult<()>>,
{
    let mut last_error: Option<AppError> = None;
    for _ in 0..INDEX_WRITE_RETRIES {
        match op().await {
            Ok(()) => return Ok(()),
            Err(error) => {
                if !error.retryable {
                    return Err(error);
                }
                last_error = Some(error);
                tokio::time::sleep(INDEX_WRITE_RETRY_DELAY).await;
            }
        }
    }
    Err(last_error.unwrap_or_else(|| internal_error("index write retries exhausted")))
}

/// 处理一个磁盘文件：no-op（hash 未变且已入库）→ 直接返回 `false`；
/// 否则 parse（缓存命中不启 sidecar）→ chunk → embed → 先删旧点再 upsert → 写块/节点/哈希。
async fn process_file(
    shared: &Arc<Shared>,
    handle: &KbHandle,
    rel_path: &str,
    cancel: &CancelToken,
) -> AppResult<bool> {
    let repo = handle.repo.as_ref();
    let kb_id = handle.kb_id.as_str();
    let abs_path = handle.files_root.join(rel_path);
    let metadata = match std::fs::metadata(&abs_path) {
        Ok(metadata) => metadata,
        Err(_) => return Ok(false),
    };
    if !metadata.is_file() {
        return Ok(false);
    }
    cancel.check()?;
    let settings = repo.settings_get()?;
    let ext = tree::extension_of(rel_path);
    let kind = ext
        .as_deref()
        .and_then(tree::kind_from_extension)
        .unwrap_or(FileKind::Other);
    let content_hash =
        sha256_file(&abs_path).map_err(|error| perknow_core::io_error("hash file", &error))?;
    let existing = repo.file_get(kb_id, rel_path)?;
    let parent_id =
        tree::ensure_dir_node(repo, kb_id, &handle.files_root, tree::parent_of(rel_path))?;
    let now = now_rfc3339_ms();
    let file_id = existing
        .as_ref()
        .map(|node| node.file_id.clone())
        .unwrap_or_else(new_file_id);
    let mut node = FileNode {
        file_id: file_id.clone(),
        kb_id: kb_id.to_owned(),
        parent_id,
        rel_path: rel_path.to_owned(),
        name: tree::name_of(rel_path).to_owned(),
        kind,
        is_dir: false,
        ext: ext.clone(),
        size: metadata.len(),
        mtime: tree::mtime_rfc3339(&metadata),
        content_hash: Some(content_hash.clone()),
        parse_status: existing
            .as_ref()
            .map(|node| node.parse_status)
            .unwrap_or(ParseStatus::Pending),
        index_status: existing
            .as_ref()
            .map(|node| node.index_status)
            .unwrap_or(IndexStatus::Pending),
        error: None,
        metadata: existing.as_ref().and_then(|node| node.metadata.clone()),
        created_at: existing
            .as_ref()
            .map(|node| node.created_at.clone())
            .unwrap_or_else(|| now.clone()),
        updated_at: now.clone(),
    };

    // no-op：内容未变、已解析、已索引 → 不调用 parser（解析缓存/时间都不消耗）；仍修正父指针等漂移字段。
    let unchanged = existing
        .as_ref()
        .map(|old| {
            old.content_hash.as_deref() == Some(content_hash.as_str())
                && old.parse_status == ParseStatus::Parsed
                && old.index_status == IndexStatus::Indexed
        })
        .unwrap_or(false);
    if unchanged {
        let drifted = existing
            .as_ref()
            .map(|old| {
                old.parent_id != node.parent_id
                    || old.name != node.name
                    || old.mtime != node.mtime
                    || old.size != node.size
                    || old.kind != node.kind
            })
            .unwrap_or(false);
        if drifted {
            node.parse_status = ParseStatus::Parsed;
            node.index_status = IndexStatus::Indexed;
            node.error = None;
            repo.file_upsert(std::slice::from_ref(&node))?;
        }
        return Ok(false);
    }

    let old_chunk_ids = if existing.is_some() {
        repo.chunk_ids_by_file(kb_id, &file_id)?
    } else {
        Vec::new()
    };

    if !shared.parser.supports(kind, ext.as_deref().unwrap_or("")) {
        // 不支持的类型：若之前有块（类型变化）先清掉，再标 unsupported。
        let mut changed = false;
        if !old_chunk_ids.is_empty() {
            index_write_with_retry(|| shared.index.delete(kb_id, &old_chunk_ids)).await?;
            repo.chunk_replace_file(kb_id, &file_id, &[])?;
            changed = true;
        }
        node.parse_status = ParseStatus::Unsupported;
        node.index_status = IndexStatus::Pending;
        node.error = None;
        node.updated_at = now_rfc3339_ms();
        repo.file_upsert(std::slice::from_ref(&node))?;
        return Ok(changed);
    }

    node.parse_status = ParseStatus::Parsing;
    node.index_status = IndexStatus::Pending;
    node.error = None;
    node.updated_at = now.clone();
    repo.file_upsert(std::slice::from_ref(&node))?;

    let file_ref = FileRef {
        kb_id: kb_id.to_owned(),
        file_id: file_id.clone(),
        rel_path: rel_path.to_owned(),
        abs_path: abs_path.to_string_lossy().to_string(),
        kind,
        size: metadata.len(),
        content_hash: Some(content_hash.clone()),
    };
    let document = match shared
        .parser
        .parse(file_ref, parse_options(&settings), cancel.clone())
        .await
    {
        Ok(document) => document,
        Err(error) => {
            if error.code == ErrorCode::Cancelled {
                mark_cancelled(repo, &mut node)?;
            } else {
                mark_failed(repo, &mut node, &error)?;
            }
            return Err(error);
        }
    };
    let chunks = match shared
        .chunker
        .chunk(kb_id, &document, &chunk_options(&settings))
    {
        Ok(chunks) => chunks,
        Err(error) => {
            mark_failed(repo, &mut node, &error)?;
            return Err(error);
        }
    };

    // 嵌入（W4-C1）：文本块走文本语义模型，图片块走图片塔（与 kb::ingest 同口径）。
    // 模型不可用/失败 → 本文件失败并写错误（不静默写空向量）。
    let mut vectors: Vec<Vec<f32>> = vec![Vec::new(); chunks.len()];
    let mut item_model_ids: Vec<String> = vec![settings.embedding.model_id.clone(); chunks.len()];
    if let Err(error) = cancel.check() {
        mark_cancelled(repo, &mut node)?;
        return Err(error);
    }
    if let Some(embedder) = &shared.embedder {
        let text_chunks: Vec<DocumentChunk> = chunks
            .iter()
            .filter(|chunk| chunk.chunk_type != ChunkType::Image)
            .cloned()
            .collect();
        if !text_chunks.is_empty() {
            match embedder.embed_chunks(&text_chunks).await {
                Ok(embedded) if embedded.len() == text_chunks.len() => {
                    let mut embedded = embedded.into_iter();
                    for (position, chunk) in chunks.iter().enumerate() {
                        if chunk.chunk_type == ChunkType::Image {
                            continue;
                        }
                        if let Some(item) = embedded.next() {
                            vectors[position] = item.vector;
                            item_model_ids[position] = embedder.model_id().to_owned();
                        }
                    }
                }
                Ok(_) => {
                    let error = internal_error("embedder returned a mismatched vector count");
                    mark_failed(repo, &mut node, &error)?;
                    return Err(error);
                }
                Err(error) => {
                    mark_failed(repo, &mut node, &error)?;
                    return Err(error);
                }
            }
        }
        let image_chunks: Vec<(usize, &DocumentChunk)> = chunks
            .iter()
            .enumerate()
            .filter(|(_, chunk)| chunk.chunk_type == ChunkType::Image)
            .collect();
        if !image_chunks.is_empty() {
            let cache_root = document.cache_path.as_deref().map(PathBuf::from);
            let mut images = Vec::with_capacity(image_chunks.len());
            for (_, chunk) in &image_chunks {
                let image_file = match &chunk.source_location {
                    SourceLocation::Image { file } => file.clone(),
                    _ => rel_path.to_owned(),
                };
                // 独立图片：files/<rel_path>；抽取图：<cache_path>/assets/...（DEC-20261221-53）。
                let image_abs = if image_file == rel_path {
                    handle.files_root.join(rel_path)
                } else if let Some(cache_root) = cache_root.as_ref() {
                    cache_root.join(&image_file)
                } else {
                    handle.files_root.join(&image_file)
                };
                images.push(ImageRef {
                    kb_id: kb_id.to_owned(),
                    file_id: chunk.file_id.clone(),
                    chunk_id: chunk.chunk_id.clone(),
                    rel_path: image_file,
                    abs_path: image_abs.to_string_lossy().to_string(),
                    content_hash: chunk.content_hash.clone(),
                });
            }
            match embedder.embed_image_chunks(&images).await {
                Ok(embedded) if embedded.len() == images.len() => {
                    let image_model_id = embedder.image_model_id().to_owned();
                    for ((position, _), item) in image_chunks.iter().zip(embedded) {
                        vectors[*position] = item.vector;
                        item_model_ids[*position] = image_model_id.clone();
                    }
                }
                Ok(_) => {
                    let error = internal_error("image embedder returned a mismatched vector count");
                    mark_failed(repo, &mut node, &error)?;
                    return Err(error);
                }
                Err(error) => {
                    mark_failed(repo, &mut node, &error)?;
                    return Err(error);
                }
            }
        }
    }

    // 取消检查点：嵌入完成后、开始改索引前的最后一次检查。一旦进入"删旧点 → upsert 新点 →
    // chunk_replace_file → 节点 indexed"，不再受取消影响（避免留下半截索引）。
    if let Err(error) = cancel.check() {
        mark_cancelled(repo, &mut node)?;
        return Err(error);
    }
    // modify：先删旧 point（chunk_id 每次重解析都会变），再 upsert 新 point（Tantivy 同 id 覆盖写）。
    if !old_chunk_ids.is_empty() {
        if let Err(error) =
            index_write_with_retry(|| shared.index.delete(kb_id, &old_chunk_ids)).await
        {
            mark_index_stale(repo, &mut node, &error)?;
            return Err(error);
        }
    }
    let items: Vec<IndexItem> = chunks
        .iter()
        .enumerate()
        .map(|(index, chunk)| IndexItem {
            chunk_id: chunk.chunk_id.clone(),
            kb_id: kb_id.to_owned(),
            file_id: file_id.clone(),
            rel_path: rel_path.to_owned(),
            file_type: kind,
            chunk_type: chunk.chunk_type,
            content: chunk.content.clone(),
            content_hash: chunk.content_hash.clone(),
            model_id: item_model_ids
                .get(index)
                .cloned()
                .unwrap_or_else(|| settings.embedding.model_id.clone()),
            seq: chunk.seq,
            source_location: chunk.source_location.clone(),
            vector: vectors.get(index).cloned().unwrap_or_default(),
        })
        .collect();
    if !items.is_empty() {
        if let Err(error) = index_write_with_retry(|| shared.index.upsert(kb_id, &items)).await {
            mark_index_stale(repo, &mut node, &error)?;
            return Err(error);
        }
    }
    repo.chunk_replace_file(kb_id, &file_id, &chunks)?;
    let _ = repo.file_hash_put(&HashRecord {
        kb_id: kb_id.to_owned(),
        rel_path: rel_path.to_owned(),
        file_id: file_id.clone(),
        content_hash: content_hash.clone(),
        size: metadata.len(),
        mtime: tree::mtime_ms(&metadata),
        hashed_at: perknow_core::now_ms(),
    });
    node.parse_status = ParseStatus::Parsed;
    node.index_status = IndexStatus::Indexed;
    node.error = None;
    node.updated_at = now_rfc3339_ms();
    repo.file_upsert(std::slice::from_ref(&node))?;
    Ok(true)
}

/// 移动：只改元数据路径 + `index.update_path`，**不解析、不嵌入**。
async fn move_node(
    shared: &Arc<Shared>,
    handle: &KbHandle,
    old_rel: &str,
    new_rel: &str,
    is_dir_hint: bool,
    cancel: &CancelToken,
) -> AppResult<bool> {
    cancel.check()?;
    let repo = handle.repo.as_ref();
    let kb_id = handle.kb_id.as_str();
    if old_rel == new_rel {
        return Ok(false);
    }
    let Some(root_node) = repo.file_get(kb_id, old_rel)? else {
        // 元数据里没有旧节点（从未入库）：按新路径处理（会走 create 流程）。
        return process_file(shared, handle, new_rel, cancel).await;
    };
    let is_dir = is_dir_hint || tree::is_dir_node(&root_node);
    let now = now_rfc3339_ms();
    if repo.file_get(kb_id, new_rel)?.is_some() {
        return Err(AppError::new(
            ErrorCode::PathConflict,
            "target path already exists in the file tree",
        ));
    }
    let new_parent =
        tree::ensure_dir_node(repo, kb_id, &handle.files_root, tree::parent_of(new_rel))?;

    if !is_dir {
        let old_hash = repo.file_hash_get(kb_id, old_rel)?;
        let chunk_ids = repo.chunk_ids_by_file(kb_id, &root_node.file_id)?;
        let mut updates: Vec<PathUpdate> = Vec::with_capacity(chunk_ids.len());
        for chunk_id in &chunk_ids {
            if let Some(chunk) = repo.chunk_get(kb_id, chunk_id)? {
                let standalone_image = chunk.chunk_type == ChunkType::Image
                    && matches!(&chunk.source_location, SourceLocation::Image { file } if !file.starts_with("assets/"));
                let content = if standalone_image {
                    repo.chunk_update_image_path(kb_id, chunk_id, new_rel)?;
                    new_rel.to_owned()
                } else {
                    chunk.content
                };
                updates.push(PathUpdate {
                    chunk_id: chunk.chunk_id,
                    rel_path: new_rel.to_owned(),
                    content,
                });
            }
        }
        let mut node = root_node.clone();
        node.rel_path = new_rel.to_owned();
        node.name = tree::name_of(new_rel).to_owned();
        node.parent_id = new_parent;
        node.updated_at = now;
        repo.file_upsert(std::slice::from_ref(&node))?;
        if let Some(mut hash) = old_hash {
            hash.rel_path = new_rel.to_owned();
            let _ = repo.file_hash_put(&hash);
        }
        if !updates.is_empty() {
            if let Err(error) =
                index_write_with_retry(|| shared.index.update_path(kb_id, &updates)).await
            {
                mark_index_stale(repo, &mut node, &error)?;
                return Err(error);
            }
        }
        return Ok(true);
    }

    // 目录：整棵子树改前缀（节点 parent_id 不变，根目录改挂到新父目录）
    let nodes = tree::db_nodes_under(repo, kb_id, old_rel)?;
    let mut moved: Vec<FileNode> = Vec::with_capacity(nodes.len());
    let mut updates: Vec<PathUpdate> = Vec::new();
    let mut hashes: Vec<HashRecord> = Vec::new();
    for node in &nodes {
        let suffix = &node.rel_path[old_rel.len()..];
        let new_path = format!("{new_rel}{suffix}");
        if new_path != new_rel && repo.file_get(kb_id, &new_path)?.is_some() {
            return Err(AppError::new(
                ErrorCode::PathConflict,
                "target path already exists in the file tree",
            ));
        }
        if let Some(mut hash) = repo.file_hash_get(kb_id, &node.rel_path)? {
            hash.rel_path = new_path.clone();
            hashes.push(hash);
        }
        if !tree::is_dir_node(node) {
            for chunk_id in repo.chunk_ids_by_file(kb_id, &node.file_id)? {
                if let Some(chunk) = repo.chunk_get(kb_id, &chunk_id)? {
                    updates.push(PathUpdate {
                        chunk_id: chunk.chunk_id,
                        rel_path: new_path.clone(),
                        content: chunk.content,
                    });
                }
            }
        }
        let mut next = node.clone();
        next.rel_path = new_path.clone();
        next.name = tree::name_of(&new_path).to_owned();
        if node.file_id == root_node.file_id {
            next.parent_id = new_parent.clone();
        }
        next.updated_at = now.clone();
        moved.push(next);
    }
    repo.file_upsert(&moved)?;
    for hash in hashes {
        let _ = repo.file_hash_put(&hash);
    }
    if !updates.is_empty() {
        if let Err(error) = shared.index.update_path(kb_id, &updates).await {
            for node in moved.iter_mut().filter(|node| !tree::is_dir_node(node)) {
                let _ = mark_index_stale(repo, node, &error);
            }
            return Err(error);
        }
    }
    Ok(true)
}
