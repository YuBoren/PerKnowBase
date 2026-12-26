//! 端口定义（`contracts/interface-contracts.md` §3.3）。
//!
//! - [`MetadataRepo`]：每库一个（`kb.sqlite3`）。W1 落地 `kb_meta`/`file_*`/`chunk_*`/`tx`；
//!   同步任务、历史、融合日志、重构断点的实现随 W2+ 的调用方一起补，未实现的方法返回 `INTERNAL`。
//! - [`AppRepo`]：应用级库（`app.sqlite3`）的注册表与应用设置（角色见 `data-model.md` §4.1）。
//! - [`RepoTx`]：不透明事务句柄（契约要求）。W1 只是 `tx` 的入参类型，不暴露任何方法。

use perknow_contracts::{
    AppResult, DocumentChunk, FileId, FileNode, HistoryFilter, HistoryPage, HistoryRecord, KbId,
    KbMetaRow, KbStatus, KbSummary, MergeJournalEntry, MergeOpRow, RebuildStateRow, SyncTask,
};

/// 文件级哈希（内部类型，字段见 `data-model.md` §2.16；时间用 epoch 毫秒）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashRecord {
    /// 所属知识库。
    pub kb_id: KbId,
    /// 相对 `files/` 的路径。
    pub rel_path: String,
    /// 文件节点 id。
    pub file_id: FileId,
    /// SHA-256 小写 hex。
    pub content_hash: String,
    /// 字节数。
    pub size: u64,
    /// 副本 mtime（epoch 毫秒）。
    pub mtime: i64,
    /// 计算时间（epoch 毫秒）。
    pub hashed_at: i64,
}

/// 不透明事务句柄：只允许在 [`MetadataRepo::tx`] 闭包内使用。
pub trait RepoTx {}

