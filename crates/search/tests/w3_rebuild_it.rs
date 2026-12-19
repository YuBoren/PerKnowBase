//! 集成测试：W3-B5 嵌入模型变更后的向量索引重建（`rebuild_vectors`）。
//!
//! 真 Qdrant 用例：设 `PKE_QDRANT_BIN`，否则打印 `[skip]`。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use perknow_contracts::{
    ChunkType, Distance, DocumentChunk, FileKind, FileNode, IndexItem, IndexStatus, KbMetaRow,
    KbSettings, KbStatus, ParseStatus, SourceLocation, VectorCfg, VectorQuery,
};
use perknow_index::{collection_name, IndexService, IndexStore};
use perknow_pipeline::{Embedder, HashingEmbedder};
use perknow_search::rebuild_vectors;
use perknow_storage::{MetadataRepo, SqliteKbRepo};

const KB: &str = "kb-rebuild";
const DEFAULT_SETTINGS: &str =
    include_str!("../../../contracts/schemas/examples/kb-settings.default.json");

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pke-rebuild-{}-{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dirs");
    dir
}

fn install_qdrant(bin: &Path, app_data: &Path) {
    let name = if cfg!(windows) {
        "qdrant.exe"
    } else {
        "qdrant"
    };
    std::fs::create_dir_all(app_data.join("qdrant").join("bin")).expect("dirs");
    std::fs::copy(bin, app_data.join("qdrant").join("bin").join(name)).expect("copy qdrant");
}

fn settings() -> KbSettings {
    serde_json::from_str(DEFAULT_SETTINGS).expect("settings")
}

fn file_node(file_id: &str, rel_path: &str) -> FileNode {
    FileNode {
        file_id: file_id.to_owned(),
        kb_id: KB.to_owned(),
        parent_id: None,
        is_dir: false,
        rel_path: rel_path.to_owned(),
        name: rel_path.rsplit('/').next().unwrap_or(rel_path).to_owned(),
        kind: FileKind::Markdown,
        ext: Some("md".to_owned()),
        size: 64,
        mtime: "2026-12-19T00:00:00.000Z".to_owned(),
        content_hash: Some("file-hash".to_owned()),
        parse_status: ParseStatus::Parsed,
        index_status: IndexStatus::Indexed,
        error: None,
        metadata: None,
        created_at: "2026-12-19T00:00:00.000Z".to_owned(),
        updated_at: "2026-12-19T00:00:00.000Z".to_owned(),
    }
}

fn chunk(chunk_id: &str, file_id: &str, content: &str) -> DocumentChunk {
    DocumentChunk {
        chunk_id: chunk_id.to_owned(),
        kb_id: KB.to_owned(),
        file_id: file_id.to_owned(),
        seq: 0,
        content: content.to_owned(),
        content_hash: format!("hash-{chunk_id}"),
        source_location: SourceLocation::Text {
            line_start: 1,
            line_end: 1,
            col_start: 0,
            col_end: 0,
        },
        chunk_type: ChunkType::Text,
        parent_id: None,
        token_count: Some(8),
        metadata: None,
    }
}

