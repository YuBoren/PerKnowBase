//! 被动文件监听（W3-C1/C2）：`notify` 递归 watch `<root>/files`，500ms 去抖，
//! 把原始通知合并成 `SyncEvent{source: Passive}` 交给同一个增量执行器；并按
//! `AppSettings.watch.interval_secs` 做周期兜底对账（错过事件的保底）。
//!
//! 说明（DEC-20261221-51）：
//! - 原始事件先按路径合并成一个 500ms 窗口（最后一次事件后静默 500ms 才 flush）；
//! - create/modify → upsert（worker 的 `process_file` 按 content_hash 判 no-op/modify）；
//!   remove → delete；rename(From/To|Both) → move（不解析不嵌入）；
//! - 同路径 create+delete 合并为 delete（worker 对未知路径 no-op 幂等）；delete 后同路径/recreate 合并为 upsert；
//! - 目录的纯 Modify 事件忽略（Windows 子项变化会附带父目录元数据变化）；目录 Create/Delete/Move 照常；
//! - 忽略临时文件名（`.~` 开头、`~$` 开头、`~` 结尾、`.swp/.swx/.tmp/.part/.partial/.crdownload`）；
//! - `AppSettings.watch.active_sync=false` 时丢弃 passive 事件并跳过周期 tick（watcher 仍挂，`watched` 如实为 true）。

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use notify::event::{EventKind, ModifyKind, RenameMode};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use perknow_contracts::{AppError, AppResult, ErrorCode, SyncEvent, SyncEventKind, SyncSource};
use perknow_core::{new_id, now_rfc3339_ms};
use perknow_fs::KbHandle;
use perknow_storage::MetadataRepo;

use crate::service::{self, Shared};

/// 去抖窗口：最后一次原始事件后静默 500ms（契约 §7.2）。
pub(crate) const DEBOUNCE: Duration = Duration::from_millis(500);

/// 把一条 notify 事件映射成的“相对路径语义动作”。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChangeHint {
    /// 创建（文件或目录）。
    Create(String),
    /// 数据/元数据修改（文件内容是否变由 worker 的 content_hash 判定）。
    Modify(String),
    /// 删除。
    Delete(String),
    /// 重命名源路径（等待配对的 To；窗口内没等到 → 视作移出监听范围 → Delete）。
    RenameFrom(String),
    /// 重命名目标路径（没有待配对 From → 视作新增/覆盖 upsert）。
    RenameTo(String),
    /// 同时带 From/To 的完整重命名。
    Rename {
        /// 旧相对路径。
        from: String,
        /// 新相对路径。
        to: String,
    },
}

/// 监听根（原始路径 + canonical 回退），用于把事件里的绝对路径转成 POSIX 相对路径。
pub(crate) struct WatchRoot {
    root: PathBuf,
    canonical: Option<PathBuf>,
}

impl WatchRoot {
    /// 由 `files/` 路径构造。
    pub(crate) fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            canonical: root.canonicalize().ok(),
        }
    }

    /// 绝对路径 → 相对 `files/` 的 POSIX 路径；不在根下/空/非法/临时文件 → `None`。
    pub(crate) fn relative(&self, path: &Path) -> Option<String> {
        let rel = path.strip_prefix(&self.root).ok().or_else(|| {
            self.canonical
                .as_deref()
                .and_then(|canonical| path.strip_prefix(canonical).ok())
        })?;
        let rel = rel.to_string_lossy().replace('\\', "/");
        if rel.is_empty() || perknow_core::validate_rel_path(&rel).is_err() || is_ignored_temp(&rel)
        {
            return None;
        }
        Some(rel)
    }
}

/// 临时文件名忽略规则（见模块注释）。
pub(crate) fn is_ignored_temp(rel_path: &str) -> bool {
    rel_path.split('/').any(|segment| {
        segment.starts_with(".~")
            || segment.starts_with("~$")
            || segment.ends_with('~')
            || segment.ends_with(".swp")
            || segment.ends_with(".swx")
            || segment.ends_with(".tmp")
            || segment.ends_with(".part")
            || segment.ends_with(".partial")
            || segment.ends_with(".crdownload")
    })
}

