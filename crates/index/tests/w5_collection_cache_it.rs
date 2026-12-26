//! W5-B1：collection 校验缓存与维度变化重建集成测试。
//!
//! 需要真 Qdrant 二进制：`PKE_QDRANT_BIN`；未设置时 `[skip]`。

use std::path::{Path, PathBuf};

use perknow_contracts::{Distance, ErrorCode, VectorCfg};
use perknow_index::{IndexService, IndexStore};

fn binary() -> Option<PathBuf> {
    let path = std::env::var("PKE_QDRANT_BIN").ok()?;
    let path = PathBuf::from(path);
    path.is_file().then_some(path)
}

fn install(binary: &Path, app_data: &Path) {
    let name = if cfg!(windows) {
        "qdrant.exe"
    } else {
        "qdrant"
    };
    std::fs::create_dir_all(app_data.join("qdrant").join("bin")).expect("qdrant bin dir");
    std::fs::copy(binary, app_data.join("qdrant").join("bin").join(name)).expect("copy qdrant");
}

fn cfg(kb_id: &str, dim: u32) -> VectorCfg {
    VectorCfg {
        collection: perknow_index::collection_name(kb_id),
        dim,
        distance: Distance::Cosine,
        on_disk: true,
    }
}

#[tokio::test(flavor = "current_thread")]
async fn collection_cache_invalidates_on_recreate_restore_and_dimension_change() {
    let Some(bin) = binary() else {
        eprintln!("[skip] PKE_QDRANT_BIN not set");
        return;
    };
    let root = std::env::temp_dir().join(format!("pke-w5-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let app_data = root.join("appdata");
    install(&bin, &app_data);
    let store = IndexStore::with_qdrant(&app_data);
    let kb_id = "kb-w5-cache";

    let cfg_4 = cfg(kb_id, 4);
    store
        .ensure_collection(kb_id, &cfg_4)
        .await
        .expect("ensure dim4");
    assert!(store.collection_verified(kb_id, &cfg_4));
    // 重复 ensure 走缓存成功（不再访问 Qdrant）。
    store
        .ensure_collection(kb_id, &cfg_4)
        .await
        .expect("ensure cached");

    // 维度变化重建（W5-B1 / DEC-20261221-55）：删集合按新维度创建，缓存切换为新规格。
    let cfg_8 = cfg(kb_id, 8);
    store
        .recreate_collection(kb_id, &cfg_8)
        .await
        .expect("recreate dim8");
    assert!(store.collection_verified(kb_id, &cfg_8));
    assert!(!store.collection_verified(kb_id, &cfg_4));

    // 旧维度规格再校验必须报 INDEX_VERSION_MISMATCH（不会误用旧缓存）。
    let error = store
        .ensure_collection(kb_id, &cfg_4)
        .await
        .expect_err("old dim must mismatch");
    assert_eq!(error.code, ErrorCode::IndexVersionMismatch);

    // 恢复快照会替换 collection：缓存必须失效，随后重新校验成功。
    let snapshot = root.join("snapshot");
    store.snapshot(kb_id, &snapshot).await.expect("snapshot");
    store.restore(kb_id, &snapshot).await.expect("restore");
    assert!(
        !store.collection_verified(kb_id, &cfg_8),
        "restore must invalidate collection cache"
    );
    store
        .ensure_collection(kb_id, &cfg_8)
        .await
        .expect("ensure after restore");
    assert!(store.collection_verified(kb_id, &cfg_8));

    let _ = std::fs::remove_dir_all(&root);
}
