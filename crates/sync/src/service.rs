//! `SyncService` 实现：状态机、触发、事件入队与消费者（`contracts/interface-contracts.md` §3.6）。
//!
//! 并发模型：
//! - 同一 `kb_id` 同时最多一个任务（`running_task_id` 作为占位，`trigger` 时若被占用 → `SYNC_IN_PROGRESS`）；
//! - `fs` 的 active 事件进 `queue`（`pending_events = queue.len()`）；空闲时起 `trigger=active` 任务批量消费；
//! - 任务在 `tokio::spawn` 的后台任务里执行；状态快照放共享 `Mutex`（不在持锁期间 await）。
//!
//! W3 起：`start` 挂真实 `notify` watcher（`watcher.rs`，500ms 去抖）并起周期兜底对账；
//! passive 事件与 fs 的 active 事件走同一个队列与增量执行器（`trigger=watch` / `active`）。
//! `stop` 只停 watcher，已入队/运行中的任务继续到完成。

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, ErrorCode, SyncAction, SyncEvent, SyncScope, SyncSource, SyncStatus,
    SyncTask, SyncTaskStatus, SyncTrigger,
};
use perknow_core::{new_id, now_rfc3339_ms, EventSink};
use perknow_fs::{KbHandle, KbLocator, SyncEventSink};
use perknow_index::IndexService;
use perknow_pipeline::{Chunker, DocumentParser, Embedder};
use perknow_storage::AppRepo;

use crate::ports::SyncService;
use crate::router::route_event;
use crate::watcher;
use crate::worker;

/// 服务共享状态（`SyncServiceImpl` 与后台任务共用）。
pub(crate) struct Shared {
    pub(crate) locator: Arc<dyn KbLocator>,
    pub(crate) app: Arc<dyn AppRepo>,
    pub(crate) parser: Arc<dyn DocumentParser>,
    pub(crate) chunker: Arc<dyn Chunker>,
    pub(crate) embedder: Option<Arc<dyn Embedder>>,
    pub(crate) index: Arc<dyn IndexService>,
    pub(crate) events: Arc<dyn EventSink>,
    pub(crate) state: Mutex<HashMap<String, KbRuntime>>,
}

/// 每个知识库的运行期状态（内存态；任务历史落 `sync_task` 表由 storage 负责）。
#[derive(Default)]
pub(crate) struct KbRuntime {
    /// 运行中（含排队）任务的 id；空闲为 `None`。
    pub(crate) running_task_id: Option<String>,
    /// 期望的监听状态（`status.watched`：watcher 任务是否在跑）。
    pub(crate) watched: bool,
    /// 运行中的 `notify` watcher 任务（start 挂上、stop/set_interval 重排时 abort）。
    pub(crate) watcher: Option<tokio::task::AbortHandle>,
    /// 最近一次成功的完成时间。
    pub(crate) last_success_at: Option<String>,
    /// 最近一次错误摘要（脱敏）。
    pub(crate) last_error: Option<String>,
    /// 待消费的 active 事件（FIFO）。
    pub(crate) queue: VecDeque<SyncEvent>,
}

/// 取状态锁；锁中毒时继续用内部数据（状态只是内存快照，不二次 panic）。
pub(crate) fn lock_state(shared: &Shared) -> MutexGuard<'_, HashMap<String, KbRuntime>> {
    match shared.state.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// `SyncService` 实现。
pub struct SyncServiceImpl {
    shared: Arc<Shared>,
}

impl SyncServiceImpl {
    /// 构造（依赖全部由外壳注入；`embedder` 为 `None` 时向量降级为 BM25-only）。
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        locator: Arc<dyn KbLocator>,
        app: Arc<dyn AppRepo>,
        parser: Arc<dyn DocumentParser>,
        chunker: Arc<dyn Chunker>,
        embedder: Option<Arc<dyn Embedder>>,
        index: Arc<dyn IndexService>,
        events: Arc<dyn EventSink>,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                locator,
                app,
                parser,
                chunker,
                embedder,
                index,
                events,
                state: Mutex::new(HashMap::new()),
            }),
        }
    }
}