/// 一条 notify 原始事件 → 若干相对路径动作（纯函数；`Access`/`Other` 一律忽略）。
pub(crate) fn classify_event(root: &WatchRoot, event: &Event) -> Vec<ChangeHint> {
    let rels: Vec<String> = event
        .paths
        .iter()
        .filter_map(|path| root.relative(path))
        .collect();
    match event.kind {
        EventKind::Create(_) => rels.into_iter().map(ChangeHint::Create).collect(),
        EventKind::Modify(ModifyKind::Name(mode)) => match mode {
            RenameMode::Both => {
                let first = event.paths.first().and_then(|path| root.relative(path));
                let last = event.paths.last().and_then(|path| root.relative(path));
                match (first, last) {
                    (Some(from), Some(to)) if event.paths.len() >= 2 => {
                        vec![ChangeHint::Rename { from, to }]
                    }
                    // 旧路径在 KB 外（文件移入）：按新增/覆盖 upsert 处理
                    (None, Some(to)) => vec![ChangeHint::RenameTo(to)],
                    // 新路径在 KB 外（文件移出）：From 残留到 flush → Delete
                    (Some(from), None) => vec![ChangeHint::RenameFrom(from)],
                    _ => Vec::new(),
                }
            }
            RenameMode::From => rels.into_iter().map(ChangeHint::RenameFrom).collect(),
            RenameMode::To => rels.into_iter().map(ChangeHint::RenameTo).collect(),
            RenameMode::Any | RenameMode::Other => {
                // 细节不足：两路径按 (from,to)；单路径看磁盘上是否已出现判定 To / From。
                if event.paths.len() >= 2 {
                    let first = event.paths.first().and_then(|path| root.relative(path));
                    let last = event.paths.last().and_then(|path| root.relative(path));
                    match (first, last) {
                        (Some(from), Some(to)) => vec![ChangeHint::Rename { from, to }],
                        (None, Some(to)) => vec![ChangeHint::RenameTo(to)],
                        (Some(from), None) => vec![ChangeHint::RenameFrom(from)],
                        _ => Vec::new(),
                    }
                } else {
                    rels.into_iter()
                        .map(|rel| {
                            if root.root.join(&rel).exists() {
                                ChangeHint::RenameTo(rel)
                            } else {
                                ChangeHint::RenameFrom(rel)
                            }
                        })
                        .collect()
                }
            }
        },
        EventKind::Modify(_) => rels.into_iter().map(ChangeHint::Modify).collect(),
        EventKind::Remove(_) => rels.into_iter().map(ChangeHint::Delete).collect(),
        EventKind::Access(_) | EventKind::Any | EventKind::Other => Vec::new(),
    }
}

/// 一个去抖窗口内合并后的动作集合（按执行顺序输出：delete → move → upsert）。
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct DebouncedOps {
    /// 删除（去抖阶段未排序；构造事件时按路径长度降序，子先于父）。
    pub(crate) deletes: BTreeSet<String>,
    /// 重命名 (from, to)。
    pub(crate) moves: Vec<(String, String)>,
    /// upsert：rel → 是否见过 Create（目录只在 Create 时输出，纯 Modify 目录忽略）。
    pub(crate) upserts: BTreeMap<String, bool>,
}

/// 500ms 窗口内的纯状态机（可单测，不接触文件系统/DB/事件）。
#[derive(Debug, Default)]
pub(crate) struct Debouncer {
    upserts: BTreeMap<String, bool>,
    deletes: BTreeSet<String>,
    moves: Vec<(String, String)>,
    pending_from: VecDeque<String>,
}

impl Debouncer {
    /// 喂入一批动作。
    pub(crate) fn push(&mut self, hints: Vec<ChangeHint>) {
        for hint in hints {
            self.push_one(hint);
        }
    }

