//! 索引快照 / 恢复集成测试（W4-B1）。
//!
//! - Tantivy（BM25-only）用例无外部依赖；
//! - 含 Qdrant 的用例需要真 Qdrant 二进制（`PKE_QDRANT_BIN`），未设置时打印 `[skip]` 跳过。

use std::path::{Path, PathBuf};

use perknow_contracts::{
    Bm25Query, ChunkType, Distance, ErrorCode, FileKind, IndexItem, SourceLocation, VectorCfg,
    VectorQuery,
};
use perknow_index::{IndexService, IndexStore, VectorSearcher};

fn cid(n: u32) -> String {
    format!("0199a1f0-0000-7000-8000-{n:012}")
}

fn item(kb_id: &str, chunk_id: &str, rel_path: &str, content: &str, vector: Vec<f32>) -> IndexItem {
    IndexItem {
        chunk_id: chunk_id.to_owned(),
        kb_id: kb_id.to_owned(),
        file_id: "file-1".to_owned(),
        rel_path: rel_path.to_owned(),
        file_type: FileKind::Markdown,
        chunk_type: ChunkType::Text,
        content: content.to_owned(),
        content_hash: format!("h-{chunk_id}"),
        model_id: "test-model".to_owned(),
        seq: 0,
        source_location: SourceLocation::Text {
            line_start: 1,
            line_end: 1,
            col_start: 0,
            col_end: 0,
        },
        vector,
    }
}

fn cfg(kb_id: &str) -> VectorCfg {
    VectorCfg {
        collection: perknow_index::collection_name(kb_id),
        dim: 4,
        distance: Distance::Cosine,
        on_disk: true,
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pke-w4-snapshot-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn qdrant_binary() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var("PKE_QDRANT_BIN").ok()?);
    path.is_file().then_some(path)
}

fn install_qdrant(binary: &Path, app_data: &Path) {
    let name = if cfg!(windows) {
        "qdrant.exe"
    } else {
        "qdrant"
    };
    std::fs::create_dir_all(app_data.join("qdrant").join("bin")).expect("qdrant bin dir");
    std::fs::copy(binary, app_data.join("qdrant").join("bin").join(name)).expect("copy qdrant");
}