/// 定位当前打开的知识库，并确认 `files/` 还在；否则 `KB_NOT_FOUND`。
pub(crate) fn locate_kb(shared: &Shared, kb_id: &str) -> AppResult<KbHandle> {
    let handle = shared.locator.locate(kb_id)?;
    if !handle.files_root.is_dir() {
        return Err(AppError::new(
            ErrorCode::KbNotFound,
            "knowledge base directory is missing",
        ));
    }
    Ok(handle)
}

/// 释放运行占位并记录本次结果；调用方随后应调用 `maybe_start_next` 消费排队事件。
pub(crate) fn record_finish(
    shared: &Shared,
    kb_id: &str,
    success_at: Option<String>,
    last_error: Option<String>,
) {
    let mut state = lock_state(shared);
    let runtime = state.entry(kb_id.to_owned()).or_default();
    runtime.running_task_id = None;
    if success_at.is_some() {
        runtime.last_success_at = success_at;
    }
    runtime.last_error = last_error;
}

/// 手动触发（`SyncTrigger::Manual`）。
pub(crate) async fn trigger_manual(
    shared: &Arc<Shared>,
    kb_id: &str,
    scope: SyncScope,
) -> AppResult<SyncTask> {
    let handle = locate_kb(shared, kb_id)?;
    let task_id = new_id();
    {
        let mut state = lock_state(shared);
        let runtime = state.entry(kb_id.to_owned()).or_default();
        if runtime.running_task_id.is_some() {
            return Err(AppError::new(
                ErrorCode::SyncInProgress,
                "a sync task is already running for this knowledge base",
            ));
        }
        runtime.running_task_id = Some(task_id.clone());
    }
    let task = SyncTask {
        task_id,
        kb_id: kb_id.to_owned(),
        status: SyncTaskStatus::Queued,
        scope,
        total: 0,
        done: 0,
        failed: 0,
        errors: Vec::new(),
        created_at: now_rfc3339_ms(),
        started_at: None,
        finished_at: None,
        trigger: SyncTrigger::Manual,
    };
    worker::persist_task(handle.repo.as_ref(), &task, true);
    let task_for_return = task.clone();
    let shared_clone = Arc::clone(shared);
    tokio::spawn(async move {
        worker::run_manual_task(shared_clone, handle, task).await;
    });
    Ok(task_for_return)
}

/// 把单个事件入队；空闲时立刻起任务消费。
fn submit_event(shared: &Arc<Shared>, event: SyncEvent) {
    // `watch.active_sync` 只控制应用内 `fs_*` 写操作后的主动触发；外部文件变化由 watcher
    // 的 passive 事件/周期兜底始终处理，不能被该开关关闭。
    if event.source == SyncSource::Active && !active_sync_enabled(shared) {
        return;
    }
    enqueue_events(shared, vec![event]);
}

fn active_sync_enabled(shared: &Shared) -> bool {
    shared
        .app
        .app_settings_get()
        .ok()
        .flatten()
        .map(|settings| settings.watch.active_sync)
        .unwrap_or(true)
}

/// 批量入队（W3：watcher 去抖窗口一次提交全部 passive 事件），随后尝试消费。
pub(crate) fn submit_passive_events(shared: &Arc<Shared>, events: Vec<SyncEvent>) {
    enqueue_events(shared, events);
}

fn enqueue_events(shared: &Arc<Shared>, events: Vec<SyncEvent>) {
    let mut kb_id: Option<String> = None;
    {
        let mut state = lock_state(shared);
        for event in events {
            if kb_id.is_none() {
                kb_id = Some(event.kb_id.clone());
            }
            state
                .entry(event.kb_id.clone())
                .or_default()
                .queue
                .push_back(event);
        }
    }
    if let Some(kb_id) = kb_id {
        maybe_start_next(shared, &kb_id);
    }
}

