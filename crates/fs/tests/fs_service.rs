//! `perknow-fs` 集成测试：真实临时目录 + 真实 SQLite（`SqliteKbRepo`），
//! 同步事件与 refresh 调度用记录器替身。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, ErrorCode, MoveOp, OpKind, Page, ParseStatus, SyncEvent, SyncEventKind,
    SyncScope, SyncSource, SyncTask, SyncTaskStatus, SyncTrigger,
};
use perknow_fs::{
    FileSystemService, FsServiceImpl, KbHandle, KbLocator, RefreshScheduler, SyncEventSink,
};
use perknow_storage::{MetadataRepo, SqliteKbRepo};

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

#[derive(Default)]
struct RecordingSink {
    events: Mutex<Vec<SyncEvent>>,
}

impl SyncEventSink for RecordingSink {
    fn submit(&self, event: SyncEvent) {
        self.events.lock().expect("sink lock").push(event);
    }
}

impl RecordingSink {
    fn take(&self) -> Vec<SyncEvent> {
        std::mem::take(&mut *self.events.lock().expect("sink lock"))
    }
}

struct RecordingScheduler {
    scopes: Mutex<Vec<SyncScope>>,
}

#[async_trait]
impl RefreshScheduler for RecordingScheduler {
    async fn schedule(&self, kb_id: &str, scope: SyncScope) -> AppResult<SyncTask> {
        self.scopes.lock().expect("sched lock").push(scope.clone());
        Ok(SyncTask {
            task_id: "task-1".to_owned(),
            kb_id: kb_id.to_owned(),
            status: SyncTaskStatus::Queued,
            scope,
            total: 0,
            done: 0,
            failed: 0,
            errors: Vec::new(),
            created_at: "2026-12-19T00:00:00.000Z".to_owned(),
            started_at: None,
            finished_at: None,
            trigger: SyncTrigger::Manual,
        })
    }
}

struct Fixture {
    base: PathBuf,
    kb_id: String,
    repo: Arc<SqliteKbRepo>,
    sink: Arc<RecordingSink>,
    scheduler: Arc<RecordingScheduler>,
    service: FsServiceImpl,
    files_root: PathBuf,
    external: PathBuf,
}

fn fixture(name: &str) -> Fixture {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fs_service_{name}"));
    let _ = std::fs::remove_dir_all(&base);
    let kb_id = "kb-fs-test".to_owned();
    let root = base.join("kbs").join(&kb_id);
    let files_root = root.join("files");
    std::fs::create_dir_all(&files_root).expect("create files root");
    let external = base.join("external");
    std::fs::create_dir_all(&external).expect("create external dir");
    let repo = Arc::new(SqliteKbRepo::open(&kb_id, &root.join("kb.sqlite3")).expect("open repo"));
    let locator: Arc<dyn KbLocator> = Arc::new(TestLocator {
        kb_id: kb_id.clone(),
        root: root.clone(),
        repo: repo.clone(),
    });
    let sink = Arc::new(RecordingSink::default());
    let scheduler = Arc::new(RecordingScheduler {
        scopes: Mutex::new(Vec::new()),
    });
    let service = FsServiceImpl::new(locator, sink.clone(), scheduler.clone());
    Fixture {
        base,
        kb_id,
        repo,
        sink,
        scheduler,
        service,
        files_root,
        external,
    }
}

fn page(offset: u32, limit: u32) -> Page {
    Page { offset, limit }
}

fn write_external(dir: &std::path::Path, relative: &str, content: &str) -> PathBuf {
    let path = dir.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent");
    }
    std::fs::write(&path, content).expect("write external");
    path
}

