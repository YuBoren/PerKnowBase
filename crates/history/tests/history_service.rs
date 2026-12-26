//! 集成测试：W3-B2 历史服务（落库、分页/过滤、软引用 alive、清理、裁剪）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use perknow_contracts::{
    ChunkType, DocumentChunk, ErrorCode, FileKind, FileNode, HistoryFilter, HistoryHit,
    HistoryLimit, HistoryRecord, HybridSpec, IndexStatus, ParseStatus, PromptPackage, SearchMode,
    SourceLocation, SummaryResponse,
};
use perknow_history::{HistoryService, HistoryServiceImpl};
use perknow_storage::{MetadataRepo, SqliteKbRepo};

const KB: &str = "kb-history";

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pke-history-{}-{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dirs");
    dir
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
        size: 128,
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

fn chunk(chunk_id: &str, file_id: &str) -> DocumentChunk {
    DocumentChunk {
        chunk_id: chunk_id.to_owned(),
        kb_id: KB.to_owned(),
        file_id: file_id.to_owned(),
        seq: 0,
        content: "硅的折射率约为 3.5。".to_owned(),
        content_hash: "chunk-hash".to_owned(),
        source_location: SourceLocation::Text {
            line_start: 1,
            line_end: 2,
            col_start: 0,
            col_end: 0,
        },
        chunk_type: ChunkType::Text,
        parent_id: None,
        token_count: Some(12),
        metadata: None,
    }
}

fn repo(dir: &Path) -> Arc<SqliteKbRepo> {
    let repo = SqliteKbRepo::open(KB, &dir.join("kb.sqlite3")).expect("open kb");
    repo.file_upsert(&[file_node("file-1", "optics/silicon.md")])
        .expect("file");
    repo.chunk_replace_file(KB, "file-1", &[chunk("chunk-1", "file-1")])
        .expect("chunk");
    Arc::new(repo)
}

fn hit(rank: u32, chunk_id: &str) -> HistoryHit {
    HistoryHit {
        chunk_id: chunk_id.to_owned(),
        file_id: "file-1".to_owned(),
        rel_path: "optics/silicon.md".to_owned(),
        file_type: FileKind::Markdown,
        source_location: SourceLocation::Text {
            line_start: 1,
            line_end: 2,
            col_start: 0,
            col_end: 0,
        },
        preview: "硅的折射率约为 3.5。".to_owned(),
        score: 0.5,
        rank,
        alive: true,
    }
}

fn record(
    id: &str,
    query: &str,
    mode: SearchMode,
    created_at: &str,
    hits: Vec<HistoryHit>,
) -> HistoryRecord {
    HistoryRecord {
        history_id: id.to_owned(),
        kb_id: KB.to_owned(),
        query: query.to_owned(),
        mode,
        hybrid: HybridSpec::default(),
        top_k: 10,
        result_summary: "摘要".to_owned(),
        hit_count: hits.len() as u32,
        degraded: false,
        hits,
        created_at: created_at.to_owned(),
        summary: None,
        prompt: None,
    }
}

#[tokio::test]
async fn record_list_filter_paginate_delete_and_get() {
    let dir = temp_dir("crud");
    let service = HistoryServiceImpl::new(repo(&dir));

    service
        .record(record(
            "h-1",
            "折射率",
            SearchMode::Minimal,
            "2026-12-19T10:00:00.000Z",
            vec![hit(0, "chunk-1")],
        ))
        .await
        .expect("record h1");
    service
        .record(record(
            "h-2",
            "硅的光学性质",
            SearchMode::Summary,
            "2026-12-19T11:00:00.000Z",
            vec![hit(0, "chunk-1")],
        ))
        .await
        .expect("record h2");
    service
        .record(record(
            "h-3",
            "向量检索",
            SearchMode::Test,
            "2026-12-19T12:00:00.000Z",
            vec![hit(0, "chunk-1"), hit(1, "chunk-missing")],
        ))
        .await
        .expect("record h3");

    // created_at 降序分页
    let page1 = service
        .list(KB, HistoryFilter::default(), 0, 2)
        .await
        .expect("page1");
    assert_eq!(page1.total, 3);
    assert!(page1.has_more);
    let ids: Vec<&str> = page1.items.iter().map(|r| r.history_id.as_str()).collect();
    assert_eq!(ids, vec!["h-3", "h-2"]);

    let page2 = service
        .list(KB, HistoryFilter::default(), 2, 2)
        .await
        .expect("page2");
    assert_eq!(page2.total, 3);
    assert!(!page2.has_more);
    assert_eq!(page2.items.len(), 1);
    assert_eq!(page2.items[0].history_id, "h-1");

    // 过滤：query 模糊 / mode / from-to
    let by_query = service
        .list(
            KB,
            HistoryFilter {
                query: Some("折射".to_owned()),
                ..HistoryFilter::default()
            },
            0,
            10,
        )
        .await
        .expect("by query");
    assert_eq!(by_query.total, 1);
    assert_eq!(by_query.items[0].history_id, "h-1");

    let by_mode = service
        .list(
            KB,
            HistoryFilter {
                mode: Some(SearchMode::Summary),
                ..HistoryFilter::default()
            },
            0,
            10,
        )
        .await
        .expect("by mode");
    assert_eq!(by_mode.total, 1);
    assert_eq!(by_mode.items[0].history_id, "h-2");

    let by_range = service
        .list(
            KB,
            HistoryFilter {
                from: Some("2026-12-19T11:00:00.000Z".to_owned()),
                to: Some("2026-12-19T12:00:00.000Z".to_owned()),
                ..HistoryFilter::default()
            },
            0,
            10,
        )
        .await
        .expect("by range");
    assert_eq!(by_range.total, 2);
    assert_eq!(by_range.items[0].history_id, "h-3");

    // get：alive 按当前块表计算（存在的 chunk=true，悬空=false），且快照原样返回
    let got = service.get(KB, "h-3").await.expect("get h3");
    assert_eq!(got.history_id, "h-3");
    assert_eq!(got.mode, SearchMode::Test);
    assert_eq!(got.hits.len(), 2);
    assert!(got.hits[0].alive);
    assert!(!got.hits[1].alive);
    assert_eq!(got.hits[0].rel_path, "optics/silicon.md");

    // 不存在的 id → PATH_NOT_FOUND
    let error = service.get(KB, "missing").await.expect_err("missing id");
    assert_eq!(error.code, ErrorCode::PathNotFound);

    // delete：幂等，返回实际删除条数
    let removed = service
        .delete(KB, &["h-1".to_owned(), "missing".to_owned()])
        .await
        .expect("delete");
    assert_eq!(removed, 1);
    assert_eq!(
        service
            .delete(KB, &["h-1".to_owned()])
            .await
            .expect("delete again"),
        0
    );
    let page = service
        .list(KB, HistoryFilter::default(), 0, 10)
        .await
        .expect("after delete");
    assert_eq!(page.total, 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn full_summary_and_prompt_snapshots_are_returned_only_by_get() {
    let dir = temp_dir("payloads");
    let service = HistoryServiceImpl::new(repo(&dir));

    let summary = SummaryResponse {
        request_id: "req-summary".to_owned(),
        answer: "这是当时完整的总结回答 [1]。".to_owned(),
        citations: Vec::new(),
        degraded: false,
        degrade_reason: None,
        usage: None,
        elapsed_ms: 12,
        model: "test-model".to_owned(),
        warnings: Vec::new(),
    };
    let mut summary_record = record(
        "h-summary",
        "完整总结",
        SearchMode::Summary,
        "2026-12-25T10:00:00.000Z",
        vec![hit(0, "chunk-1")],
    );
    summary_record.summary = Some(summary.clone());

    let prompt = PromptPackage {
        query: "完整提示词".to_owned(),
        mode: SearchMode::Test,
        context_blocks: Vec::new(),
        instructions: "请引用 [n]".to_owned(),
        rendered_prompt: "完整增强提示词快照".to_owned(),
        hit_refs: Vec::new(),
        token_estimate: 3,
        truncated: false,
    };
    let mut prompt_record = record(
        "h-prompt",
        "完整提示词",
        SearchMode::Test,
        "2026-12-25T11:00:00.000Z",
        vec![hit(0, "chunk-1")],
    );
    prompt_record.prompt = Some(prompt.clone());

    service
        .record(summary_record)
        .await
        .expect("record summary");
    service.record(prompt_record).await.expect("record prompt");

    let page = service
        .list(KB, HistoryFilter::default(), 0, 10)
        .await
        .expect("list");
    assert_eq!(page.total, 2);
    assert!(page
        .items
        .iter()
        .all(|item| item.summary.is_none() && item.prompt.is_none()));

    let got_summary = service.get(KB, "h-summary").await.expect("get summary");
    assert_eq!(got_summary.summary.as_ref(), Some(&summary));
    assert!(got_summary.prompt.is_none());
    let got_prompt = service.get(KB, "h-prompt").await.expect("get prompt");
    assert_eq!(got_prompt.prompt.as_ref(), Some(&prompt));
    assert!(got_prompt.summary.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn alive_becomes_false_when_file_content_changes_or_is_deleted() {
    let dir = temp_dir("alive");
    let repo = repo(&dir);
    let service = HistoryServiceImpl::new(repo.clone());

    service
        .record(record(
            "h-alive",
            "折射率",
            SearchMode::Minimal,
            "2026-12-19T10:00:00.000Z",
            vec![hit(0, "chunk-1")],
        ))
        .await
        .expect("record");
    assert!(service.get(KB, "h-alive").await.expect("get").hits[0].alive);

    // 内容修改：worker 会删旧块、建新 chunk_id → 快照块悬空，但快照字段不改写
    repo.chunk_replace_file(KB, "file-1", &[chunk("chunk-2", "file-1")])
        .expect("replace chunks");
    let after_modify = service.get(KB, "h-alive").await.expect("get after modify");
    assert!(!after_modify.hits[0].alive);
    assert_eq!(after_modify.hits[0].chunk_id, "chunk-1");
    assert_eq!(after_modify.hits[0].rel_path, "optics/silicon.md");

    // 列表路径同样复算 alive
    let page = service
        .list(KB, HistoryFilter::default(), 0, 10)
        .await
        .expect("list");
    assert!(!page.items[0].hits[0].alive);

    // 文件删除：块随外键级联删除 → 仍 alive=false，get 不报错
    repo.file_delete(KB, &["optics/silicon.md".to_owned()])
        .expect("delete file");
    let after_delete = service.get(KB, "h-alive").await.expect("get after delete");
    assert!(!after_delete.hits[0].alive);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn clear_before_and_trim_semantics() {
    let dir = temp_dir("clear-trim");
    let service = HistoryServiceImpl::new(repo(&dir));
    for (index, stamp) in [
        "2026-12-19T10:00:00.000Z",
        "2026-12-19T11:00:00.000Z",
        "2026-12-19T12:00:00.000Z",
        "2026-12-19T13:00:00.000Z",
    ]
    .into_iter()
    .enumerate()
    {
        service
            .record(record(
                &format!("h-{index}"),
                "查询",
                SearchMode::Minimal,
                stamp,
                vec![hit(0, "chunk-1")],
            ))
            .await
            .expect("record");
    }

    // clear before 12:00 → 只删 10:00、11:00 两条（不含 12:00）
    let deleted = service
        .clear(KB, Some("2026-12-19T12:00:00.000Z".to_owned()))
        .await
        .expect("clear before");
    assert_eq!(deleted, 2);
    let page = service
        .list(KB, HistoryFilter::default(), 0, 10)
        .await
        .expect("list remaining");
    let ids: Vec<&str> = page.items.iter().map(|r| r.history_id.as_str()).collect();
    assert_eq!(ids, vec!["h-3", "h-2"]);

    // clear 全部
    assert_eq!(service.clear(KB, None).await.expect("clear all"), 2);
    assert_eq!(
        service
            .list(KB, HistoryFilter::default(), 0, 10)
            .await
            .expect("empty")
            .total,
        0
    );

    // 非法 before → SEARCH_INVALID_REQUEST
    let error = service
        .clear(KB, Some("not-a-timestamp".to_owned()))
        .await
        .expect_err("bad timestamp");
    assert_eq!(error.code, ErrorCode::SearchInvalidRequest);

    // 条数裁剪：先按 keep 删最旧
    for index in 0..5 {
        service
            .record(record(
                &format!("t-{index}"),
                "查询",
                SearchMode::Minimal,
                &format!("2026-12-19T1{index}:00:00.000Z"),
                vec![hit(0, "chunk-1")],
            ))
            .await
            .expect("record");
    }
    assert_eq!(service.trim(KB, 2, 1_000_000).await.expect("trim keep"), 3);
    let page = service
        .list(KB, HistoryFilter::default(), 0, 10)
        .await
        .expect("after trim");
    assert_eq!(page.total, 2);
    assert_eq!(page.items[0].history_id, "t-4");
    assert_eq!(page.items[1].history_id, "t-3");

    // 字节裁剪：上限极小 → 从旧到新删空
    let removed = service.trim(KB, 10, 1).await.expect("trim bytes");
    assert_eq!(removed, 2);
    assert_eq!(
        service
            .list(KB, HistoryFilter::default(), 0, 10)
            .await
            .expect("after byte trim")
            .total,
        0
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn record_applies_configured_history_limit() {
    let dir = temp_dir("limit");
    let service = HistoryServiceImpl::new(repo(&dir)).with_limit(HistoryLimit {
        max_items: 2,
        max_bytes: 1_000_000,
    });
    for index in 0..4 {
        service
            .record(record(
                &format!("l-{index}"),
                "查询",
                SearchMode::Minimal,
                &format!("2026-12-19T1{index}:00:00.000Z"),
                vec![hit(0, "chunk-1")],
            ))
            .await
            .expect("record");
    }
    let page = service
        .list(KB, HistoryFilter::default(), 0, 10)
        .await
        .expect("list");
    assert_eq!(page.total, 2);
    let ids: Vec<&str> = page.items.iter().map(|r| r.history_id.as_str()).collect();
    assert_eq!(ids, vec!["l-3", "l-2"]);

    // 超出 20 条快照上限的写入被拒绝
    let hits: Vec<HistoryHit> = (0..21).map(|rank| hit(rank, "chunk-1")).collect();
    let error = service
        .record(record(
            "too-many",
            "查询",
            SearchMode::Minimal,
            "2026-12-19T15:00:00.000Z",
            hits,
        ))
        .await
        .expect_err("too many hits");
    assert_eq!(error.code, ErrorCode::Internal);

    let _ = std::fs::remove_dir_all(&dir);
}