/// 若该库空闲且队列非空：领取全部排队事件，起一个 `trigger=active` 任务。
pub(crate) fn maybe_start_next(shared: &Arc<Shared>, kb_id: &str) {
    // 没有 tokio 运行时的同步调用（如纯同步单测）只入队，等有运行时再消费。
    if tokio::runtime::Handle::try_current().is_err() {
        return;
    }
    let claimed = {
        let mut state = lock_state(shared);
        let Some(runtime) = state.get_mut(kb_id) else {
            return;
        };
        if runtime.running_task_id.is_some() || runtime.queue.is_empty() {
            return;
        }
        let events: Vec<SyncEvent> = runtime.queue.drain(..).collect();
        let rel_paths: Vec<String> = events.iter().map(|event| event.rel_path.clone()).collect();
        let task_id = new_id();
        runtime.running_task_id = Some(task_id.clone());
        (task_id, rel_paths, events)
    };
    let (task_id, rel_paths, events) = claimed;
    // 队列里有 passive（watcher）事件 → `watch`；纯 fs_* active 事件 → `active`。
    let trigger = if events
        .iter()
        .any(|event| event.source == SyncSource::Passive)
    {
        SyncTrigger::Watch
    } else {
        SyncTrigger::Active
    };
    let task = SyncTask {
        task_id,
        kb_id: kb_id.to_owned(),
        status: SyncTaskStatus::Queued,
        scope: SyncScope::Paths { rel_paths },
        total: 0,
        done: 0,
        failed: 0,
        errors: Vec::new(),
        created_at: now_rfc3339_ms(),
        started_at: None,
        finished_at: None,
        trigger,
    };
    let shared_clone = Arc::clone(shared);
    tokio::spawn(async move {
        worker::run_event_task(shared_clone, task, events).await;
    });
}

/// 周期兜底对账（W3-C1）：仅当该库空闲时起一个 `trigger=watch`、`scope=All` 的任务；
/// 忙/无运行时则跳过本次 tick（返回 `false`）。
pub(crate) fn spawn_watch_scan(shared: &Arc<Shared>, kb_id: &str, handle: KbHandle) -> bool {
    if tokio::runtime::Handle::try_current().is_err() {
        return false;
    }
    let task_id = new_id();
    {
        let mut state = lock_state(shared);
        let runtime = state.entry(kb_id.to_owned()).or_default();
        if runtime.running_task_id.is_some() {
            return false;
        }
        runtime.running_task_id = Some(task_id.clone());
    }
    let task = SyncTask {
        task_id,
        kb_id: kb_id.to_owned(),
        status: SyncTaskStatus::Queued,
        scope: SyncScope::All,
        total: 0,
        done: 0,
        failed: 0,
        errors: Vec::new(),
        created_at: now_rfc3339_ms(),
        started_at: None,
        finished_at: None,
        trigger: SyncTrigger::Watch,
    };
    worker::persist_task(handle.repo.as_ref(), &task, true);
    let shared_clone = Arc::clone(shared);
    tokio::spawn(async move {
        worker::run_manual_task(shared_clone, handle, task).await;
    });
    true
}

