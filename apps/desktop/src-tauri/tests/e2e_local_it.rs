//! 本地端到端签收测试：建库 → 复制/注册 → Python sidecar 解析 → 分块 → ONNX 嵌入 →
//! Qdrant + Tantivy 写入 → 混合检索（BM25 + Vector + RRF）→（可选）真实 LLM 总结。
//!
//! 用与桌面端完全相同的装配（`Services::new`），只是不经 Tauri 窗口。
//!
//! 环境变量（缺一即 **失败**，不降级）：
//! - `PKE_E2E_LOCAL=1`：开启本测试（CI 不设则 `[skip]`）；
//! - `ORT_DYLIB_PATH`：ONNX Runtime 动态库；
//! - `PKE_EMBED_MODEL_DIR`：真实多语种语义嵌入模型目录（`model_quantized.onnx` + `vocab.txt`）；
//! - `PKE_IMAGE_MODEL_DIR`：多语种 CLIP 图片塔目录（`vision_model_quantized.onnx` / `text_model.onnx` / `vocab.txt`）；
//! - `PKE_QDRANT_BIN`：真 Qdrant 可执行文件（复制到 `<app_data>/qdrant/bin/`）；
//! - `PKE_LLM_*`：设置后额外验证真实 DeepSeek 总结（未设则打印提示并跳过总结段）。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use perknow_contracts::{
    CreateKbRequest, HistoryFilter, HybridSpec, HybridWeights, KbStatus, SearchMode, SearchOptions,
    SearchRequest, SearchScope, VectorQuery,
};
use perknow_core::{new_request_id, CancelToken, NoopEventSink};
use perknow_desktop_lib::services::{build_minimal_search_service, resolve_llm, Services};
use perknow_history::{HistoryService, HistoryServiceImpl};
use perknow_index::{collection_name, IndexService};
use perknow_kb::KnowledgeBaseService;
use perknow_pipeline::SEMANTIC_MODEL_ID;
use perknow_search::{HistoryRecorder, SearchService, SearchServiceImpl};
use perknow_settings::SettingsService;
use perknow_storage::{MetadataRepo, SqliteKbRepo};

