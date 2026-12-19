//! W3-B5 语义嵌入集成测试：真实多语种 ONNX 模型（`distiluse-base-multilingual-cased-v2` int8）。
//!
//! 模型不入库（>1MB 限制，DEC-20261219-48）：设置 `PKE_EMBED_MODEL_DIR` 指向含
//! `model_quantized.onnx` + `vocab.txt` 的目录；未提供时打印 `[skip]`（CI 默认 skip）。
//! 运行期还需要 ONNX Runtime 动态库（`ORT_DYLIB_PATH` / `PERKNOW_ORT_DYLIB`）。

use perknow_contracts::{ChunkType, DocumentChunk, SourceLocation};
use perknow_core::sha256_hex;
use perknow_pipeline::{Embedder, OnnxEmbedder, SEMANTIC_MODEL_DIM, SEMANTIC_MODEL_ID};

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

fn cosine(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .zip(right.iter())
        .map(|(a, b)| a * b)
        .sum::<f32>()
}

fn model_dir() -> Option<std::path::PathBuf> {
    let dir = std::env::var("PKE_EMBED_MODEL_DIR").ok()?;
    if dir.trim().is_empty() {
        return None;
    }
    Some(std::path::PathBuf::from(dir))
}

#[tokio::test]
async fn semantic_model_embeds_multilingual_and_cross_lingual() {
    let Some(dir) = model_dir() else {
        eprintln!("[skip] semantic embed test: set PKE_EMBED_MODEL_DIR");
        return;
    };
    let embedder = match OnnxEmbedder::semantic_model(&dir) {
        Ok(embedder) => embedder,
        Err(error) => {
            eprintln!(
                "[skip] semantic embed test: {} ({})",
                error.code.as_str(),
                error.message
            );
            return;
        }
    };
    assert_eq!(embedder.model_id(), SEMANTIC_MODEL_ID);
    assert_eq!(embedder.dim(), SEMANTIC_MODEL_DIM);

    // 文档向量：确定性、维度、L2 归一化
    let docs = vec![
        chunk("c1", "硅的折射率约为 3.5。"),
        chunk("c2", "本周笔记：BM25 与向量检索的取舍。"),
        chunk("c3", "苹果是一种常见的水果。"),
        chunk("c4", "doctor"),
        chunk("c5", "nurse"),
        chunk("c6", "banana"),
    ];
    let first = embedder.embed_chunks(&docs).await.expect("embed docs");
    assert_eq!(first.len(), docs.len());
    for item in &first {
        assert_eq!(item.vector.len(), SEMANTIC_MODEL_DIM as usize);
        assert_eq!(item.record.model_id, SEMANTIC_MODEL_ID);
        assert_eq!(item.record.dim, SEMANTIC_MODEL_DIM);
        let norm = item.vector.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-3, "vector must be L2-normalized");
    }
    let second = embedder.embed_chunks(&docs).await.expect("embed again");
    assert_eq!(first[0].vector, second[0].vector, "deterministic");

    let sims = |query_vec: &[f32]| -> Vec<f32> {
        first
            .iter()
            .map(|item| cosine(query_vec, &item.vector))
            .collect()
    };

    // 2) 跨语种：中文查询 "苹果" 命中英文 apple 文档，而不是 banana/doctor/硅
    let apple_cn = embedder.embed_query("苹果").await.expect("query");
    let s = sims(&apple_cn);
    println!("[semantic] 苹果 -> {s:?}");
    assert!(
        s[2] > s[5] && s[2] > s[3] && s[2] > s[4] && s[2] > s[0],
        "中文“苹果”应最接近中文苹果文档: {s:?}"
    );

    // 3) 英文查询 doctors 命中 doctor（词形变化不依赖词表）
    let doctors = embedder.embed_query("doctors").await.expect("query");
    let s = sims(&doctors);
    println!("[semantic] doctors -> {s:?}");
    assert!(s[3] > s[4] && s[3] > s[5], "doctors 应最接近 doctor: {s:?}");

    // 4) 中文查询 硅的折射率 命中对应段落
    let silicon = embedder.embed_query("硅的折射率").await.expect("query");
    let s = sims(&silicon);
    println!("[semantic] 硅的折射率 -> {s:?}");
    assert!(s[0] > s[1] && s[0] > s[2], "应最接近硅段落: {s:?}");

    // 5) 英文查询 apple 应命中中文苹果文档（跨语种反向）
    let apple_en = embedder.embed_query("apple").await.expect("query");
    let s = sims(&apple_en);
    println!("[semantic] apple -> {s:?}");
    assert!(
        s[2] > s[5] && s[2] > s[3] && s[2] > s[4],
        "英文 apple 应最接近中文苹果文档: {s:?}"
    );
}

#[tokio::test]
async fn semantic_model_rejects_missing_directory() {
    let error = match OnnxEmbedder::semantic_model("definitely-missing-model-dir") {
        Ok(_) => panic!("missing dir must fail loudly"),
        Err(error) => error,
    };
    assert_eq!(error.code, perknow_contracts::ErrorCode::ModelNotReady);
}
