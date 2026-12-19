//! 同步服务端口（`contracts/interface-contracts.md` §3.6）。

use async_trait::async_trait;
use perknow_contracts::{AppResult, SyncAction, SyncEvent, SyncScope, SyncStatus, SyncTask};

/// 增量同步服务。
#[async_trait]
pub trait SyncService: Send + Sync {
    /// 启动监听（幂等）：W2 只记录期望状态；W3 才真正挂 `notify` watcher。
    async fn start(&self, kb_id: &str) -> AppResult<()>;
    /// 停止监听（幂等）；已入队任务继续执行到完成。
    async fn stop(&self, kb_id: &str) -> AppResult<()>;
    /// 手动触发：同库同时最多一个运行中任务（否则 `SYNC_IN_PROGRESS`）；返回已创建的任务（`queued`）。
    async fn trigger(&self, kb_id: &str, scope: SyncScope) -> AppResult<SyncTask>;
    /// 只读快照：运行中任务、待处理事件数、监听状态、最近成功/失败。
    async fn status(&self, kb_id: &str) -> AppResult<SyncStatus>;
    /// 设置监听周期（10..=3600 秒）：写应用设置；越界 → `SETTINGS_INVALID`。
    async fn set_interval(&self, kb_id: &str, secs: u32) -> AppResult<()>;
    /// 纯路由：事件 → 动作序列；不读文件、不写库、不发事件、不调 index/pipeline。
    async fn route(&self, ev: SyncEvent) -> AppResult<Vec<SyncAction>>;
}
