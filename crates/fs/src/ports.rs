//! 文件系统服务端口与外壳注入点（`contracts/interface-contracts.md` §3.4）。
//!
//! 为什么需要这些 trait：fs 不能依赖 `kb`（拿不到打开中的库）也不能依赖 `sync`（发事件），
//! 因此由外壳（`apps/desktop`）用适配器提供；单元测试可用临时目录与记录器替换。

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use perknow_contracts::{
    AddResult, AppResult, ChildPage, MoveOp, MoveResult, OperationHandle, Page, RemoveResult,
    SourceLocation, SyncEvent, SyncScope, SyncTask, TextPreview,
};
use perknow_storage::SqliteKbRepo;

/// 已打开知识库的句柄。
#[derive(Clone)]
pub struct KbHandle {
    /// 知识库 id。
    pub kb_id: String,
    /// `<storage_root>/<kb_id>` 绝对路径。
    pub root_dir: PathBuf,
    /// `<root_dir>/files` 绝对路径（fs 操作的根）。
    pub files_root: PathBuf,
    /// 与外壳共享的库连接（`MetadataRepo` 实现）。
    pub repo: Arc<SqliteKbRepo>,
}

/// 按 `kb_id` 定位当前打开的知识库。未打开/不是当前库 → `KB_NOT_FOUND`。
pub trait KbLocator: Send + Sync {
    /// 取句柄。
    fn locate(&self, kb_id: &str) -> AppResult<KbHandle>;
}

/// `SyncEvent` 的接收方（由 `perknow-sync` 实现；fs 只发出、不处理）。
pub trait SyncEventSink: Send + Sync {
    /// 提交一条事件；实现必须**非阻塞**（排队即可）。
    fn submit(&self, event: SyncEvent);
}

/// `fs_refresh` 的调度器：把“对账”交给同步任务，fs 不直接写索引。
#[async_trait]
pub trait RefreshScheduler: Send + Sync {
    /// 以 `scope` 触发一次同步任务；已有任务在跑 → `SYNC_IN_PROGRESS`。
    async fn schedule(&self, kb_id: &str, scope: SyncScope) -> AppResult<SyncTask>;
}

/// 文件系统服务（§3.4 签名逐字对齐）。
#[async_trait]
pub trait FileSystemService: Send + Sync {
    /// 只返回 `rel_dir` 的直接子节点（不递归）；目录优先、同组按 `rel_path` 稳定排序（0.1.3 起由 `is_dir` 判定）。
    async fn list_children(&self, kb_id: &str, rel_dir: &str, p: Page) -> AppResult<ChildPage>;
    /// 复制外部文件到库内：同内容（hash 相同）跳过；重名不覆盖，记入 `failed`；成功后逐文件发 active create 事件。
    async fn add_files(
        &self,
        kb_id: &str,
        target_rel_dir: &str,
        sources: &[PathBuf],
    ) -> AppResult<AddResult>;
    /// 递归复制文件夹，保留目录结构；冲突策略同 `add_files`；成功后按文件发 active create 事件。
    async fn add_folder(
        &self,
        kb_id: &str,
        target_rel_dir: &str,
        source: &std::path::Path,
    ) -> AppResult<AddResult>;
    /// 删除文件/目录；不存在的路径记入 `failed`；成功的路径发 active delete 事件。
    async fn remove(&self, kb_id: &str, rel_paths: &[String]) -> AppResult<RemoveResult>;
    /// 同库内移动/重命名；目标父目录必须存在；冲突记入 `failed`；成功的条目发 active move 事件。
    async fn move_entries(&self, kb_id: &str, ops: &[MoveOp]) -> AppResult<MoveResult>;
    /// 用系统默认应用打开；`at` 本期只作提示（尽力而为）；路径缺失 → `PATH_NOT_FOUND`。
    async fn open_external(
        &self,
        kb_id: &str,
        rel_path: &str,
        at: Option<SourceLocation>,
    ) -> AppResult<()>;
    /// 在系统资源管理器中定位；任一路径缺失 → `PATH_NOT_FOUND`（不做部分成功）。
    async fn reveal(&self, kb_id: &str, rel_paths: &[String]) -> AppResult<()>;
    /// 读取文件文本预览（只读；最多 `max_bytes`，超限截断；0.1.4）。
    async fn read_text(
        &self,
        kb_id: &str,
        rel_path: &str,
        max_bytes: u32,
    ) -> AppResult<TextPreview>;
    /// 对指定目录（`None`=全库）做一次全量对账，返回长任务句柄；不直接写索引（交给 sync 任务）。
    async fn refresh(&self, kb_id: &str, rel_dir: Option<String>) -> AppResult<OperationHandle>;
}
