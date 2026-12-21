//! W4-B2 图片向量化集成测试：真实多语种 CLIP 图片塔 + `tests/integration/fixtures/image/diagram.png`。
//!
//! 依赖（缺一打印 `[skip]`，CI 默认跳过）：
//! - `PKE_EMBED_MODEL_DIR`（文本语义模型，distiluse 768）
//! - `PKE_IMAGE_MODEL_DIR`（多语种 CLIP：vision_model_quantized.onnx / text_model.onnx / vocab.txt）
//! - `ORT_DYLIB_PATH` / `PERKNOW_ORT_DYLIB`

use std::path::PathBuf;

use perknow_contracts::{ChunkType, ImageRef};
use perknow_pipeline::{Embedder, OnnxEmbedder, IMAGE_MODEL_DIM, IMAGE_MODEL_ID};

fn env_dir(key: &str) -> Option<PathBuf> {
    let value = std::env::var(key).ok()?;
    if value.trim().is_empty() {
        return None;
    }
    let path = PathBuf::from(value);
    path.is_dir().then_some(path)
}

fn fixture_image() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("tests/integration/fixtures/image/diagram.png")
}

fn cosine(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .zip(right.iter())
        .map(|(a, b)| a * b)
        .sum::<f32>()
}

#[tokio::test]
async fn multilingual_clip_image_embedding_and_text_to_image_query() {
    let Some(text_dir) = env_dir("PKE_EMBED_MODEL_DIR") else {
        eprintln!("[skip] image embed test: set PKE_EMBED_MODEL_DIR");
        return;
    };
    let Some(image_dir) = env_dir("PKE_IMAGE_MODEL_DIR") else {
        eprintln!("[skip] image embed test: set PKE_IMAGE_MODEL_DIR");
        return;
    };
    let embedder = match OnnxEmbedder::semantic_model_with_vision(&text_dir, &image_dir) {
        Ok(embedder) => embedder,
        Err(error) => {
            eprintln!(
                "[skip] image embed test: {} ({})",
                error.code.as_str(),
                error.message
            );
            return;
        }
    };
    assert!(embedder.supports_images());
    assert_eq!(embedder.model_id(), perknow_pipeline::SEMANTIC_MODEL_ID);
    assert_eq!(embedder.image_model_id(), IMAGE_MODEL_ID);

    let fixture = fixture_image();
    let image = ImageRef {
        kb_id: "kb-image-test".to_owned(),
        file_id: "file-image-1".to_owned(),
        chunk_id: "chunk-image-1".to_owned(),
        rel_path: "image/diagram.png".to_owned(),
        abs_path: fixture.to_string_lossy().to_string(),
        content_hash: "hash-diagram".to_owned(),
    };
    let embedded = embedder
        .embed_image_chunks(std::slice::from_ref(&image))
        .await
        .expect("embed image");
    assert_eq!(embedded.len(), 1);
    assert_eq!(embedded[0].vector.len(), IMAGE_MODEL_DIM as usize);
    assert_eq!(embedded[0].record.model_id, IMAGE_MODEL_ID);
    assert_eq!(embedded[0].record.dim, IMAGE_MODEL_DIM);
    assert_eq!(embedded[0].record.chunk_id, "chunk-image-1");
    let norm = embedded[0]
        .vector
        .iter()
        .map(|value| value * value)
        .sum::<f32>()
        .sqrt();
    assert!(
        (norm - 1.0).abs() < 1e-3,
        "image vector must be L2 normalized"
    );

    // 以文搜图：中文查询“折线图/图表”与示意图的相似度应高于无关概念“身份证/苹果”。
    let mut sims = Vec::new();
    for query in ["折线图", "图表", "身份证", "苹果", "医生"] {
        let query_vector = embedder
            .embed_image_query(query)
            .await
            .expect("embed image query");
        assert_eq!(query_vector.len(), IMAGE_MODEL_DIM as usize);
        sims.push((query, cosine(&query_vector, &embedded[0].vector)));
    }
    println!("[image] sims={sims:?}");
    let sim_of = |name: &str| {
        sims.iter()
            .find(|(query, _)| *query == name)
            .map(|(_, value)| *value)
            .expect("query present")
    };
    assert!(
        sim_of("折线图") > sim_of("身份证"),
        "diagram should be closer to 折线图 than to 身份证"
    );
    assert!(
        sim_of("图表") > sim_of("苹果"),
        "diagram should be closer to 图表 than to 苹果"
    );

    // 纯文本模型（未装配视觉塔）必须明确不支持图片，而不是悄悄返回文本向量。
    let text_only = OnnxEmbedder::semantic_model(&text_dir).expect("text model");
    assert!(!text_only.supports_images());
    let error = text_only
        .embed_image_query("图表")
        .await
        .expect_err("text-only embedder must reject image query");
    assert_eq!(error.code, perknow_contracts::ErrorCode::ModelNotReady);
}

#[test]
fn image_chunk_contract_shape() {
    // 直接构造一个图片块，验证分词器侧的产出契约（不需要模型文件）。
    use perknow_contracts::{
        Block, BlockType, ChunkOptions, ParsedDocument, ParserInfo, SourceLocation, TableData,
    };
    let doc = ParsedDocument {
        file_id: "file-image-1".to_owned(),
        rel_path: "image/diagram.png".to_owned(),
        kind: perknow_contracts::FileKind::Image,
        parser: ParserInfo {
            name: "native".to_owned(),
            version: "1".to_owned(),
            mode: "raw".to_owned(),
        },
        blocks: vec![Block {
            block_id: "b0".to_owned(),
            order: 0,
            block_type: BlockType::Image,
            text: None,
            source_location: SourceLocation::Image {
                file: "image/diagram.png".to_owned(),
            },
            level: None,
            table: None::<TableData>,
            image: Some(perknow_contracts::ImageRefData {
                rel_path: "image/diagram.png".to_owned(),
            }),
            metadata: None,
        }],
        warnings: Vec::new(),
        page_count: None,
        cache_path: None,
        parsed_at: "2026-12-21T00:00:00.000Z".to_owned(),
        elapsed_ms: 0,
    };
    let opts = ChunkOptions {
        strategy: "recursive".to_owned(),
        max_chars: 512,
        overlap_chars: 64,
        code_aware: true,
    };
    let chunks = perknow_pipeline::Chunker::chunk(
        &perknow_pipeline::RecursiveChunker,
        "kb-image-test",
        &doc,
        &opts,
    )
    .expect("chunk");
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].chunk_type, ChunkType::Image);
    assert_eq!(chunks[0].content, "image/diagram.png");
    assert!(matches!(
        chunks[0].source_location,
        SourceLocation::Image { .. }
    ));
}
