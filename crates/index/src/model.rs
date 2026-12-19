//! 索引层私有模型：Tantivy schema、命中结构、序列化助手（`data-model.md` §3.2）。
//!
//! 本模块只被本 crate 内部与 `perknow-search` 使用（BAN-09：公共 API 从 `lib.rs` 导出）。
//! 字段顺序与 `data-model.md` §3.2 表格一致，缺一不可；新增字段按契约走 MINOR。

use perknow_contracts::{AppError, AppResult, ErrorCode, FileKind, SourceLocation};
use serde::de::DeserializeOwned;
use serde::Serialize;
use tantivy::schema::{
    Field, IndexRecordOption, NumericOptions, Schema, TextFieldIndexing, TextOptions,
};

/// Tantivy 的 8 个字段（`data-model.md` §3.2）。
#[derive(Debug, Clone)]
pub struct Bm25Fields {
    /// 块 id（主键，`delete`/`update_path` 按它定位）。
    pub chunk_id: Field,
    /// 知识库 id。
    pub kb_id: Field,
    /// 文件 id。
    pub file_id: Field,
    /// 块正文（唯一语料来源，BAN-07）。
    pub content: Field,
    /// 相对路径（移动时整体重建文档）。
    pub rel_path: Field,
    /// 文件类型（小写取值）。
    pub file_type: Field,
    /// 定位符（JSON 串）。
    pub source_location: Field,
    /// 文件内序号。
    pub seq: Field,
}

/// 字段名常量：建库与开库两侧共用，避免拼错。
const F_CHUNK_ID: &str = "chunk_id";
const F_KB_ID: &str = "kb_id";
const F_FILE_ID: &str = "file_id";
const F_CONTENT: &str = "content";
const F_REL_PATH: &str = "rel_path";
const F_FILE_TYPE: &str = "file_type";
const F_SOURCE_LOCATION: &str = "source_location";
const F_SEQ: &str = "seq";

/// `content` 使用的分词器名。
///
/// 注意：`tantivy-jieba` 是**硬依赖**，W1 没有「缺依赖降级 default + ngram」的分支
/// （契约 §3.2 的降级要求属可选路径）；这条偏离已记在 `DEC-20261208-32`。
pub const JIEBA_TOKENIZER: &str = "jieba";

fn string_field(indexed: bool) -> TextOptions {
    let indexing = TextFieldIndexing::default()
        .set_tokenizer("raw")
        .set_index_option(IndexRecordOption::Basic);
    let options = TextOptions::default().set_stored();
    if indexed {
        options.set_indexing_options(indexing)
    } else {
        options
    }
}

/// 构造 schema（仅建库时用；开库时从磁盘读回）。
pub fn build_schema() -> (Schema, Bm25Fields) {
    let mut builder = Schema::builder();

    let content_options = TextOptions::default().set_stored().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(JIEBA_TOKENIZER)
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );

    let fields = Bm25Fields {
        // chunk_id 必须可检索：delete_term 与过滤都依赖它。
        chunk_id: builder.add_text_field(F_CHUNK_ID, string_field(true)),
        kb_id: builder.add_text_field(F_KB_ID, string_field(true)),
        file_id: builder.add_text_field(F_FILE_ID, string_field(true)),
        content: builder.add_text_field(F_CONTENT, content_options),
        rel_path: builder.add_text_field(F_REL_PATH, string_field(true)),
        file_type: builder.add_text_field(F_FILE_TYPE, string_field(true)),
        source_location: builder.add_text_field(F_SOURCE_LOCATION, string_field(false)),
        seq: builder.add_u64_field(
            F_SEQ,
            NumericOptions::default()
                .set_stored()
                .set_fast()
                .set_indexed(),
        ),
    };

    (builder.build(), fields)
}