#[tokio::test(flavor = "current_thread")]
async fn bm25_snapshot_restore_roundtrip_and_rekey() {
    let root = temp_dir("bm25");
    let store = IndexStore::bm25_only(root.join("tantivy-a"));
    store
        .ensure_collection("kb-source", &cfg("kb-source"))
        .await
        .expect("ensure");
    store
        .upsert(
            "kb-source",
            &[item(
                "kb-source",
                &cid(1),
                "notes/optics.md",
                "硅的折射率约为 3.5，斯涅尔定律描述折射。",
                Vec::new(),
            )],
        )
        .await
        .expect("upsert");

    let snapshot = root.join("snapshot-a");
    store
        .snapshot("kb-source", &snapshot)
        .await
        .expect("snapshot");
    assert!(snapshot.join("tantivy").join("meta.json").is_file());
    assert!(!snapshot.join("qdrant.snapshot").exists());
    // 导出不改动现有索引：原库仍可检索。
    let source_hits = IndexService::search_bm25(
        &store,
        "kb-source",
        &Bm25Query {
            query: "硅的折射率".to_owned(),
            top_k: 5,
            filters: None,
        },
    )
    .await
    .expect("source search");
    assert_eq!(source_hits.len(), 1);

    // 恢复到另一个索引根、不同 kb_id（模拟导入 rekey）。
    let restored = IndexStore::bm25_only(root.join("tantivy-b"));
    restored
        .restore("kb-target", &snapshot)
        .await
        .expect("restore");
    let hits =
        perknow_index::Bm25Searcher::search_bm25_hits(&restored, "kb-target", "硅的折射率", 5)
            .expect("restored bm25");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].chunk_id, cid(1));
    assert_eq!(hits[0].rel_path, "notes/optics.md");
    assert_eq!(
        hits[0].kb_id, "kb-target",
        "snapshot restore must rekey kb_id"
    );

    // 快照目录非空 → 拒绝覆盖。
    let error = store
        .snapshot("kb-source", &snapshot)
        .await
        .expect_err("non-empty destination");
    assert_eq!(error.code, ErrorCode::PathConflict);

    // 空目录允许作为快照目标。
    let empty = root.join("snapshot-empty");
    std::fs::create_dir_all(&empty).expect("empty dir");
    store
        .snapshot("kb-source", &empty)
        .await
        .expect("snapshot into empty dir");
    assert!(empty.join("tantivy").join("meta.json").is_file());

    // 不存在的快照目录 → PATH_NOT_FOUND。
    let error = restored
        .restore("kb-target", &root.join("missing-snapshot"))
        .await
        .expect_err("missing snapshot");
    assert_eq!(error.code, ErrorCode::PathNotFound);

    // 损坏快照（缺 meta.json）→ INDEX_VERSION_MISMATCH（需重建）。
    let broken = root.join("snapshot-broken");
    std::fs::create_dir_all(broken.join("tantivy")).expect("broken dir");
    std::fs::write(broken.join("tantivy").join("junk"), b"x").expect("junk");
    let error = restored
        .restore("kb-target", &broken)
        .await
        .expect_err("broken snapshot");
    assert_eq!(error.code, ErrorCode::IndexVersionMismatch);

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "current_thread")]
async fn qdrant_snapshot_restore_overwrites_target_and_rekeys_payload() {
    let Some(binary) = qdrant_binary() else {
        eprintln!("[skip] PKE_QDRANT_BIN not set");
        return;
    };
    let root = temp_dir("qdrant");
    let app_data = root.join("app-data");
    install_qdrant(&binary, &app_data);
    let store = IndexStore::with_qdrant(&app_data);

    store
        .ensure_collection("kb-source", &cfg("kb-source"))
        .await
        .expect("ensure source");
    store
        .upsert(
            "kb-source",
            &[
                item(
                    "kb-source",
                    &cid(1),
                    "notes/optics.md",
                    "硅的折射率约为 3.5。",
                    vec![1.0, 0.0, 0.0, 0.0],
                ),
                item(
                    "kb-source",
                    &cid(2),
                    "notes/fruit.md",
                    "apple is a fruit.",
                    vec![0.0, 1.0, 0.0, 0.0],
                ),
            ],
        )
        .await
        .expect("upsert source");

    let snapshot = root.join("snapshot");
    store
        .snapshot("kb-source", &snapshot)
        .await
        .expect("snapshot");
    assert!(snapshot.join("tantivy").join("meta.json").is_file());
    let qdrant_snapshot = snapshot.join("qdrant.snapshot");
    assert!(qdrant_snapshot.is_file());
    assert!(std::fs::metadata(&qdrant_snapshot).expect("meta").len() > 0);
    println!(
        "[snapshot] qdrant snapshot bytes={}",
        std::fs::metadata(&qdrant_snapshot).expect("meta").len()
    );

    // 目标库先有一套旧数据，验证恢复会整体覆盖（不残留旧点）。
    store
        .ensure_collection("kb-target", &cfg("kb-target"))
        .await
        .expect("ensure target");
    store
        .upsert(
            "kb-target",
            &[item(
                "kb-target",
                &cid(9),
                "old/stale.md",
                "stale content from target",
                vec![0.0, 0.0, 1.0, 0.0],
            )],
        )
        .await
        .expect("upsert target");

    store
        .restore("kb-target", &snapshot)
        .await
        .expect("restore target");

    // Qdrant：快照数据恢复 + 旧点消失 + payload kb_id 对齐目标库。
    let vector_hits = VectorSearcher::search_vector_hits(
        &store,
        "kb-target",
        &VectorQuery {
            vector: vec![1.0, 0.0, 0.0, 0.0],
            top_k: 5,
            filters: None,
        },
    )
    .expect("vector search restored");
    assert!(
        vector_hits.iter().all(|hit| hit.chunk_id != cid(9)),
        "stale target point must be removed: {vector_hits:?}"
    );
    assert_eq!(vector_hits[0].chunk_id, cid(1));
    assert_eq!(vector_hits[0].rel_path, "notes/optics.md");
    assert_eq!(
        vector_hits[0].kb_id, "kb-target",
        "qdrant payload kb_id must be rekeyed"
    );

    // Tantivy：BM25 可检索且 kb_id 已改写。
    let bm25_hits =
        perknow_index::Bm25Searcher::search_bm25_hits(&store, "kb-target", "硅的折射率", 5)
            .expect("bm25 restored");
    assert_eq!(bm25_hits.len(), 1);
    assert_eq!(bm25_hits[0].chunk_id, cid(1));
    assert_eq!(bm25_hits[0].kb_id, "kb-target");

    // 损坏的 qdrant 快照 → 明确失败（不静默成功）。
    let broken = root.join("snapshot-broken");
    std::fs::create_dir_all(broken.join("tantivy")).expect("broken dir");
    for entry in std::fs::read_dir(snapshot.join("tantivy")).expect("read tantivy") {
        let path = entry.expect("entry").path();
        if path.is_file() {
            std::fs::copy(
                &path,
                broken.join("tantivy").join(path.file_name().expect("name")),
            )
            .expect("copy tantivy");
        }
    }
    std::fs::write(broken.join("qdrant.snapshot"), b"not a qdrant snapshot")
        .expect("write corrupt snapshot");
    let error = store
        .restore("kb-broken", &broken)
        .await
        .expect_err("corrupt qdrant snapshot");
    println!("[snapshot] corrupt restore error={}", error.code.as_str());
    assert!(
        matches!(
            error.code,
            ErrorCode::IndexVersionMismatch | ErrorCode::IndexUnavailable
        ),
        "unexpected error code: {:?}",
        error.code
    );

    drop(store);
    let _ = std::fs::remove_dir_all(&root);
}