#[async_trait]
impl SyncService for SyncServiceImpl {
    async fn start(&self, kb_id: &str) -> AppResult<()> {
        // 幂等：已有 watcher 直接 no-op（不重复挂、不触发扫描）。
        {
            let state = lock_state(&self.shared);
            if state
                .get(kb_id)
                .map(|runtime| runtime.watcher.is_some())
                .unwrap_or(false)
            {
                return Ok(());
            }
        }
        let handle = locate_kb(&self.shared, kb_id)?;
        let fallback_interval = self
            .shared
            .app
            .app_settings_get()?
            .map(|settings| settings.watch.interval_secs)
            .unwrap_or(60);
        // 持锁创建：并发 start 只有一个会挂上 watcher。
        let mut state = lock_state(&self.shared);
        let runtime = state.entry(kb_id.to_owned()).or_default();
        if runtime.watcher.is_some() {
            return Ok(());
        }
        let abort = watcher::spawn_watcher(
            Arc::clone(&self.shared),
            kb_id.to_owned(),
            handle,
            fallback_interval,
        )?;
        runtime.watcher = Some(abort);
        runtime.watched = true;
        Ok(())
    }

    async fn stop(&self, kb_id: &str) -> AppResult<()> {
        // 幂等；已入队/运行中的任务继续到完成（不取消），只停 watcher。
        let mut state = lock_state(&self.shared);
        if let Some(runtime) = state.get_mut(kb_id) {
            if let Some(abort) = runtime.watcher.take() {
                abort.abort();
            }
            runtime.watched = false;
        }
        Ok(())
    }

    async fn trigger(&self, kb_id: &str, scope: SyncScope) -> AppResult<SyncTask> {
        trigger_manual(&self.shared, kb_id, scope).await
    }

    async fn status(&self, kb_id: &str) -> AppResult<SyncStatus> {
        if self.shared.app.registry_get(kb_id)?.is_none() {
            return Err(AppError::new(
                ErrorCode::KbNotFound,
                "knowledge base is not registered",
            ));
        }
        let interval_secs = self
            .shared
            .app
            .app_settings_get()?
            .map(|settings| settings.watch.interval_secs)
            .unwrap_or(60);
        let state = lock_state(&self.shared);
        let runtime = state.get(kb_id);
        Ok(SyncStatus {
            running_task_id: runtime.and_then(|rt| rt.running_task_id.clone()),
            pending_events: runtime.map(|rt| rt.queue.len() as u32).unwrap_or(0),
            watched: runtime.map(|rt| rt.watched).unwrap_or(false),
            interval_secs,
            last_success_at: runtime.and_then(|rt| rt.last_success_at.clone()),
            last_error: runtime.and_then(|rt| rt.last_error.clone()),
        })
    }

    async fn set_interval(&self, kb_id: &str, secs: u32) -> AppResult<()> {
        if !(10..=3600).contains(&secs) {
            return Err(AppError::new(
                ErrorCode::SettingsInvalid,
                "sync interval must be within 10..=3600 seconds",
            ));
        }
        if self.shared.app.registry_get(kb_id)?.is_none() {
            return Err(AppError::new(
                ErrorCode::KbNotFound,
                "knowledge base is not registered",
            ));
        }
        let mut settings = self.shared.app.app_settings_get()?.ok_or_else(|| {
            AppError::new(
                ErrorCode::SettingsInvalid,
                "app settings are not initialised",
            )
        })?;
        if settings.watch.interval_secs != secs {
            settings.watch.interval_secs = secs;
            self.shared.app.app_settings_put(&settings)?;
        }
        // 重排 watcher：在跑 → abort 旧任务并按新设置重挂（首个 tick 从新间隔起算）。
        let restart = {
            let mut state = lock_state(&self.shared);
            match state
                .get_mut(kb_id)
                .and_then(|runtime| runtime.watcher.take())
            {
                Some(abort) => {
                    abort.abort();
                    if let Some(runtime) = state.get_mut(kb_id) {
                        runtime.watched = false;
                    }
                    true
                }
                None => false,
            }
        };
        if restart {
            self.start(kb_id).await?;
        }
        Ok(())
    }

    async fn route(&self, ev: SyncEvent) -> AppResult<Vec<SyncAction>> {
        route_event(&ev)
    }
}

impl SyncEventSink for SyncServiceImpl {
    fn submit(&self, event: SyncEvent) {
        submit_event(&self.shared, event);
    }
}
