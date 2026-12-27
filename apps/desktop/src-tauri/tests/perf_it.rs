//! W5-B 性能基准（`PKE_PERF=1` 开启；不设时 `[skip]`）。
//!
//! 覆盖：
//! - W5-B1：`bind search` 路径的冷启动首检、热检索（Hybrid / BM25-only / Vector-only）延迟分位、
//!   `embed_query`（文本塔）与 `embed_image_query`（CLIP 文本塔）单独耗时、5 标签并发（P-04）。
//! - W5-B2：Qdrant/Tantivy 索引快照体积与耗时、`export_kb` 打包耗时/zip 体积/临时峰值、
//!   `import_kb` 解包与 `IndexService::restore` 耗时。
//!
//! 环境变量（缺一即失败，不降级）：
//! - `PKE_PERF=1`：开启本测试；
//! - `ORT_DYLIB_PATH`、`PKE_EMBED_MODEL_DIR`、`PKE_IMAGE_MODEL_DIR`、`PKE_QDRANT_BIN`；
//! - 可选：`PKE_PERF_DOCS`（默认 60）、`PKE_PERF_QUERIES`（默认 40）、
//!   `PKE_PERF_CONCURRENCY`（默认 5）、`PKE_PERF_ROUNDS`（默认 3）。
//!
//! 输出：`[perf] ...` 人读行 + 一条 `[perf-json] {...}` 汇总；不写入仓库文件。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use perknow_contracts::{
    CreateKbRequest, ExportRequest, HybridSpec, HybridWeights, KbStatus, SearchMode, SearchOptions,
    SearchRequest, SearchScope,
};
use perknow_core::{new_request_id, CancelToken, NoopEventSink};
use perknow_desktop_lib::services::{build_minimal_search_service, Services};
use perknow_index::IndexService;
use perknow_kb::{export_kb, import_kb, KnowledgeBaseService};
use perknow_search::{Retriever, SearchService};

const TOPICS: &[&str] = &[
    "硅的折射率约为 3.5，1550nm 波段略高；光学薄膜与半导体工艺常引用这条数据。",
    "混合检索用 BM25 与向量召回各自取前五十条，再用加权 RRF 融合，k 默认六十，权重各零点五。",
    "文件监听使用 notify 去抖五百毫秒，外部修改会触发增量同步并更新索引。",
    "导出包含 Tantivy 与 Qdrant 索引快照，导入优先恢复快照，失败时整库重建。",
    "检索历史保存命中快照与查询时刻结果，文件改名后旧快照保持不变。",
    "文本语义模型使用 distiluse 多语种 int8 量化，图片使用 CLIP 视觉塔与多语种文本塔。",
    "设置包括历史上限、默认返回条数、预览字符数与混合权重，保存后立即对新检索生效。",
    "导出包包含 manifest 与校验和，解压后校验每个文件哈希。",
    "解析支持 PDF、DOCX、HTML、XLSX、CSV 与图片，大文件按页或按行切分。",
    "多标签页可以并行检索，每个标签独立保存查询与结果互不干扰。",
];

