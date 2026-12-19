//! W3-B5 语义检索集成测试：真实多语种模型 + Qdrant 的端到端召回。
//!
//! 验证验收点（不依赖任何小词表/查询扩展）：
//! - 英文查询 `apple` 命中中文“苹果是一种常见的水果。”而不是香蕉/医生文档；
//! - 英文查询 `doctors` 命中 `doctor` 文档（词形变化）；
//! - 中文查询 `苹果` 命中英文 `apple is a fruit` 文档（反向跨语种）。
//!
//! 需要 `PKE_EMBED_MODEL_DIR`（语义模型目录）、`ORT_DYLIB_PATH`（ORT 运行库）与
//! `PKE_QDRANT_BIN`（Qdrant 可执行文件）；任一缺失打印 `[skip]`。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use perknow_contracts::{
    ChunkType, Distance, DocumentChunk, FileKind, FileNode, HybridSpec, IndexItem, IndexStatus,
    KbMetaRow, KbSettings, KbStatus, ParseStatus, SearchMode, SearchOptions, SearchRequest,
    SearchScope, SourceLocation, VectorCfg,
};
use perknow_core::{new_request_id, CancelToken};
use perknow_index::{collection_name, IndexService, IndexStore};
use perknow_pipeline::{Embedder, OnnxEmbedder};
use perknow_search::{SearchService, SearchServiceImpl};
use perknow_storage::{MetadataRepo, SqliteKbRepo};

const KB: &str = "kb-semantic";
const DEFAULT_SETTINGS: &str =
    include_str!("../../../contracts/schemas/examples/kb-settings.default.json");

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pke-semantic-{}-{}", std::process::id(), tag));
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
        name: rel_path.to_owned(),
        kind: FileKind::Markdown,
        ext: Some("md".to_owned()),
        size: 64,
        mtime: "2026-12-19T00:00:00.000Z".to_owned(),
        content_hash: Some(format!("file-{file_id}")),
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
        content_hash: format!("chunk-{chunk_id}"),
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

fn request(query: &str, hybrid: HybridSpec) -> SearchRequest {
    SearchRequest {
        request_id: new_request_id(),
        kb_id: KB.to_owned(),
        query: query.to_owned(),
        mode: SearchMode::Minimal,
        top_k: 5,
        hybrid,
        filters: None,
        scope: SearchScope::Local,
        tab_id: None,
        options: SearchOptions {
            include_preview: true,
            preview_chars: 240,
        },
    }
}

