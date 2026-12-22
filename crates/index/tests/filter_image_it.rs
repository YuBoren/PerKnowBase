//! W4-B2 索引层测试：过滤条件下推（Tantivy/Qdrant）与图片命名向量（`image`，512 维）。
//!
//! Qdrant 用例需要 `PKE_QDRANT_BIN`，未设置打印 `[skip]` 跳过。

use std::path::{Path, PathBuf};

use perknow_contracts::{
    Bm25Query, ChunkType, Distance, FileKind, IndexItem, SearchFilters, SourceLocation, VectorCfg,
    VectorQuery,
};
use perknow_index::{Bm25Searcher, IndexService, IndexStore, VectorSearcher};

fn cid(n: u32) -> String {
    format!("0199a1f0-0000-7000-8000-{n:012}")
}

fn item(
    chunk_id: &str,
    rel_path: &str,
    file_type: FileKind,
    chunk_type: ChunkType,
    content: &str,
    vector: Vec<f32>,
) -> IndexItem {
    IndexItem {
        chunk_id: chunk_id.to_owned(),
        kb_id: "kb-w4".to_owned(),
        file_id: "file-1".to_owned(),
        rel_path: rel_path.to_owned(),
        file_type,
        chunk_type,
        content: content.to_owned(),
        content_hash: format!("h-{chunk_id}"),
        model_id: "test-model".to_owned(),
        seq: 0,
        source_location: if chunk_type == ChunkType::Image {
            SourceLocation::Image {
                file: rel_path.to_owned(),
            }
        } else {
            SourceLocation::Text {
                line_start: 1,
                line_end: 1,
                col_start: 0,
                col_end: 0,
            }
        },
        vector,
    }
}

fn image_vector() -> Vec<f32> {
    let mut vector = vec![0.0f32; 512];
    vector[0] = 1.0;
    vector
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pke-w4-index-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn qdrant_binary() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var("PKE_QDRANT_BIN").ok()?);
    path.is_file().then_some(path)
}

fn install_qdrant(binary: &Path, app_data: &Path) {
    let name = if cfg!(windows) {
        "qdrant.exe"
    } else {
        "qdrant"
    };
    std::fs::create_dir_all(app_data.join("qdrant").join("bin")).expect("qdrant bin");
    std::fs::copy(binary, app_data.join("qdrant").join("bin").join(name)).expect("copy qdrant");
}

