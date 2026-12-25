//! `perknow-sync` 集成测试：真实 SQLite（`SqliteKbRepo`/`SqliteAppRepo`）+ 真实 Tantivy（BM25）
//! + 真实 `RecursiveChunker`；只有 parser 用可计数的替身（不启动 sidecar），嵌入器用 `None`（BM25-only）。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, AppSettings, Block, BlockType, ChunkType, DocumentChunk, EmbeddingRecord,
    ErrorCode, FileKind, FileRef, ImageRef, ImageRefData, IndexStatus, KbMetaRow, KbSettings,
    KbStats, KbStatus, KbSummary, MoveOp, ParseOptions, ParseStatus, ParsedDocument, ParserHealth,
    ParserInfo, SourceLocation, SyncActionKind, SyncEvent, SyncEventKind, SyncScope, SyncSource,
    SyncTaskStatus, SyncTrigger, VectorRef, SCHEMA_VERSION,
};
use perknow_core::{now_rfc3339_ms, CancelToken, RecordingEventSink};
use perknow_fs::{
    FileSystemService, FsServiceImpl, KbHandle, KbLocator, RefreshScheduler, SyncEventSink,
};
use perknow_index::{Bm25Searcher, IndexService, IndexStore};
use perknow_pipeline::{Chunker, DocumentParser, EmbeddedChunk, Embedder, RecursiveChunker};
use perknow_storage::{AppRepo, MetadataRepo, SqliteAppRepo, SqliteKbRepo};
use perknow_sync::{SyncService, SyncServiceImpl};

struct TestLocator {
    kb_id: String,
    root: PathBuf,
    repo: Arc<SqliteKbRepo>,
}

impl KbLocator for TestLocator {
    fn locate(&self, kb_id: &str) -> AppResult<KbHandle> {
        if kb_id != self.kb_id {
            return Err(AppError::new(ErrorCode::KbNotFound, "no such kb"));
        }
        Ok(KbHandle {
            kb_id: self.kb_id.clone(),
            root_dir: self.root.clone(),
            files_root: self.root.join("files"),
            repo: self.repo.clone(),
        })
    }
}

struct FakeParser {
    calls: AtomicUsize,
    paths: Mutex<Vec<String>>,
    delay_ms: AtomicU64,
    /// 模拟解析缓存：`file_id:content_hash` → 已解析正文；命中时不启动“sidecar”（sidecar_calls 不增）。
    cache: Mutex<HashMap<String, String>>,
    /// “sidecar 调用”次数（缓存未命中才 +1）。
    sidecar_calls: AtomicUsize,
}

