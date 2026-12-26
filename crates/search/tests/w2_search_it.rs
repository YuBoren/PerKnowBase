//! 集成测试：W2 混合检索 + RRF、提示词/降级总结、查询嵌入，以及 W3 真实 LLM 总结。
//!
//! - 真 Qdrant 用例：设 `PKE_QDRANT_BIN`，否则打印 `[skip]` 跳过；
//! - 真 LLM 用例：设 `PKE_LLM_BASE_URL` / `PKE_LLM_MODEL` / `PKE_LLM_API_KEY`，否则跳过（密钥不入库）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use perknow_contracts::{
    ChunkType, Distance, DocumentChunk, FileKind, FileNode, HybridSpec, IndexItem, IndexStatus,
    KbMetaRow, KbSettings, KbStatus, ParseStatus, SearchMode, SearchOptions, SearchRequest,
    SearchScope, SourceLocation, VectorCfg,
};
use perknow_core::CancelToken;
use perknow_index::{IndexService, IndexStore};
use perknow_pipeline::{Embedder, HashingEmbedder};
use perknow_search::{SearchCancels, SearchService, SearchServiceImpl};
use perknow_storage::{MetadataRepo, SqliteKbRepo};

const KB: &str = "kb-w2";

/// Qdrant 的 point id 必须是 UUID；契约里 chunk_id 是 UUIDv7。
fn cid(n: u32) -> String {
    format!("0199a1f0-0000-7000-8000-{n:012}")
}

fn c1() -> String {
    cid(1)
}

fn c2() -> String {
    cid(2)
}
const DEFAULT_SETTINGS: &str =
    include_str!("../../../contracts/schemas/examples/kb-settings.default.json");

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pke-search-w2-{}-{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dirs");
    dir
}

fn settings() -> KbSettings {
    serde_json::from_str(DEFAULT_SETTINGS).expect("settings")
}

fn file_node(file_id: &str, rel_path: &str, seq: u32) -> FileNode {
    FileNode {
        file_id: file_id.to_owned(),
        kb_id: KB.to_owned(),
        parent_id: None,
        is_dir: false,
        rel_path: rel_path.to_owned(),
        name: rel_path.rsplit('/').next().unwrap_or(rel_path).to_owned(),
        kind: FileKind::Markdown,
        ext: Some("md".to_owned()),
        size: 128,
        mtime: "2026-12-19T00:00:00.000Z".to_owned(),
        content_hash: Some(format!("file-hash-{seq}")),
        parse_status: ParseStatus::Parsed,
        index_status: IndexStatus::Indexed,
        error: None,
        metadata: None,
        created_at: "2026-12-19T00:00:00.000Z".to_owned(),
        updated_at: "2026-12-19T00:00:00.000Z".to_owned(),
    }
}

fn chunk(chunk_id: &str, file_id: &str, seq: u32, content: &str) -> DocumentChunk {
    DocumentChunk {
        chunk_id: chunk_id.to_owned(),
        kb_id: KB.to_owned(),
        file_id: file_id.to_owned(),
        seq,
        content: content.to_owned(),
        content_hash: format!("chunk-hash-{seq}"),
        source_location: SourceLocation::Text {
            line_start: seq * 10 + 1,
            line_end: seq * 10 + 8,
            col_start: 0,
            col_end: 0,
        },
        chunk_type: ChunkType::Text,
        parent_id: None,
        token_count: Some(42),
        metadata: None,
    }
}

fn index_item(chunk: &DocumentChunk, rel_path: &str, vector: Vec<f32>) -> IndexItem {
    IndexItem {
        chunk_id: chunk.chunk_id.clone(),
        kb_id: KB.to_owned(),
        file_id: chunk.file_id.clone(),
        rel_path: rel_path.to_owned(),
        file_type: FileKind::Markdown,
        chunk_type: ChunkType::Text,
        content: chunk.content.clone(),
        content_hash: chunk.content_hash.clone(),
        model_id: "hash-ngram-768-v1".to_owned(),
        seq: chunk.seq,
        source_location: chunk.source_location.clone(),
        vector,
    }
}