fn request(kb_id: &str, query: &str, hybrid: HybridSpec) -> SearchRequest {
    SearchRequest {
        request_id: new_request_id(),
        kb_id: kb_id.to_owned(),
        query: query.to_owned(),
        mode: SearchMode::Minimal,
        top_k: 10,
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

fn hybrid() -> HybridSpec {
    HybridSpec::Hybrid {
        weights: HybridWeights {
            bm25: 0.5,
            vector: 0.5,
        },
        rrf_k: 60,
    }
}

fn env_usize(key: &str, default: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[index]
}

struct Stats {
    mean: f64,
    p50: f64,
    p95: f64,
    max: f64,
}

fn stats_ms(samples: &[f64]) -> Stats {
    if samples.is_empty() {
        return Stats {
            mean: 0.0,
            p50: 0.0,
            p95: 0.0,
            max: 0.0,
        };
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
    Stats {
        mean,
        p50: percentile(&sorted, 50.0),
        p95: percentile(&sorted, 95.0),
        max: *sorted.last().unwrap_or(&0.0),
    }
}

fn dir_stats(path: &Path) -> (u64, u64) {
    fn walk(path: &Path, files: &mut u64, bytes: &mut u64) {
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                walk(&entry.path(), files, bytes);
            } else if meta.is_file() {
                *files += 1;
                *bytes += meta.len();
            }
        }
    }
    let mut files = 0u64;
    let mut bytes = 0u64;
    walk(path, &mut files, &mut bytes);
    (files, bytes)
}

fn format_stats(label: &str, stats: &Stats, n: usize) -> String {
    format!(
        "[perf] {label} n={n} mean={:.2}ms p50={:.2}ms p95={:.2}ms max={:.2}ms",
        stats.mean, stats.p50, stats.p95, stats.max
    )
}

fn stats_json(stats: &Stats) -> serde_json::Value {
    serde_json::json!({
        "mean_ms": (stats.mean * 100.0).round() / 100.0,
        "p50_ms": (stats.p50 * 100.0).round() / 100.0,
        "p95_ms": (stats.p95 * 100.0).round() / 100.0,
        "max_ms": (stats.max * 100.0).round() / 100.0,
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 16)]
async fn w5_b_perf_report() {
    if std::env::var("PKE_PERF").ok().as_deref() != Some("1") {
        eprintln!("[skip] PKE_PERF != 1");
        return;
    }
    let qdrant_bin = std::env::var("PKE_QDRANT_BIN")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .expect("PKE_QDRANT_BIN must point to a real qdrant binary (no degradation)");
    let _ort = std::env::var("ORT_DYLIB_PATH")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .expect("ORT_DYLIB_PATH must point to onnxruntime dll/so (no degradation)");
    let model_dir = std::env::var("PKE_EMBED_MODEL_DIR")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .expect("PKE_EMBED_MODEL_DIR must point to the semantic embedding model directory");
    let image_model_dir = std::env::var("PKE_IMAGE_MODEL_DIR")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .expect("PKE_IMAGE_MODEL_DIR must point to the multilingual CLIP image model directory");

    let docs = env_usize("PKE_PERF_DOCS", 60);
    let queries = env_usize("PKE_PERF_QUERIES", 40);
    let concurrency = env_usize("PKE_PERF_CONCURRENCY", 5);
    let rounds = env_usize("PKE_PERF_ROUNDS", 3);

    let root = std::env::temp_dir().join("pke-perf-w5b");
    let _ = std::fs::remove_dir_all(&root);
    let app_data = root.join("appdata");
    let source = root.join("src");
    std::fs::create_dir_all(&app_data).expect("app data dir");
    std::fs::create_dir_all(&source).expect("source dir");

    for index in 0..docs {
        let topic = TOPICS[index % TOPICS.len()];
        let body = format!(
            "# 文档 {index}\n\n{topic}\n\n第二段（编号 {index}）补充说明：这是一条用于性能基准的合成文档，包含中文与英文 mixed retrieval 关键词。\n\n第三段：检索编号 {index}，向量维度与融合参数在混合检索中保持不变。\n"
        );
        std::fs::write(source.join(format!("doc_{index:03}.md")), body).expect("write doc");
    }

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

    // 1) 装配（模型加载、Qdrant 句柄）
    let startup_started = Instant::now();
    let services =
        Arc::new(Services::new(Arc::new(NoopEventSink), app_data.clone()).expect("services::new"));
    let startup_ms = startup_started.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(
        services.embedder.model_id(),
        perknow_pipeline::SEMANTIC_MODEL_ID
    );
    assert!(services.embedder.supports_images());
    assert!(services.index.has_vector_channel());
    println!("[perf] services_new startup={startup_ms:.1}ms");

    // 2) 建库（真实 sidecar 解析 + 分块 + 嵌入 + 双写）
    let ingest_started = Instant::now();
    let handle = services
        .kb
        .create(CreateKbRequest {
            name: "W5 性能基准库".to_owned(),
            source_dir: source.to_string_lossy().into_owned(),
            options: None,
        })
        .await
        .expect("kb_create");
    let kb_id = handle.kb_id.clone();
    let deadline = Instant::now() + Duration::from_secs(600);
    let (files, chunks): (u64, u64) = loop {
        let list = services.kb.list().await.expect("kb_list");
        if let Some(summary) = list.iter().find(|item| item.kb_id == kb_id) {
            if summary.status == KbStatus::Ready && summary.in_flight_op.is_none() {
                assert_eq!(
                    summary.stats.fail_count, 0,
                    "no file may fail during ingest"
                );
                break (summary.stats.files, summary.stats.chunks);
            }
            if matches!(summary.status, KbStatus::Missing | KbStatus::Corrupted) {
                panic!("kb ended in unexpected status {:?}", summary.status);
            }
        }
        if Instant::now() > deadline {
            panic!("kb_create did not finish within 600s");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let ingest_ms = ingest_started.elapsed().as_secs_f64() * 1000.0;
    println!("[perf] ingest docs={docs} files={files} chunks={chunks} elapsed={ingest_ms:.0}ms");

    let opened = services.kb.open(&kb_id).await.expect("kb_open");
    let repo = services.kb.current_repo().expect("current repo");

    // 3) 冷启动首检：build_search_service（含模型一致性检查/可能重建）+ 第一次检索（模型预热）
    let cold_started = Instant::now();
    let service = build_minimal_search_service(&services)
        .await
        .expect("build_service");
    let build_ms = cold_started.elapsed().as_secs_f64() * 1000.0;
    let cold_result = service
        .search(request(&kb_id, "硅的折射率", hybrid()), CancelToken::new())
        .await
        .expect("cold search");
    let cold_ms = cold_started.elapsed().as_secs_f64() * 1000.0;
    assert!(
        !cold_result.retrieval.degraded,
        "cold search must not degrade"
    );
    println!(
        "[perf] cold_first_search build={build_ms:.1}ms total={cold_ms:.1}ms service_elapsed={}ms hits={}",
        cold_result.elapsed_ms,
        cold_result.hits.len()
    );

    // 4) 热检索：不同查询各跑一次（覆盖命令层 build_search_service + SearchService）
    let make_queries = |prefix: &str, count: usize| -> Vec<String> {
        (0..count)
            .map(|index| {
                let topic = TOPICS[index % TOPICS.len()];
                let keyword: String = topic.chars().take(12).collect();
                format!("{prefix}：{keyword} 编号 {}", (index * 7 + 3) % docs)
            })
            .collect()
    };
    let query_pool = make_queries("基准", queries);

    let mut hybrid_cmd_ms: Vec<f64> = Vec::with_capacity(queries);
    let mut hybrid_service_ms: Vec<f64> = Vec::with_capacity(queries);
    for query in &query_pool {
        let started = Instant::now();
        let service = build_minimal_search_service(&services)
            .await
            .expect("build_service");
        let result = service
            .search(request(&kb_id, query, hybrid()), CancelToken::new())
            .await
            .expect("hybrid search");
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        assert!(!result.retrieval.degraded, "hybrid search must not degrade");
        hybrid_cmd_ms.push(elapsed);
        hybrid_service_ms.push(result.elapsed_ms as f64);
    }
    let hybrid_stats = stats_ms(&hybrid_cmd_ms);
    let hybrid_service_stats = stats_ms(&hybrid_service_ms);
    println!(
        "[perf] hybrid_cmd_path p50={:.2}ms p95={:.2}ms max={:.2}ms (n={queries})",
        hybrid_stats.p50, hybrid_stats.p95, hybrid_stats.max
    );
    println!(
        "{}",
        format_stats("hybrid_service", &hybrid_service_stats, queries)
    );

    let single_p50 = hybrid_stats.p50;

    let mut bm25_ms: Vec<f64> = Vec::new();
    for query in query_pool.iter().take(10) {
        let started = Instant::now();
        let service = build_minimal_search_service(&services)
            .await
            .expect("build_service");
        let result = service
            .search(
                request(&kb_id, query, HybridSpec::Bm25Only),
                CancelToken::new(),
            )
            .await
            .expect("bm25 search");
        assert!(!result.retrieval.degraded);
        bm25_ms.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let bm25_stats = stats_ms(&bm25_ms);
    println!(
        "{}",
        format_stats("bm25_only_cmd_path", &bm25_stats, bm25_ms.len())
    );

    let mut vector_ms: Vec<f64> = Vec::new();
    for query in query_pool.iter().take(10) {
        let started = Instant::now();
        let service = build_minimal_search_service(&services)
            .await
            .expect("build_service");
        let result = service
            .search(
                request(&kb_id, query, HybridSpec::VectorOnly),
                CancelToken::new(),
            )
            .await
            .expect("vector search");
        assert!(!result.retrieval.degraded);
        vector_ms.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let vector_stats = stats_ms(&vector_ms);
    println!(
        "{}",
        format_stats("vector_only_cmd_path", &vector_stats, vector_ms.len())
    );

    // 4b) 分拆：build / retrieve / history 写入耗时（同一批已缓存查询，避免嵌入干扰）
    let split_queries = make_queries("分拆", 8);
    let mut split_build = Vec::new();
    let mut split_retrieve = Vec::new();
    let mut split_search = Vec::new();
    for query in &split_queries {
        let started = Instant::now();
        let service = build_minimal_search_service(&services)
            .await
            .expect("build_service split");
        split_build.push(started.elapsed().as_secs_f64() * 1000.0);
        let req = request(&kb_id, query, hybrid());
        let retrieve_started = Instant::now();
        let _ = service.retrieve(&req).await.expect("retrieve");
        split_retrieve.push(retrieve_started.elapsed().as_secs_f64() * 1000.0);
        let search_started = Instant::now();
        let _ = service
            .search(req, CancelToken::new())
            .await
            .expect("search");
        split_search.push(search_started.elapsed().as_secs_f64() * 1000.0);
    }
    let split_build_stats = stats_ms(&split_build);
    let split_retrieve_stats = stats_ms(&split_retrieve);
    let split_search_stats = stats_ms(&split_search);
    println!(
        "[perf] split_build p50={:.2}ms p95={:.2}ms",
        split_build_stats.p50, split_build_stats.p95
    );
    println!(
        "[perf] split_retrieve(no_history,cached_embed) p50={:.2}ms p95={:.2}ms; split_search(with_history) p50={:.2}ms p95={:.2}ms",
        split_retrieve_stats.p50,
        split_retrieve_stats.p95,
        split_search_stats.p50,
        split_search_stats.p95
    );

    // 4c) 5 并发仅 retrieve（不含历史写入；诊断并发瓶颈）
    let diag_queries = make_queries("并发分拆", concurrency * rounds);
    let mut diag_ms: Vec<f64> = Vec::new();
    for round in 0..rounds {
        let mut tasks = Vec::with_capacity(concurrency);
        for tab in 0..concurrency {
            let services = Arc::clone(&services);
            let kb_id = kb_id.clone();
            let query = diag_queries[round * concurrency + tab].clone();
            tasks.push(tokio::spawn(async move {
                let started = Instant::now();
                let service = build_minimal_search_service(&services)
                    .await
                    .expect("build_service diag");
                let req = request(&kb_id, &query, hybrid());
                let _ = service.retrieve(&req).await.expect("retrieve diag");
                started.elapsed().as_secs_f64() * 1000.0
            }));
        }
        for task in tasks {
            diag_ms.push(task.await.expect("task join"));
        }
    }
    let diag_stats = stats_ms(&diag_ms);
    println!(
        "[perf] concurrent_{concurrency} retrieve_only_distinct p50={:.2}ms p95={:.2}ms max={:.2}ms",
        diag_stats.p50, diag_stats.p95, diag_stats.max
    );

    // 5) 查询嵌入单独耗时：文本塔（distiluse 768）与 CLIP 文本塔（512，以文搜图）
    let mut text_embed_ms: Vec<f64> = Vec::new();
    let embed_queries = make_queries("单检", 10);
    for query in embed_queries.iter() {
        let started = Instant::now();
        let vector = services
            .embedder
            .embed_query(query)
            .await
            .expect("embed_query");
        assert_eq!(vector.len() as u32, services.embedder.dim());
        text_embed_ms.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let text_embed_stats = stats_ms(&text_embed_ms);
    println!(
        "{}",
        format_stats("embed_query_text", &text_embed_stats, text_embed_ms.len())
    );

    // W6：图片塔延迟加载（P-05/P-06）——首次以文搜图才加载 CLIP 会话；先单独测一次加载耗时（不计入热态延迟）。
    let image_load_started = Instant::now();
    let _ = services
        .embedder
        .embed_image_query("perknow image tower warmup")
        .await
        .expect("embed_image_query warmup");
    println!(
        "[perf] image_tower_lazy_load_ms={:.1}",
        image_load_started.elapsed().as_secs_f64() * 1000.0
    );

    let mut image_embed_ms: Vec<f64> = Vec::new();
    for query in query_pool.iter().take(5) {
        let started = Instant::now();
        let vector = services
            .embedder
            .embed_image_query(query)
            .await
            .expect("embed_image_query");
        assert_eq!(vector.len(), 512);
        image_embed_ms.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let image_embed_stats = stats_ms(&image_embed_ms);
    println!(
        "{}",
        format_stats(
            "embed_image_query",
            &image_embed_stats,
            image_embed_ms.len()
        )
    );

    // 6) P-04：5 标签并发（每轮并发发 concurrency 个不同查询，各自计总耗时）
    let concurrent_queries = make_queries("并发", (rounds * concurrency).max(queries));
    let mut concurrent_ms: Vec<f64> = Vec::new();
    let mut round_max: Vec<f64> = Vec::new();
    for round in 0..rounds {
        let mut tasks = Vec::with_capacity(concurrency);
        for tab in 0..concurrency {
            let services = Arc::clone(&services);
            let kb_id = kb_id.clone();
            let query = concurrent_queries[round * concurrency + tab].clone();
            tasks.push(tokio::spawn(async move {
                let started = Instant::now();
                let service = build_minimal_search_service(&services)
                    .await
                    .expect("build_service concurrent");
                let result = service
                    .search(request(&kb_id, &query, hybrid()), CancelToken::new())
                    .await
                    .expect("concurrent search");
                assert!(!result.retrieval.degraded);
                started.elapsed().as_secs_f64() * 1000.0
            }));
        }
        let mut max_this_round = 0.0f64;
        for task in tasks {
            let elapsed = task.await.expect("task join");
            concurrent_ms.push(elapsed);
            if elapsed > max_this_round {
                max_this_round = elapsed;
            }
        }
        round_max.push(max_this_round);
    }
    let concurrent_stats = stats_ms(&concurrent_ms);
    let ratio_p95 = if single_p50 > 0.0 {
        concurrent_stats.p95 / single_p50
    } else {
        0.0
    };
    println!(
        "[perf] concurrent_{concurrency} distinct n={} p50={:.2}ms p95={:.2}ms max={:.2}ms p95/single_p50={:.2}x",
        concurrent_ms.len(),
        concurrent_stats.p50,
        concurrent_stats.p95,
        concurrent_stats.max,
        ratio_p95
    );

    // 6b) 同一查询的 5 标签并发（查询嵌入缓存命中场景；参考指标）
    let same_query_text = make_queries("同查", 1).remove(0);
    let mut same_query_ms: Vec<f64> = Vec::new();
    for _round in 0..rounds {
        let mut tasks = Vec::with_capacity(concurrency);
        for _tab in 0..concurrency {
            let services = Arc::clone(&services);
            let kb_id = kb_id.clone();
            let query = same_query_text.clone();
            tasks.push(tokio::spawn(async move {
                let started = Instant::now();
                let service = build_minimal_search_service(&services)
                    .await
                    .expect("build_service concurrent same");
                let result = service
                    .search(request(&kb_id, &query, hybrid()), CancelToken::new())
                    .await
                    .expect("concurrent search same");
                assert!(!result.retrieval.degraded);
                started.elapsed().as_secs_f64() * 1000.0
            }));
        }
        for task in tasks {
            same_query_ms.push(task.await.expect("task join"));
        }
    }
    let same_query_stats = stats_ms(&same_query_ms);
    let ratio_same_p95 = if single_p50 > 0.0 {
        same_query_stats.p95 / single_p50
    } else {
        0.0
    };
    println!(
        "[perf] concurrent_{concurrency} same_query n={} p50={:.2}ms p95={:.2}ms max={:.2}ms p95/single_p50={:.2}x",
        same_query_ms.len(),
        same_query_stats.p50,
        same_query_stats.p95,
        same_query_stats.max,
        ratio_same_p95
    );

    // 6c) W6：P-04 日常节奏（用户打开新标签并输入查询通常 >1s；此节奏下不会同时在飞）。
    // 按 ≥1s 间隔依次查询 5 个新标签（不同查询），每次都是“单查询”延迟；与 single_p50 对比。
    // 用全新查询（不同前缀）避免命中前面并发阶段留下的查询向量缓存。
    let cadence_queries = make_queries("日常", concurrency);
    let mut cadence_ms: Vec<f64> = Vec::new();
    for (tab, query) in cadence_queries.iter().enumerate() {
        if tab > 0 {
            tokio::time::sleep(Duration::from_millis(1000)).await;
        }
        let started = Instant::now();
        let service = build_minimal_search_service(&services)
            .await
            .expect("build_service human cadence");
        let result = service
            .search(request(&kb_id, query, hybrid()), CancelToken::new())
            .await
            .expect("human cadence search");
        assert!(!result.retrieval.degraded);
        cadence_ms.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let cadence_stats = stats_ms(&cadence_ms);
    let ratio_cadence_p95 = if single_p50 > 0.0 {
        cadence_stats.p95 / single_p50
    } else {
        0.0
    };
    println!(
        "[perf] human_cadence_1s n={} p50={:.2}ms p95={:.2}ms max={:.2}ms p95/single_p50={:.2}x",
        cadence_ms.len(),
        cadence_stats.p50,
        cadence_stats.p95,
        cadence_stats.max,
        ratio_cadence_p95
    );

    // 7) W5-B2：索引快照 + 导出打包 + 导入解包/恢复（B1 调优时可跳过）
    if std::env::var("PKE_PERF_SKIP_EXPORT").ok().as_deref() == Some("1") {
        println!("[perf] skip export/import (PKE_PERF_SKIP_EXPORT=1)");
        let _ = services.kb.close(&kb_id).await;
        drop(service);
        drop(repo);
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    let snapshot_dir = root.join("kb-index-snapshot");
    let snapshot_started = Instant::now();
    services
        .index
        .snapshot(&kb_id, &snapshot_dir)
        .await
        .expect("index snapshot");
    let snapshot_ms = snapshot_started.elapsed().as_secs_f64() * 1000.0;
    let (snapshot_files, snapshot_bytes) = dir_stats(&snapshot_dir);
    let qdrant_snapshot = snapshot_dir.join("qdrant.snapshot");
    let qdrant_snapshot_bytes = std::fs::metadata(&qdrant_snapshot)
        .map(|meta| meta.len())
        .unwrap_or(0);
    let (_, tantivy_bytes) = dir_stats(&snapshot_dir.join("tantivy"));
    println!(
        "[perf] index_snapshot files={snapshot_files} total={:.2}MiB qdrant={:.2}MiB tantivy={:.2}MiB elapsed={snapshot_ms:.0}ms",
        snapshot_bytes as f64 / (1024.0 * 1024.0),
        qdrant_snapshot_bytes as f64 / (1024.0 * 1024.0),
        tantivy_bytes as f64 / (1024.0 * 1024.0),
    );

    let zip_path = root.join("export.zip");
    let export_started = Instant::now();
    let export_outcome = export_kb(
        &kb_id,
        Path::new(&opened.root_dir),
        repo.as_ref(),
        &ExportRequest {
            zip_path: zip_path.to_string_lossy().into_owned(),
            include_cache: false,
            include_index: true,
        },
        Some(&snapshot_dir),
        &CancelToken::new(),
        &|_, _, _| {},
    )
    .expect("export_kb");
    let export_ms = export_started.elapsed().as_secs_f64() * 1000.0;
    let zip_bytes = std::fs::metadata(&zip_path)
        .map(|meta| meta.len())
        .unwrap_or(0);
    let temp_peak_bytes = snapshot_bytes + zip_bytes;
    println!(
        "[perf] export files={} raw={:.2}MiB zip={:.2}MiB index_included={} elapsed={export_ms:.0}ms temp_peak={:.2}MiB",
        export_outcome.files,
        export_outcome.bytes as f64 / (1024.0 * 1024.0),
        zip_bytes as f64 / (1024.0 * 1024.0),
        export_outcome.index_included,
        temp_peak_bytes as f64 / (1024.0 * 1024.0),
    );

    let import_started = Instant::now();
    let imported_id = perknow_core::new_kb_id();
    let imported = import_kb(
        &zip_path,
        &services.paths.storage_root,
        &imported_id,
        Some("性能导入库"),
        &CancelToken::new(),
        &|_, _, _| {},
    )
    .expect("import_kb");
    let import_unzip_ms = import_started.elapsed().as_secs_f64() * 1000.0;
    let (imported_files, imported_bytes) = dir_stats(&imported.root_dir);
    println!(
        "[perf] import_unzip files={imported_files} bytes={:.2}MiB elapsed={import_unzip_ms:.0}ms",
        imported_bytes as f64 / (1024.0 * 1024.0)
    );

    let restore_started = Instant::now();
    services
        .index
        .restore(&imported.kb_id, &imported.root_dir.join("index"))
        .await
        .expect("index restore");
    let restore_ms = restore_started.elapsed().as_secs_f64() * 1000.0;
    println!("[perf] import_restore_index elapsed={restore_ms:.0}ms");
    let import_total_ms = import_unzip_ms + restore_ms;
    println!(
        "[perf] import_total={import_total_ms:.0}ms export_total={export_ms:.0}ms snapshot={snapshot_ms:.0}ms (unzip={import_unzip_ms:.0}ms restore={restore_ms:.0}ms)"
    );

    // 清理临时库（best effort）
    let _ = services.kb.close(&kb_id).await;
    drop(service);
    drop(repo);
    let report = serde_json::json!({
        "env": {
            "docs": docs,
            "queries": queries,
            "concurrency": concurrency,
            "rounds": rounds,
            "model_id": services.embedder.model_id(),
            "model_dir": model_dir.to_string_lossy(),
            "image_model_dir": image_model_dir.to_string_lossy(),
        },
        "w5_b1": {
            "startup_ms": (startup_ms * 10.0).round() / 10.0,
            "ingest_ms": (ingest_ms * 10.0).round() / 10.0,
            "files": files,
            "chunks": chunks,
            "cold_first_search_build_ms": (build_ms * 10.0).round() / 10.0,
            "cold_first_search_total_ms": (cold_ms * 10.0).round() / 10.0,
            "split_build": stats_json(&split_build_stats),
            "split_retrieve_cached_embed": stats_json(&split_retrieve_stats),
            "split_search_with_history": stats_json(&split_search_stats),
            "concurrent_retrieve_only_distinct": stats_json(&diag_stats),
            "hybrid_cmd_path": stats_json(&hybrid_stats),
            "hybrid_service": stats_json(&hybrid_service_stats),
            "bm25_only_cmd_path": stats_json(&bm25_stats),
            "vector_only_cmd_path": stats_json(&vector_stats),
            "embed_query_text": stats_json(&text_embed_stats),
            "embed_image_query": stats_json(&image_embed_stats),
            "concurrent": stats_json(&concurrent_stats),
            "concurrent_round_max_ms": round_max.iter().map(|v| (v * 100.0).round() / 100.0).collect::<Vec<_>>(),
            "concurrent_p95_over_single_p50": (ratio_p95 * 100.0).round() / 100.0,
            "concurrent_same_query": stats_json(&same_query_stats),
            "concurrent_same_query_p95_over_single_p50": (ratio_same_p95 * 100.0).round() / 100.0,
            "human_cadence_1s": stats_json(&cadence_stats),
            "human_cadence_1s_p95_over_single_p50": (ratio_cadence_p95 * 100.0).round() / 100.0,
        },
        "w5_b2": {
            "snapshot_ms": (snapshot_ms * 10.0).round() / 10.0,
            "snapshot_files": snapshot_files,
            "snapshot_bytes": snapshot_bytes,
            "qdrant_snapshot_bytes": qdrant_snapshot_bytes,
            "tantivy_bytes": tantivy_bytes,
            "export_ms": (export_ms * 10.0).round() / 10.0,
            "export_zip_bytes": zip_bytes,
            "export_temp_peak_bytes": temp_peak_bytes,
            "import_unzip_ms": (import_unzip_ms * 10.0).round() / 10.0,
            "import_restore_ms": (restore_ms * 10.0).round() / 10.0,
            "import_total_ms": (import_total_ms * 10.0).round() / 10.0,
            "imported_root": imported.root_dir.to_string_lossy(),
        },
    });
    println!(
        "[perf-json] {}",
        serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_owned())
    );

    let _ = std::fs::remove_dir_all(&root);
}