    /// 是否有待 flush 的内容。
    pub(crate) fn has_pending(&self) -> bool {
        !self.upserts.is_empty()
            || !self.deletes.is_empty()
            || !self.moves.is_empty()
            || !self.pending_from.is_empty()
    }

    fn push_one(&mut self, hint: ChangeHint) {
        match hint {
            ChangeHint::Create(rel) => self.upsert(rel, true),
            ChangeHint::Modify(rel) => self.upsert(rel, false),
            ChangeHint::Delete(rel) => self.delete(rel),
            ChangeHint::RenameFrom(rel) => self.pending_from.push_back(rel),
            ChangeHint::RenameTo(to) => {
                if let Some(from) = self.pending_from.pop_front() {
                    self.record_move(from, to);
                } else {
                    self.upsert(to, true);
                }
            }
            ChangeHint::Rename { from, to } => self.record_move(from, to),
        }
    }

    fn upsert(&mut self, rel: String, created: bool) {
        // delete 之后又出现（重建/移回）：净效应是 upsert。
        self.deletes.remove(&rel);
        // 若此前是“先删除父目录”，父目录的重建意味着其下条目会由目录 Create 递归发现：保留子 upsert 无害。
        let entry = self.upserts.entry(rel).or_insert(false);
        *entry = *entry || created;
    }

    fn delete(&mut self, rel: String) {
        // 删除目录/文件：其下尚未执行的 upsert 都作废（目录 Delete 在 worker 里递归处理 DB 子树）。
        let under: Vec<String> = self
            .upserts
            .keys()
            .filter(|candidate| *candidate == &rel || is_strictly_under(candidate, &rel))
            .cloned()
            .collect();
        for candidate in under {
            self.upserts.remove(&candidate);
        }
        self.deletes.insert(rel);
    }

    fn record_move(&mut self, from: String, to: String) {
        if from == to {
            return;
        }
        // 窗口内连续重命名（a→b→c）：合并成 a→c，否则执行时旧节点路径已对不上。
        if let Some(existing) = self.moves.iter_mut().find(|(_, old_to)| old_to == &from) {
            existing.1 = to.clone();
            self.upserts.remove(&to);
            self.deletes.remove(&to);
            return;
        }
        self.upserts.remove(&from);
        self.deletes.remove(&from);
        self.upserts.remove(&to);
        self.deletes.remove(&to);
        // 旧路径子树下的待办动作在新路径下无效（目录 Move 在 worker 里整棵子树改前缀）。
        let under: Vec<String> = self
            .upserts
            .keys()
            .filter(|candidate| is_strictly_under(candidate, &from))
            .cloned()
            .collect();
        for candidate in under {
            self.upserts.remove(&candidate);
        }
        let under_deletes: Vec<String> = self
            .deletes
            .iter()
            .filter(|candidate| is_strictly_under(candidate, &from))
            .cloned()
            .collect();
        for candidate in under_deletes {
            self.deletes.remove(&candidate);
        }
        if !self
            .moves
            .iter()
            .any(|(old_from, old_to)| old_from == &from && old_to == &to)
        {
            self.moves.push((from, to));
        }
    }

    /// 取出本窗口的净动作（并清空状态）。残留的 RenameFrom（移出 KB）并入 Delete。
    pub(crate) fn take(&mut self) -> DebouncedOps {
        while let Some(from) = self.pending_from.pop_front() {
            self.deletes.insert(from);
        }
        DebouncedOps {
            deletes: std::mem::take(&mut self.deletes),
            moves: std::mem::take(&mut self.moves),
            upserts: std::mem::take(&mut self.upserts),
        }
    }
}

fn is_strictly_under(rel_path: &str, dir: &str) -> bool {
    if dir.is_empty() {
        return false;
    }
    rel_path.len() > dir.len() + 1
        && rel_path.starts_with(dir)
        && rel_path.as_bytes().get(dir.len()) == Some(&b'/')
}

