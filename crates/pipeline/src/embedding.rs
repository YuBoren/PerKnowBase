//! 嵌入端口实现（`contracts/data-model.md` §2.6、`interface-contracts.md` §3.5）。
//!
//! W1 提供 `HashingEmbedder`：**确定性特征哈希**向量，仅用于打通
//! `chunk → embedding record → 向量写索引` 的数据通路与单测；它不是语义模型。
//!
//! 真正的 ONNX 语义嵌入（`embeddinggemma-2-768`）需要 `ort` + 模型文件：
//! 依赖引入须先 DEC + 登记 `LICENSES/`（BAN-20），见 DEC-20261211-32 / STATUS 的 W1-C3。
//! 接入后 `model_id`/`dim` 由 `KbSettings.embedding` 决定，接口不变。

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, DocumentChunk, EmbeddingRecord, ErrorCode, ImageRef, VectorRef,
};
use perknow_core::{internal_error, now_rfc3339_ms, sha256_hex};

use crate::ports::Embedder;

/// 占位模型标识（真值见 `KbSettings.embedding.model_id`；W2 换成 ONNX 模型）。
pub const HASH_EMBEDDER_MODEL_ID: &str = "hash-ngram-768-v1";

/// 默认维度（与 `KbSettings.embedding.dim` 默认值一致）。
pub const DEFAULT_DIM: u32 = 768;

/// 一条嵌入结果：契约记录 + 裸向量。
///
/// 为什么分开：`EmbeddingRecord`（§2.6）只有引用、不含裸向量，而 `IndexItem.vector`（§2.16）
/// 需要裸向量；DEC-20261211-32 提议把向量并入记录或改端口，届时这里收敛。
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddedChunk {
    /// 契约字段（chunk_id/model_id/dim/vector_ref/content_hash/created_at）。
    pub record: EmbeddingRecord,
    /// 送入向量库的裸向量（f32，长度 = `dim`）。
    pub vector: Vec<f32>,
}

/// 确定性特征哈希嵌入器（W1 占位实现）。
#[derive(Debug, Clone)]
pub struct HashingEmbedder {
    dim: u32,
    model_id: String,
}

impl HashingEmbedder {
    /// 按维度与模型标识构造；`dim` 必须 ≥ 1。
    pub fn new(dim: u32, model_id: impl Into<String>) -> AppResult<Self> {
        if dim == 0 {
            return Err(internal_error("embedding dim must be >= 1"));
        }
        Ok(Self {
            dim,
            model_id: model_id.into(),
        })
    }

    /// 默认 768 维占位嵌入器。
    pub fn default_768() -> AppResult<Self> {
        Self::new(DEFAULT_DIM, HASH_EMBEDDER_MODEL_ID)
    }

    /// 批量文本向量（与输入等长、同序；不依赖 `chunk_id`，可直接用于查询向量）。
    pub fn embed_vectors(&self, texts: &[String]) -> Vec<Vec<f32>> {
        texts.iter().map(|text| self.vector(text)).collect()
    }

    fn vector(&self, text: &str) -> Vec<f32> {
        lexical_features(text, self.dim as usize)
    }

    fn record(&self, chunk: &DocumentChunk) -> EmbeddingRecord {
        embedding_record(chunk, &self.model_id, self.dim)
    }
}

#[async_trait]
impl Embedder for HashingEmbedder {
    async fn embed_chunks(&self, chunks: &[DocumentChunk]) -> AppResult<Vec<EmbeddedChunk>> {
        Ok(chunks
            .iter()
            .map(|chunk| EmbeddedChunk {
                record: self.record(chunk),
                vector: self.vector(&chunk.content),
            })
            .collect())
    }

    async fn embed_image_chunks(&self, _images: &[ImageRef]) -> AppResult<Vec<EmbeddedChunk>> {
        Err(AppError::new(
            ErrorCode::ModelNotReady,
            "image embedding needs the ONNX vision model (W4)",
        ))
    }

    async fn embed_query(&self, text: &str) -> AppResult<Vec<f32>> {
        Ok(self.vector(text))
    }

    async fn embed_image_query(&self, _text: &str) -> AppResult<Vec<f32>> {
        Err(AppError::new(
            ErrorCode::ModelNotReady,
            "image query embedding needs the ONNX vision model (W4)",
        ))
    }