#[tokio::test]
async fn add_files_copies_emits_create_and_skips_same_content() {
    let f = fixture("add_files");
    let a = write_external(&f.external, "a.md", "# Alpha\n\nhello alpha world");
    let b = write_external(&f.external, "b.txt", "hello beta world");

    let result = f
        .service
        .add_files(&f.kb_id, "", &[a.clone(), b.clone()])
        .await
        .expect("add_files");
    assert_eq!(result.added, 2);
    assert_eq!(result.skipped, 0);
    assert!(result.failed.is_empty(), "failed: {:?}", result.failed);
    assert_eq!(
        std::fs::read_to_string(f.files_root.join("a.md")).expect("copied"),
        "# Alpha\n\nhello alpha world"
    );
    let events = f.sink.take();
    assert_eq!(events.len(), 2);
    assert!(events
        .iter()
        .all(|event| event.kind == SyncEventKind::Create
            && event.source == SyncSource::Active
            && !event.is_dir
            && event.old_rel_path.is_none()
            && event.kb_id == f.kb_id));
    let node = f
        .repo
        .file_get(&f.kb_id, "a.md")
        .expect("file_get")
        .expect("node exists");
    assert_eq!(node.parse_status, ParseStatus::Pending);
    assert!(node.content_hash.is_some());
    assert_eq!(node.parent_id, None);

    // 同内容（hash 相同）→ skipped；不再发事件。
    let again = f
        .service
        .add_files(&f.kb_id, "", std::slice::from_ref(&a))
        .await
        .expect("add again");
    assert_eq!(again.added, 0);
    assert_eq!(again.skipped, 1);
    assert!(again.failed.is_empty());
    assert!(f.sink.take().is_empty());

    // 同名不同内容 → failed[PATH_CONFLICT]，不覆盖。
    let other = write_external(&f.external, "other/a.md", "different content");
    let conflict = f
        .service
        .add_files(&f.kb_id, "", &[other])
        .await
        .expect("conflict");
    assert_eq!(conflict.added, 0);
    assert_eq!(conflict.failed.len(), 1);
    assert_eq!(conflict.failed[0].code, "PATH_CONFLICT");
    assert!(!conflict.failed[0].source.is_empty());
    assert_eq!(
        std::fs::read_to_string(f.files_root.join("a.md")).expect("original kept"),
        "# Alpha\n\nhello alpha world"
    );

    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn add_files_reports_missing_sources_and_missing_target() {
    let f = fixture("add_files_failures");
    let missing = f.external.join("missing.md");
    let result = f
        .service
        .add_files(&f.kb_id, "", &[missing])
        .await
        .expect("missing source is a failed item");
    assert_eq!(result.added, 0);
    assert_eq!(result.failed.len(), 1);
    assert_eq!(result.failed[0].code, "PATH_NOT_FOUND");

    let source = write_external(&f.external, "x.md", "x");
    let error = f
        .service
        .add_files(&f.kb_id, "nope", &[source])
        .await
        .expect_err("missing target dir");
    assert_eq!(error.code, ErrorCode::PathNotFound);
}

#[tokio::test]
async fn add_folder_keeps_structure_and_lists_direct_children() {
    let f = fixture("add_folder");
    let source = f.external.join("notes");
    write_external(&source, "x.md", "alpha x content");
    write_external(&source, "sub/y.txt", "beta y content");
    write_external(&source, "sub/deep/z.md", "gamma z content");
    std::fs::create_dir_all(source.join("empty")).expect("empty dir");

    let result = f
        .service
        .add_folder(&f.kb_id, "", &source)
        .await
        .expect("add_folder");
    assert_eq!(result.added, 3, "failed: {:?}", result.failed);
    assert_eq!(result.skipped, 0);
    assert!(result.failed.is_empty());
    assert!(f.files_root.join("notes/sub/deep/z.md").is_file());
    let events = f.sink.take();
    assert_eq!(events.len(), 3);
    assert!(events
        .iter()
        .all(|event| event.kind == SyncEventKind::Create && !event.is_dir));

    let root_children = f
        .service
        .list_children(&f.kb_id, "", page(0, 200))
        .await
        .expect("root list");
    assert_eq!(root_children.total, 1);
    assert_eq!(root_children.items[0].rel_path, "notes");
    assert_eq!(root_children.items[0].parse_status, ParseStatus::Skipped);

    let notes = f
        .service
        .list_children(&f.kb_id, "notes", page(0, 200))
        .await
        .expect("notes list");
    let paths: Vec<&str> = notes
        .items
        .iter()
        .map(|node| node.rel_path.as_str())
        .collect();
    assert_eq!(paths, vec!["notes/empty", "notes/sub", "notes/x.md"]);
    assert_eq!(notes.total, 3);
    assert!(!notes.has_more);

    let paged = f
        .service
        .list_children(&f.kb_id, "notes", page(1, 1))
        .await
        .expect("paged list");
    assert_eq!(paged.items.len(), 1);
    assert_eq!(paged.items[0].rel_path, "notes/sub");
    assert_eq!(paged.total, 3);
    assert!(paged.has_more);

    let deep = f
        .service
        .list_children(&f.kb_id, "notes/sub/deep", page(0, 200))
        .await
        .expect("deep list");
    assert_eq!(deep.items.len(), 1);
    assert_eq!(deep.items[0].rel_path, "notes/sub/deep/z.md");

    // 再次 add_folder：同内容全部 skipped，不覆盖、不发事件。
    let again = f
        .service
        .add_folder(&f.kb_id, "", &source)
        .await
        .expect("add_folder again");
    assert_eq!(again.added, 0);
    assert_eq!(again.skipped, 3);
    assert!(again.failed.is_empty());
    assert!(f.sink.take().is_empty());

    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn remove_deletes_files_and_directories_and_emits_events() {
    let f = fixture("remove");
    let a = write_external(&f.external, "a.md", "alpha");
    let folder = f.external.join("notes");
    write_external(&folder, "x.md", "x content");
    write_external(&folder, "sub/y.txt", "y content");
    f.service
        .add_files(&f.kb_id, "", &[a])
        .await
        .expect("add file");
    f.service
        .add_folder(&f.kb_id, "", &folder)
        .await
        .expect("add folder");
    f.sink.take();

    let removed = f
        .service
        .remove(&f.kb_id, &["a.md".to_owned()])
        .await
        .expect("remove file");
    assert_eq!(removed.removed, 1);
    assert!(!f.files_root.join("a.md").exists());
    let events = f.sink.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, SyncEventKind::Delete);
    assert!(!events[0].is_dir);
    assert_eq!(events[0].rel_path, "a.md");

    let removed_dir = f
        .service
        .remove(&f.kb_id, &["notes".to_owned()])
        .await
        .expect("remove dir");
    assert_eq!(removed_dir.removed, 1);
    assert!(!f.files_root.join("notes").exists());
    let events = f.sink.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, SyncEventKind::Delete);
    assert!(events[0].is_dir);

    let missing = f
        .service
        .remove(&f.kb_id, &["nope.md".to_owned()])
        .await
        .expect("missing is failed item");
    assert_eq!(missing.removed, 0);
    assert_eq!(missing.failed.len(), 1);
    assert_eq!(missing.failed[0].rel_path, "nope.md");
    assert_eq!(missing.failed[0].code, "PATH_NOT_FOUND");
    assert!(f.sink.take().is_empty());

    let escape = f
        .service
        .remove(&f.kb_id, &["../outside.md".to_owned()])
        .await
        .expect("escape is failed item");
    assert_eq!(escape.removed, 0);
    assert_eq!(escape.failed[0].code, "PATH_OUTSIDE_KB");

    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn move_renames_and_emits_move_events() {
    let f = fixture("move");
    let a = write_external(&f.external, "a.md", "alpha");
    let folder = f.external.join("notes");
    write_external(&folder, "x.md", "x content");
    write_external(&folder, "sub/y.txt", "y content");
    f.service
        .add_files(&f.kb_id, "", &[a])
        .await
        .expect("add a");
    f.service
        .add_folder(&f.kb_id, "", &folder)
        .await
        .expect("add notes");
    std::fs::create_dir_all(f.files_root.join("archive")).expect("mkdir archive");
    f.sink.take();

    let file_move = f
        .service
        .move_entries(
            &f.kb_id,
            &[MoveOp {
                from: "a.md".to_owned(),
                to_parent: "notes".to_owned(),
            }],
        )
        .await
        .expect("move file");
    assert_eq!(file_move.moved, 1, "failed: {:?}", file_move.failed);
    assert!(f.files_root.join("notes/a.md").is_file());
    assert!(!f.files_root.join("a.md").exists());
    let events = f.sink.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, SyncEventKind::Move);
    assert_eq!(events[0].rel_path, "notes/a.md");
    assert_eq!(events[0].old_rel_path.as_deref(), Some("a.md"));
    assert!(!events[0].is_dir);

    let dir_move = f
        .service
        .move_entries(
            &f.kb_id,
            &[MoveOp {
                from: "notes".to_owned(),
                to_parent: "archive".to_owned(),
            }],
        )
        .await
        .expect("move dir");
    assert_eq!(dir_move.moved, 1, "failed: {:?}", dir_move.failed);
    assert!(f.files_root.join("archive/notes/sub/y.txt").is_file());
    assert!(!f.files_root.join("notes").exists());
    let events = f.sink.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, SyncEventKind::Move);
    assert_eq!(events[0].rel_path, "archive/notes");
    assert_eq!(events[0].old_rel_path.as_deref(), Some("notes"));
    assert!(events[0].is_dir);

    // 目标已存在 → failed[PATH_CONFLICT]（不覆盖）
    std::fs::write(f.files_root.join("archive/notes/sub/x.md"), "blocker").expect("blocker file");
    let conflict = f
        .service
        .move_entries(
            &f.kb_id,
            &[MoveOp {
                from: "archive/notes/x.md".to_owned(),
                to_parent: "archive/notes/sub".to_owned(),
            }],
        )
        .await
        .expect("conflicting move");
    assert_eq!(conflict.moved, 0);
    assert_eq!(conflict.failed.len(), 1);
    assert_eq!(conflict.failed[0].code, "PATH_CONFLICT");

    let missing_parent = f
        .service
        .move_entries(
            &f.kb_id,
            &[MoveOp {
                from: "archive/notes/x.md".to_owned(),
                to_parent: "no-such-dir".to_owned(),
            }],
        )
        .await
        .expect("missing parent");
    assert_eq!(missing_parent.moved, 0);
    assert_eq!(missing_parent.failed[0].code, "PATH_NOT_FOUND");

    let into_self = f
        .service
        .move_entries(
            &f.kb_id,
            &[MoveOp {
                from: "archive".to_owned(),
                to_parent: "archive/notes".to_owned(),
            }],
        )
        .await
        .expect("into self");
    assert_eq!(into_self.moved, 0);
    assert_eq!(into_self.failed[0].code, "PATH_CONFLICT");

    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn list_children_validates_directory() {
    let f = fixture("list_children");
    assert_eq!(
        f.service
            .list_children(&f.kb_id, "", page(0, 200))
            .await
            .expect("root")
            .total,
        0
    );
    let missing = f
        .service
        .list_children(&f.kb_id, "nope", page(0, 200))
        .await
        .expect_err("missing dir");
    assert_eq!(missing.code, ErrorCode::PathNotFound);
    let escape = f
        .service
        .list_children(&f.kb_id, "../", page(0, 200))
        .await
        .expect_err("escape");
    assert_eq!(escape.code, ErrorCode::PathOutsideKb);

    std::fs::write(f.files_root.join("note.md"), "content").expect("write");
    let not_dir = f
        .service
        .list_children(&f.kb_id, "note.md", page(0, 200))
        .await
        .expect_err("file is not a dir");
    assert_eq!(not_dir.code, ErrorCode::PathNotFound);

    let unknown_kb = f
        .service
        .list_children("other-kb", "", page(0, 200))
        .await
        .expect_err("unknown kb");
    assert_eq!(unknown_kb.code, ErrorCode::KbNotFound);

    let opened = f
        .service
        .open_external(&f.kb_id, "nope.md", None)
        .await
        .expect_err("open missing");
    assert_eq!(opened.code, ErrorCode::PathNotFound);

    let _ = std::fs::remove_dir_all(&f.base);
}

