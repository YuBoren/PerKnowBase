//! ONNX 占位模型集成测试：加载 `crates/pipeline/models/text-projection-64-768.onnx` 并批量嵌入。
//!
//! 运行期依赖 ONNX Runtime 动态库（`ort` 的 `load-dynamic`）：
//!
//! - 设置 `PERKNOW_ORT_DYLIB`（或 `ORT_DYLIB_PATH`）指向 `onnxruntime.dll/so/dylib`；
//! - 未提供时打印 `skip`（CI 默认 skip，见 STATUS 的 W1-C3 阻塞项：需要 CI 提供 ORT 运行库）。

use perknow_contracts::{ChunkType, DocumentChunk, SourceLocation};
use perknow_core::sha256_hex;
use perknow_pipeline::{Embedder, OnnxEmbedder, ONNX_INTERIM_DIM, ONNX_INTERIM_MODEL_ID};

fn chunk(id: &str, content: &str) -> DocumentChunk {
    DocumentChunk {
        chunk_id: id.to_owned(),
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
async fn interim_model_embeds_chunks_or_skips() {
    let embedder = match OnnxEmbedder::interim() {
        Ok(embedder) => embedder,
        Err(error) => {
            eprintln!(
                "skip ONNX interim model test: {} ({})",
                error.code.as_str(),
                error.message
            );
            return;
        }
    };
    let chunks = vec![
        chunk("c1", "硅的折射率约为 3.5"),
        chunk("c2", "hello world"),
    ];
    let first = embedder.embed_chunks(&chunks).await.expect("embed");
    assert_eq!(first.len(), chunks.len());
    for item in &first {
        assert_eq!(item.vector.len(), ONNX_INTERIM_DIM as usize);
        assert_eq!(item.record.model_id, ONNX_INTERIM_MODEL_ID);
        assert_eq!(item.record.dim, ONNX_INTERIM_DIM);
        let norm = item
            .vector
            .iter()
            .map(|value| value * value)
            .sum::<f32>()
            .sqrt();
        assert!(
            norm < 1e-6 || (norm - 1.0).abs() < 1e-3,
            "vector must be L2-normalized"
        );
    }
    let second = embedder.embed_chunks(&chunks).await.expect("embed again");
    assert_eq!(first[0].vector, second[0].vector);

    let query = embedder.embed_query("硅的折射率").await.expect("query");
    assert_eq!(query.len(), ONNX_INTERIM_DIM as usize);
    assert_eq!(embedder.dim(), ONNX_INTERIM_DIM);
    assert_eq!(embedder.model_id(), ONNX_INTERIM_MODEL_ID);
}
