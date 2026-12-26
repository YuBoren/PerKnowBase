//! W5-B1：查询嵌入动态合批与缓存正确性（真实模型；缺环境变量时 `[skip]`）。
//!
//! - 并发查询走自动合批（1ms 窗口合并成一次 ONNX 推理），结果须与顺序逐条推理一致；
//! - 同一实例内重复查询命中缓存（第二次结果与第一次逐位一致）；
//! - 支持图片塔时同样验证 `embed_image_query` 的合批结果。

use std::path::PathBuf;
use std::sync::Arc;

use perknow_pipeline::{Embedder, OnnxEmbedder, SEMANTIC_MODEL_FILE};

fn model_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var("PKE_EMBED_MODEL_DIR").ok()?);
    let ort = std::env::var("ORT_DYLIB_PATH").ok()?;
    (dir.join(SEMANTIC_MODEL_FILE).is_file() && PathBuf::from(ort).is_file()).then_some(dir)
}

fn image_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var("PKE_IMAGE_MODEL_DIR").ok()?);
    dir.join("vision_model_quantized.onnx")
        .is_file()
        .then_some(dir)
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_embed_query_matches_sequential_and_cache_is_exact() {
    let Some(dir) = model_dir() else {
        eprintln!("[skip] PKE_EMBED_MODEL_DIR / ORT_DYLIB_PATH not set");
        return;
    };
    let embedder = Arc::new(OnnxEmbedder::semantic_model(&dir).expect("semantic model"));
    let texts = [
        "硅的折射率",
        "BM25 与向量检索",
        "加权 RRF 融合权重",
        "导出索引快照",
        "多标签并发检索",
    ];

    let mut sequential = Vec::new();
    for text in &texts {
        sequential.push(embedder.embed_query(text).await.expect("sequential query"));
    }
    for vector in &sequential {
        assert_eq!(vector.len() as u32, embedder.dim());
        assert!(
            (cosine(vector, vector) - 1.0).abs() < 1e-3,
            "vectors must be L2-normalized"
        );
    }

    // 同一实例重复查询：缓存命中的向量与第一次逐位一致。
    let again = embedder.embed_query(texts[0]).await.expect("cached query");
    assert_eq!(
        again, sequential[0],
        "query cache must return the exact vector"
    );

    // 新实例（空缓存）+ 5 并发：合批推理的结果须与顺序结果同向（cosine ≈ 1）。
    let fresh = Arc::new(OnnxEmbedder::semantic_model(&dir).expect("semantic model"));
    let mut handles = Vec::new();
    for text in texts {
        let embedder = Arc::clone(&fresh);
        handles.push(tokio::spawn(async move {
            embedder.embed_query(text).await.expect("concurrent query")
        }));
    }
    for (index, handle) in handles.into_iter().enumerate() {
        let vector = handle.await.expect("join");
        assert_eq!(vector.len() as u32, fresh.dim());
        let similarity = cosine(&sequential[index], &vector);
        assert!(
            similarity > 0.99,
            "concurrent batched query #{index} drifted: cosine={similarity}"
        );
    }

    // 同一查询 5 并发（冷缓存）：同批去重只推理一次，5 个任务拿到同一向量。
    let dedupe = Arc::new(OnnxEmbedder::semantic_model(&dir).expect("semantic model dedupe"));
    let mut handles = Vec::new();
    for _ in 0..5 {
        let embedder = Arc::clone(&dedupe);
        let text = texts[0].to_owned();
        handles.push(tokio::spawn(async move {
            embedder.embed_query(&text).await.expect("dedupe query")
        }));
    }
    let mut same_vectors = Vec::new();
    for handle in handles {
        same_vectors.push(handle.await.expect("join"));
    }
    for vector in &same_vectors {
        assert_eq!(
            vector, &same_vectors[0],
            "same query batch must share one vector"
        );
        let similarity = cosine(&sequential[0], vector);
        assert!(
            similarity > 0.99,
            "dedupe vector drifted: cosine={similarity}"
        );
    }

    // 图片查询：新实例（空缓存）+ 并发合批，与顺序结果一致。
    let Some(image_model_dir) = image_dir() else {
        eprintln!("[skip] PKE_IMAGE_MODEL_DIR not set; image batch check skipped");
        return;
    };
    let image_embedder = Arc::new(
        OnnxEmbedder::semantic_model_with_vision(&dir, &image_model_dir).expect("vision model"),
    );
    let image_texts = ["折线图", "示意图", "图表数据", "身份证", "苹果"];
    let mut sequential_image = Vec::new();
    for text in image_texts {
        sequential_image.push(
            image_embedder
                .embed_image_query(text)
                .await
                .expect("sequential image query"),
        );
    }
    let repeat = image_embedder
        .embed_image_query(image_texts[0])
        .await
        .expect("cached image query");
    assert_eq!(repeat, sequential_image[0]);

    let fresh_image = Arc::new(
        OnnxEmbedder::semantic_model_with_vision(&dir, &image_model_dir).expect("vision model"),
    );
    let mut handles = Vec::new();
    for text in image_texts {
        let embedder = Arc::clone(&fresh_image);
        handles.push(tokio::spawn(async move {
            embedder.embed_image_query(text).await.expect("image query")
        }));
    }
    for (index, handle) in handles.into_iter().enumerate() {
        let vector = handle.await.expect("join");
        assert_eq!(vector.len(), 512);
        let similarity = cosine(&sequential_image[index], &vector);
        assert!(
            similarity > 0.99,
            "concurrent batched image query #{index} drifted: cosine={similarity}"
        );
    }
}