fn seed_repo(dir: &Path) -> Arc<SqliteKbRepo> {
    let repo = SqliteKbRepo::open(KB, &dir.join("kb.sqlite3")).expect("open kb");
    repo.meta_put(&KbMetaRow {
        kb_id: KB.to_owned(),
        name: "测试库".to_owned(),
        root_dir: dir.to_string_lossy().into_owned(),
        status: KbStatus::Ready,
        created_at: 1_766_000_000_000,
        updated_at: 1_766_000_000_000,
        schema_version: 1,
        contract_version: "0.1.2".to_owned(),
        app_version: "0.1.0".to_owned(),
        index_version: 3,
        vector_model: "hash-ngram-768-v1".to_owned(),
        vector_dim: 768,
        settings_snapshot: settings(),
        stats_files: 2,
        stats_chunks: 2,
        stats_vectors: 2,
        stats_failed: 0,
    })
    .expect("meta");
    repo.file_upsert(&[
        file_node("file-1", "optics/silicon.md", 0),
        file_node("file-2", "notes/weekly.md", 1),
    ])
    .expect("files");
    Arc::new(repo)
}

fn request(query: &str, mode: SearchMode, hybrid: HybridSpec) -> SearchRequest {
    SearchRequest {
        request_id: "req-w2".to_owned(),
        kb_id: KB.to_owned(),
        query: query.to_owned(),
        mode,
        top_k: 10,
        hybrid,
        filters: None,
        scope: SearchScope::default(),
        tab_id: None,
        options: SearchOptions {
            include_preview: true,
            preview_chars: 240,
        },
    }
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

#[tokio::test(flavor = "current_thread")]
async fn hybrid_rrf_with_qdrant() {
    let Some(bin) = std::env::var("PKE_QDRANT_BIN")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    else {
        eprintln!("[skip] PKE_QDRANT_BIN not set");
        return;
    };
    let dir = temp_dir("hybrid");
    let app_data = dir.join("appdata");
    install_qdrant(&bin, &app_data);
    let repo = seed_repo(&dir);

    let chunks = [
        chunk(
            &c1(),
            "file-1",
            0,
            "硅的折射率约为 3.5，这是半导体工艺里最常被引用的一条数据。",
        ),
        chunk(&c2(), "file-2", 1, "本周笔记：BM25 与向量检索的取舍。"),
    ];
    repo.chunk_replace_file(KB, "file-1", &chunks[0..1])
        .expect("chunks1");
    repo.chunk_replace_file(KB, "file-2", &chunks[1..2])
        .expect("chunks2");

    let embedder: Arc<dyn Embedder> = Arc::new(HashingEmbedder::default_768().expect("embedder"));
    let embedded = embedder.embed_chunks(&chunks).await.expect("embed");
    let items = vec![
        index_item(&chunks[0], "optics/silicon.md", embedded[0].vector.clone()),
        index_item(&chunks[1], "notes/weekly.md", embedded[1].vector.clone()),
    ];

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
    store.upsert(KB, &items).await.expect("upsert");

    let service = SearchServiceImpl::with_vector(repo, Arc::clone(&store), embedder.clone());
    let result = service
        .search(
            request("折射率", SearchMode::Minimal, HybridSpec::default()),
            CancelToken::new(),
        )
        .await
        .expect("hybrid search");

    assert!(
        !result.retrieval.degraded,
        "vector channel is up; must not degrade"
    );
    assert!(result.retrieval.bm25_candidates >= 1);
    assert!(result.retrieval.vector_candidates >= 1);
    assert_eq!(result.index_version, 3);
    assert!(
        result.warnings.is_empty(),
        "warnings: {:?}",
        result.warnings
    );

    let top = result.hits.first().expect("top hit");
    assert_eq!(top.rel_path, "optics/silicon.md");
    assert_eq!(top.rank, 0);
    assert!(
        top.score > 0.0 && top.score < 0.1,
        "RRF score expected small, got {}",
        top.score
    );
    assert!(top.retriever_scores.bm25.is_some());
    assert!(top.retriever_scores.vector.is_some());
    for (pos, hit) in result.hits.iter().enumerate() {
        assert_eq!(hit.rank, pos as u32);
    }

    // VectorOnly：只走向量，同样能命中
    let only = service
        .search(
            request("折射率", SearchMode::Minimal, HybridSpec::VectorOnly),
            CancelToken::new(),
        )
        .await
        .expect("vector only");
    assert!(!only.retrieval.degraded);
    assert_eq!(
        only.hits.first().map(|h| h.rel_path.as_str()),
        Some("optics/silicon.md")
    );
    assert!(only.hits[0].retriever_scores.bm25.is_none());
    assert!(only.hits[0].retriever_scores.vector.is_some());

    // 测试模式：PromptPackage
    let package = service
        .build_prompt(request("折射率", SearchMode::Test, HybridSpec::default()))
        .await
        .expect("build prompt");
    assert_eq!(package.mode, SearchMode::Test);
    assert!(!package.context_blocks.is_empty());
    assert_eq!(package.hit_refs.len(), package.context_blocks.len());
    assert_eq!(package.hit_refs[0], result.hits[0].chunk_id);
    assert!(package.rendered_prompt.contains("[1]"));
    assert!(package.instructions.contains("[n]"));
    assert!(!package.truncated);

    // 总结模式（无 LLM）：契约降级路径
    let summary = service
        .summarize(
            request("折射率", SearchMode::Summary, HybridSpec::default()),
            CancelToken::new(),
        )
        .await
        .expect("summarize");
    assert!(summary.degraded);
    assert!(summary.degrade_reason.is_some());
    assert_eq!(summary.citations.len(), result.hits.len());
    assert_eq!(summary.citations[0].ref_no, 1);
    assert!(summary
        .warnings
        .iter()
        .any(|w| w.code == "LLM_NOT_CONFIGURED"));
    assert!(!summary.answer.is_empty());

    drop(service);
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "current_thread")]
async fn hybrid_degrades_to_bm25_without_qdrant() {
    let dir = temp_dir("degrade");
    let repo = seed_repo(&dir);
    let chunks = [
        chunk(&c1(), "file-1", 0, "硅的折射率约为 3.5，半导体工艺的基础。"),
        chunk(&c2(), "file-2", 1, "本周笔记：BM25 与向量检索的取舍。"),
    ];
    repo.chunk_replace_file(KB, "file-1", &chunks[0..1])
        .expect("chunks1");
    repo.chunk_replace_file(KB, "file-2", &chunks[1..2])
        .expect("chunks2");

    let store = Arc::new(IndexStore::bm25_only(dir.join("tantivy")));
    store
        .upsert(
            KB,
            &[
                index_item(&chunks[0], "optics/silicon.md", Vec::new()),
                index_item(&chunks[1], "notes/weekly.md", Vec::new()),
            ],
        )
        .await
        .expect("upsert");

    let embedder: Arc<dyn Embedder> = Arc::new(HashingEmbedder::default_768().expect("embedder"));
    let service = SearchServiceImpl::with_vector(repo, Arc::clone(&store), embedder);

    let result = service
        .search(
            request("折射率", SearchMode::Minimal, HybridSpec::default()),
            CancelToken::new(),
        )
        .await
        .expect("degraded search");
    assert!(result.retrieval.degraded);
    assert_eq!(result.retrieval.vector_candidates, 0);
    assert!(result
        .warnings
        .iter()
        .any(|w| w.code == "VECTOR_CHANNEL_UNAVAILABLE"));
    assert!(result
        .hits
        .iter()
        .all(|h| h.retriever_scores.vector.is_none()));
    assert_eq!(
        result.hits.first().map(|h| h.rel_path.as_str()),
        Some("optics/silicon.md")
    );

    // VectorOnly 在向量通道不可用时必须报错，不能偷偷用 BM25 顶替
    let error = service
        .search(
            request("折射率", SearchMode::Minimal, HybridSpec::VectorOnly),
            CancelToken::new(),
        )
        .await
        .expect_err("vector only without qdrant must fail");
    assert_eq!(error.code, perknow_contracts::ErrorCode::IndexUnavailable);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "current_thread")]