impl Bm25Fields {
    /// 从已存在的 schema 取字段（开库路径）；缺字段说明索引是旧版本 → `INDEX_VERSION_MISMATCH`。
    pub fn from_schema(schema: &Schema) -> AppResult<Self> {
        let get = |name: &str| {
            schema.get_field(name).map_err(|_| {
                AppError::new(
                    ErrorCode::IndexVersionMismatch,
                    format!("tantivy index is missing field `{name}`; rebuild required"),
                )
            })
        };
        Ok(Self {
            chunk_id: get(F_CHUNK_ID)?,
            kb_id: get(F_KB_ID)?,
            file_id: get(F_FILE_ID)?,
            content: get(F_CONTENT)?,
            rel_path: get(F_REL_PATH)?,
            file_type: get(F_FILE_TYPE)?,
            source_location: get(F_SOURCE_LOCATION)?,
            seq: get(F_SEQ)?,
        })
    }
}

/// BM25 单路命中：比契约的 `ScoredChunk` 多带路径与定位符。
///
/// 为什么需要它：`SearchHit` 必须给出 `rel_path`/`file_type`/`source_location`，而
/// `DocumentChunk` 不含 `rel_path`、`file_type`，`MetadataRepo` 又没有按 `file_id` 反查的端口。
/// 索引本身已经存了这两个字段，直接带回可省一次库往返（对 P-01 有利）。
/// 契约里的 `IndexService::search_bm25` 仍然只返回 `ScoredChunk`（见 `service.rs`）。
#[derive(Debug, Clone)]
pub struct Bm25Hit {
    /// 块 id。
    pub chunk_id: String,
    /// 知识库 id。
    pub kb_id: String,
    /// 文件 id。
    pub file_id: String,
    /// 相对路径。
    pub rel_path: String,
    /// 文件类型。
    pub file_type: FileKind,
    /// 定位符。
    pub source_location: SourceLocation,
    /// BM25 原始分（越大越相关）。
    pub score: f32,
}

/// 契约 §3.2 规定的字段名清单（8 个）。供测试与契约校验使用。
pub fn field_names() -> Vec<&'static str> {
    vec![
        F_CHUNK_ID,
        F_KB_ID,
        F_FILE_ID,
        F_CONTENT,
        F_REL_PATH,
        F_FILE_TYPE,
        F_SOURCE_LOCATION,
        F_SEQ,
    ]
}

/// 向量通道的命中（比契约 `ScoredChunk` 多带回 Qdrant payload 中的路径与定位符）。
///
/// 与 `Bm25Hit` 同形；分开命名是为了让两路各自的语义清楚（检索侧做 RRF 融合要用这些元信息）。
#[derive(Debug, Clone)]
pub struct VectorHit {
    /// 块 id。
    pub chunk_id: String,
    /// 知识库 id。
    pub kb_id: String,
    /// 文件 id。
    pub file_id: String,
    /// 相对路径。
    pub rel_path: String,
    /// 文件类型。
    pub file_type: FileKind,
    /// 定位符。
    pub source_location: SourceLocation,
    /// 相似度分（越大越相关）。
    pub score: f32,
}

/// 枚举/结构 → STORED 字符串。
pub(crate) fn encode<T: Serialize>(value: &T) -> AppResult<String> {
    serde_json::to_string(value).map_err(|_| {
        AppError::new(
            ErrorCode::Internal,
            "cannot encode index field as json string",
        )
    })
}

/// STORED 字符串 → 枚举/结构；无法解析返回 `None`（视为脏文档，由调用方跳过并计数）。
pub(crate) fn decode<T: DeserializeOwned>(raw: &str) -> Option<T> {
    serde_json::from_str(raw).ok()
}

/// 校验 `kb_id`：契约 §4 规定它是 UUIDv7（小写带连字符），这里按「路径安全 + 字符集」双重限制。
///
/// 不能只信调用方：`PathBuf::join` 遇到 `..` 或绝对路径会逃出索引根目录，
/// 一个 `kb_id = "../../../escape"` 就能在任意可写位置造出索引文件。
pub fn validate_kb_id(kb_id: &str) -> AppResult<()> {
    let bad = kb_id.is_empty()
        || kb_id.len() > 64
        || kb_id == "."
        || kb_id == ".."
        || kb_id.starts_with('.')
        || kb_id
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    if bad {
        return Err(AppError::new(
            ErrorCode::SearchInvalidRequest,
            "invalid kb_id: expected UUID-like [0-9a-z-]",
        ));
    }
    Ok(())
}