fn make_event(
    kb_id: &str,
    kind: SyncEventKind,
    rel_path: String,
    old_rel_path: Option<String>,
    is_dir: bool,
) -> SyncEvent {
    SyncEvent {
        event_id: new_id(),
        kb_id: kb_id.to_owned(),
        rel_path,
        kind,
        old_rel_path,
        is_dir,
        detected_at: now_rfc3339_ms(),
        source: SyncSource::Passive,
    }
}

/// 把去抖后的净动作构造成 `SyncEvent`（需要读磁盘元数据与 DB 判断 is_dir/存在性）。
pub(crate) fn build_sync_events(
    kb_id: &str,
    handle: &KbHandle,
    ops: DebouncedOps,
) -> Vec<SyncEvent> {
    let repo: &perknow_storage::SqliteKbRepo = handle.repo.as_ref();
    let files_root = &handle.files_root;
    let mut events = Vec::new();

    // 1) delete：最深优先；DB 里完全未知的删除（从未同步过）直接跳过（worker 也是 no-op）。
    let mut deletes: Vec<String> = ops.deletes.into_iter().collect();
    deletes.sort_by(|left, right| right.len().cmp(&left.len()).then_with(|| left.cmp(right)));
    for rel in deletes {
        let node = match repo.file_get(kb_id, &rel) {
            Ok(node) => node,
            Err(_) => continue,
        };
        let is_dir = match &node {
            Some(node) if node.is_dir => true,
            _ => perknow_fs::tree::db_nodes_under(repo, kb_id, &rel)
                .map(|nodes| nodes.iter().any(|candidate| candidate.rel_path != rel))
                .unwrap_or(false),
        };
        if node.is_none() && !is_dir {
            continue;
        }
        events.push(make_event(kb_id, SyncEventKind::Delete, rel, None, is_dir));
    }

    // 2) move：新路径必须已在磁盘上（事件滞后/组合不完整则跳过，由周期 All 对账兜底）。
    for (from, to) in ops.moves {
        let Ok(metadata) = std::fs::symlink_metadata(files_root.join(&to)) else {
            continue;
        };
        let is_dir = metadata.is_dir()
            || repo
                .file_get(kb_id, &from)
                .ok()
                .flatten()
                .map(|node| node.is_dir)
                .unwrap_or(false);
        events.push(make_event(
            kb_id,
            SyncEventKind::Move,
            to,
            Some(from),
            is_dir,
        ));
    }

    // 3) upsert：文件 → Create/Modify（worker 同一分支）；目录仅 Create 时输出（纯 Modify 目录忽略）。
    for (rel, created) in ops.upserts {
        let Ok(metadata) = std::fs::metadata(files_root.join(&rel)) else {
            continue;
        };
        if metadata.is_dir() {
            if created {
                events.push(make_event(kb_id, SyncEventKind::Create, rel, None, true));
            }
        } else if metadata.is_file() {
            let kind = if created {
                SyncEventKind::Create
            } else {
                SyncEventKind::Modify
            };
            events.push(make_event(kb_id, kind, rel, None, false));
        }
    }
    events
}

/// `AppSettings.watch.active_sync`（默认 true；读失败时不因设置抖动关掉自动同步）。
fn auto_sync_enabled(shared: &Shared) -> bool {
    shared
        .app
        .app_settings_get()
        .ok()
        .flatten()
        .map(|settings| settings.watch.active_sync)
        .unwrap_or(true)
}

fn interval_secs(shared: &Shared, fallback: u32) -> u32 {
    shared
        .app
        .app_settings_get()
        .ok()
        .flatten()
        .map(|settings| settings.watch.interval_secs)
        .filter(|secs| (10..=3600).contains(secs))
        .unwrap_or(fallback)
}