fn request(kb_id: &str, query: &str, mode: SearchMode) -> SearchRequest {
    SearchRequest {
        request_id: new_request_id(),
        kb_id: kb_id.to_owned(),
        query: query.to_owned(),
        mode,
        top_k: 5,
        hybrid: HybridSpec::Hybrid {
            weights: HybridWeights {
                bm25: 0.5,
                vector: 0.5,
            },
            rrf_k: 60,
        },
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
async fn full_chain_build_parse_embed_index_search() {
    if std::env::var("PKE_E2E_LOCAL").ok().as_deref() != Some("1") {
        eprintln!("[skip] PKE_E2E_LOCAL != 1");
        return;
    }

    let qdrant_bin = std::env::var("PKE_QDRANT_BIN")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .expect("PKE_QDRANT_BIN must point to a real qdrant binary (no degradation)");
    let ort = std::env::var("ORT_DYLIB_PATH")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .expect("ORT_DYLIB_PATH must point to onnxruntime dll/so (no degradation)");
    let model_dir = std::env::var("PKE_EMBED_MODEL_DIR")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .expect("PKE_EMBED_MODEL_DIR must point to the semantic embedding model directory (no degradation)");
    let image_model_dir = std::env::var("PKE_IMAGE_MODEL_DIR")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .expect("PKE_IMAGE_MODEL_DIR must point to the multilingual CLIP image model directory (no degradation)");

    let root = std::env::temp_dir().join("pke-e2e-local");
    let _ = std::fs::remove_dir_all(&root);
    let app_data = root.join("appdata");
    let source = root.join("src");
    std::fs::create_dir_all(&app_data).expect("app data dir");
    std::fs::create_dir_all(&source).expect("source dir");

    // 两篇真实文档：一篇用于验证混合检索命中、一篇作为干扰项。
    std::fs::write(
        source.join("optics.md"),
        "# 硅的光学性质\n\n硅的折射率约为 3.5，这是半导体工艺中最常被引用的一条数据。\n在 1550nm 波段，硅的折射率会略高一些。\n",
    )
    .expect("write optics.md");
    std::fs::write(
        source.join("weekly.md"),
        "# 周报\n\n本周讨论了 BM25 与向量检索的混合方案，以及 RRF 融合参数的取舍。\n",
    )
    .expect("write weekly.md");

    // Qdrant 二进制放到 `<app_data>/qdrant/bin/`（与 W5 安装布局一致）。
    let qdrant_name = if cfg!(windows) {
        "qdrant.exe"
    } else {
        "qdrant"
    };
    std::fs::create_dir_all(app_data.join("qdrant").join("bin")).expect("qdrant bin dir");
    std::fs::copy(
        &qdrant_bin,
        app_data.join("qdrant").join("bin").join(qdrant_name),
    )
    .expect("copy qdrant binary");

    // 与桌面端同一套装配：embedder 必须是真实多语种语义模型（不再回退 Hashing/占位）。
    let services = Services::new(Arc::new(NoopEventSink), app_data.clone()).expect("services::new");
    assert_eq!(
        services.embedder.model_id(),
        SEMANTIC_MODEL_ID,
        "semantic embedder must be active (ORT_DYLIB_PATH={}, model_dir={})",
        ort.display(),
        model_dir.display()
    );
    assert!(
        services.embedder.supports_images(),
        "image tower must be active (PKE_IMAGE_MODEL_DIR={})",
        image_model_dir.display()
    );
    assert!(
        services.index.has_vector_channel(),
        "qdrant channel must be enabled (<app_data>/qdrant/bin/{qdrant_name})"
    );
    println!("[e2e] embedder model_id={}", services.embedder.model_id());

    // 1) 建库（复制 → 建库 → 注册 → 解析 → 分块 → 嵌入 → Qdrant/Tantivy 写入）
    let handle = services
        .kb
        .create(CreateKbRequest {
            name: "E2E 本地签收库".to_owned(),
            source_dir: source.to_string_lossy().into_owned(),
            options: None,
        })
        .await
        .expect("kb_create");
    let kb_id = handle.kb_id.clone();
    println!("[e2e] kb_id={kb_id} op_id={}", handle.op_id);

    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let list = services.kb.list().await.expect("kb_list");
        if let Some(summary) = list.iter().find(|item| item.kb_id == kb_id) {
            if summary.status == KbStatus::Ready && summary.in_flight_op.is_none() {
                println!(
                    "[e2e] kb ready: files={} chunks={} vectors={} failed={}",
                    summary.stats.files,
                    summary.stats.chunks,
                    summary.stats.vectors,
                    summary.stats.fail_count
                );
                assert_eq!(
                    summary.stats.fail_count, 0,
                    "no file may fail during ingest"
                );
                assert!(
                    summary.stats.files >= 2,
                    "both markdown files must be ingested"
                );
                assert!(summary.stats.chunks >= 2, "chunks must be produced");
                // 注意：`stats_vectors` 由 storage::stats_refresh 固定写 0（A 的统计尚未接 Qdrant 计数），
                // 向量是否真写入下面用 `search_vector` 直接验证，不依赖该统计字段。
                break;
            }
            if matches!(summary.status, KbStatus::Missing | KbStatus::Corrupted) {
                panic!("kb ended in unexpected status {:?}", summary.status);
            }
        }
        if Instant::now() > deadline {
            panic!(
                "kb_create did not finish in 120s; list={:?}",
                services.kb.list().await
            );
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // 2) 打开库，检查元数据库状态
    let opened = services.kb.open(&kb_id).await.expect("kb_open");
    assert_eq!(opened.kb_id, kb_id);
    let repo = services.kb.current_repo().expect("current repo");
    let meta = repo
        .kb_meta_get(&kb_id)
        .expect("kb_meta_get")
        .expect("kb_meta exists");
    assert!(
        meta.index_version >= 1,
        "index_version must be bumped after ingest"
    );
    for rel in ["optics.md", "weekly.md"] {
        let node = repo
            .file_get(&kb_id, rel)
            .expect("file_get")
            .expect("file node exists");
        assert_eq!(
            node.parse_status,
            perknow_contracts::ParseStatus::Parsed,
            "{rel} must be parsed"
        );
        assert_eq!(
            node.index_status,
            perknow_contracts::IndexStatus::Indexed,
            "{rel} must be indexed"
        );
    }
    let optics = repo.file_get(&kb_id, "optics.md").unwrap().unwrap();
    let chunk_ids = repo.chunk_ids_by_file(&kb_id, &optics.file_id).unwrap();
    assert!(
        !chunk_ids.is_empty(),
        "optics.md must have chunks in SQLite"
    );
    println!("[e2e] parsed+chunked: optics.md chunks={}", chunk_ids.len());

    // 3) 索引健康：Qdrant 与 Tantivy 都在，且 collection 已建
    let health = services.index.health().await.expect("index health");
    assert!(health.qdrant_ok && health.tantivy_ok, "health={health:?}");
    let expected_collection = collection_name(&kb_id);
    assert!(
        health
            .collections
            .iter()
            .any(|name| name == &expected_collection),
        "collection {expected_collection} missing: {:?}",
        health.collections
    );

    // 3b) 直接向量检索：证明 chunk 向量确实已写入 Qdrant（不依赖 kb stats 字段）
    let query_vector = services
        .embedder
        .embed_query("硅的折射率")
        .await
        .expect("embed_query");
    let vector_hits = services
        .index
        .search_vector(
            &kb_id,
            &VectorQuery {
                vector: query_vector,
                top_k: 5,
                filters: None,
            },
        )
        .await
        .expect("index search_vector");
    assert!(
        !vector_hits.is_empty(),
        "Qdrant must contain vectors for the kb"
    );
    println!(
        "[e2e] qdrant search_vector: hits={} top_chunk={}",
        vector_hits.len(),
        vector_hits[0].chunk_id
    );

    // 4) 混合检索（与前端相同的 hybrid 0.5/0.5/60）
    // 历史写入（W3-B2）：与桌面命令层相同——search 经端口异步写 history。
    let history_limit = services
        .settings
        .get_app()
        .await
        .expect("app settings")
        .storage
        .history_limit;
    let search = SearchServiceImpl::with_vector(
        repo.clone(),
        services.index.clone(),
        services.embedder.clone(),
    )
    .with_cancels(services.search_cancels.clone())
    .with_history(Arc::new(E2EHistoryRecorder {
        inner: HistoryServiceImpl::new(repo.clone()).with_limit(history_limit),
    }));
    let (llm, llm_cfg) = resolve_llm(&services.settings).await.expect("resolve_llm");
    let has_llm = llm.is_some();
    let search = match llm {
        Some(gateway) => search.with_llm(gateway, llm_cfg),
        None => search,
    };

    let result = search
        .search(
            request(&kb_id, "硅的折射率", SearchMode::Minimal),
            CancelToken::new(),
        )
        .await
        .expect("search_minimal");
    println!(
        "[e2e] search: degraded={} bm25={} vector={} fused={} hits={}",
        result.retrieval.degraded,
        result.retrieval.bm25_candidates,
        result.retrieval.vector_candidates,
        result.retrieval.fused,
        result.hits.len()
    );
    assert!(
        !result.retrieval.degraded,
        "hybrid must not degrade: warnings={:?}",
        result.warnings
    );
    assert!(
        result.retrieval.bm25_candidates >= 1,
        "bm25 channel must have candidates"
    );
    assert!(
        result.retrieval.vector_candidates >= 1,
        "vector channel must have candidates"
    );
    assert!(!result.hits.is_empty(), "search must return hits");
    assert_eq!(result.hits[0].rel_path, "optics.md");
    assert!(
        result.hits[0].preview.contains("折射率"),
        "preview={}",
        result.hits[0].preview
    );
    assert!(result.hits[0].retriever_scores.bm25.is_some());
    assert!(result.hits[0].retriever_scores.vector.is_some());
    assert_eq!(result.index_version, meta.index_version);
    assert!(
        result.warnings.is_empty(),
        "unexpected warnings: {:?}",
        result.warnings
    );

    // 4b) 历史：检索成功后写入一条 minimal 记录，快照 alive=true
    let history = HistoryServiceImpl::new(repo.clone());
    let page = history
        .list(&kb_id, HistoryFilter::default(), 0, 10)
        .await
        .expect("history_list");
    assert_eq!(
        page.total, 1,
        "minimal search must write exactly one history"
    );
    assert_eq!(page.items[0].mode, SearchMode::Minimal);
    assert_eq!(page.items[0].query, "硅的折射率");
    assert_eq!(page.items[0].hits.len(), result.hits.len());
    assert!(page.items[0].hits[0].alive);
    let got = history
        .get(&kb_id, &page.items[0].history_id)
        .await
        .expect("history_get");
    assert_eq!(got.history_id, page.items[0].history_id);
    assert!(got.hits.iter().all(|hit| hit.alive));
    println!(
        "[e2e] history: total={} hits={} alive={}",
        page.total,
        got.hits.len(),
        got.hits.iter().filter(|hit| hit.alive).count()
    );

    // 5) 真实 DeepSeek 总结（可选：需要 PKE_LLM_* 环境变量）
    if has_llm {
        let summary = search
            .summarize(
                request(&kb_id, "硅的折射率是多少？", SearchMode::Summary),
                CancelToken::new(),
            )
            .await
            .expect("search_summary");
        println!(
            "[e2e] summary: degraded={} model={} citations={} usage={:?} answer={}",
            summary.degraded,
            summary.model,
            summary.citations.len(),
            summary.usage,
            summary.answer.chars().take(100).collect::<String>()
        );
        assert!(
            !summary.degraded,
            "summary must not degrade: {:?} {:?}",
            summary.degrade_reason, summary.warnings
        );
        assert!(!summary.answer.trim().is_empty());
        assert!(
            summary
                .citations
                .iter()
                .any(|item| item.rel_path == "optics.md"),
            "citations must point to optics.md: {:?}",
            summary.citations
        );
        assert!(summary.usage.is_some(), "usage must be present");

        // 总结同样写历史（mode=summary）
        let page = history
            .list(&kb_id, HistoryFilter::default(), 0, 10)
            .await
            .expect("history after summary");
        assert_eq!(page.total, 2, "summary must write a second history record");
        assert!(page
            .items
            .iter()
            .any(|item| item.mode == SearchMode::Summary));
    } else {
        println!("[e2e] PKE_LLM_* not set; summary step skipped");
    }

    // 6) W5-B1：桌面命令装配路径（build_minimal_search_service）——后台历史写线程异步落库
    let desktop_search = build_minimal_search_service(&services)
        .await
        .expect("build_minimal_search_service");
    let desktop_result = desktop_search
        .search(
            request(&kb_id, "硅的折射率 桌面路径", SearchMode::Minimal),
            CancelToken::new(),
        )
        .await
        .expect("desktop minimal search");
    assert!(!desktop_result.retrieval.degraded);
    let expected_total = if has_llm { 3 } else { 2 };
    let history_deadline = Instant::now() + Duration::from_secs(5);
    let mut history_total = 0;
    while Instant::now() < history_deadline {
        let page = history
            .list(&kb_id, HistoryFilter::default(), 0, 10)
            .await
            .expect("history after desktop search");
        history_total = page.total;
        if history_total >= expected_total {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        history_total, expected_total,
        "desktop async history writer must persist the new record within 5s"
    );
    println!("[e2e] desktop async history persisted: total={history_total}");

    services.kb.close(&kb_id).await.expect("kb_close");
    drop(search);
    drop(repo);
    drop(services);
    let _ = std::fs::remove_dir_all(&root);
}

/// 与桌面命令层一致的历史端口适配（search → history 经端口解耦）。
struct E2EHistoryRecorder {
    inner: HistoryServiceImpl<SqliteKbRepo>,
}

#[async_trait::async_trait]
impl HistoryRecorder for E2EHistoryRecorder {
    async fn record(
        &self,
        record: perknow_contracts::HistoryRecord,
    ) -> perknow_contracts::AppResult<()> {
        self.inner.record(record).await
    }
}
