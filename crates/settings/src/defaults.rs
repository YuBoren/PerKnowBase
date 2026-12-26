//! 设置默认值（`contracts/data-model.md` §2.14）。
//!
//! 默认值集中在两处：本文件和 `contracts/schemas/app-settings.schema.json`。改默认值必须同时改契约
//! （MINOR）与本文件；`scripts/validate-contracts.ps1` 不会比对两者，评审时人工核对。

use std::path::Path;

use perknow_contracts::{
    AppSettings, ChunkCfg, ChunkStrategy, CreatedFrom, DisplaySettings, EmbeddingCfg, HistoryLimit,
    HybridSpec, KbSearchCfg, KbSearchOverrides, KbSettings, LlmCfg, LlmProvider, LlmSettings,
    MineruMode, ParseCfg, SearchSettings, StorageSettings, UiSettings, WatchSettings,
    CONTRACT_VERSION,
};

/// 本 crate 的版本（= workspace 版本），写入 `created_from.app_version`。
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// 应用设置默认值。`storage_root` 由外壳传入（默认 `<app_data>/kbs`）。
pub fn default_app_settings(storage_root: &Path) -> AppSettings {
    AppSettings {
        storage: StorageSettings {
            storage_root: storage_root.to_string_lossy().to_string(),
            history_limit: HistoryLimit {
                max_items: 500,
                max_bytes: 50 * 1024 * 1024,
            },
        },
        watch: WatchSettings {
            interval_secs: 60,
            active_sync: true,
        },
        search: SearchSettings {
            default_hybrid: HybridSpec::default_hybrid(),
            top_k: 10,
            rrf_k: 60,
        },
        display: DisplaySettings {
            top_k_options: vec![5, 10, 20],
            preview_chars: 240,
        },
        llm: LlmSettings {
            cfg: LlmCfg {
                provider: LlmProvider::OpenaiCompat,
                base_url: String::new(),
                model: String::new(),
                timeout_ms: 60_000,
                max_tokens: None,
                has_key: false,
            },
            enabled: false,
        },
        ui: UiSettings {
            max_tabs: 5,
            locale: "zh-CN".to_owned(),
            theme: "system".to_owned(),
        },
    }
}

/// 库级设置默认值：分块/嵌入/解析用契约默认值，检索继承应用级。
pub fn default_kb_settings(app: &AppSettings) -> KbSettings {
    KbSettings {
        chunk: ChunkCfg {
            strategy: ChunkStrategy::Recursive,
            max_chars: 800,
            overlap_chars: 120,
            code_aware: true,
        },
        embedding: EmbeddingCfg {
            // W3-B5：真实多语种语义模型（DEC-20261219-48）；与 perknow_pipeline::SEMANTIC_MODEL_ID 一致。
            // W5-A3：可选模型由外壳用 PKE_EMBED_MODEL_ID / PKE_EMBED_DIM 声明（缺省=distiluse 768），
            // 新库的 settings_snapshot / vector_model 与活动嵌入器保持一致（见 DEC-20261226-62）。
            model_id: std::env::var("PKE_EMBED_MODEL_ID")
                .ok()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| "distiluse-base-multilingual-cased-v2-int8".to_owned()),
            dim: std::env::var("PKE_EMBED_DIM")
                .ok()
                .and_then(|value| value.trim().parse::<u32>().ok())
                .filter(|value| *value > 0)
                .unwrap_or(768),
            batch_size: 16,
            image_enabled: true,
        },
        parse: ParseCfg {
            mineru_mode: MineruMode::Standard,
            cache_enabled: true,
            keep_cache_on_export: false,
        },
        search: KbSearchCfg {
            overrides: KbSearchOverrides {
                default_hybrid: Some(app.search.default_hybrid.clone()),
                rrf_k: Some(app.search.rrf_k),
            },
        },
        created_from: CreatedFrom {
            app_version: APP_VERSION.to_owned(),
            contract_version: CONTRACT_VERSION.to_owned(),
        },
    }
}