async fn mode_and_cancel_contract() {
    let dir = temp_dir("mode");
    let repo = seed_repo(&dir);
    repo.chunk_replace_file(KB, "file-1", &[chunk(&c1(), "file-1", 0, "内容")])
        .expect("chunks");
    let store = Arc::new(IndexStore::bm25_only(dir.join("tantivy")));
    store
        .upsert(
            KB,
            &[index_item(
                &chunk(&c1(), "file-1", 0, "内容"),
                "a.md",
                Vec::new(),
            )],
        )
        .await
        .expect("upsert");
    let embedder: Arc<dyn Embedder> = Arc::new(HashingEmbedder::default_768().expect("e"));
    let cancels = Arc::new(SearchCancels::new());
    let service =
        SearchServiceImpl::with_vector(repo, store, embedder).with_cancels(cancels.clone());

    // 命令名决定 mode：不一致 → SEARCH_INVALID_REQUEST
    let error = service
        .search(
            request("内容", SearchMode::Test, HybridSpec::Bm25Only),
            CancelToken::new(),
        )
        .await
        .expect_err("wrong mode");
    assert_eq!(
        error.code,
        perknow_contracts::ErrorCode::SearchInvalidRequest
    );
    // `search_test` 同样要求 mode=test：其它模式在进检索前就拒绝。
    for wrong_mode in [SearchMode::Minimal, SearchMode::Summary] {
        let error = service
            .build_prompt(request("内容", wrong_mode, HybridSpec::Bm25Only))
            .await
            .expect_err("build_prompt requires mode=test");
        assert_eq!(
            error.code,
            perknow_contracts::ErrorCode::SearchInvalidRequest
        );
    }

    // cancel 注册表语义：未知 id 幂等 Ok；登记后可取消
    service.cancel("unknown").await.expect("unknown cancel ok");
    let token = CancelToken::new();
    cancels.register("req-w2", token.clone());
    service.cancel("req-w2").await.expect("cancel ok");
    assert!(token.is_cancelled());
    // 取消后再次查询 → SEARCH_CANCELLED
    let error = service
        .search(
            request("内容", SearchMode::Minimal, HybridSpec::Bm25Only),
            token,
        )
        .await
        .expect_err("cancelled");
    assert_eq!(error.code, perknow_contracts::ErrorCode::SearchCancelled);

    let _ = std::fs::remove_dir_all(&dir);
}

