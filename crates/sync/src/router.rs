//! `SyncRouter` 纯路由（`contracts/data-model.md` §5.4）。
//!
//! 事件 → 动作序列是契约表；本模块**不读文件、不写库、不发事件、不调 index/pipeline**。
//! 目录事件的递归展开在执行层（`worker`）完成，路由本身只看事件字段。

use perknow_contracts::{AppResult, SyncAction, SyncActionKind, SyncEvent, SyncEventKind};
use perknow_core::internal_error;

const CREATE_ACTIONS: &[SyncActionKind] = &[
    SyncActionKind::Parse,
    SyncActionKind::Chunk,
    SyncActionKind::Embed,
    SyncActionKind::IndexUpsert,
    SyncActionKind::MetaUpdate,
];

const DELETE_ACTIONS: &[SyncActionKind] =
    &[SyncActionKind::IndexDelete, SyncActionKind::MetaDelete];

const MOVE_ACTIONS: &[SyncActionKind] =
    &[SyncActionKind::MetaUpdate, SyncActionKind::IndexPathUpdate];

/// 把一条 `SyncEvent` 路由成动作序列。
///
/// - `create` → parse → chunk → embed → index_upsert → meta_update
/// - `modify` → 同 `create`（`index_upsert` 前由执行层先删旧 point）
/// - `delete` → index_delete → meta_delete
/// - `move` → meta_update → index_path_update（不解析、不嵌入）
///
/// `SyncAction.file_id` 由执行层在处理时补全（路由不读库）；`MOVE` 缺 `old_rel_path` → `INTERNAL`。
pub fn route_event(ev: &SyncEvent) -> AppResult<Vec<SyncAction>> {
    let kinds: &[SyncActionKind] = match ev.kind {
        SyncEventKind::Create | SyncEventKind::Modify => CREATE_ACTIONS,
        SyncEventKind::Delete => DELETE_ACTIONS,
        SyncEventKind::Move => {
            if ev.old_rel_path.as_deref().unwrap_or("").is_empty() {
                return Err(internal_error("MOVE SyncEvent requires old_rel_path"));
            }
            MOVE_ACTIONS
        }
    };
    Ok(kinds
        .iter()
        .map(|kind| SyncAction {
            kind: *kind,
            rel_path: ev.rel_path.clone(),
            file_id: None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use perknow_contracts::SyncSource;

    fn event(kind: SyncEventKind, old_rel_path: Option<&str>) -> SyncEvent {
        SyncEvent {
            event_id: "e1".to_owned(),
            kb_id: "kb1".to_owned(),
            rel_path: "notes/a.md".to_owned(),
            kind,
            old_rel_path: old_rel_path.map(|path| path.to_owned()),
            is_dir: false,
            detected_at: "2026-12-19T00:00:00.000Z".to_owned(),
            source: SyncSource::Active,
        }
    }

    fn kinds(actions: Vec<SyncAction>) -> Vec<SyncActionKind> {
        actions.into_iter().map(|action| action.kind).collect()
    }

    #[test]
    fn create_and_modify_follow_contract_table() {
        let expected = vec![
            SyncActionKind::Parse,
            SyncActionKind::Chunk,
            SyncActionKind::Embed,
            SyncActionKind::IndexUpsert,
            SyncActionKind::MetaUpdate,
        ];
        assert_eq!(
            kinds(route_event(&event(SyncEventKind::Create, None)).unwrap()),
            expected
        );
        assert_eq!(
            kinds(route_event(&event(SyncEventKind::Modify, None)).unwrap()),
            expected
        );
    }

    #[test]
    fn delete_removes_index_then_metadata() {
        assert_eq!(
            kinds(route_event(&event(SyncEventKind::Delete, None)).unwrap()),
            vec![SyncActionKind::IndexDelete, SyncActionKind::MetaDelete]
        );
    }

    #[test]
    fn move_only_updates_paths() {
        assert_eq!(
            kinds(route_event(&event(SyncEventKind::Move, Some("notes/old.md"))).unwrap()),
            vec![SyncActionKind::MetaUpdate, SyncActionKind::IndexPathUpdate]
        );
    }

    #[test]
    fn move_requires_old_rel_path() {
        assert!(route_event(&event(SyncEventKind::Move, None)).is_err());
    }

    #[test]
    fn actions_carry_the_event_path() {
        let actions = route_event(&event(SyncEventKind::Create, None)).unwrap();
        assert!(actions.iter().all(|action| action.rel_path == "notes/a.md"));
        assert!(actions.iter().all(|action| action.file_id.is_none()));
    }
}