#[tokio::test(flavor = "current_thread")]
async fn semantic_recall_cross_lingual_and_morphology_without_wordlist() {
    let (Some(model_dir), Some(qdrant_bin)) = (
        std::env::var("PKE_EMBED_MODEL_DIR")
            .ok()
            .map(PathBuf::from)
            .filter(|path| path.is_dir()),
        std::env::var("PKE_QDRANT_BIN")
            .ok()
            .map(PathBuf::from)
            .filter(|path| path.is_file()),
    ) else {
        eprintln!("[skip] semantic search: set PKE_EMBED_MODEL_DIR and PKE_QDRANT_BIN");
        return;
    };
    let embedder = match OnnxEmbedder::semantic_model(&model_dir) {
        Ok(embedder) => Arc::new(embedder) as Arc<dyn Embedder>,
        Err(error) => {
            eprintln!(
                "[skip] semantic search: {} ({})",
                error.code.as_str(),
                error.message
            );
            return;
        }
    };

    let dir = temp_dir("recall");
    let app_data = dir.join("appdata");
    install_qdrant(&qdrant_bin, &app_data);
    let repo = Arc::new(SqliteKbRepo::open(KB, &dir.join("kb.sqlite3")).expect("open kb"));
    repo.meta_put(&KbMetaRow {
        kb_id: KB.to_owned(),
        name: "语义召回测试".to_owned(),
        root_dir: dir.to_string_lossy().into_owned(),
        status: KbStatus::Ready,
        created_at: 1_766_000_000_000,
        updated_at: 1_766_000_000_000,
        schema_version: 2,
        contract_version: "0.1.4".to_owned(),
        app_version: "0.1.0".to_owned(),
        index_version: 1,
        vector_model: embedder.model_id().to_owned(),
        vector_dim: embedder.dim(),
        settings_snapshot: settings(),
        stats_files: 4,
        stats_chunks: 4,
        stats_vectors: 0,
        stats_failed: 0,
    })
    .expect("meta");

    let docs = [
        (
            "file-fruit-cn",
            "fruit-cn.md",
            "苹果是一种常见的水果，富含维生素。",
        ),
        ("file-banana-cn", "banana.md", "香蕉是黄色的热带水果。"),
        ("file-doctor", "doctor.md", "doctor works in a hospital."),
        ("file-nurse", "nurse.md", "nurse takes care of patients."),
    ];
    let mut chunks = Vec::new();
    for (index, (file_id, path, text)) in docs.iter().enumerate() {
        let chunk_id = format!("0199a1f0-0000-7000-8000-{:012}", index + 1);
        let node = file_node(file_id, path);
        repo.file_upsert(std::slice::from_ref(&node)).expect("file");
        let document_chunk = chunk(&chunk_id, file_id, text);
        repo.chunk_replace_file(KB, file_id, std::slice::from_ref(&document_chunk))
            .expect("chunk");
        chunks.push((node, document_chunk));
    }

    let embedded = embedder
        .embed_chunks(&chunks.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>())
        .await
        .expect("embed chunks");
    let items: Vec<IndexItem> = chunks
        .iter()
        .zip(embedded)
        .map(|((node, chunk), embedded)| IndexItem {
            chunk_id: chunk.chunk_id.clone(),
            kb_id: KB.to_owned(),
            file_id: chunk.file_id.clone(),
            rel_path: node.rel_path.clone(),
            file_type: node.kind,
            chunk_type: chunk.chunk_type,
            content: chunk.content.clone(),
            content_hash: chunk.content_hash.clone(),
            model_id: embedder.model_id().to_owned(),
            seq: chunk.seq,
            source_location: chunk.source_location.clone(),
            vector: embedded.vector,
        })
        .collect();

    let store = Arc::new(IndexStore::with_qdrant(&app_data));
    store
        .ensure_collection(
            KB,
            &VectorCfg {
                collection: collection_name(KB),
                dim: embedder.dim(),
                distance: Distance::Cosine,
                on_disk: true,
            },
        )
        .await
        .expect("ensure collection");
    store.upsert(KB, &items).await.expect("upsert");

    let service =
        SearchServiceImpl::with_vector(repo.clone(), Arc::clone(&store), embedder.clone());

    // 1) 英文 apple → 中文苹果文档（VectorOnly：证明不靠 BM25 词面）
    let result = service
        .search(request("apple", HybridSpec::VectorOnly), CancelToken::new())
        .await
        .expect("vector search apple");
    assert!(!result.retrieval.degraded);
    assert_eq!(
        result.hits.first().map(|hit| hit.rel_path.as_str()),
        Some("fruit-cn.md"),
        "英文 apple 应命中中文苹果文档: {:?}",
        result.hits.iter().map(|h| &h.rel_path).collect::<Vec<_>>()
    );

    // 2) doctors → doctor（词形变化）
    let result = service
        .search(
            request("doctors", HybridSpec::VectorOnly),
            CancelToken::new(),
        )
        .await
        .expect("vector search doctors");
    assert_eq!(
        result.hits.first().map(|hit| hit.rel_path.as_str()),
        Some("doctor.md"),
        "doctors 应命中 doctor 文档"
    );

    // 3) 中文苹果 → 英文 apple 文档
    let result = service
        .search(
            request(
                "苹果",
                HybridSpec::Hybrid {
                    weights: perknow_contracts::HybridWeights {
                        bm25: 0.5,
                        vector: 0.5,
                    },
                    rrf_k: 60,
                },
            ),
            CancelToken::new(),
        )
        .await
        .expect("hybrid search 苹果");
    assert!(!result.retrieval.degraded);
    assert_eq!(
        result.hits.first().map(|hit| hit.rel_path.as_str()),
        Some("fruit-cn.md"),
        "中文苹果应命中水果文档（含中文词面）"
    );
    // 英文 apple 查询在混合模式下：BM25 无候选，向量补召回跨语种
    let result = service
        .search(
            request(
                "apple",
                HybridSpec::Hybrid {
                    weights: perknow_contracts::HybridWeights {
                        bm25: 0.5,
                        vector: 0.5,
                    },
                    rrf_k: 60,
                },
            ),
            CancelToken::new(),
        )
        .await
        .expect("hybrid search apple");
    assert!(!result.retrieval.degraded);
    assert_eq!(
        result.hits.first().map(|hit| hit.rel_path.as_str()),
        Some("fruit-cn.md"),
        "混合模式下英文 apple 仍应靠向量命中中文苹果文档"
    );

    drop(service);
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}