#[tokio::test(flavor = "current_thread")]
async fn rebuild_after_model_change_reembeds_chunks_and_updates_meta() {
    let Some(bin) = std::env::var("PKE_QDRANT_BIN")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    else {
        eprintln!("[skip] PKE_QDRANT_BIN not set");
        return;
    };
    let dir = temp_dir("model-change");
    let app_data = dir.join("appdata");
    install_qdrant(&bin, &app_data);

    let repo = Arc::new(SqliteKbRepo::open(KB, &dir.join("kb.sqlite3")).expect("open kb"));
    repo.meta_put(&KbMetaRow {
        kb_id: KB.to_owned(),
        name: "重建测试库".to_owned(),
        root_dir: dir.to_string_lossy().into_owned(),
        status: KbStatus::Ready,
        created_at: 1_766_000_000_000,
        updated_at: 1_766_000_000_000,
        schema_version: 2,
        contract_version: "0.1.4".to_owned(),
        app_version: "0.1.0".to_owned(),
        index_version: 7,
        // 模拟旧库：W2 占位模型 / 旧维度（512）的索引。
        vector_model: "old-hash-placeholder".to_owned(),
        vector_dim: 512,
        settings_snapshot: settings(),
        stats_files: 2,
        stats_chunks: 2,
        stats_vectors: 0,
        stats_failed: 0,
    })
    .expect("meta");
    repo.file_upsert(&[
        file_node("file-1", "optics/silicon.md"),
        file_node("file-2", "notes/weekly.md"),
    ])
    .expect("files");
    let chunks = [
        chunk(
            "0199a1f0-0000-7000-8000-000000000001",
            "file-1",
            "硅的折射率约为 3.5。",
        ),
        chunk(
            "0199a1f0-0000-7000-8000-000000000002",
            "file-2",
            "本周笔记：BM25 与向量检索的取舍。",
        ),
    ];
    repo.chunk_replace_file(KB, "file-1", &chunks[0..1])
        .expect("chunks1");
    repo.chunk_replace_file(KB, "file-2", &chunks[1..2])
        .expect("chunks2");

    let store = Arc::new(IndexStore::with_qdrant(&app_data));
    // 旧 collection：维度 512，写入一条旧点（与新模型不兼容）。
    store
        .ensure_collection(
            KB,
            &VectorCfg {
                collection: collection_name(KB),
                dim: 512,
                distance: Distance::Cosine,
                on_disk: true,
            },
        )
        .await
        .expect("old collection");
    let old_item = IndexItem {
        chunk_id: chunks[0].chunk_id.clone(),
        kb_id: KB.to_owned(),
        file_id: "file-1".to_owned(),
        rel_path: "optics/silicon.md".to_owned(),
        file_type: FileKind::Markdown,
        chunk_type: ChunkType::Text,
        content: chunks[0].content.clone(),
        content_hash: chunks[0].content_hash.clone(),
        model_id: "old-hash-placeholder".to_owned(),
        seq: 0,
        source_location: chunks[0].source_location.clone(),
        vector: vec![0.1f32; 512],
    };
    store.upsert(KB, &[old_item]).await.expect("old upsert");

    // 新模型（此处用确定性 Hashing 768 代替真实语义模型——重建逻辑与模型实现无关）。
    let embedder: Arc<dyn Embedder> = Arc::new(HashingEmbedder::default_768().expect("embedder"));
    assert_eq!(embedder.dim(), 768);
    let rebuilt = rebuild_vectors(repo.as_ref(), store.as_ref(), embedder.as_ref(), KB)
        .await
        .expect("rebuild");
    assert_eq!(rebuilt, 2, "both chunks must be re-embedded");

    // 元数据对齐新模型 + 维度，index_version 递增
    let meta = repo.kb_meta_get(KB).expect("meta").expect("meta row");
    assert_eq!(meta.vector_model, embedder.model_id());
    assert_eq!(meta.vector_dim, 768);
    assert_eq!(meta.index_version, 8);

    // 新 collection 可检索且命中正确块
    let query = embedder.embed_query("折射率").await.expect("query");
    let hits = store
        .search_vector(
            KB,
            &VectorQuery {
                vector: query,
                top_k: 5,
                filters: None,
            },
        )
        .await
        .expect("search rebuilt collection");
    assert!(!hits.is_empty());
    assert_eq!(hits[0].chunk_id, chunks[0].chunk_id);

    // 重复重建幂等（再次重建不报错、仍然 2 块）
    let rebuilt_again = rebuild_vectors(repo.as_ref(), store.as_ref(), embedder.as_ref(), KB)
        .await
        .expect("rebuild again");
    assert_eq!(rebuilt_again, 2);
    let meta = repo.kb_meta_get(KB).expect("meta").expect("meta row");
    assert_eq!(meta.index_version, 9);

    // 不带向量通道的 IndexStore 必须显式失败（不能假装重建成功）
    let bm25_only = IndexStore::bm25_only(dir.join("tantivy-only"));
    let error = rebuild_vectors(repo.as_ref(), &bm25_only, embedder.as_ref(), KB)
        .await
        .expect_err("no vector channel");
    assert_eq!(error.code, perknow_contracts::ErrorCode::IndexUnavailable);

    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}