#[tokio::test(flavor = "current_thread")]
async fn tantivy_filter_pushdown_by_file_type_and_rel_path_prefix() {
    let root = temp_dir("tantivy-filter");
    let store = IndexStore::bm25_only(root.join("tantivy"));
    store
        .ensure_collection(
            "kb-w4",
            &VectorCfg {
                collection: perknow_index::collection_name("kb-w4"),
                dim: 4,
                distance: Distance::Cosine,
                on_disk: true,
            },
        )
        .await
        .expect("ensure");
    store
        .upsert(
            "kb-w4",
            &[
                item(
                    &cid(1),
                    "notes/silicon.md",
                    FileKind::Markdown,
                    ChunkType::Text,
                    "silicon refractive index is 3.5",
                    Vec::new(),
                ),
                item(
                    &cid(2),
                    "notes/silicon.txt",
                    FileKind::Text,
                    ChunkType::Text,
                    "silicon wafer notes",
                    Vec::new(),
                ),
                item(
                    &cid(3),
                    "docs/silicon.md",
                    FileKind::Markdown,
                    ChunkType::Text,
                    "silicon in docs",
                    Vec::new(),
                ),
            ],
        )
        .await
        .expect("upsert");

    let all =
        Bm25Searcher::search_bm25_hits_filtered(&store, "kb-w4", "silicon", 10, None).expect("all");
    assert_eq!(all.len(), 3);

    let markdown = Bm25Searcher::search_bm25_hits_filtered(
        &store,
        "kb-w4",
        "silicon",
        10,
        Some(&SearchFilters {
            file_types: vec![FileKind::Markdown],
            ..SearchFilters::default()
        }),
    )
    .expect("file_types");
    assert_eq!(markdown.len(), 2);
    assert!(markdown
        .iter()
        .all(|hit| hit.file_type == FileKind::Markdown));

    let prefix = Bm25Searcher::search_bm25_hits_filtered(
        &store,
        "kb-w4",
        "silicon",
        10,
        Some(&SearchFilters {
            rel_path_prefix: Some("notes/".to_owned()),
            ..SearchFilters::default()
        }),
    )
    .expect("prefix");
    assert_eq!(prefix.len(), 2);
    assert!(prefix.iter().all(|hit| hit.rel_path.starts_with("notes/")));

    let both = Bm25Searcher::search_bm25_hits_filtered(
        &store,
        "kb-w4",
        "silicon",
        10,
        Some(&SearchFilters {
            file_types: vec![FileKind::Markdown],
            rel_path_prefix: Some("docs/".to_owned()),
            ..SearchFilters::default()
        }),
    )
    .expect("both");
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].chunk_id, cid(3));

    // IndexService::search_bm25 也走同一过滤路径。
    let scored = IndexService::search_bm25(
        &store,
        "kb-w4",
        &Bm25Query {
            query: "silicon".to_owned(),
            top_k: 10,
            filters: Some(SearchFilters {
                file_types: vec![FileKind::Text],
                ..SearchFilters::default()
            }),
        },
    )
    .await
    .expect("scored");
    assert_eq!(scored.len(), 1);
    assert_eq!(scored[0].chunk_id, cid(2));

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "current_thread")]
async fn qdrant_image_vector_and_payload_filters() {
    let Some(binary) = qdrant_binary() else {
        eprintln!("[skip] PKE_QDRANT_BIN not set");
        return;
    };
    let root = temp_dir("qdrant-image");
    let app_data = root.join("app");
    install_qdrant(&binary, &app_data);
    let store = IndexStore::with_qdrant(&app_data);
    let cfg = VectorCfg {
        collection: perknow_index::collection_name("kb-w4"),
        dim: 4,
        distance: Distance::Cosine,
        on_disk: true,
    };
    store
        .ensure_collection("kb-w4", &cfg)
        .await
        .expect("ensure");
    store
        .upsert(
            "kb-w4",
            &[
                item(
                    &cid(1),
                    "notes/silicon.md",
                    FileKind::Markdown,
                    ChunkType::Text,
                    "silicon refractive index",
                    vec![1.0, 0.0, 0.0, 0.0],
                ),
                item(
                    &cid(2),
                    "pics/diagram.png",
                    FileKind::Image,
                    ChunkType::Image,
                    "pics/diagram.png",
                    image_vector(),
                ),
            ],
        )
        .await
        .expect("upsert text + image");

    // 文本向量只命中文本点；图片向量只命中图片点。
    let text_hits = VectorSearcher::search_vector_hits(
        &store,
        "kb-w4",
        &VectorQuery {
            vector: vec![1.0, 0.0, 0.0, 0.0],
            top_k: 5,
            filters: None,
        },
    )
    .expect("text search");
    assert_eq!(text_hits.len(), 1);
    assert_eq!(text_hits[0].chunk_id, cid(1));

    let image_hits = VectorSearcher::search_image_vector_hits(
        &store,
        "kb-w4",
        &VectorQuery {
            vector: image_vector(),
            top_k: 5,
            filters: None,
        },
    )
    .expect("image search");
    assert_eq!(image_hits.len(), 1);
    assert_eq!(image_hits[0].chunk_id, cid(2));

    // chunk_types 下推：图片检索只接受 image，文本/其它类型应无命中。
    let filtered_image = VectorSearcher::search_image_vector_hits(
        &store,
        "kb-w4",
        &VectorQuery {
            vector: image_vector(),
            top_k: 5,
            filters: Some(SearchFilters {
                chunk_types: vec![ChunkType::Image],
                file_types: vec![FileKind::Image],
                ..SearchFilters::default()
            }),
        },
    )
    .expect("filtered image");
    assert_eq!(filtered_image.len(), 1);
    let excluded = VectorSearcher::search_image_vector_hits(
        &store,
        "kb-w4",
        &VectorQuery {
            vector: image_vector(),
            top_k: 5,
            filters: Some(SearchFilters {
                chunk_types: vec![ChunkType::Text],
                ..SearchFilters::default()
            }),
        },
    )
    .expect("excluded image");
    assert!(excluded.is_empty());

    // file_types 下推：文本向量过滤 Markdown 命中，过滤 Image 不命中。
    let text_filtered = VectorSearcher::search_vector_hits(
        &store,
        "kb-w4",
        &VectorQuery {
            vector: vec![1.0, 0.0, 0.0, 0.0],
            top_k: 5,
            filters: Some(SearchFilters {
                file_types: vec![FileKind::Markdown],
                ..SearchFilters::default()
            }),
        },
    )
    .expect("text filtered");
    assert_eq!(text_filtered.len(), 1);
    let text_excluded = VectorSearcher::search_vector_hits(
        &store,
        "kb-w4",
        &VectorQuery {
            vector: vec![1.0, 0.0, 0.0, 0.0],
            top_k: 5,
            filters: Some(SearchFilters {
                file_types: vec![FileKind::Image],
                ..SearchFilters::default()
            }),
        },
    )
    .expect("text excluded");
    assert!(text_excluded.is_empty());

    drop(store);
    let _ = std::fs::remove_dir_all(&root);
}