/// 挂 watcher 并启动后台任务：返回可 abort 的句柄（stop/重排用）。
pub(crate) fn spawn_watcher(
    shared: Arc<Shared>,
    kb_id: String,
    handle: KbHandle,
    fallback_interval_secs: u32,
) -> AppResult<tokio::task::AbortHandle> {
    let watched_root = handle.files_root.clone();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<notify::Result<Event>>();
    let mut watcher: RecommendedWatcher = notify::recommended_watcher(move |result| {
        let _ = tx.send(result);
    })
    .map_err(|_| AppError::new(ErrorCode::IoError, "cannot create the filesystem watcher"))?;
    watcher
        .watch(&watched_root, RecursiveMode::Recursive)
        .map_err(|_| {
            AppError::new(
                ErrorCode::IoError,
                "cannot watch the knowledge base files directory",
            )
        })?;
    let join = tokio::spawn(async move {
        watcher_loop(shared, kb_id, handle, watcher, rx, fallback_interval_secs).await;
    });
    Ok(join.abort_handle())
}

async fn sleep_until_opt(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending::<()>().await,
    }
}

#[allow(clippy::too_many_arguments)]
async fn watcher_loop(
    shared: Arc<Shared>,
    kb_id: String,
    handle: KbHandle,
    _watcher: RecommendedWatcher,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<notify::Result<Event>>,
    fallback_interval_secs: u32,
) {
    let root = WatchRoot::new(&handle.files_root);
    let mut debouncer = Debouncer::default();
    let mut deadline: Option<tokio::time::Instant> = None;
    let mut next_tick = tokio::time::Instant::now()
        + Duration::from_secs(interval_secs(&shared, fallback_interval_secs).max(1) as u64);

    loop {
        tokio::select! {
            received = rx.recv() => {
                match received {
                    Some(Ok(event)) => {
                        let hints = classify_event(&root, &event);
                        if !hints.is_empty() {
                            debouncer.push(hints);
                            deadline = Some(tokio::time::Instant::now() + DEBOUNCE);
                        }
                    }
                    Some(Err(_error)) => {
                        // 不打印错误详情（可能含绝对路径，BAN-16）；下一轮周期对账兜底。
                        tracing::debug!(target: "perknow_sync", "filesystem watcher reported an error");
                    }
                    None => break,
                }
            }
            _ = sleep_until_opt(deadline) => {
                deadline = None;
                if !debouncer.has_pending() {
                    continue;
                }
                let ops = debouncer.take();
                let events = build_sync_events(&kb_id, &handle, ops);
                if !events.is_empty() && auto_sync_enabled(&shared) {
                    service::submit_passive_events(&shared, events);
                }
            }
            _ = tokio::time::sleep_until(next_tick) => {
                if auto_sync_enabled(&shared) {
                    let _ = service::spawn_watch_scan(&shared, &kb_id, handle.clone());
                }
                next_tick = tokio::time::Instant::now()
                    + Duration::from_secs(interval_secs(&shared, fallback_interval_secs).max(1) as u64);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{CreateKind, RemoveKind};
    use notify::Event;

    fn scratch(name: &str) -> std::path::PathBuf {
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join("target")
            });
        let base = target.join("tmp").join(name);
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("create scratch");
        base
    }

    fn root_for(dir: &Path) -> WatchRoot {
        WatchRoot::new(dir)
    }

    fn event_with(kind: EventKind, paths: &[&Path]) -> Event {
        let mut event = Event::new(kind);
        for path in paths {
            event = event.add_path((*path).to_path_buf());
        }
        event
    }

    #[test]
    fn classify_create_modify_remove_and_ignore_access() {
        let base = scratch("watcher_classify_basic");
        let root = root_for(&base);
        let file = base.join("notes").join("a.md");

        assert_eq!(
            classify_event(
                &root,
                &event_with(EventKind::Create(CreateKind::File), &[&file])
            ),
            vec![ChangeHint::Create("notes/a.md".to_owned())]
        );
        assert_eq!(
            classify_event(
                &root,
                &event_with(
                    EventKind::Modify(ModifyKind::Data(notify::event::DataChange::Content)),
                    &[&file]
                )
            ),
            vec![ChangeHint::Modify("notes/a.md".to_owned())]
        );
        assert_eq!(
            classify_event(
                &root,
                &event_with(EventKind::Remove(RemoveKind::File), &[&file])
            ),
            vec![ChangeHint::Delete("notes/a.md".to_owned())]
        );
        assert!(classify_event(
            &root,
            &event_with(EventKind::Access(notify::event::AccessKind::Read), &[&file])
        )
        .is_empty());
        assert!(classify_event(&root, &event_with(EventKind::Other, &[&file])).is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn classify_ignores_outside_root_and_temp_names() {
        let base = scratch("watcher_classify_ignore");
        let root = root_for(&base);
        let outside = base.parent().expect("parent").join("outside.md");
        assert!(classify_event(
            &root,
            &event_with(EventKind::Create(CreateKind::Any), &[&outside])
        )
        .is_empty());

        for name in [
            "notes/.~lock.a.md#",
            "notes/~$draft.docx",
            "notes/a.md~",
            "notes/a.swp",
            "x.tmp",
            "x.part",
            "x.partial",
            "x.crdownload",
        ] {
            let path = base.join(name);
            assert!(
                classify_event(
                    &root,
                    &event_with(EventKind::Create(CreateKind::Any), &[&path])
                )
                .is_empty(),
                "{name} should be ignored"
            );
        }
        let normal = base.join("notes/a.md");
        assert_eq!(
            classify_event(
                &root,
                &event_with(EventKind::Create(CreateKind::Any), &[&normal])
            )
            .len(),
            1
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn classify_rename_modes() {
        let base = scratch("watcher_classify_rename");
        let root = root_for(&base);
        let from = base.join("a.md");
        let to = base.join("b.md");
        std::fs::write(&to, "b").expect("write b");

        assert_eq!(
            classify_event(
                &root,
                &event_with(
                    EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
                    &[&from, &to]
                )
            ),
            vec![ChangeHint::Rename {
                from: "a.md".to_owned(),
                to: "b.md".to_owned()
            }]
        );
        assert_eq!(
            classify_event(
                &root,
                &event_with(
                    EventKind::Modify(ModifyKind::Name(RenameMode::From)),
                    &[&from]
                )
            ),
            vec![ChangeHint::RenameFrom("a.md".to_owned())]
        );
        assert_eq!(
            classify_event(
                &root,
                &event_with(EventKind::Modify(ModifyKind::Name(RenameMode::To)), &[&to])
            ),
            vec![ChangeHint::RenameTo("b.md".to_owned())]
        );
        // 单路径 Any：磁盘上已存在 → To；不存在 → From。
        assert_eq!(
            classify_event(
                &root,
                &event_with(EventKind::Modify(ModifyKind::Name(RenameMode::Any)), &[&to])
            ),
            vec![ChangeHint::RenameTo("b.md".to_owned())]
        );
        assert_eq!(
            classify_event(
                &root,
                &event_with(
                    EventKind::Modify(ModifyKind::Name(RenameMode::Any)),
                    &[&from]
                )
            ),
            vec![ChangeHint::RenameFrom("a.md".to_owned())]
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn debouncer_coalesces_upserts_and_deletes() {
        let mut debouncer = Debouncer::default();
        debouncer.push(vec![
            ChangeHint::Create("a.md".to_owned()),
            ChangeHint::Modify("a.md".to_owned()),
            ChangeHint::Modify("b.md".to_owned()),
        ]);
        let ops = debouncer.take();
        assert_eq!(ops.upserts.get("a.md"), Some(&true));
        assert_eq!(ops.upserts.get("b.md"), Some(&false));
        assert!(ops.deletes.is_empty() && ops.moves.is_empty());
        assert!(!debouncer.has_pending());

        // create 后 delete 同路径：只剩 delete（worker 对未知路径 no-op）。
        debouncer.push(vec![
            ChangeHint::Create("tmp.md".to_owned()),
            ChangeHint::Delete("tmp.md".to_owned()),
        ]);
        let ops = debouncer.take();
        assert!(ops.upserts.is_empty());
        assert!(ops.deletes.contains("tmp.md"));

        // delete 后 recreate 同路径：净 upsert。
        debouncer.push(vec![
            ChangeHint::Delete("a.md".to_owned()),
            ChangeHint::Create("a.md".to_owned()),
        ]);
        let ops = debouncer.take();
        assert!(ops.deletes.is_empty());
        assert_eq!(ops.upserts.get("a.md"), Some(&true));

        // 删除父目录：其下待执行 upsert 被丢弃。
        debouncer.push(vec![
            ChangeHint::Create("dir/x.md".to_owned()),
            ChangeHint::Create("dir".to_owned()),
            ChangeHint::Delete("dir".to_owned()),
        ]);
        let ops = debouncer.take();
        assert!(ops.upserts.is_empty());
        assert!(ops.deletes.contains("dir"));
    }

    #[test]
    fn debouncer_pairs_renames_chains_moves_and_orphans() {
        let mut debouncer = Debouncer::default();
        debouncer.push(vec![
            ChangeHint::RenameFrom("a.md".to_owned()),
            ChangeHint::RenameTo("b.md".to_owned()),
        ]);
        let ops = debouncer.take();
        assert_eq!(ops.moves, vec![("a.md".to_owned(), "b.md".to_owned())]);

        // From/To 成对出现（Windows）。
        debouncer.push(vec![
            ChangeHint::RenameFrom("x.md".to_owned()),
            ChangeHint::RenameTo("y.md".to_owned()),
        ]);
        assert_eq!(
            debouncer.take().moves,
            vec![("x.md".to_owned(), "y.md".to_owned())]
        );

        // 只有 To → upsert（新增/覆盖）。
        debouncer.push(vec![ChangeHint::RenameTo("new.md".to_owned())]);
        let ops = debouncer.take();
        assert!(ops.moves.is_empty());
        assert_eq!(ops.upserts.get("new.md"), Some(&true));

        // 只有 From → flush 时转 Delete（移出 KB）。
        debouncer.push(vec![ChangeHint::RenameFrom("gone.md".to_owned())]);
        let ops = debouncer.take();
        assert!(ops.deletes.contains("gone.md"));

        // 窗口内连续重命名 a→b→c 合并为 a→c。
        debouncer.push(vec![
            ChangeHint::RenameFrom("a.md".to_owned()),
            ChangeHint::RenameTo("b.md".to_owned()),
            ChangeHint::RenameFrom("b.md".to_owned()),
            ChangeHint::RenameTo("c.md".to_owned()),
        ]);
        let ops = debouncer.take();
        assert_eq!(ops.moves, vec![("a.md".to_owned(), "c.md".to_owned())]);
        assert!(ops.upserts.is_empty());

        // 重命名后同路径 Modify：Move + upsert（worker 对 move 后的 upsert 幂等）。
        debouncer.push(vec![
            ChangeHint::Rename {
                from: "a.md".to_owned(),
                to: "b.md".to_owned(),
            },
            ChangeHint::Modify("b.md".to_owned()),
        ]);
        let ops = debouncer.take();
        assert_eq!(ops.moves, vec![("a.md".to_owned(), "b.md".to_owned())]);
        assert_eq!(ops.upserts.get("b.md"), Some(&false));

        // 目录重命名：旧路径子树下的待办 upsert 丢弃。
        debouncer.push(vec![
            ChangeHint::RenameFrom("dir".to_owned()),
            ChangeHint::Create("dir/child.md".to_owned()),
            ChangeHint::RenameTo("moved".to_owned()),
        ]);
        let ops = debouncer.take();
        assert_eq!(ops.moves, vec![("dir".to_owned(), "moved".to_owned())]);
        assert!(ops.upserts.is_empty());
    }

    #[test]
    fn relative_path_accepts_canonical_root_alias() {
        let base = scratch("watcher_relative");
        std::fs::create_dir_all(base.join("files")).expect("mkdir");
        let root = WatchRoot::new(&base.join("files"));
        let file = base.join("files").join("a.md");
        assert_eq!(root.relative(&file), Some("a.md".to_owned()));
        assert_eq!(
            root.relative(&base.join("files")),
            None,
            "root itself is ignored"
        );
        assert_eq!(root.relative(&base.join("outside.md")), None);
        let _ = std::fs::remove_dir_all(&base);
    }
}