// ===================== W3：总结模式接 LLM 网关 =====================

use perknow_contracts::LlmProbeResult;
use perknow_llm::LlmGateway;

struct FakeGateway {
    reply: Result<String, perknow_contracts::ErrorCode>,
    model: String,
}

#[async_trait::async_trait]
impl LlmGateway for FakeGateway {
    async fn complete(
        &self,
        _req: perknow_contracts::LlmRequest,
    ) -> perknow_contracts::AppResult<perknow_contracts::LlmResponse> {
        match &self.reply {
            Ok(content) => Ok(perknow_contracts::LlmResponse {
                model: self.model.clone(),
                content: content.clone(),
                usage: Some(perknow_contracts::Usage {
                    prompt_tokens: 11,
                    completion_tokens: 7,
                    total_tokens: 18,
                }),
                finish_reason: perknow_contracts::FinishReason::Stop,
                elapsed_ms: 5,
            }),
            Err(code) => Err(perknow_contracts::AppError::new(
                *code,
                "fake gateway failure",
            )),
        }
    }

    async fn probe(
        &self,
        cfg: &perknow_contracts::LlmCfg,
    ) -> perknow_contracts::AppResult<LlmProbeResult> {
        Ok(LlmProbeResult {
            ok: true,
            model: Some(cfg.model.clone()),
            latency_ms: 1,
            error: None,
        })
    }
}

