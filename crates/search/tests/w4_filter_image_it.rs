//! W4-B2 检索集成测试：
//! - `SearchFilters` 全链路（file_types / rel_path_prefix / chunk_types / mtime_after，含候选过采样）；
//! - 真实多语种 CLIP 图片向量 + Qdrant 的以文搜图（需要模型与 Qdrant，缺一 `[skip]`）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use perknow_contracts::{
    ChunkType, Distance, DocumentChunk, FileKind, FileNode, HybridSpec, ImageRef, IndexItem,
    IndexStatus, KbMetaRow, KbSettings, KbStatus, ParseStatus, SearchFilters, SearchMode,
    SearchOptions, SearchRequest, SearchScope, SourceLocation, VectorCfg,
};
use perknow_core::CancelToken;
use perknow_index::{IndexService, IndexStore};
use perknow_pipeline::{Embedder, OnnxEmbedder};
use perknow_search::{SearchService, SearchServiceImpl};
use perknow_storage::{MetadataRepo, SqliteKbRepo};

const KB: &str = "kb-w4";

fn cid(n: u32) -> String {
    format!("0199a1f0-0000-7000-8000-{n:012}")
}

const DEFAULT_SETTINGS: &str =
    include_str!("../../../contracts/schemas/examples/kb-settings.default.json");

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pke-search-w4-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dirs");
    dir
}

fn settings() -> KbSettings {
    serde_json::from_str(DEFAULT_SETTINGS).expect("settings")
}

#[allow(clippy::too_many_arguments)]
fn file_node(kb_id: &str, file_id: &str, rel_path: &str, kind: FileKind, mtime: &str) -> FileNode {
    let ext = rel_path.rsplit('.').next().map(str::to_owned);
    FileNode {
        file_id: file_id.to_owned(),
        kb_id: kb_id.to_owned(),
        parent_id: None,
        is_dir: false,
        rel_path: rel_path.to_owned(),
        name: rel_path.rsplit('/').next().unwrap_or(rel_path).to_owned(),
        kind,
        ext,
        size: 128,
        mtime: mtime.to_owned(),
        content_hash: Some(format!("file-hash-{file_id}")),
        parse_status: ParseStatus::Parsed,
        index_status: IndexStatus::Indexed,
        error: None,
        metadata: None,
        created_at: "2026-12-01T00:00:00.000Z".to_owned(),
        updated_at: mtime.to_owned(),
    }
}

#[allow(clippy::too_many_arguments)]
fn chunk(
    kb_id: &str,
    chunk_id: &str,
    file_id: &str,
    seq: u32,
    content: &str,
    chunk_type: ChunkType,
    location: SourceLocation,
) -> DocumentChunk {
    DocumentChunk {
        chunk_id: chunk_id.to_owned(),
        kb_id: kb_id.to_owned(),
        file_id: file_id.to_owned(),
        seq,
        content: content.to_owned(),
        content_hash: format!("chunk-hash-{chunk_id}"),
        source_location: location,
        chunk_type,
        parent_id: None,
        token_count: Some(10),
        metadata: None,
    }
}

fn request(
    kb_id: &str,
    query: &str,
    hybrid: HybridSpec,
    filters: Option<SearchFilters>,
) -> SearchRequest {
    SearchRequest {
        request_id: "req-w4".to_owned(),
        kb_id: kb_id.to_owned(),
        query: query.to_owned(),
        mode: SearchMode::Minimal,
        top_k: 5,
        hybrid,
        filters,
        scope: SearchScope::default(),
        tab_id: None,
        options: SearchOptions {
            include_preview: true,
            preview_chars: 240,
        },
    }
}

fn seed_repo(
    dir: &Path,
    kb_id: &str,
    files: &[FileNode],
    chunks: &[DocumentChunk],
    vector_model: &str,
    vector_dim: u32,
) -> Arc<SqliteKbRepo> {
    let repo = SqliteKbRepo::open(kb_id, &dir.join("kb.sqlite3")).expect("open kb");
    repo.meta_put(&KbMetaRow {
        kb_id: kb_id.to_owned(),
        name: "W4 测试库".to_owned(),
        root_dir: dir.to_string_lossy().into_owned(),
        status: KbStatus::Ready,
        created_at: 1_766_000_000_000,
        updated_at: 1_766_000_000_000,
        schema_version: 2,
        contract_version: "0.1.5".to_owned(),
        app_version: "0.1.0".to_owned(),
        index_version: 1,
        vector_model: vector_model.to_owned(),
        vector_dim,
        settings_snapshot: settings(),
        stats_files: files.len() as u64,
        stats_chunks: chunks.len() as u64,
        stats_vectors: chunks.len() as u64,
        stats_failed: 0,
    })
    .expect("meta");
    repo.file_upsert(files).expect("files");
    for file in files {
        let file_chunks: Vec<DocumentChunk> = chunks
            .iter()
            .filter(|chunk| chunk.file_id == file.file_id)
            .cloned()
            .collect();
        if !file_chunks.is_empty() {
            repo.chunk_replace_file(kb_id, &file.file_id, &file_chunks)
                .expect("chunks");
        }
    }
    Arc::new(repo)
}

