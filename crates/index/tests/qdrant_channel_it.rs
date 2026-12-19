//! 集成测试（本机专用，不入库）：W2-B1 Qdrant 向量通道。
//!
//! 需要真 Qdrant 二进制：设 `PKE_QDRANT_BIN`（例 `E:/dev/qdrant/qdrant.exe`）；未设置则跳过。

use std::path::{Path, PathBuf};

use perknow_contracts::{
    ChunkType, Distance, FileKind, IndexItem, PathUpdate, SourceLocation, VectorCfg, VectorQuery,
};
use perknow_index::{IndexService, IndexStore};

/// Qdrant 要求 point id 为 uint 或 UUID；契约里 chunk_id 是 UUIDv7。
fn cid(n: u32) -> String {
    format!("0199a1f0-0000-7000-8000-{n:012}")
}

fn binary() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var("PKE_QDRANT_BIN").ok()?);
    path.is_file().then_some(path)
}

fn temp_app_data(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pke-w2-{}-{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("qdrant").join("bin")).expect("dirs");
    dir
}

fn install(binary: &Path, app_data: &Path) {
    let name = if cfg!(windows) {
        "qdrant.exe"
    } else {
        "qdrant"
    };
    std::fs::copy(binary, app_data.join("qdrant").join("bin").join(name)).expect("copy");
}

fn item(chunk_id: &str, rel_path: &str, seq: u32, vector: Vec<f32>) -> IndexItem {
    IndexItem {
        chunk_id: chunk_id.to_owned(),
        kb_id: "kb-w2".to_owned(),
        file_id: "file-1".to_owned(),
        rel_path: rel_path.to_owned(),
        file_type: FileKind::Markdown,
        chunk_type: ChunkType::Text,
        content: "some content".to_owned(),
        content_hash: format!("h-{seq}"),
        model_id: "test-model".to_owned(),
        seq,
        source_location: SourceLocation::Text {
            line_start: 1,
            line_end: 2,
            col_start: 0,
            col_end: 0,
        },
        vector,
    }
}

#[tokio::test(flavor = "current_thread")]
async fn qdrant_channel_roundtrip() {
    let Some(bin) = binary() else {
        eprintln!("[skip] PKE_QDRANT_BIN not set");
        return;
    };
    let app_data = temp_app_data("channel");
    install(&bin, &app_data);

    let store = IndexStore::with_qdrant(&app_data);
    let cfg = VectorCfg {
        collection: perknow_index::collection_name("kb-w2"),
        dim: 4,
        distance: Distance::Cosine,
        on_disk: true,
    };
    store
        .ensure_collection("kb-w2", &cfg)
        .await
        .expect("ensure");
    // 幂等
    store
        .ensure_collection("kb-w2", &cfg)
        .await
        .expect("ensure again");

    // 维度不一致 → INDEX_VERSION_MISMATCH
    let mut bad = cfg.clone();
    bad.dim = 8;
    let error = store
        .ensure_collection("kb-w2", &bad)
        .await
        .expect_err("dim mismatch");
    assert_eq!(
        error.code,
        perknow_contracts::ErrorCode::IndexVersionMismatch
    );

    // 写入（双写：Qdrant + Tantivy）
    store
        .upsert(
            "kb-w2",
            &[
                item(&cid(1), "a.md", 0, vec![1.0, 0.0, 0.0, 0.0]),
                item(&cid(2), "b.md", 1, vec![0.0, 1.0, 0.0, 0.0]),
            ],
        )
        .await
        .expect("upsert");

    // 向量检索：查 [1,0,0,0] 应命中 c1 为首
    let hits = store
        .search_vector(
            "kb-w2",
            &VectorQuery {
                vector: vec![1.0, 0.0, 0.0, 0.0],
                top_k: 5,
                filters: None,
            },
        )
        .await
        .expect("search");
    assert!(!hits.is_empty());
    assert_eq!(hits[0].chunk_id, cid(1));
    assert_eq!(hits[0].retriever, perknow_contracts::Retriever::Vector);
    let rich = perknow_index::VectorSearcher::search_vector_hits(
        &store,
        "kb-w2",
        &VectorQuery {
            vector: vec![0.0, 1.0, 0.0, 0.0],
            top_k: 1,
            filters: None,
        },
    )
    .expect("rich");
    assert_eq!(rich[0].chunk_id, cid(2));
    assert_eq!(rich[0].rel_path, "b.md");

    // 移动：只改 payload rel_path
    store
        .update_path(
            "kb-w2",
            &[PathUpdate {
                chunk_id: cid(2),
                rel_path: "moved/b.md".to_owned(),
                content: "some content".to_owned(),
            }],
        )
        .await
        .expect("update_path");
    let rich = perknow_index::VectorSearcher::search_vector_hits(
        &store,
        "kb-w2",
        &VectorQuery {
            vector: vec![0.0, 1.0, 0.0, 0.0],
            top_k: 1,
            filters: None,
        },
    )
    .expect("rich after move");
    assert_eq!(rich[0].rel_path, "moved/b.md");

    // 删除
    store.delete("kb-w2", &[cid(1)]).await.expect("delete");
    let hits = store
        .search_vector(
            "kb-w2",
            &VectorQuery {
                vector: vec![1.0, 0.0, 0.0, 0.0],
                top_k: 5,
                filters: None,
            },
        )
        .await
        .expect("search after delete");
    assert!(hits.iter().all(|hit| hit.chunk_id != cid(1)));

    // 混批（一半有向量一半没有）→ 明确拒绝，不半写
    let error = store
        .upsert(
            "kb-w2",
            &[
                item(&cid(3), "c.md", 2, vec![1.0, 0.0, 0.0, 0.0]),
                item(&cid(4), "d.md", 3, Vec::new()),
            ],
        )
        .await
        .expect_err("mixed batch must be rejected");
    assert_eq!(error.code, perknow_contracts::ErrorCode::IndexUnavailable);

    // 全空向量 → BM25-only（不触碰 Qdrant）
    store
        .upsert("kb-w2", &[item(&cid(5), "e.md", 4, Vec::new())])
        .await
        .expect("bm25-only upsert");
    let hits = IndexService::search_bm25(
        &store,
        "kb-w2",
        &perknow_contracts::Bm25Query {
            query: "content".to_owned(),
            top_k: 5,
            filters: None,
        },
    )
    .await
    .expect("bm25");
    assert!(hits.iter().any(|h| h.chunk_id == cid(5)));

    let health = store.health().await.expect("health");
    assert!(health.qdrant_ok && health.tantivy_ok);
    assert!(health
        .collections
        .iter()
        .any(|c| c == &perknow_index::collection_name("kb-w2")));

    drop(store);
    let _ = std::fs::remove_dir_all(&app_data);
}

#[tokio::test(flavor = "current_thread")]
async fn bm25_only_build_reports_vector_unavailable() {
    let dir = std::env::temp_dir().join(format!("pke-w2-bm25-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = IndexStore::bm25_only(dir.join("tantivy"));
    let error = store
        .search_vector(
            "kb-x",
            &VectorQuery {
                vector: vec![1.0],
                top_k: 1,
                filters: None,
            },
        )
        .await
        .expect_err("no vector channel");
    assert_eq!(error.code, perknow_contracts::ErrorCode::IndexUnavailable);
    let _ = std::fs::remove_dir_all(&dir);
}
