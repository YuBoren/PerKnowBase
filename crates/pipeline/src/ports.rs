//! 管线端口（`contracts/interface-contracts.md` §3.5）。
//!
//! 与契约的两处偏差已在 `decisions.md` DEC-20261211-32（Proposed）说明：
//!
//! 1. `Chunker::chunk` 增加 `kb_id` 参数——`ParsedDocument` 不含 `kb_id`，
//!    而 `DocumentChunk.kb_id` 必填；由编排层传入，避免让 Chunker 反查元数据库。
//! 2. `Embedder` 以 `embed_chunks` 取代 `embed_texts(&[String])`——后者给不出
//!    `chunk_id`，也无法把裸向量交给 `IndexService`（`IndexItem.vector`）。
//!    向量以 `EmbeddedChunk { record, vector }` 返回，`EmbeddingRecord` 字段保持契约不变。

use async_trait::async_trait;
use perknow_contracts::{
    AppResult, ChunkOptions, DocumentChunk, FileKind, FileRef, ImageRef, ParseOptions,
    ParsedDocument, ParserHealth,
};
use perknow_core::CancelToken;

use crate::embedding::EmbeddedChunk;

/// 解析端口（`interface-contracts.md` §3.5）。
#[async_trait]
pub trait DocumentParser: Send + Sync {
    /// 解析一个文件：先查缓存，未命中才调 sidecar；不写元数据库、不改 `files/`。
    async fn parse(
        &self,
        file: FileRef,
        opts: ParseOptions,
        cancel: CancelToken,
    ) -> AppResult<ParsedDocument>;

    /// 纯能力判断：按 `FileKind` + 扩展名（大小写不敏感）判断，不访问磁盘。
    fn supports(&self, kind: FileKind, ext: &str) -> bool;

    /// 探活；sidecar 不可用 → `PARSER_UNAVAILABLE`（不重试）。
    async fn health(&self) -> AppResult<ParserHealth>;
}

/// 分块端口：纯函数、确定性。
pub trait Chunker: Send + Sync {
    /// 同一 `kb_id + ParsedDocument + ChunkOptions` 必须产出完全一致的块
    /// （`chunk_id` 除外——它是每次解析新生成的 UUIDv7，身份由 `content_hash` 保证）。
    fn chunk(
        &self,
        kb_id: &str,
        doc: &ParsedDocument,
        opts: &ChunkOptions,
    ) -> AppResult<Vec<DocumentChunk>>;
}

/// 嵌入端口：批量、等长同序；不写库。
#[async_trait]
pub trait Embedder: Send + Sync {
    /// 批量嵌入块内容；输出与输入等长、同序，向量随记录一起返回（见 DEC-20261211-32）。
    async fn embed_chunks(&self, chunks: &[DocumentChunk]) -> AppResult<Vec<EmbeddedChunk>>;

    /// 批量嵌入图片（W4-B2：多语种 CLIP 视觉塔，512 维，与图片查询文本同一空间）。
    async fn embed_image_chunks(&self, images: &[ImageRef]) -> AppResult<Vec<EmbeddedChunk>>;

    /// 查询文本的向量（文本块检索侧使用；文本嵌入模型空间）。
    async fn embed_query(&self, text: &str) -> AppResult<Vec<f32>>;

    /// 图片检索的查询文本向量（W4-B2：多语种 CLIP 文本塔，与图片向量同一空间；`supports_images=false` 时 `MODEL_NOT_READY`）。
    async fn embed_image_query(&self, text: &str) -> AppResult<Vec<f32>>;

    /// 当前模型维度（常量）。
    fn dim(&self) -> u32;

    /// 当前模型标识（与 `EmbeddingRecord.model_id` 一致）。
    fn model_id(&self) -> &str;

    /// 是否支持图片向量化/以文搜图（仅装配了视觉塔的嵌入器返回 true）。
    fn supports_images(&self) -> bool;

    /// 图片嵌入模型标识（未装配视觉塔时回退文本模型标识）。
    fn image_model_id(&self) -> &str {
        self.model_id()
    }
}