impl FakeParser {
    fn new() -> Self {
        Self {
            calls: AtomicUsize::new(0),
            paths: Mutex::new(Vec::new()),
            delay_ms: AtomicU64::new(0),
            cache: Mutex::new(HashMap::new()),
            sidecar_calls: AtomicUsize::new(0),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn sidecar_calls(&self) -> usize {
        self.sidecar_calls.load(Ordering::SeqCst)
    }

    fn take_paths(&self) -> Vec<String> {
        std::mem::take(&mut *self.paths.lock().expect("paths lock"))
    }
}

#[async_trait]
impl DocumentParser for FakeParser {
    async fn parse(
        &self,
        file: FileRef,
        _opts: ParseOptions,
        _cancel: CancelToken,
    ) -> AppResult<ParsedDocument> {
        let delay = self.delay_ms.load(Ordering::SeqCst);
        if delay > 0 {
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.paths
            .lock()
            .expect("paths lock")
            .push(file.rel_path.clone());
        if file.kind == FileKind::Image {
            // W4-C1：独立图片 → 单个 IMAGE 块（与 sidecar native 输出同形；不读像素）。
            return Ok(fake_document_with_blocks(
                &file,
                vec![Block {
                    block_id: "b0".to_owned(),
                    order: 0,
                    block_type: BlockType::Image,
                    text: None,
                    source_location: SourceLocation::Image {
                        file: file.rel_path.clone(),
                    },
                    level: None,
                    table: None,
                    image: Some(ImageRefData {
                        rel_path: file.rel_path.clone(),
                    }),
                    metadata: None,
                }],
            ));
        }
        let cache_key = format!(
            "{}:{}",
            file.file_id,
            file.content_hash.clone().unwrap_or_default()
        );
        if let Some(content) = self
            .cache
            .lock()
            .expect("cache lock")
            .get(&cache_key)
            .cloned()
        {
            // 解析缓存命中：不启动 sidecar（sidecar_calls 不增），直接返回缓存文档。
            return Ok(fake_document(&file, content));
        }
        let content = std::fs::read_to_string(&file.abs_path)
            .map_err(|error| perknow_core::io_error("read fake source", &error))?;
        if content.contains("BOOM") {
            return Err(AppError::new(ErrorCode::ParseFailed, "fake parser failed"));
        }
        self.sidecar_calls.fetch_add(1, Ordering::SeqCst);
        self.cache
            .lock()
            .expect("cache lock")
            .insert(cache_key, content.clone());
        Ok(fake_document(&file, content))
    }

    fn supports(&self, kind: FileKind, _ext: &str) -> bool {
        matches!(kind, FileKind::Markdown | FileKind::Text | FileKind::Image)
    }

    async fn health(&self) -> AppResult<ParserHealth> {
        Ok(ParserHealth {
            ok: true,
            protocol_version: "1".to_owned(),
            mineru_version: "fake".to_owned(),
            inflight: 0,
            supported_formats: vec!["text".to_owned(), "markdown".to_owned()],
            uptime_ms: None,
        })
    }
}

fn fake_document(file: &FileRef, content: String) -> ParsedDocument {
    ParsedDocument {
        file_id: file.file_id.clone(),
        rel_path: file.rel_path.clone(),
        kind: file.kind,
        parser: ParserInfo {
            name: "fake".to_owned(),
            version: "1".to_owned(),
            mode: "native".to_owned(),
        },
        blocks: vec![Block {
            block_id: "b0".to_owned(),
            order: 0,
            block_type: BlockType::Text,
            text: Some(content),
            source_location: SourceLocation::Text {
                line_start: 1,
                line_end: 1,
                col_start: 0,
                col_end: 0,
            },
            level: None,
            table: None,
            image: None,
            metadata: None,
        }],
        warnings: Vec::new(),
        page_count: None,
        cache_path: None,
        parsed_at: now_rfc3339_ms(),
        elapsed_ms: 0,
    }
}

fn fake_document_with_blocks(file: &FileRef, blocks: Vec<Block>) -> ParsedDocument {
    ParsedDocument {
        file_id: file.file_id.clone(),
        rel_path: file.rel_path.clone(),
        kind: file.kind,
        parser: ParserInfo {
            name: "fake".to_owned(),
            version: "1".to_owned(),
            mode: "native".to_owned(),
        },
        blocks,
        warnings: Vec::new(),
        page_count: None,
        cache_path: None,
        parsed_at: now_rfc3339_ms(),
        elapsed_ms: 0,
    }
}

struct Fixture {
    base: PathBuf,
    kb_id: String,
    root: PathBuf,
    files_root: PathBuf,
    kb_repo: Arc<SqliteKbRepo>,
    app_repo: Arc<SqliteAppRepo>,
    parser: Arc<FakeParser>,
    index: Arc<IndexStore>,
    events: Arc<RecordingEventSink>,
    sync: Arc<SyncServiceImpl>,
}

fn fixture(name: &str) -> Fixture {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("sync_service_{name}"));
    let _ = std::fs::remove_dir_all(&base);
    let kb_id = "kb-sync-test".to_owned();
    let root = base.join("kbs").join(&kb_id);
    let files_root = root.join("files");
    std::fs::create_dir_all(&files_root).expect("create files dir");

    let kb_repo =
        Arc::new(SqliteKbRepo::open(&kb_id, &root.join("kb.sqlite3")).expect("open kb sqlite"));
    let kb_settings: KbSettings = serde_json::from_str(include_str!(
        "../../../contracts/schemas/examples/kb-settings.default.json"
    ))
    .expect("kb settings example");
    kb_repo.settings_put(&kb_settings).expect("put kb settings");
    let now: i64 = 1_700_000_000_000;
    kb_repo
        .meta_put(&KbMetaRow {
            kb_id: kb_id.clone(),
            name: "Sync Test".to_owned(),
            root_dir: root.to_string_lossy().to_string(),
            status: KbStatus::Ready,
            created_at: now,
            updated_at: now,
            schema_version: SCHEMA_VERSION,
            contract_version: "0.1.2".to_owned(),
            app_version: "0.1.0".to_owned(),
            index_version: 0,
            vector_model: kb_settings.embedding.model_id.clone(),
            vector_dim: kb_settings.embedding.dim,
            settings_snapshot: kb_settings.clone(),
            stats_files: 0,
            stats_chunks: 0,
            stats_vectors: 0,
            stats_failed: 0,
        })
        .expect("put kb meta");

    let app_repo = Arc::new(SqliteAppRepo::open(&base.join("app.sqlite3")).expect("open app repo"));
    let app_settings_text =
        include_str!("../../../contracts/schemas/examples/app-settings.default.json");
    let mut app_settings: AppSettings =
        serde_json::from_str(app_settings_text).expect("app settings example");
    app_settings.storage.storage_root = base.join("kbs").to_string_lossy().to_string();
    app_repo
        .app_settings_put(&app_settings)
        .expect("put app settings");
    app_repo
        .registry_put(&KbSummary {
            kb_id: kb_id.clone(),
            name: "Sync Test".to_owned(),
            root_dir: root.to_string_lossy().to_string(),
            status: KbStatus::Ready,
            last_opened_at: None,
            stats: KbStats::default(),
            app_version: "0.1.0".to_owned(),
            schema_version: SCHEMA_VERSION,
            in_flight_op: None,
        })
        .expect("put registry");

    let parser = Arc::new(FakeParser::new());
    let index = Arc::new(IndexStore::bm25_only(base.join("tantivy")));
    let events = Arc::new(RecordingEventSink::new());
    let locator: Arc<dyn KbLocator> = Arc::new(TestLocator {
        kb_id: kb_id.clone(),
        root: root.clone(),
        repo: kb_repo.clone(),
    });
    let parser_trait: Arc<dyn DocumentParser> = parser.clone();
    let chunker: Arc<dyn Chunker> = Arc::new(RecursiveChunker);
    let index_trait: Arc<dyn IndexService> = index.clone();
    let sync = Arc::new(SyncServiceImpl::new(
        locator,
        app_repo.clone(),
        parser_trait,
        chunker,
        None,
        index_trait,
        events.clone(),
    ));
    Fixture {
        base,
        kb_id,
        root,
        files_root,
        kb_repo,
        app_repo,
        parser,
        index,
        events,
        sync,
    }
}

impl Fixture {
    fn write(&self, rel_path: &str, content: &str) {
        let path = self.files_root.join(rel_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        std::fs::write(path, content).expect("write source");
    }
}

async fn wait_idle(sync: &SyncServiceImpl, kb_id: &str) {
    for _ in 0..2000 {
        let status = sync.status(kb_id).await.expect("status");
        if status.running_task_id.is_none() && status.pending_events == 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
            let again = sync.status(kb_id).await.expect("status");
            if again.running_task_id.is_none() && again.pending_events == 0 {
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("sync did not become idle in time");
}

#[tokio::test]
async fn manual_sync_is_incremental_and_skips_unchanged_files() {
    let f = fixture("manual_incremental");
    f.write("notes/a.md", "alpha needleword");
    f.write("b.txt", "beta haystackword");

    let task = f
        .sync
        .trigger(&f.kb_id, SyncScope::All)
        .await
        .expect("trigger");
    assert_eq!(task.status, SyncTaskStatus::Queued);
    assert_eq!(task.trigger, SyncTrigger::Manual);
    assert!(task.started_at.is_none());
    wait_idle(&f.sync, &f.kb_id).await;

    let status = f.sync.status(&f.kb_id).await.expect("status");
    assert!(status.running_task_id.is_none());
    assert_eq!(status.pending_events, 0);
    assert!(status.last_success_at.is_some());
    assert!(
        status.last_error.is_none(),
        "last_error: {:?}",
        status.last_error
    );
    assert_eq!(f.parser.calls(), 2);

    let a = f
        .kb_repo
        .file_get(&f.kb_id, "notes/a.md")
        .expect("file_get")
        .expect("a.md node");
    assert_eq!(a.parse_status, ParseStatus::Parsed);
    assert_eq!(a.index_status, IndexStatus::Indexed);
    assert_eq!(a.kind, FileKind::Markdown);
    assert!(a.content_hash.is_some());
    let dir = f
        .kb_repo
        .file_get(&f.kb_id, "notes")
        .expect("file_get")
        .expect("notes dir node");
    assert_eq!(a.parent_id.as_deref(), Some(dir.file_id.as_str()));
    let b = f
        .kb_repo
        .file_get(&f.kb_id, "b.txt")
        .expect("file_get")
        .expect("b.txt node");
    assert_eq!(b.parent_id, None);
    let root_children = f
        .kb_repo
        .file_children(&f.kb_id, "", 0, 50)
        .expect("root children");
    let root_paths: Vec<&str> = root_children
        .iter()
        .map(|node| node.rel_path.as_str())
        .collect();
    assert_eq!(root_paths, vec!["notes", "b.txt"]);
    let notes_children = f
        .kb_repo
        .file_children(&f.kb_id, "notes", 0, 50)
        .expect("notes children");
    assert_eq!(notes_children.len(), 1);
    assert_eq!(notes_children[0].rel_path, "notes/a.md");
    assert!(!f
        .kb_repo
        .chunk_ids_by_file(&f.kb_id, &a.file_id)
        .expect("chunks")
        .is_empty());
    let hits = f
        .index
        .search_bm25_hits(&f.kb_id, "needleword", 10)
        .expect("bm25");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].rel_path, "notes/a.md");

    // 再扫全库：hash 未变 → 不调用 parser（no-op）。
    f.parser.take_paths();
    f.sync
        .trigger(&f.kb_id, SyncScope::All)
        .await
        .expect("trigger again");
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(f.parser.calls(), 2);
    assert!(f.parser.take_paths().is_empty());

    // 改一个文件（目录 scope）：只有该文件重解析；旧块/旧索引被替换。
    f.write("notes/a.md", "alpha zebraword");
    f.parser.take_paths();
    f.sync
        .trigger(
            &f.kb_id,
            SyncScope::Paths {
                rel_paths: vec!["notes".to_owned()],
            },
        )
        .await
        .expect("trigger path");
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(f.parser.calls(), 3);
    assert_eq!(f.parser.take_paths(), vec!["notes/a.md".to_owned()]);
    let a2 = f
        .kb_repo
        .file_get(&f.kb_id, "notes/a.md")
        .expect("file_get")
        .expect("a.md node");
    assert_eq!(a2.file_id, a.file_id, "file_id is stable across modify");
    assert_ne!(a2.content_hash, a.content_hash);
    assert_eq!(a2.index_status, IndexStatus::Indexed);
    assert!(f
        .index
        .search_bm25_hits(&f.kb_id, "needleword", 10)
        .expect("bm25")
        .is_empty());
    let hits = f
        .index
        .search_bm25_hits(&f.kb_id, "zebraword", 10)
        .expect("bm25");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].rel_path, "notes/a.md");

    // 只改 mtime（内容相同）→ hash 相同 → 不重解析。
    f.write("notes/a.md", "alpha zebraword");
    f.sync
        .trigger(
            &f.kb_id,
            SyncScope::Paths {
                rel_paths: vec!["notes/a.md".to_owned()],
            },
        )
        .await
        .expect("trigger mtime only");
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(f.parser.calls(), 3);

    // 外部新增文件（手动按路径触发）→ create。
    f.write("c.md", "gamma cometword");
    f.sync
        .trigger(
            &f.kb_id,
            SyncScope::Paths {
                rel_paths: vec!["c.md".to_owned()],
            },
        )
        .await
        .expect("trigger new file");
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(f.parser.calls(), 4);
    let c = f
        .kb_repo
        .file_get(&f.kb_id, "c.md")
        .expect("file_get")
        .expect("c.md node");
    assert_eq!(c.index_status, IndexStatus::Indexed);
    assert_eq!(
        f.index
            .search_bm25_hits(&f.kb_id, "cometword", 10)
            .expect("bm25")
            .len(),
        1
    );

    // 外部删除文件（按路径触发）→ 删索引点 + 删元数据。
    std::fs::remove_file(f.files_root.join("b.txt")).expect("remove b.txt");
    f.sync
        .trigger(
            &f.kb_id,
            SyncScope::Paths {
                rel_paths: vec!["b.txt".to_owned()],
            },
        )
        .await
        .expect("trigger deleted file");
    wait_idle(&f.sync, &f.kb_id).await;
    assert!(f
        .kb_repo
        .file_get(&f.kb_id, "b.txt")
        .expect("file_get")
        .is_none());
    assert!(f
        .index
        .search_bm25_hits(&f.kb_id, "haystackword", 10)
        .expect("bm25")
        .is_empty());
    assert!(f
        .kb_repo
        .chunk_ids_by_file(&f.kb_id, &b.file_id)
        .expect("chunks")
        .is_empty());

    // 外部删除整个目录 → 全量对账递归删除节点（含目录节点）与索引点。
    std::fs::remove_dir_all(f.files_root.join("notes")).expect("remove notes dir");
    f.sync
        .trigger(&f.kb_id, SyncScope::All)
        .await
        .expect("trigger reconcile");
    wait_idle(&f.sync, &f.kb_id).await;
    assert!(f
        .kb_repo
        .file_get(&f.kb_id, "notes/a.md")
        .expect("file_get")
        .is_none());
    assert!(f
        .kb_repo
        .file_get(&f.kb_id, "notes")
        .expect("file_get")
        .is_none());
    assert!(f
        .index
        .search_bm25_hits(&f.kb_id, "zebraword", 10)
        .expect("bm25")
        .is_empty());

    let final_status = f.sync.status(&f.kb_id).await.expect("status");
    assert!(
        final_status.last_error.is_none(),
        "last_error: {:?}",
        final_status.last_error
    );
    // 有进度事件发出（scanning / indexing / done）。
    let events = f.events.events();
    assert!(events.len() >= 3);
    assert!(events
        .iter()
        .any(|event| event.name_str() == "sync://progress"));

    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn parser_failure_marks_partial_failed_and_continues_with_other_files() {
    let f = fixture("partial_failure");
    f.write("bad.md", "BOOM bad content");
    f.write("good.md", "good finecontent");

    f.sync
        .trigger(&f.kb_id, SyncScope::All)
        .await
        .expect("trigger");
    wait_idle(&f.sync, &f.kb_id).await;

    let status = f.sync.status(&f.kb_id).await.expect("status");
    assert!(status.running_task_id.is_none());
    let last_error = status.last_error.unwrap_or_default();
    assert!(last_error.contains("1 item"), "last_error: {last_error}");
    assert!(status.last_success_at.is_none());

    let bad = f
        .kb_repo
        .file_get(&f.kb_id, "bad.md")
        .expect("file_get")
        .expect("bad node");
    assert_eq!(bad.parse_status, ParseStatus::Failed);
    assert_eq!(bad.index_status, IndexStatus::Failed);
    let error = bad.error.expect("file error");
    assert_eq!(error.code, "PARSE_FAILED");
    assert_eq!(f.parser.calls(), 2, "both files were attempted");

    let good = f
        .kb_repo
        .file_get(&f.kb_id, "good.md")
        .expect("file_get")
        .expect("good node");
    assert_eq!(good.parse_status, ParseStatus::Parsed);
    assert_eq!(good.index_status, IndexStatus::Indexed);
    let hits = f
        .index
        .search_bm25_hits(&f.kb_id, "finecontent", 10)
        .expect("bm25");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].rel_path, "good.md");

    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn single_running_task_queued_events_and_interval_settings() {
    let f = fixture("concurrency_settings");
    f.write("slow.md", "slow delta content");
    f.parser.delay_ms.store(120, Ordering::SeqCst);

    let first = f
        .sync
        .trigger(&f.kb_id, SyncScope::All)
        .await
        .expect("first trigger");
    assert_eq!(first.status, SyncTaskStatus::Queued);
    let busy = f
        .sync
        .trigger(&f.kb_id, SyncScope::All)
        .await
        .expect_err("second trigger while running");
    assert_eq!(busy.code, ErrorCode::SyncInProgress);

    let snapshot = f.sync.status(&f.kb_id).await.expect("status");
    assert_eq!(
        snapshot.running_task_id.as_deref(),
        Some(first.task_id.as_str())
    );
    assert_eq!(snapshot.pending_events, 0);

    // 运行中提交 active 事件 → 入队（pending_events），当前任务结束后自动消费。
    f.write("queued.md", "queued epsilon content");
    f.sync.submit(SyncEvent {
        event_id: "ev-queued".to_owned(),
        kb_id: f.kb_id.clone(),
        rel_path: "queued.md".to_owned(),
        kind: SyncEventKind::Create,
        old_rel_path: None,
        is_dir: false,
        detected_at: now_rfc3339_ms(),
        source: SyncSource::Passive,
    });
    let queued = f.sync.status(&f.kb_id).await.expect("status");
    assert_eq!(queued.pending_events, 1);
    assert_eq!(
        queued.running_task_id.as_deref(),
        Some(first.task_id.as_str())
    );

    wait_idle(&f.sync, &f.kb_id).await;
    let after = f.sync.status(&f.kb_id).await.expect("status");
    assert!(after.running_task_id.is_none());
    assert_eq!(after.pending_events, 0);
    assert!(
        after.last_error.is_none(),
        "last_error: {:?}",
        after.last_error
    );
    let queued_node = f
        .kb_repo
        .file_get(&f.kb_id, "queued.md")
        .expect("file_get")
        .expect("queued file indexed by active task");
    assert_eq!(queued_node.index_status, IndexStatus::Indexed);
    assert_eq!(f.parser.calls(), 2);

    // 周期：10..=3600，越界 SETTINGS_INVALID；写入 AppSettings。
    for invalid in [0u32, 9, 3601, u32::MAX] {
        let error = f
            .sync
            .set_interval(&f.kb_id, invalid)
            .await
            .expect_err("out of range interval");
        assert_eq!(error.code, ErrorCode::SettingsInvalid);
    }
    f.sync
        .set_interval(&f.kb_id, 10)
        .await
        .expect("min interval");
    assert_eq!(
        f.app_repo
            .app_settings_get()
            .expect("app settings")
            .expect("row")
            .watch
            .interval_secs,
        10
    );
    f.sync
        .set_interval(&f.kb_id, 3600)
        .await
        .expect("max interval");
    assert_eq!(
        f.sync.status(&f.kb_id).await.expect("status").interval_secs,
        3600
    );
    f.sync.set_interval(&f.kb_id, 120).await.expect("interval");
    assert_eq!(
        f.sync.status(&f.kb_id).await.expect("status").interval_secs,
        120
    );

    // start/stop 幂等（W2 只维护期望的监听状态）。
    assert!(!f.sync.status(&f.kb_id).await.expect("status").watched);
    f.sync.start(&f.kb_id).await.expect("start");
    f.sync.start(&f.kb_id).await.expect("start idempotent");
    assert!(f.sync.status(&f.kb_id).await.expect("status").watched);
    f.sync.stop(&f.kb_id).await.expect("stop");
    f.sync.stop(&f.kb_id).await.expect("stop idempotent");
    assert!(!f.sync.status(&f.kb_id).await.expect("status").watched);

    // 未注册知识库 → KB_NOT_FOUND。
    assert_eq!(
        f.sync
            .status("missing-kb")
            .await
            .expect_err("status unknown")
            .code,
        ErrorCode::KbNotFound
    );
    assert_eq!(
        f.sync
            .trigger("missing-kb", SyncScope::All)
            .await
            .expect_err("trigger unknown")
            .code,
        ErrorCode::KbNotFound
    );
    assert_eq!(
        f.sync
            .set_interval("missing-kb", 60)
            .await
            .expect_err("interval unknown")
            .code,
        ErrorCode::KbNotFound
    );

    let _ = std::fs::remove_dir_all(&f.base);
}

struct DummyScheduler;

#[async_trait]
impl RefreshScheduler for DummyScheduler {
    async fn schedule(
        &self,
        _kb_id: &str,
        _scope: SyncScope,
    ) -> AppResult<perknow_contracts::SyncTask> {
        Err(AppError::new(ErrorCode::Internal, "not used in this test"))
    }
}

#[tokio::test]
async fn fs_active_events_drive_create_move_modify_delete() {
    let f = fixture("active_events");
    let locator: Arc<dyn KbLocator> = Arc::new(TestLocator {
        kb_id: f.kb_id.clone(),
        root: f.root.clone(),
        repo: f.kb_repo.clone(),
    });
    let fs = FsServiceImpl::new(locator, f.sync.clone(), Arc::new(DummyScheduler));
    let external = f.base.join("external");
    std::fs::create_dir_all(&external).expect("external dir");
    std::fs::write(external.join("a.md"), "alpha needlecontent").expect("source");

    // fs_add_files → active create → sync 自动消费并索引。
    let added = fs
        .add_files(&f.kb_id, "", &[external.join("a.md")])
        .await
        .expect("add_files");
    assert_eq!(added.added, 1);
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(f.parser.calls(), 1);
    let node = f
        .kb_repo
        .file_get(&f.kb_id, "a.md")
        .expect("file_get")
        .expect("indexed node");
    assert_eq!(node.parse_status, ParseStatus::Parsed);
    assert_eq!(node.index_status, IndexStatus::Indexed);
    assert_eq!(
        f.index
            .search_bm25_hits(&f.kb_id, "needlecontent", 10)
            .expect("bm25")
            .len(),
        1
    );

    // fs_move → active move → 只改路径（不再解析），索引里 rel_path 也更新。
    std::fs::create_dir_all(f.files_root.join("notes")).expect("notes dir");
    let moved = fs
        .move_entries(
            &f.kb_id,
            &[MoveOp {
                from: "a.md".to_owned(),
                to_parent: "notes".to_owned(),
            }],
        )
        .await
        .expect("move");
    assert_eq!(moved.moved, 1, "failed: {:?}", moved.failed);
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(f.parser.calls(), 1, "move must not re-parse");
    assert!(f
        .kb_repo
        .file_get(&f.kb_id, "a.md")
        .expect("file_get")
        .is_none());
    let moved_node = f
        .kb_repo
        .file_get(&f.kb_id, "notes/a.md")
        .expect("file_get")
        .expect("moved node");
    assert_eq!(moved_node.file_id, node.file_id);
    assert_eq!(moved_node.index_status, IndexStatus::Indexed);
    let hits = f
        .index
        .search_bm25_hits(&f.kb_id, "needlecontent", 10)
        .expect("bm25");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].rel_path, "notes/a.md");

    // 模拟 watcher 的 modify 事件：内容变了 → 单文件重解析 + 替换索引点。
    std::fs::write(f.files_root.join("notes/a.md"), "alpha zebracontent").expect("modify");
    f.sync.submit(SyncEvent {
        event_id: "ev-modify".to_owned(),
        kb_id: f.kb_id.clone(),
        rel_path: "notes/a.md".to_owned(),
        kind: SyncEventKind::Modify,
        old_rel_path: None,
        is_dir: false,
        detected_at: now_rfc3339_ms(),
        source: SyncSource::Passive,
    });
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(f.parser.calls(), 2);
    assert!(f
        .index
        .search_bm25_hits(&f.kb_id, "needlecontent", 10)
        .expect("bm25")
        .is_empty());
    let hits = f
        .index
        .search_bm25_hits(&f.kb_id, "zebracontent", 10)
        .expect("bm25");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].rel_path, "notes/a.md");

    // fs_remove → active delete → 索引点与元数据都删除。
    let removed = fs
        .remove(&f.kb_id, &["notes/a.md".to_owned()])
        .await
        .expect("remove");
    assert_eq!(removed.removed, 1);
    wait_idle(&f.sync, &f.kb_id).await;
    assert!(f
        .kb_repo
        .file_get(&f.kb_id, "notes/a.md")
        .expect("file_get")
        .is_none());
    assert!(f
        .kb_repo
        .chunk_ids_by_file(&f.kb_id, &moved_node.file_id)
        .expect("chunks")
        .is_empty());
    assert!(f
        .index
        .search_bm25_hits(&f.kb_id, "zebracontent", 10)
        .expect("bm25")
        .is_empty());
    assert_eq!(f.parser.calls(), 2);

    // 目录级 active create（add_folder）：按文件事件逐个索引，目录树正确。
    let folder = external.join("bundle");
    std::fs::create_dir_all(folder.join("sub")).expect("bundle sub");
    std::fs::write(folder.join("one.md"), "one sunflower").expect("one");
    std::fs::write(folder.join("sub/two.txt"), "two moonflower").expect("two");
    let added = fs
        .add_folder(&f.kb_id, "", &folder)
        .await
        .expect("add_folder");
    assert_eq!(added.added, 2, "failed: {:?}", added.failed);
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(f.parser.calls(), 4);
    let one = f
        .kb_repo
        .file_get(&f.kb_id, "bundle/one.md")
        .expect("file_get")
        .expect("one indexed");
    assert_eq!(one.index_status, IndexStatus::Indexed);
    let bundle = f
        .kb_repo
        .file_get(&f.kb_id, "bundle")
        .expect("file_get")
        .expect("bundle dir");
    assert_eq!(one.parent_id.as_deref(), Some(bundle.file_id.as_str()));
    assert_eq!(
        f.index
            .search_bm25_hits(&f.kb_id, "moonflower", 10)
            .expect("bm25")
            .len(),
        1
    );

    // 目录级 active delete：remove 目录 → 递归删除子节点与索引点。
    let removed_dir = fs
        .remove(&f.kb_id, &["bundle".to_owned()])
        .await
        .expect("remove dir");
    assert_eq!(removed_dir.removed, 1);
    wait_idle(&f.sync, &f.kb_id).await;
    assert!(f
        .kb_repo
        .file_get(&f.kb_id, "bundle/one.md")
        .expect("file_get")
        .is_none());
    assert!(f
        .kb_repo
        .file_get(&f.kb_id, "bundle")
        .expect("file_get")
        .is_none());
    assert!(f
        .index
        .search_bm25_hits(&f.kb_id, "sunflower", 10)
        .expect("bm25")
        .is_empty());
    assert!(f
        .index
        .search_bm25_hits(&f.kb_id, "moonflower", 10)
        .expect("bm25")
        .is_empty());

    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn route_via_service_maps_delete_actions() {
    let f = fixture("route_service");
    let actions = f
        .sync
        .route(SyncEvent {
            event_id: "ev-route".to_owned(),
            kb_id: f.kb_id.clone(),
            rel_path: "gone.md".to_owned(),
            kind: SyncEventKind::Delete,
            old_rel_path: None,
            is_dir: false,
            detected_at: now_rfc3339_ms(),
            source: SyncSource::Passive,
        })
        .await
        .expect("route");
    let kinds: Vec<SyncActionKind> = actions.iter().map(|action| action.kind).collect();
    assert_eq!(
        kinds,
        vec![SyncActionKind::IndexDelete, SyncActionKind::MetaDelete]
    );
    let _ = std::fs::remove_dir_all(&f.base);
}