fn llm_cfg(model: &str) -> perknow_contracts::LlmCfg {
    perknow_contracts::LlmCfg {
        provider: perknow_contracts::LlmProvider::OpenaiCompat,
        base_url: "http://127.0.0.1:1".to_owned(),
        model: model.to_owned(),
        timeout_ms: 5_000,
        max_tokens: Some(256),
        has_key: true,
    }
}

async fn seed_bm25(dir: &Path) -> (Arc<SqliteKbRepo>, Arc<IndexStore>) {
    let repo = seed_repo(dir);
    let chunks = [
        chunk(
            &c1(),
            "file-1",
            0,
            "硅的折射率约为 3.5，这是半导体工艺里最常被引用的一条数据。",
        ),
        chunk(&c2(), "file-2", 1, "本周笔记：BM25 与向量检索的取舍。"),
    ];
    repo.chunk_replace_file(KB, "file-1", &chunks[0..1])
        .expect("chunks1");
    repo.chunk_replace_file(KB, "file-2", &chunks[1..2])
        .expect("chunks2");
    let store = Arc::new(IndexStore::bm25_only(dir.join("tantivy")));
    store
        .upsert(
            KB,
            &[
                index_item(&chunks[0], "optics/silicon.md", Vec::new()),
                index_item(&chunks[1], "notes/weekly.md", Vec::new()),
            ],
        )
        .await
        .expect("upsert");
    (repo, store)
}

fn summary_service(
    repo: Arc<SqliteKbRepo>,
    store: Arc<IndexStore>,
    gateway: Arc<dyn LlmGateway>,
    cfg: perknow_contracts::LlmCfg,
) -> SearchServiceImpl<SqliteKbRepo> {
    let embedder: Arc<dyn Embedder> = Arc::new(HashingEmbedder::default_768().expect("embedder"));
    SearchServiceImpl::with_vector(repo, store, embedder).with_llm(gateway, cfg)
}

#[tokio::test(flavor = "current_thread")]
async fn summary_uses_gateway_and_validates_citations() {
    let dir = temp_dir("summary-llm");
    let (repo, store) = seed_bm25(&dir).await;
    let service = summary_service(
        repo,
        store,
        Arc::new(FakeGateway {
            reply: Ok("根据资料，硅的折射率约为 3.5 [1]。".to_owned()),
            model: "fake-model".to_owned(),
        }),
        llm_cfg("fake-model"),
    );
    let summary = service
        .summarize(
            request("折射率", SearchMode::Summary, HybridSpec::Bm25Only),
            CancelToken::new(),
        )
        .await
        .expect("summary");
    assert!(
        !summary.degraded,
        "unexpected degrade: {:?} {:?}",
        summary.degrade_reason, summary.warnings
    );
    assert_eq!(summary.model, "fake-model");
    assert!(summary.answer.contains("[1]"));
    assert_eq!(summary.citations.len(), 1);
    assert_eq!(summary.citations[0].ref_no, 1);
    assert_eq!(summary.citations[0].rel_path, "optics/silicon.md");
    assert!(summary.citations[0]
        .quote
        .as_deref()
        .unwrap_or("")
        .contains("折射率"));
    assert_eq!(summary.usage.map(|usage| usage.total_tokens), Some(18));
    assert!(summary.warnings.is_empty());
    assert!(summary.degrade_reason.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "current_thread")]
async fn summary_degrades_on_out_of_range_citation() {
    let dir = temp_dir("summary-bad-cite");
    let (repo, store) = seed_bm25(&dir).await;
    let service = summary_service(
        repo,
        store,
        Arc::new(FakeGateway {
            reply: Ok("答案见 [9]".to_owned()),
            model: "fake-model".to_owned(),
        }),
        llm_cfg("fake-model"),
    );
    let summary = service
        .summarize(
            request("折射率", SearchMode::Summary, HybridSpec::Bm25Only),
            CancelToken::new(),
        )
        .await
        .expect("summary degrades, not errors");
    assert!(summary.degraded);
    assert!(summary
        .warnings
        .iter()
        .any(|warning| warning.code == "LLM_CITATIONS_INVALID"));
    assert!(!summary.answer.is_empty());
    assert!(!summary.citations.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "current_thread")]