#[tokio::test]
async fn refresh_schedules_sync_scope_and_returns_operation_handle() {
    let f = fixture("refresh");
    std::fs::create_dir_all(f.files_root.join("sub")).expect("mkdir sub");
    let handle = f
        .service
        .refresh(&f.kb_id, None)
        .await
        .expect("refresh all");
    assert_eq!(handle.kind, OpKind::FsRefresh);
    assert_eq!(handle.op_id, "task-1");
    assert_eq!(handle.kb_id, f.kb_id);
    assert_eq!(handle.started_at, "2026-12-19T00:00:00.000Z");
    assert_eq!(
        *f.scheduler.scopes.lock().expect("lock"),
        vec![SyncScope::All]
    );

    let scoped = f
        .service
        .refresh(&f.kb_id, Some("sub".to_owned()))
        .await
        .expect("refresh sub");
    assert_eq!(scoped.kind, OpKind::FsRefresh);
    assert_eq!(
        *f.scheduler.scopes.lock().expect("lock"),
        vec![
            SyncScope::All,
            SyncScope::Paths {
                rel_paths: vec!["sub".to_owned()]
            }
        ]
    );

    let missing = f
        .service
        .refresh(&f.kb_id, Some("nope".to_owned()))
        .await
        .expect_err("missing dir");
    assert_eq!(missing.code, ErrorCode::PathNotFound);

    let _ = std::fs::remove_dir_all(&f.base);
}