#[tokio::test(flavor = "current_thread")]
async fn search_filters_full_chain_bm25_only() {
    let dir = temp_dir("filters");
    let file_many = "file-many";
    let file_table = "file-table";
    let file_new = "file-new";
    let files = vec![
        file_node(
            KB,
            file_many,
            "optics/many.md",
            FileKind::Markdown,
            "2026-12-19T00:00:00.000Z",
        ),
        file_node(
            KB,
            file_table,
            "notes/table.md",
            FileKind::Markdown,
            "2026-12-01T00:00:00.000Z",
        ),
        file_node(
            KB,
            file_new,
            "docs/new.txt",
            FileKind::Text,
            "2026-12-20T00:00:00.000Z",
        ),
    ];

    // 60 条高词频文本块压满 BM25 前 50；验证 chunk_types / mtime_after 靠候选过采样也能召回。
    let mut chunks = Vec::new();
    for index in 0..60u32 {
        chunks.push(chunk(
            KB,
            &cid(100 + index),
            file_many,
            index,
            "silicon silicon silicon silicon silicon silicon silicon",
            ChunkType::Text,
            SourceLocation::Text {
                line_start: index + 1,
                line_end: index + 1,
                col_start: 0,
                col_end: 0,
            },
        ));
    }
    chunks.push(chunk(
        KB,
        &cid(2),
        file_table,
        0,
        "silicon table",
        ChunkType::Table,
        SourceLocation::Table {
            sheet: "Sheet1".to_owned(),
            row: Some(0),
            col: Some(0),
        },
    ));
    chunks.push(chunk(
        KB,
        &cid(3),
        file_new,
        0,
        "silicon newest",
        ChunkType::Text,
        SourceLocation::Text {
            line_start: 1,
            line_end: 1,
            col_start: 0,
            col_end: 0,
        },
    ));

    let repo = seed_repo(&dir, KB, &files, &chunks, "hash-ngram-768-v1", 768);
    let store = Arc::new(IndexStore::bm25_only(dir.join("tantivy")));
    store
        .ensure_collection(
            KB,
            &VectorCfg {
                collection: perknow_index::collection_name(KB),
                dim: 768,
                distance: Distance::Cosine,
                on_disk: true,
            },
        )
        .await
        .expect("ensure");
    let items: Vec<IndexItem> = chunks
        .iter()
        .map(|chunk| IndexItem {
            chunk_id: chunk.chunk_id.clone(),
            kb_id: KB.to_owned(),
            file_id: chunk.file_id.clone(),
            rel_path: files
                .iter()
                .find(|file| file.file_id == chunk.file_id)
                .map(|file| file.rel_path.clone())
                .expect("file"),
            file_type: files
                .iter()
                .find(|file| file.file_id == chunk.file_id)
                .map(|file| file.kind)
                .expect("file kind"),
            chunk_type: chunk.chunk_type,
            content: chunk.content.clone(),
            content_hash: chunk.content_hash.clone(),
            model_id: "hash-ngram-768-v1".to_owned(),
            seq: chunk.seq,
            source_location: chunk.source_location.clone(),
            vector: Vec::new(),
        })
        .collect();
    store.upsert(KB, &items).await.expect("upsert");

    let service = SearchServiceImpl::new(repo, store);
    let bm25 = HybridSpec::Bm25Only;

    // file_types 下推到 Tantivy：只返回 Text 文件的新文档。
    let result = service
        .search(
            request(
                KB,
                "silicon",
                bm25.clone(),
                Some(SearchFilters {
                    file_types: vec![FileKind::Text],
                    ..SearchFilters::default()
                }),
            ),
            CancelToken::new(),
        )
        .await
        .expect("file_types");
    assert_eq!(result.hits.len(), 1);
    assert_eq!(result.hits[0].chunk_id, cid(3));

    // rel_path_prefix 下推到 Tantivy：只返回 notes/ 下的块。
    let result = service
        .search(
            request(
                KB,
                "silicon",
                bm25.clone(),
                Some(SearchFilters {
                    rel_path_prefix: Some("notes/".to_owned()),
                    ..SearchFilters::default()
                }),
            ),
            CancelToken::new(),
        )
        .await
        .expect("prefix");
    assert_eq!(result.hits.len(), 1);
    assert_eq!(result.hits[0].chunk_id, cid(2));

    // chunk_types 未在索引字段中：靠候选过采样 + 元数据库过滤，仍能命中第 61 条。
    let result = service
        .search(
            request(
                KB,
                "silicon",
                bm25.clone(),
                Some(SearchFilters {
                    chunk_types: vec![ChunkType::Table],
                    ..SearchFilters::default()
                }),
            ),
            CancelToken::new(),
        )
        .await
        .expect("chunk_types");
    assert_eq!(result.hits.len(), 1);
    assert_eq!(result.hits[0].chunk_id, cid(2));
    assert_eq!(result.hits[0].chunk_type, ChunkType::Table);

    // mtime_after 由元数据库 mtime 判定（含下界）：只有 12-20 的 docs/new.txt 命中。
    let result = service
        .search(
            request(
                KB,
                "silicon",
                bm25.clone(),
                Some(SearchFilters {
                    mtime_after: Some("2026-12-19T12:00:00.000Z".to_owned()),
                    ..SearchFilters::default()
                }),
            ),
            CancelToken::new(),
        )
        .await
        .expect("mtime");
    assert_eq!(result.hits.len(), 1);
    assert_eq!(result.hits[0].chunk_id, cid(3));
    assert!(
        result.warnings.is_empty(),
        "mtime_after is implemented; no unsupported warning expected"
    );

    // 组合过滤：Markdown + Table → notes/table.md 的表格块。
    let result = service
        .search(
            request(
                KB,
                "silicon",
                bm25,
                Some(SearchFilters {
                    file_types: vec![FileKind::Markdown],
                    chunk_types: vec![ChunkType::Table],
                    ..SearchFilters::default()
                }),
            ),
            CancelToken::new(),
        )
        .await
        .expect("combined");
    assert_eq!(result.hits.len(), 1);
    assert_eq!(result.hits[0].chunk_id, cid(2));

    // 非法时间戳必须明确报 SEARCH_INVALID_REQUEST，而不是静默忽略过滤。
    let error = service
        .search(
            request(
                KB,
                "silicon",
                HybridSpec::Bm25Only,
                Some(SearchFilters {
                    mtime_after: Some("not-a-time".to_owned()),
                    ..SearchFilters::default()
                }),
            ),
            CancelToken::new(),
        )
        .await
        .expect_err("invalid mtime");
    assert_eq!(
        error.code,
        perknow_contracts::ErrorCode::SearchInvalidRequest
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "current_thread")]
async fn image_semantic_search_with_real_model_and_qdrant() {
    let Some(binary) = std::env::var("PKE_QDRANT_BIN")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    else {
        eprintln!("[skip] PKE_QDRANT_BIN not set");
        return;
    };
    let Some(text_dir) = std::env::var("PKE_EMBED_MODEL_DIR")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
    else {
        eprintln!("[skip] PKE_EMBED_MODEL_DIR not set");
        return;
    };
    let Some(image_dir) = std::env::var("PKE_IMAGE_MODEL_DIR")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
    else {
        eprintln!("[skip] PKE_IMAGE_MODEL_DIR not set");
        return;
    };
    let embedder = match OnnxEmbedder::semantic_model_with_vision(&text_dir, &image_dir) {
        Ok(embedder) => embedder,
        Err(error) => {
            eprintln!(
                "[skip] image search test: {} ({})",
                error.code.as_str(),
                error.message
            );
            return;
        }
    };

    let dir = temp_dir("image");
    let app_data = dir.join("appdata");
    let name = if cfg!(windows) {
        "qdrant.exe"
    } else {
        "qdrant"
    };
    std::fs::create_dir_all(app_data.join("qdrant").join("bin")).expect("qdrant bin");
    std::fs::copy(&binary, app_data.join("qdrant").join("bin").join(name)).expect("copy qdrant");

    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/integration/fixtures/image/diagram.png");
    let files = vec![
        file_node(
            KB,
            "file-text",
            "notes/optics.md",
            FileKind::Markdown,
            "2026-12-20T00:00:00.000Z",
        ),
        file_node(
            KB,
            "file-image",
            "pics/diagram.png",
            FileKind::Image,
            "2026-12-20T00:00:00.000Z",
        ),
    ];
    let text_chunk = chunk(
        KB,
        &cid(1),
        "file-text",
        0,
        "硅的折射率约为 3.5。",
        ChunkType::Text,
        SourceLocation::Text {
            line_start: 1,
            line_end: 1,
            col_start: 0,
            col_end: 0,
        },
    );
    let image_chunk = chunk(
        KB,
        &cid(2),
        "file-image",
        0,
        "pics/diagram.png",
        ChunkType::Image,
        SourceLocation::Image {
            file: "pics/diagram.png".to_owned(),
        },
    );
    let chunks = vec![text_chunk.clone(), image_chunk.clone()];
    let repo = seed_repo(
        &dir,
        KB,
        &files,
        &chunks,
        embedder.model_id(),
        embedder.dim(),
    );

    let text_embedded = embedder
        .embed_chunks(std::slice::from_ref(&text_chunk))
        .await
        .expect("embed text");
    let image_embedded = embedder
        .embed_image_chunks(&[ImageRef {
            kb_id: KB.to_owned(),
            file_id: "file-image".to_owned(),
            chunk_id: image_chunk.chunk_id.clone(),
            rel_path: "pics/diagram.png".to_owned(),
            abs_path: fixture.to_string_lossy().to_string(),
            content_hash: image_chunk.content_hash.clone(),
        }])
        .await
        .expect("embed image");

    let store = Arc::new(IndexStore::with_qdrant(&app_data));
    store
        .ensure_collection(
            KB,
            &VectorCfg {
                collection: perknow_index::collection_name(KB),
                dim: embedder.dim(),
                distance: Distance::Cosine,
                on_disk: true,
            },
        )
        .await
        .expect("ensure");
    store
        .upsert(
            KB,
            &[
                IndexItem {
                    chunk_id: text_chunk.chunk_id.clone(),
                    kb_id: KB.to_owned(),
                    file_id: text_chunk.file_id.clone(),
                    rel_path: "notes/optics.md".to_owned(),
                    file_type: FileKind::Markdown,
                    chunk_type: ChunkType::Text,
                    content: text_chunk.content.clone(),
                    content_hash: text_chunk.content_hash.clone(),
                    model_id: embedder.model_id().to_owned(),
                    seq: 0,
                    source_location: text_chunk.source_location.clone(),
                    vector: text_embedded[0].vector.clone(),
                },
                IndexItem {
                    chunk_id: image_chunk.chunk_id.clone(),
                    kb_id: KB.to_owned(),
                    file_id: image_chunk.file_id.clone(),
                    rel_path: "pics/diagram.png".to_owned(),
                    file_type: FileKind::Image,
                    chunk_type: ChunkType::Image,
                    content: image_chunk.content.clone(),
                    content_hash: image_chunk.content_hash.clone(),
                    model_id: embedder.image_model_id().to_owned(),
                    seq: 0,
                    source_location: image_chunk.source_location.clone(),
                    vector: image_embedded[0].vector.clone(),
                },
            ],
        )
        .await
        .expect("upsert text + image");

    let embedder: Arc<dyn Embedder> = Arc::new(embedder);
    let service = SearchServiceImpl::with_vector(repo, store, embedder);

    // 以文搜图：中文“折线图”即使与文件名/文本无词面重叠，也应召回示意图。
    let result = service
        .search(
            request(KB, "折线图", HybridSpec::default(), None),
            CancelToken::new(),
        )
        .await
        .expect("image query");
    assert!(
        !result.retrieval.degraded,
        "both channels must be available"
    );
    let image_hit = result
        .hits
        .iter()
        .find(|hit| hit.chunk_id == cid(2))
        .expect("diagram image should be recalled by 折线图");
    assert_eq!(image_hit.chunk_type, ChunkType::Image);
    assert_eq!(image_hit.file_type, FileKind::Image);
    assert_eq!(image_hit.rel_path, "pics/diagram.png");

    // chunk_types=[image] 只返回图片命中。
    let result = service
        .search(
            request(
                KB,
                "折线图",
                HybridSpec::default(),
                Some(SearchFilters {
                    chunk_types: vec![ChunkType::Image],
                    ..SearchFilters::default()
                }),
            ),
            CancelToken::new(),
        )
        .await
        .expect("image filter");
    assert!(result
        .hits
        .iter()
        .all(|hit| hit.chunk_type == ChunkType::Image));
    assert!(result.hits.iter().any(|hit| hit.chunk_id == cid(2)));

    // file_types=[markdown] 排除图片块。
    let result = service
        .search(
            request(
                KB,
                "硅的折射率",
                HybridSpec::default(),
                Some(SearchFilters {
                    file_types: vec![FileKind::Markdown],
                    ..SearchFilters::default()
                }),
            ),
            CancelToken::new(),
        )
        .await
        .expect("text filter");
    assert!(result
        .hits
        .iter()
        .all(|hit| hit.file_type == FileKind::Markdown));
    assert!(result.hits.iter().all(|hit| hit.chunk_id != cid(2)));

    let _ = std::fs::remove_dir_all(&dir);
}