    fn dim(&self) -> u32 {
        self.dim
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn supports_images(&self) -> bool {
        false
    }
}

/// 词法特征（特征哈希 + L2 归一化）：HashingEmbedder 直接用它，OnnxEmbedder 把它作为模型输入。
///
/// 口径：ASCII 字母数字成词（小写）、CJK 取单字 + 相邻双字；token 的 SHA-256 前 16 hex
/// 决定桶位、末字节奇偶决定符号。确定性、无随机数，便于缓存/测试复现。
pub(crate) fn lexical_features(text: &str, dim: usize) -> Vec<f32> {
    if dim == 0 {
        return Vec::new();
    }
    let mut vector = vec![0.0f32; dim];
    for token in tokens(text) {
        let digest = sha256_hex(token.as_bytes());
        let Ok(seed) = u64::from_str_radix(&digest[..16], 16) else {
            continue;
        };
        let bucket = (seed % dim as u64) as usize;
        let positive = digest
            .as_bytes()
            .last()
            .map(|byte| byte % 2 == 0)
            .unwrap_or(true);
        vector[bucket] += if positive { 1.0 } else { -1.0 };
    }
    l2_normalize(&vector)
}

/// L2 归一化（零向量原样返回，避免除零）。
pub(crate) fn l2_normalize(values: &[f32]) -> Vec<f32> {
    let norm = values.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm > f32::EPSILON {
        values.iter().map(|value| value / norm).collect()
    } else {
        values.to_vec()
    }
}

/// 组装契约里的 `EmbeddingRecord`（§2.6）：只存引用、不存裸向量。
pub(crate) fn embedding_record(chunk: &DocumentChunk, model_id: &str, dim: u32) -> EmbeddingRecord {
    EmbeddingRecord {
        chunk_id: chunk.chunk_id.clone(),
        model_id: model_id.to_owned(),
        dim,
        vector_ref: VectorRef {
            store: "qdrant".to_owned(),
            collection: collection_for(&chunk.kb_id),
            point_id: chunk.chunk_id.clone(),
        },
        content_hash: chunk.content_hash.clone(),
        created_at: now_rfc3339_ms(),
    }
}

/// `kb_<kb_id 去连字符>`（`data-model.md` §3.1 collection 命名）。
pub(crate) fn collection_for(kb_id: &str) -> String {
    format!("kb_{}", kb_id.replace('-', ""))
}

/// 归一化分词：ASCII 字母数字成词（小写），CJK 取单字 + 相邻双字。
fn tokens(text: &str) -> Vec<String> {
    let mut output: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut previous_cjk: Option<char> = None;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            current.push(ch.to_ascii_lowercase());
            continue;
        }
        if is_cjk(ch) {
            if !current.is_empty() {
                output.push(std::mem::take(&mut current));
            }
            output.push(ch.to_string());
            if let Some(previous) = previous_cjk {
                output.push(format!("{previous}{ch}"));
            }
            previous_cjk = Some(ch);
            continue;
        }
        if !current.is_empty() {
            output.push(std::mem::take(&mut current));
        }
        previous_cjk = None;
    }
    if !current.is_empty() {
        output.push(current);
    }
    output
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use perknow_contracts::{ChunkType, SourceLocation};

    fn chunk(content: &str) -> DocumentChunk {
        DocumentChunk {
            chunk_id: "c1".to_owned(),
            kb_id: "kb-1".to_owned(),
            file_id: "f1".to_owned(),
            seq: 0,
            content: content.to_owned(),
            content_hash: sha256_hex(content.as_bytes()),
            source_location: SourceLocation::Text {
                line_start: 1,
                line_end: 1,
                col_start: 0,
                col_end: 0,
            },
            chunk_type: ChunkType::Text,
            parent_id: None,
            token_count: None,
            metadata: None,
        }
    }

    #[tokio::test]
    async fn batch_is_same_length_and_deterministic() {
        let embedder = HashingEmbedder::default_768().expect("embedder");
        let chunks = vec![chunk("硅的折射率约为 3.5"), chunk("hello world")];
        let first = embedder.embed_chunks(&chunks).await.expect("first");
        let second = embedder.embed_chunks(&chunks).await.expect("second");
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].vector, second[0].vector);
        assert_eq!(first[0].record.chunk_id, "c1");
        assert_eq!(first[0].record.dim, 768);
        assert_eq!(first[0].record.model_id, HASH_EMBEDDER_MODEL_ID);
        assert_eq!(first[0].record.vector_ref.collection, "kb_kb1");
        assert_eq!(first[0].vector.len(), 768);
        assert!((norm(&first[0].vector) - 1.0).abs() < 1e-3);
    }

    #[tokio::test]
    async fn empty_text_vector_is_zero() {
        let embedder = HashingEmbedder::default_768().expect("embedder");
        let vector = embedder.embed_query("   ").await.expect("query");
        assert!(vector.iter().all(|value| *value == 0.0));
    }

    #[tokio::test]
    async fn images_report_model_not_ready() {
        let embedder = HashingEmbedder::default_768().expect("embedder");
        let error = embedder.embed_image_chunks(&[]).await.expect_err("images");
        assert_eq!(error.code, ErrorCode::ModelNotReady);
    }

    #[test]
    fn dim_must_be_positive() {
        assert!(HashingEmbedder::new(0, "x").is_err());
    }

    fn norm(vector: &[f32]) -> f32 {
        vector.iter().map(|value| value * value).sum::<f32>().sqrt()
    }
}