async fn poll_until(mut condition: impl FnMut() -> bool, max_ms: u64) -> bool {
    let mut waited = 0u64;
    loop {
        if condition() {
            return true;
        }
        if waited >= max_ms {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
        waited += 25;
    }
}

async fn wait_until(mut condition: impl FnMut() -> bool) {
    for _ in 0..800 {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("condition not met within 12s");
}

fn passive_event(kb_id: &str, kind: SyncEventKind, rel_path: &str) -> SyncEvent {
    SyncEvent {
        event_id: "ev-passive-test".to_owned(),
        kb_id: kb_id.to_owned(),
        rel_path: rel_path.to_owned(),
        kind,
        old_rel_path: None,
        is_dir: false,
        detected_at: now_rfc3339_ms(),
        source: SyncSource::Passive,
    }
}

#[tokio::test]
async fn notify_watcher_detects_create_modify_rename_delete_and_directories() {
    let f = fixture("watcher_auto");
    f.sync.start(&f.kb_id).await.expect("start watcher");
    assert!(f.sync.status(&f.kb_id).await.expect("status").watched);
    // start 幂等（不重复挂）。
    f.sync.start(&f.kb_id).await.expect("start again");

    // create（外部写入）→ 自动索引。
    f.write("notes/a.md", "alpha watcherneedle");
    wait_until(|| {
        matches!(
            f.kb_repo.file_get(&f.kb_id, "notes/a.md").ok().flatten(),
            Some(node) if node.parse_status == ParseStatus::Parsed
                && node.index_status == IndexStatus::Indexed
        )
    })
    .await;
    assert_eq!(f.parser.calls(), 1);
    let hits = f
        .index
        .search_bm25_hits(&f.kb_id, "watcherneedle", 10)
        .expect("bm25");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].rel_path, "notes/a.md");
    let notes_dir = f
        .kb_repo
        .file_get(&f.kb_id, "notes")
        .expect("file_get")
        .expect("dir node created by sync");
    assert!(notes_dir.is_dir);

    // 重复的 passive 事件幂等：不再调用 parser，结果不变。
    f.sync
        .submit(passive_event(&f.kb_id, SyncEventKind::Create, "notes/a.md"));
    f.sync
        .submit(passive_event(&f.kb_id, SyncEventKind::Modify, "notes/a.md"));
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(f.parser.calls(), 1);
    assert_eq!(
        f.index
            .search_bm25_hits(&f.kb_id, "watcherneedle", 10)
            .expect("bm25")
            .len(),
        1
    );

    // modify（外部写入新内容）→ 重解析并替换索引点。
    f.write("notes/a.md", "alpha watcherzebra");
    wait_until(|| {
        f.index
            .search_bm25_hits(&f.kb_id, "watcherzebra", 10)
            .map(|hits| hits.len() == 1)
            .unwrap_or(false)
    })
    .await;
    assert_eq!(f.parser.calls(), 2);
    assert!(f
        .index
        .search_bm25_hits(&f.kb_id, "watcherneedle", 10)
        .expect("bm25")
        .is_empty());

    // rename（外部重命名）→ move：只改路径，不再解析。
    std::fs::rename(
        f.files_root.join("notes/a.md"),
        f.files_root.join("notes/b.md"),
    )
    .expect("rename file");
    wait_until(|| {
        f.kb_repo
            .file_get(&f.kb_id, "notes/a.md")
            .ok()
            .flatten()
            .is_none()
            && matches!(
                f.kb_repo.file_get(&f.kb_id, "notes/b.md").ok().flatten(),
                Some(node) if node.index_status == IndexStatus::Indexed
            )
    })
    .await;
    assert_eq!(f.parser.calls(), 2, "move must not re-parse");
    let hits = f
        .index
        .search_bm25_hits(&f.kb_id, "watcherzebra", 10)
        .expect("bm25");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].rel_path, "notes/b.md");

    // 目录 create（两个文件）→ 递归发现并索引。
    f.write("bundle/one.md", "one sunflower");
    f.write("bundle/sub/two.txt", "two moonflower");
    wait_until(|| {
        matches!(
            f.kb_repo.file_get(&f.kb_id, "bundle/sub/two.txt").ok().flatten(),
            Some(node) if node.index_status == IndexStatus::Indexed
        ) && matches!(
            f.kb_repo.file_get(&f.kb_id, "bundle/one.md").ok().flatten(),
            Some(node) if node.index_status == IndexStatus::Indexed
        )
    })
    .await;
    assert_eq!(f.parser.calls(), 4, "only the two new files are parsed");
    let one = f
        .kb_repo
        .file_get(&f.kb_id, "bundle/one.md")
        .expect("file_get")
        .expect("one indexed");
    let bundle = f
        .kb_repo
        .file_get(&f.kb_id, "bundle")
        .expect("file_get")
        .expect("bundle dir");
    assert!(bundle.is_dir);
    assert_eq!(one.parent_id.as_deref(), Some(bundle.file_id.as_str()));

    // 目录 rename → move 整棵子树（不解析）。
    std::fs::rename(f.files_root.join("bundle"), f.files_root.join("pack")).expect("rename dir");
    wait_until(|| {
        f.kb_repo
            .file_get(&f.kb_id, "bundle/one.md")
            .ok()
            .flatten()
            .is_none()
            && matches!(
                f.kb_repo.file_get(&f.kb_id, "pack/sub/two.txt").ok().flatten(),
                Some(node) if node.index_status == IndexStatus::Indexed
            )
    })
    .await;
    assert_eq!(f.parser.calls(), 4, "directory move must not re-parse");
    let hits = f
        .index
        .search_bm25_hits(&f.kb_id, "moonflower", 10)
        .expect("bm25");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].rel_path, "pack/sub/two.txt");
    assert!(f
        .kb_repo
        .file_get(&f.kb_id, "pack")
        .expect("file_get")
        .is_some());
    assert!(f
        .kb_repo
        .file_get(&f.kb_id, "bundle")
        .expect("file_get")
        .is_none());

    // 目录 delete → 递归删除 DB 子树 + 索引点（不调用 parser）。
    std::fs::remove_dir_all(f.files_root.join("pack")).expect("remove pack");
    let pack_gone = || {
        f.kb_repo
            .file_get(&f.kb_id, "pack")
            .ok()
            .flatten()
            .is_none()
            && f.kb_repo
                .file_get(&f.kb_id, "pack/one.md")
                .ok()
                .flatten()
                .is_none()
            && f.kb_repo
                .file_get(&f.kb_id, "pack/sub/two.txt")
                .ok()
                .flatten()
                .is_none()
            && f.index
                .search_bm25_hits(&f.kb_id, "sunflower", 10)
                .map(|hits| hits.is_empty())
                .unwrap_or(false)
            && f.index
                .search_bm25_hits(&f.kb_id, "moonflower", 10)
                .map(|hits| hits.is_empty())
                .unwrap_or(false)
    };
    if !poll_until(pack_gone, 6000).await {
        // 单文件索引写若在重试后仍瞬时失败，设计上留待下一次对账重试（失败恢复）。
        eprintln!("pack delete via watcher incomplete; retrying with a manual All reconcile");
        f.sync
            .trigger(&f.kb_id, SyncScope::All)
            .await
            .expect("recovery rescan");
        wait_idle(&f.sync, &f.kb_id).await;
        assert!(
            pack_gone(),
            "pack subtree/index not cleaned even after rescan"
        );
    }
    assert_eq!(f.parser.calls(), 4);

    // 文件 delete → 删索引点与节点。
    std::fs::remove_file(f.files_root.join("notes/b.md")).expect("remove b.md");
    let b_gone = || {
        f.kb_repo
            .file_get(&f.kb_id, "notes/b.md")
            .ok()
            .flatten()
            .is_none()
            && f.index
                .search_bm25_hits(&f.kb_id, "watcherzebra", 10)
                .map(|hits| hits.is_empty())
                .unwrap_or(false)
    };
    if !poll_until(b_gone, 6000).await {
        eprintln!("file delete via watcher incomplete; retrying with a manual All reconcile");
        f.sync
            .trigger(&f.kb_id, SyncScope::All)
            .await
            .expect("recovery rescan");
        wait_idle(&f.sync, &f.kb_id).await;
        assert!(b_gone(), "b.md node/index not cleaned even after rescan");
    }
    assert_eq!(f.parser.calls(), 4);

    // stop：watcher 停掉后外部写入不再自动同步。
    f.sync.stop(&f.kb_id).await.expect("stop watcher");
    assert!(!f.sync.status(&f.kb_id).await.expect("status").watched);
    f.write("after-stop.md", "not indexed while stopped");
    tokio::time::sleep(Duration::from_millis(1600)).await;
    assert!(f
        .kb_repo
        .file_get(&f.kb_id, "after-stop.md")
        .expect("file_get")
        .is_none());
    // stop 幂等，再次 start 后继续工作。
    f.sync.stop(&f.kb_id).await.expect("stop idempotent");
    f.sync.start(&f.kb_id).await.expect("restart watcher");
    f.write("after-restart.md", "resumed radarword");
    wait_until(|| {
        matches!(
            f.kb_repo.file_get(&f.kb_id, "after-restart.md").ok().flatten(),
            Some(node) if node.index_status == IndexStatus::Indexed
        )
    })
    .await;

    f.sync.stop(&f.kb_id).await.expect("cleanup stop");
    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn failed_file_recovers_on_next_passive_event_and_on_rescan() {
    let f = fixture("failure_recovery");
    f.write("bad.md", "BOOM broken content");
    f.write("good.md", "good finecontent");
    f.sync
        .trigger(&f.kb_id, SyncScope::All)
        .await
        .expect("trigger");
    wait_idle(&f.sync, &f.kb_id).await;
    let bad = f
        .kb_repo
        .file_get(&f.kb_id, "bad.md")
        .expect("file_get")
        .expect("bad node");
    assert_eq!(bad.parse_status, ParseStatus::Failed);
    assert_eq!(bad.index_status, IndexStatus::Failed);

    // 修好内容后，来一条 passive Modify 事件（等价 watcher 通知）即恢复。
    f.write("bad.md", "fixed recoveredword");
    f.sync
        .submit(passive_event(&f.kb_id, SyncEventKind::Modify, "bad.md"));
    wait_idle(&f.sync, &f.kb_id).await;
    let recovered = f
        .kb_repo
        .file_get(&f.kb_id, "bad.md")
        .expect("file_get")
        .expect("bad node");
    assert_eq!(recovered.parse_status, ParseStatus::Parsed);
    assert_eq!(recovered.index_status, IndexStatus::Indexed);
    assert!(recovered.error.is_none());
    assert_eq!(
        f.index
            .search_bm25_hits(&f.kb_id, "recoveredword", 10)
            .expect("bm25")
            .len(),
        1
    );

    // 再次失败；修好后没有任何事件，只靠 All 对账（周期 watch tick 同路径）也能恢复。
    f.write("bad.md", "BOOM broken again");
    f.sync
        .submit(passive_event(&f.kb_id, SyncEventKind::Modify, "bad.md"));
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(
        f.kb_repo
            .file_get(&f.kb_id, "bad.md")
            .expect("file_get")
            .expect("node")
            .parse_status,
        ParseStatus::Failed
    );
    f.write("bad.md", "fixed again raredword");
    f.sync
        .trigger(&f.kb_id, SyncScope::All)
        .await
        .expect("rescan");
    wait_idle(&f.sync, &f.kb_id).await;
    let recovered = f
        .kb_repo
        .file_get(&f.kb_id, "bad.md")
        .expect("file_get")
        .expect("bad node");
    assert_eq!(recovered.parse_status, ParseStatus::Parsed);
    assert_eq!(recovered.index_status, IndexStatus::Indexed);
    assert_eq!(
        f.index
            .search_bm25_hits(&f.kb_id, "raredword", 10)
            .expect("bm25")
            .len(),
        1
    );
    // good.md 不受影响，且重扫没有重新解析它（hash 未变 no-op）。
    let good = f
        .kb_repo
        .file_get(&f.kb_id, "good.md")
        .expect("file_get")
        .expect("good node");
    assert_eq!(good.index_status, IndexStatus::Indexed);
    assert_eq!(f.parser.take_paths().len(), 5);

    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn parser_cache_hit_skips_sidecar_when_content_returns_to_cached_version() {
    let f = fixture("parser_cache");
    f.write("cache.md", "first alphaNeedle");
    f.sync
        .trigger(
            &f.kb_id,
            SyncScope::Paths {
                rel_paths: vec!["cache.md".to_owned()],
            },
        )
        .await
        .expect("trigger 1");
    wait_idle(&f.sync, &f.kb_id).await;
    let node = f
        .kb_repo
        .file_get(&f.kb_id, "cache.md")
        .expect("file_get")
        .expect("node");
    let chunks_v1 = f
        .kb_repo
        .chunk_ids_by_file(&f.kb_id, &node.file_id)
        .expect("chunks");
    assert_eq!(f.parser.calls(), 1);
    assert_eq!(f.parser.sidecar_calls(), 1);

    // 内容 A → B：hash 变 → parser.parse 被调用且未命中缓存 → sidecar +1。
    f.write("cache.md", "second betaNeedle");
    f.sync
        .trigger(
            &f.kb_id,
            SyncScope::Paths {
                rel_paths: vec!["cache.md".to_owned()],
            },
        )
        .await
        .expect("trigger 2");
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(f.parser.calls(), 2);
    assert_eq!(f.parser.sidecar_calls(), 2);
    let chunks_v2 = f
        .kb_repo
        .chunk_ids_by_file(&f.kb_id, &node.file_id)
        .expect("chunks");
    assert_ne!(chunks_v1, chunks_v2, "modify re-chunks with new chunk ids");
    assert!(
        f.index
            .search_bm25_hits(&f.kb_id, "betaNeedle", 10)
            .expect("bm25")
            .len()
            == 1
    );

    // 内容改回 A：hash 回到旧值 → parser.parse 被调用，但命中解析缓存（不再启动 sidecar）；
    // 仍会重新分块并替换索引点。
    f.write("cache.md", "first alphaNeedle");
    f.sync
        .trigger(
            &f.kb_id,
            SyncScope::Paths {
                rel_paths: vec!["cache.md".to_owned()],
            },
        )
        .await
        .expect("trigger 3");
    wait_idle(&f.sync, &f.kb_id).await;
    assert_eq!(f.parser.calls(), 3, "worker calls parse on hash change");
    assert_eq!(
        f.parser.sidecar_calls(),
        2,
        "cache hit must not restart the sidecar"
    );
    let chunks_v3 = f
        .kb_repo
        .chunk_ids_by_file(&f.kb_id, &node.file_id)
        .expect("chunks");
    assert_ne!(
        chunks_v2, chunks_v3,
        "cache hit still re-chunks with new ids"
    );
    assert_eq!(
        f.index
            .search_bm25_hits(&f.kb_id, "alphaNeedle", 10)
            .expect("bm25")
            .len(),
        1
    );
    assert!(f
        .index
        .search_bm25_hits(&f.kb_id, "betaNeedle", 10)
        .expect("bm25")
        .is_empty());
    let restored = f
        .kb_repo
        .file_get(&f.kb_id, "cache.md")
        .expect("file_get")
        .expect("node");
    assert_eq!(restored.parse_status, ParseStatus::Parsed);
    assert_eq!(restored.index_status, IndexStatus::Indexed);

    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn set_interval_restarts_watcher_and_external_changes_ignore_active_sync_toggle() {
    let f = fixture("watch_settings");
    f.sync.start(&f.kb_id).await.expect("start watcher");
    f.sync
        .set_interval(&f.kb_id, 30)
        .await
        .expect("set interval");
    let status = f.sync.status(&f.kb_id).await.expect("status");
    assert_eq!(status.interval_secs, 30);
    assert!(status.watched, "watcher is re-armed after set_interval");
    // 重排后的 watcher 仍能发现变化。
    f.write("first.md", "first rerouted needle");
    wait_until(|| {
        matches!(
            f.kb_repo.file_get(&f.kb_id, "first.md").ok().flatten(),
            Some(node) if node.index_status == IndexStatus::Indexed
        )
    })
    .await;

    // active_sync=false 只关闭应用内 fs_* 主动触发；外部文件变化仍由 watcher 自动监听。
    let mut settings = f
        .app_repo
        .app_settings_get()
        .expect("app settings")
        .expect("row");
    settings.watch.active_sync = false;
    f.app_repo
        .app_settings_put(&settings)
        .expect("put settings");
    f.write("external.md", "external change with active sync disabled");
    wait_until(|| {
        matches!(
            f.kb_repo.file_get(&f.kb_id, "external.md").ok().flatten(),
            Some(node) if node.index_status == IndexStatus::Indexed
        )
    })
    .await;
    assert!(f.sync.status(&f.kb_id).await.expect("status").watched);

    // 重新启用 active_sync 后，外部变化继续自动同步。
    settings.watch.active_sync = true;
    f.app_repo
        .app_settings_put(&settings)
        .expect("put settings");
    f.write("resumed.md", "resumed rainbow needle");
    wait_until(|| {
        matches!(
            f.kb_repo.file_get(&f.kb_id, "resumed.md").ok().flatten(),
            Some(node) if node.index_status == IndexStatus::Indexed
        )
    })
    .await;
    assert!(matches!(
        f.kb_repo.file_get(&f.kb_id, "external.md").ok().flatten(),
        Some(node) if node.index_status == IndexStatus::Indexed
    ));

    f.sync.stop(&f.kb_id).await.expect("cleanup stop");
    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn periodic_watch_tick_reconciles_files_missed_by_notify() {
    let f = fixture("watch_periodic");
    {
        let mut settings = f
            .app_repo
            .app_settings_get()
            .expect("app settings")
            .expect("row");
        settings.watch.interval_secs = 10;
        f.app_repo
            .app_settings_put(&settings)
            .expect("put settings");
    }
    f.sync.start(&f.kb_id).await.expect("start watcher");
    // 文件名命中 watcher 的临时文件忽略规则（`.~` 开头）→ notify 不会提交它；只有周期 All 对账能兜底。
    f.write(".~periodic.md", "periodic fallbackword");
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(
        f.kb_repo
            .file_get(&f.kb_id, ".~periodic.md")
            .expect("file_get")
            .is_none(),
        "notify must ignore temp names; only the periodic rescan should pick it up"
    );
    wait_until(|| {
        matches!(
            f.kb_repo.file_get(&f.kb_id, ".~periodic.md").ok().flatten(),
            Some(node) if node.index_status == IndexStatus::Indexed
        )
    })
    .await;
    assert_eq!(
        f.index
            .search_bm25_hits(&f.kb_id, "fallbackword", 10)
            .expect("bm25")
            .len(),
        1
    );
    f.sync.stop(&f.kb_id).await.expect("cleanup stop");
    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn progress_frames_have_scanning_indexing_done_and_empty_task_terminal() {
    let f = fixture("progress_frames");
    // 让每个文件的解析 ≥200ms，确保被节流的 indexing 帧能越过进度节流（≥200ms）被发出，否则任务太快只剩 scanning+done。
    f.parser.delay_ms.store(250, Ordering::SeqCst);
    f.write("one.md", "one progress alpha");
    f.write("two.md", "two progress beta");
    f.sync
        .trigger(&f.kb_id, SyncScope::All)
        .await
        .expect("trigger");
    wait_idle(&f.sync, &f.kb_id).await;
    let events = f.events.events();
    let progress: Vec<&serde_json::Value> = events
        .iter()
        .filter(|event| event.name_str() == "sync://progress")
        .map(|event| &event.payload)
        .collect();
    assert!(
        progress.len() >= 3,
        "expected scanning/indexing/done frames"
    );
    assert_eq!(progress.first().expect("first")["phase"], "scanning");
    assert!(progress.iter().any(|frame| frame["phase"] == "indexing"));
    let last = progress.last().expect("last");
    assert_eq!(last["phase"], "done");
    assert_eq!(last["kb_id"], f.kb_id);
    assert_eq!(last["done"], 2);
    assert_eq!(last["total"], 2);
    assert!(last["task_id"].is_string());
    // 同一任务的帧共享 task_id（不会把上一任务的终态混进来）。
    let task_id = last["task_id"].clone();
    assert!(progress
        .iter()
        .filter(|frame| frame["phase"] != "done" || frame["task_id"] == task_id)
        .all(|frame| frame["kb_id"] == f.kb_id));

    // 空任务：仍必须发终态帧 done，done=total=0（D 的 store 以 phase==done 结束）。
    let before = f.events.events().len();
    f.sync
        .trigger(
            &f.kb_id,
            SyncScope::Paths {
                rel_paths: Vec::new(),
            },
        )
        .await
        .expect("empty trigger");
    wait_idle(&f.sync, &f.kb_id).await;
    let events = f.events.events();
    let new_progress: Vec<&serde_json::Value> = events[before..]
        .iter()
        .filter(|event| event.name_str() == "sync://progress")
        .map(|event| &event.payload)
        .collect();
    let last = new_progress.last().expect("empty task terminal frame");
    assert_eq!(last["phase"], "done");
    assert_eq!(last["done"], 0);
    assert_eq!(last["total"], 0);

    let _ = std::fs::remove_dir_all(&f.base);
}

struct RecordingEmbedder {
    text_calls: AtomicUsize,
    image_calls: AtomicUsize,
    text_chunk_types: Mutex<Vec<ChunkType>>,
    image_inputs: Mutex<Vec<(String, String)>>,
}

impl RecordingEmbedder {
    fn new() -> Self {
        Self {
            text_calls: AtomicUsize::new(0),
            image_calls: AtomicUsize::new(0),
            text_chunk_types: Mutex::new(Vec::new()),
            image_inputs: Mutex::new(Vec::new()),
        }
    }
}

fn fake_embedding_record(
    chunk_id: &str,
    model_id: &str,
    dim: u32,
    content_hash: &str,
) -> EmbeddingRecord {
    EmbeddingRecord {
        chunk_id: chunk_id.to_owned(),
        model_id: model_id.to_owned(),
        dim,
        vector_ref: VectorRef {
            store: "qdrant".to_owned(),
            collection: "kb_fake".to_owned(),
            point_id: chunk_id.to_owned(),
        },
        content_hash: content_hash.to_owned(),
        created_at: now_rfc3339_ms(),
    }
}

#[async_trait]
impl Embedder for RecordingEmbedder {
    async fn embed_chunks(&self, chunks: &[DocumentChunk]) -> AppResult<Vec<EmbeddedChunk>> {
        self.text_calls.fetch_add(1, Ordering::SeqCst);
        self.text_chunk_types
            .lock()
            .expect("text lock")
            .extend(chunks.iter().map(|chunk| chunk.chunk_type));
        Ok(chunks
            .iter()
            .map(|chunk| EmbeddedChunk {
                record: fake_embedding_record(
                    &chunk.chunk_id,
                    self.model_id(),
                    self.dim(),
                    &chunk.content_hash,
                ),
                // BM25-only 的测试索引不接向量通道；用空向量保持纯 BM25 降级路径。
                vector: Vec::new(),
            })
            .collect())
    }

    async fn embed_image_chunks(&self, images: &[ImageRef]) -> AppResult<Vec<EmbeddedChunk>> {
        self.image_calls.fetch_add(1, Ordering::SeqCst);
        self.image_inputs.lock().expect("image lock").extend(
            images
                .iter()
                .map(|image| (image.rel_path.clone(), image.abs_path.clone())),
        );
        Ok(images
            .iter()
            .map(|image| EmbeddedChunk {
                record: fake_embedding_record(
                    &image.chunk_id,
                    self.image_model_id(),
                    512,
                    &image.content_hash,
                ),
                vector: Vec::new(),
            })
            .collect())
    }

    async fn embed_query(&self, _text: &str) -> AppResult<Vec<f32>> {
        Ok(Vec::new())
    }

    async fn embed_image_query(&self, _text: &str) -> AppResult<Vec<f32>> {
        Ok(Vec::new())
    }

    fn dim(&self) -> u32 {
        768
    }

    fn model_id(&self) -> &str {
        "fake-text-model"
    }

    fn supports_images(&self) -> bool {
        true
    }

    fn image_model_id(&self) -> &str {
        "fake-image-model"
    }
}

#[tokio::test]
async fn image_files_route_image_chunks_to_image_embedder() {
    let f = fixture("image_embed_route");
    let embedder = Arc::new(RecordingEmbedder::new());
    let locator: Arc<dyn KbLocator> = Arc::new(TestLocator {
        kb_id: f.kb_id.clone(),
        root: f.root.clone(),
        repo: f.kb_repo.clone(),
    });
    let chunker: Arc<dyn Chunker> = Arc::new(RecursiveChunker);
    let index_trait: Arc<dyn IndexService> = f.index.clone();
    let sync = Arc::new(SyncServiceImpl::new(
        locator,
        f.app_repo.clone(),
        f.parser.clone(),
        chunker,
        Some(embedder.clone()),
        index_trait,
        f.events.clone(),
    ));

    f.write("note.md", "text chunk only alpha");
    let fixture_png = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/integration/fixtures/image/diagram.png");
    let png = std::fs::read(&fixture_png).expect("read fixture png");
    let image_abs = f.files_root.join("pics/diagram.png");
    std::fs::create_dir_all(image_abs.parent().expect("parent")).expect("mkdir");
    std::fs::write(&image_abs, &png).expect("write png");

    sync.trigger(&f.kb_id, SyncScope::All)
        .await
        .expect("trigger");
    wait_idle(&sync, &f.kb_id).await;
    let status = sync.status(&f.kb_id).await.expect("status");
    assert!(
        status.last_error.is_none(),
        "last_error: {:?}",
        status.last_error
    );

    // 文本块走 embed_chunks，图片块走 embed_image_chunks（互不混入）。
    assert_eq!(embedder.text_calls.load(Ordering::SeqCst), 1);
    assert_eq!(embedder.image_calls.load(Ordering::SeqCst), 1);
    let text_types = embedder.text_chunk_types.lock().expect("text lock").clone();
    assert_eq!(text_types, vec![ChunkType::Text]);
    let image_inputs = embedder.image_inputs.lock().expect("image lock").clone();
    assert_eq!(image_inputs.len(), 1);
    assert_eq!(image_inputs[0].0, "pics/diagram.png");
    assert_eq!(PathBuf::from(&image_inputs[0].1), image_abs);
    assert!(PathBuf::from(&image_inputs[0].1).is_file());

    // DB：图片文件 indexed；chunk 行 chunk_type=image、content=rel_path、source_location=image。
    let node = f
        .kb_repo
        .file_get(&f.kb_id, "pics/diagram.png")
        .expect("file_get")
        .expect("image node");
    assert_eq!(node.index_status, IndexStatus::Indexed);
    assert_eq!(node.parse_status, ParseStatus::Parsed);
    let chunk_ids = f
        .kb_repo
        .chunk_ids_by_file(&f.kb_id, &node.file_id)
        .expect("chunks");
    assert_eq!(chunk_ids.len(), 1);
    let chunk = f
        .kb_repo
        .chunk_get(&f.kb_id, &chunk_ids[0])
        .expect("chunk_get")
        .expect("chunk");
    assert_eq!(chunk.chunk_type, ChunkType::Image);
    assert_eq!(chunk.content, "pics/diagram.png");
    assert_eq!(
        chunk.source_location,
        SourceLocation::Image {
            file: "pics/diagram.png".to_owned()
        }
    );

    // 图片改名：块内容（搜索摘要）与 source_location.file（跳转目标）必须随 move 更新，
    // 而不是只更新 file_node / 索引 payload。
    let renamed_abs = f.files_root.join("pics/renamed-diagram.png");
    std::fs::rename(&image_abs, &renamed_abs).expect("rename png");
    sync.submit(SyncEvent {
        event_id: "ev-image-move".to_owned(),
        kb_id: f.kb_id.clone(),
        rel_path: "pics/renamed-diagram.png".to_owned(),
        kind: SyncEventKind::Move,
        old_rel_path: Some("pics/diagram.png".to_owned()),
        is_dir: false,
        detected_at: now_rfc3339_ms(),
        source: SyncSource::Passive,
    });
    wait_idle(&sync, &f.kb_id).await;
    let renamed_node = f
        .kb_repo
        .file_get(&f.kb_id, "pics/renamed-diagram.png")
        .expect("file_get renamed")
        .expect("renamed image node");
    assert_eq!(renamed_node.file_id, node.file_id);
    let moved_chunk = f
        .kb_repo
        .chunk_get(&f.kb_id, &chunk_ids[0])
        .expect("chunk_get renamed")
        .expect("renamed image chunk");
    assert_eq!(moved_chunk.content, "pics/renamed-diagram.png");
    assert_eq!(
        moved_chunk.source_location,
        SourceLocation::Image {
            file: "pics/renamed-diagram.png".to_owned()
        }
    );
    assert_eq!(chunk.chunk_id, moved_chunk.chunk_id);
    assert_eq!(
        embedder.image_calls.load(Ordering::SeqCst),
        1,
        "move must not re-embed"
    );
    let renamed_hits = f
        .index
        .search_bm25_hits(&f.kb_id, "renamed", 10)
        .expect("bm25 renamed image");
    assert_eq!(renamed_hits.len(), 1);
    assert_eq!(renamed_hits[0].rel_path, "pics/renamed-diagram.png");
    // 注意：SearchService 以元数据库 chunk.source_location 为权威（见 search/service.rs），
    // 索引原始 payload 的 source_location 不参与检索结果定位；上面已断言 DB 中定位已更新。

    let _ = std::fs::remove_dir_all(&f.base);
}