async fn summary_degrades_when_gateway_fails() {
    let dir = temp_dir("summary-fail");
    let (repo, store) = seed_bm25(&dir).await;
    let service = summary_service(
        repo,
        store,
        Arc::new(FakeGateway {
            reply: Err(perknow_contracts::ErrorCode::LlmTimeout),
            model: "fake-model".to_owned(),
        }),
        llm_cfg("fake-model"),
    );
    let summary = service
        .summarize(
            request("折射率", SearchMode::Summary, HybridSpec::Bm25Only),
            CancelToken::new(),
        )
        .await
        .expect("summary degrades, not errors");
    assert!(summary.degraded);
    assert!(summary.warnings.iter().any(
        |warning| warning.code == "LLM_CALL_FAILED" && warning.message.contains("LLM_TIMEOUT")
    ));
    assert!(summary
        .degrade_reason
        .as_deref()
        .unwrap_or("")
        .contains("LLM_TIMEOUT"));
    assert!(!summary.answer.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

/// 真实 DeepSeek API 驱动的总结模式（本机设 `PKE_LLM_*` 时运行，否则跳过）。
#[tokio::test(flavor = "current_thread")]
async fn summary_with_real_deepseek() {
    let base = std::env::var("PKE_LLM_BASE_URL")
        .unwrap_or_default()
        .trim()
        .to_owned();
    let model = std::env::var("PKE_LLM_MODEL")
        .unwrap_or_default()
        .trim()
        .to_owned();
    let key = std::env::var("PKE_LLM_API_KEY")
        .unwrap_or_default()
        .trim()
        .to_owned();
    if base.is_empty() || model.is_empty() || key.is_empty() {
        eprintln!("[skip] PKE_LLM_* not set");
        return;
    }
    let dir = temp_dir("summary-real");
    let (repo, store) = seed_bm25(&dir).await;
    let mut cfg = llm_cfg(&model);
    cfg.base_url = base;
    cfg.timeout_ms = 60_000;
    let gateway: Arc<dyn LlmGateway> =
        Arc::new(perknow_llm::OpenAiCompatGateway::new(&cfg, key).expect("real gateway"));
    let service = summary_service(repo, store, gateway, cfg);

    let summary = service
        .summarize(
            request("折射率", SearchMode::Summary, HybridSpec::Bm25Only),
            CancelToken::new(),
        )
        .await
        .expect("real summary");
    assert!(
        !summary.degraded,
        "real LLM degraded: {:?} {:?}",
        summary.degrade_reason, summary.warnings
    );
    assert!(!summary.answer.trim().is_empty());
    assert!(!summary.citations.is_empty());
    assert!(summary
        .citations
        .iter()
        .any(|citation| citation.ref_no == 1 && citation.rel_path == "optics/silicon.md"));
    // DeepSeek 服务端可能返回映射后的模型名（实测 deepseek-chat -> deepseek-flash），只要求非空。
    assert!(!summary.model.is_empty());
    assert!(summary.usage.is_some());
    println!(
        "[real-summary] model={} degraded={} citations={} usage={:?} elapsed_ms={} answer_chars={}",
        summary.model,
        summary.degraded,
        summary.citations.len(),
        summary.usage,
        summary.elapsed_ms,
        summary.answer.chars().count()
    );
    println!(
        "[real-summary] answer={}",
        summary.answer.chars().take(120).collect::<String>()
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// ===================== W3-B2：检索成功后写历史（端口解耦） =====================

use std::sync::Mutex;

use perknow_search::HistoryRecorder;

struct FakeHistoryRecorder {
    records: Mutex<Vec<perknow_contracts::HistoryRecord>>,
    fail: bool,
}

#[async_trait::async_trait]
impl HistoryRecorder for FakeHistoryRecorder {
    async fn record(
        &self,
        record: perknow_contracts::HistoryRecord,
    ) -> perknow_contracts::AppResult<()> {
        if self.fail {
            return Err(perknow_contracts::AppError::new(
                perknow_contracts::ErrorCode::Internal,
                "history sink unavailable",
            ));
        }
        self.records.lock().expect("lock").push(record);
        Ok(())
    }
}

#[tokio::test(flavor = "current_thread")]
async fn search_records_history_for_all_modes_and_ignores_failures() {
    let dir = temp_dir("history-record");
    let (repo, store) = seed_bm25(&dir).await;
    let recorder = Arc::new(FakeHistoryRecorder {
        records: Mutex::new(Vec::new()),
        fail: false,
    });
    let embedder: Arc<dyn Embedder> = Arc::new(HashingEmbedder::default_768().expect("embedder"));
    let service = SearchServiceImpl::with_vector(repo.clone(), store.clone(), embedder)
        .with_history(recorder.clone());

    // minimal
    let result = service
        .search(
            request("硅的折射率", SearchMode::Minimal, HybridSpec::Bm25Only),
            CancelToken::new(),
        )
        .await
        .expect("search");
    assert!(!result.hits.is_empty());

    // test（PromptPackage）
    let package = service
        .build_prompt(request("折射率", SearchMode::Test, HybridSpec::Bm25Only))
        .await
        .expect("build prompt");
    assert!(!package.context_blocks.is_empty());

    // summary（无网关 → 契约降级，仍写历史且 degraded=true）
    let summary = service
        .summarize(
            request("折射率", SearchMode::Summary, HybridSpec::Bm25Only),
            CancelToken::new(),
        )
        .await
        .expect("summarize");
    assert!(summary.degraded);

    {
        let records = recorder.records.lock().expect("lock");
        assert_eq!(records.len(), 3);
        // 顺序：minimal、test、summary
        assert_eq!(records[0].mode, SearchMode::Minimal);
        assert_eq!(records[0].query, "硅的折射率");
        assert_eq!(records[0].top_k, 10);
        assert_eq!(records[0].hybrid, HybridSpec::Bm25Only);
        assert!(!records[0].degraded);
        assert_eq!(records[0].hit_count as usize, result.hits.len());
        assert!(!records[0].hits.is_empty());
        assert_eq!(records[0].hits[0].chunk_id, result.hits[0].chunk_id);
        assert!(records[0].hits[0].alive);
        assert!(records[0].hits[0].preview.chars().count() <= 240);
        assert!(!records[0].result_summary.is_empty());
        assert!(records[0].result_summary.chars().count() <= 200);
        assert!(records[0].summary.is_none());
        assert!(records[0].prompt.is_none());

        assert_eq!(records[1].mode, SearchMode::Test);
        assert_eq!(records[1].hits.len(), package.context_blocks.len());
        assert_eq!(records[1].prompt.as_ref(), Some(&package));
        assert!(records[1].summary.is_none());

        assert_eq!(records[2].mode, SearchMode::Summary);
        assert!(records[2].degraded);
        assert!(!records[2].hits.is_empty());
        assert_eq!(records[2].summary.as_ref(), Some(&summary));
        assert!(records[2].prompt.is_none());
    }

    // 写入失败不影响检索结果
    let failing = Arc::new(FakeHistoryRecorder {
        records: Mutex::new(Vec::new()),
        fail: true,
    });
    let embedder: Arc<dyn Embedder> = Arc::new(HashingEmbedder::default_768().expect("embedder"));
    let service = SearchServiceImpl::with_vector(repo, store, embedder).with_history(failing);
    let result = service
        .search(
            request("折射率", SearchMode::Minimal, HybridSpec::Bm25Only),
            CancelToken::new(),
        )
        .await
        .expect("search survives history failure");
    assert!(!result.hits.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}