/// 每库元数据读取端口（唯一 SQL 出口）。
pub trait MetadataRepo: Send + Sync {
    /// 读 `kb_meta`；不存在返回 `None`。
    fn kb_meta_get(&self, kb_id: &str) -> AppResult<Option<KbMetaRow>>;
    /// 单事务 +1 并返回新值；缺行 → `KB_CORRUPTED`。
    fn kb_meta_incr_index_version(&self, kb_id: &str) -> AppResult<u64>;
    /// 记录当前向量索引使用的嵌入模型与维度（W3-B5 重建索引后回写）；缺行 → `KB_CORRUPTED`。
    fn kb_meta_set_vector(&self, kb_id: &str, model_id: &str, dim: u32) -> AppResult<()>;
    /// 按 `file_id` upsert；不删除未出现的节点。
    fn file_upsert(&self, nodes: &[FileNode]) -> AppResult<()>;
    /// 按 `(kb_id, rel_path)` 精确读取。
    fn file_get(&self, kb_id: &str, rel_path: &str) -> AppResult<Option<FileNode>>;
    /// 删除文件/目录（FK 级联），返回删除行数。
    fn file_delete(&self, kb_id: &str, paths: &[String]) -> AppResult<usize>;
    /// 只返回直接子节点；目录优先、按 `rel_path` 稳定排序（0.1.3 起由 `is_dir` 判定）。
    fn file_children(
        &self,
        kb_id: &str,
        rel_dir: &str,
        offset: u32,
        limit: u32,
    ) -> AppResult<Vec<FileNode>>;
    /// 读文件级哈希。
    fn file_hash_get(&self, kb_id: &str, rel_path: &str) -> AppResult<Option<HashRecord>>;
    /// 按 `(kb_id, rel_path)` upsert 文件级哈希。
    fn file_hash_put(&self, record: &HashRecord) -> AppResult<()>;
    /// 单事务替换一个文件的全部块（删旧 → 插新 → 置 `index_status=indexing`）。
    fn chunk_replace_file(
        &self,
        kb_id: &str,
        file_id: &str,
        chunks: &[DocumentChunk],
    ) -> AppResult<()>;
    /// 按 `chunk_id` 读取块。
    fn chunk_get(&self, kb_id: &str, chunk_id: &str) -> AppResult<Option<DocumentChunk>>;
    /// 批量按 `chunk_id` 读取块（W5-B1：一次查询替代逐条点查，降低并发检索的 SQLite 锁竞争）。
    /// 返回顺序不保证；不存在的 id 直接跳过。
    fn chunk_get_many(&self, kb_id: &str, chunk_ids: &[String]) -> AppResult<Vec<DocumentChunk>> {
        let mut chunks = Vec::with_capacity(chunk_ids.len());
        for chunk_id in chunk_ids {
            if let Some(chunk) = self.chunk_get(kb_id, chunk_id)? {
                chunks.push(chunk);
            }
        }
        Ok(chunks)
    }
    /// 文件全部块 id，按 `seq` 升序。
    fn chunk_ids_by_file(&self, kb_id: &str, file_id: &str) -> AppResult<Vec<String>>;
    /// 文件改名后同步独立的图片块：更新内容、哈希与 `source_location.file`（W4 验收修复）。
    fn chunk_update_image_path(&self, kb_id: &str, chunk_id: &str, new_rel: &str) -> AppResult<()>;
    /// 库内是否存在图片块（W5-B1：无图片块时检索跳过 CLIP 文本塔查询；默认保守返回 true）。
    fn has_image_chunks(&self, _kb_id: &str) -> AppResult<bool> {
        Ok(true)
    }
    /// 插入同步任务（W2）。
    fn sync_task_create(&self, task: &SyncTask) -> AppResult<()>;
    /// 更新同步任务（W2）。
    fn sync_task_update(&self, task: &SyncTask) -> AppResult<()>;
    /// 写历史与命中快照（W2，B 的调用方）。
    fn history_insert(&self, record: &HistoryRecord) -> AppResult<()>;
    /// 历史分页（W2；`created_at` 降序，`filter` 在 SQL 层生效）。
    fn history_list(
        &self,
        kb_id: &str,
        filter: HistoryFilter,
        offset: u32,
        limit: u32,
    ) -> AppResult<HistoryPage>;
    /// 按 id 读取单条历史（含命中快照）；不存在返回 `None`（W3，B 的调用方）。
    fn history_get(&self, kb_id: &str, id: &str) -> AppResult<Option<HistoryRecord>>;
    /// 删除历史（W2；命中快照随外键级联删除）。
    fn history_delete(&self, kb_id: &str, ids: &[String]) -> AppResult<usize>;
    /// 裁剪历史（W2；从旧到新，先按条数再按字节数）。
    fn history_trim(&self, kb_id: &str, keep: u32, max_bytes: u64) -> AppResult<u32>;
    /// 追加融合日志（W3）。
    fn journal_append(&self, entry: &MergeJournalEntry) -> AppResult<()>;
    /// upsert 融合整体状态（W3）。
    fn merge_op_put(&self, op: &MergeOpRow) -> AppResult<()>;
    /// upsert 重构断点（W3）。
    fn rebuild_state_put(&self, state: &RebuildStateRow) -> AppResult<()>;
    /// 单事务执行闭包；`Err` 时整体回滚。
    ///
    /// 用显式泛型 `F`（而不是 `impl FnOnce`）实现，避免 trait 方法里 APIT 的签名一致性歧义；
    /// 语义与契约 `fn tx<T>(&self, f: impl FnOnce(&dyn RepoTx) -> Result<T>)` 相同。
    fn tx<T, F>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&dyn RepoTx) -> AppResult<T>;
}

/// 应用级库端口：知识库注册表 + 应用设置（`data-model.md` §4.1）。
pub trait AppRepo: Send + Sync {
    /// 读应用设置；`app_settings` 缺行返回 `None`（由服务层用默认值）。
    fn app_settings_get(&self) -> AppResult<Option<perknow_contracts::AppSettings>>;
    /// 写应用设置（单行、单事务）。
    fn app_settings_put(&self, settings: &perknow_contracts::AppSettings) -> AppResult<()>;
    /// 列出注册表（`last_opened_at` 降序，未打开的按 name）。
    fn registry_list(&self) -> AppResult<Vec<KbSummary>>;
    /// 读单个注册项。
    fn registry_get(&self, kb_id: &str) -> AppResult<Option<KbSummary>>;
    /// upsert 注册项（`created_at`/`contract_version` 仅在首次插入时写入）。
    fn registry_put(&self, summary: &KbSummary) -> AppResult<()>;
    /// 只更新状态；缺行 → `KB_NOT_FOUND`。
    fn registry_set_status(&self, kb_id: &str, status: KbStatus) -> AppResult<()>;
    /// 更新最近打开时间；缺行 → `KB_NOT_FOUND`。
    fn registry_touch_opened(&self, kb_id: &str) -> AppResult<()>;
    /// 删除注册项，返回删除行数。
    fn registry_delete(&self, kb_id: &str) -> AppResult<usize>;
}
