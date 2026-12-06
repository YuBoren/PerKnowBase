//! 局部更新（patch）的应用与校验，以及“是否触发重构”的判定（DEC-20261026-05）。
//!
//! 规则：`None` 表示“不变”；越界一律 `SETTINGS_INVALID`；不可变项（`ui.max_tabs`）不在 patch 结构里，
//! 因此无法被改。重构判定只比对 `contracts/data-model.md` §4.4 列出的触发字段。

use perknow_contracts::{
    AppError, AppResult, AppSettings, AppSettingsPatch, ErrorCode, HybridSpec, KbSettings,
    KbSettingsPatch, RebuildReason, RebuildReasonDetail,
};
use serde::Serialize;

/// `SETTINGS_INVALID` 的统一构造。
pub fn invalid(message: &str) -> AppError {
    AppError::new(ErrorCode::SettingsInvalid, message.to_owned())
}

/// 枚举/标量的可读标签（用于 `RebuildReasonDetail` 的 old/new）。
pub fn label<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(text)) => text,
        Ok(other) => other.to_string(),
        Err(_) => "?".to_owned(),
    }
}

/// 校验混合检索参数（`data-model.md` §2.7：权重和 1、`rrf_k` 10..=200）。
pub fn validate_hybrid(spec: &HybridSpec) -> AppResult<()> {
    if let HybridSpec::Hybrid { weights, rrf_k } = spec {
        if !(0.0..=1.0).contains(&weights.bm25) || !(0.0..=1.0).contains(&weights.vector) {
            return Err(invalid("hybrid weights must be within 0..=1"));
        }
        if (weights.bm25 + weights.vector - 1.0).abs() > 1e-3 {
            return Err(invalid("hybrid weights must sum to 1"));
        }
        if !(10..=200).contains(rrf_k) {
            return Err(invalid("rrf_k must be within 10..=200"));
        }
    }
    Ok(())
}

/// 应用设置整体校验（导入路径用）。
pub fn validate_app_settings(settings: &AppSettings) -> AppResult<()> {
    if settings.storage.storage_root.trim().is_empty() {
        return Err(invalid("storage_root must not be empty"));
    }
    if !(10..=3600).contains(&settings.watch.interval_secs) {
        return Err(invalid("watch.interval_secs must be within 10..=3600"));
    }
    if !(1..=50).contains(&settings.search.top_k) {
        return Err(invalid("search.top_k must be within 1..=50"));
    }
    if !(10..=200).contains(&settings.search.rrf_k) {
        return Err(invalid("search.rrf_k must be within 10..=200"));
    }
    validate_hybrid(&settings.search.default_hybrid)?;
    if settings.display.top_k_options.is_empty() {
        return Err(invalid("display.top_k_options must not be empty"));
    }
    if settings
        .display
        .top_k_options
        .iter()
        .any(|value| !(1..=50).contains(value))
    {
        return Err(invalid(
            "display.top_k_options entries must be within 1..=50",
        ));
    }
    if !(80..=2000).contains(&settings.display.preview_chars) {
        return Err(invalid("display.preview_chars must be within 80..=2000"));
    }
    if settings.llm.cfg.timeout_ms == 0 {
        return Err(invalid("llm.timeout_ms must be positive"));
    }
    if settings.ui.max_tabs != 5 {
        return Err(invalid("ui.max_tabs is fixed at 5"));
    }
    Ok(())
}

/// 应用一组 patch 到应用设置。
pub fn apply_app_patch(
    mut current: AppSettings,
    patch: AppSettingsPatch,
) -> AppResult<AppSettings> {
    if let Some(group) = patch.storage {
        if let Some(root) = group.storage_root {
            if root.trim().is_empty() {
                return Err(invalid("storage_root must not be empty"));
            }
            current.storage.storage_root = root;
        }
        if let Some(limit) = group.history_limit {
            current.storage.history_limit = limit;
        }
    }
    if let Some(group) = patch.watch {
        if let Some(interval) = group.interval_secs {
            if !(10..=3600).contains(&interval) {
                return Err(invalid("watch.interval_secs must be within 10..=3600"));
            }
            current.watch.interval_secs = interval;
        }
        if let Some(active) = group.active_sync {
            current.watch.active_sync = active;
        }
    }
    if let Some(group) = patch.search {
        if let Some(spec) = group.default_hybrid {
            validate_hybrid(&spec)?;
            current.search.default_hybrid = spec;
        }
        if let Some(top_k) = group.top_k {
            if !(1..=50).contains(&top_k) {
                return Err(invalid("search.top_k must be within 1..=50"));
            }
            current.search.top_k = top_k;
        }
        if let Some(rrf_k) = group.rrf_k {
            if !(10..=200).contains(&rrf_k) {
                return Err(invalid("search.rrf_k must be within 10..=200"));
            }
            current.search.rrf_k = rrf_k;
        }
    }
    if let Some(group) = patch.display {
        if let Some(options) = group.top_k_options {
            if options.is_empty() || options.iter().any(|value| !(1..=50).contains(value)) {
                return Err(invalid(
                    "display.top_k_options entries must be within 1..=50",
                ));
            }
            current.display.top_k_options = options;
        }
        if let Some(preview_chars) = group.preview_chars {
            if !(80..=2000).contains(&preview_chars) {
                return Err(invalid("display.preview_chars must be within 80..=2000"));
            }
            current.display.preview_chars = preview_chars;
        }
    }
    if let Some(group) = patch.llm {
        if let Some(mut cfg) = group.cfg {
            if cfg.timeout_ms == 0 {
                return Err(invalid("llm.timeout_ms must be positive"));
            }
            // 密钥不在 patch 里：`has_key` 以已存值为准，避免前端用旧快照覆盖。
            cfg.has_key = current.llm.cfg.has_key;
            current.llm.cfg = cfg;
        }
        if let Some(enabled) = group.enabled {
            current.llm.enabled = enabled;
        }
    }
    if let Some(group) = patch.ui {
        if let Some(locale) = group.locale {
            if locale.len() < 2 {
                return Err(invalid("ui.locale must be at least 2 characters"));
            }
            current.ui.locale = locale;
        }
        if let Some(theme) = group.theme {
            if theme.trim().is_empty() {
                return Err(invalid("ui.theme must not be empty"));
            }
            current.ui.theme = theme;
        }
    }
    current.ui.max_tabs = 5;
    validate_app_settings(&current)?;
    Ok(current)
}

/// 库级 patch 的结果：新设置 + 是否需重构 + 触发字段差异。
#[derive(Debug, Clone)]
pub struct KbPatchOutcome {
    /// 更新后的设置。
    pub settings: KbSettings,
    /// 是否需要重建索引（**不自动执行**）。
    pub requires_rebuild: bool,
    /// 触发原因分类。
    pub reason: Option<RebuildReason>,
    /// 逐字段差异。
    pub reasons: Vec<RebuildReasonDetail>,
}

/// 应用一组 patch 到库级设置，并判定是否触发重构。
pub fn apply_kb_patch(current: KbSettings, patch: KbSettingsPatch) -> AppResult<KbPatchOutcome> {
    let mut next = current.clone();

    if let Some(group) = patch.chunk {
        if let Some(strategy) = group.strategy {
            next.chunk.strategy = strategy;
        }
        if let Some(max_chars) = group.max_chars {
            if max_chars == 0 {
                return Err(invalid("chunk.max_chars must be positive"));
            }
            next.chunk.max_chars = max_chars;
        }
        if let Some(overlap) = group.overlap_chars {
            if overlap >= next.chunk.max_chars {
                return Err(invalid(
                    "chunk.overlap_chars must be smaller than chunk.max_chars",
                ));
            }
            next.chunk.overlap_chars = overlap;
        }
        if let Some(code_aware) = group.code_aware {
            next.chunk.code_aware = code_aware;
        }
    }
    if let Some(group) = patch.embedding {
        if let Some(model_id) = group.model_id {
            if model_id.trim().is_empty() {
                return Err(invalid("embedding.model_id must not be empty"));
            }
            next.embedding.model_id = model_id;
        }
        if let Some(dim) = group.dim {
            if ![128u32, 256, 512, 768].contains(&dim) {
                return Err(invalid("embedding.dim must be one of 128/256/512/768"));
            }
            next.embedding.dim = dim;
        }
        if let Some(batch_size) = group.batch_size {
            if batch_size == 0 {
                return Err(invalid("embedding.batch_size must be positive"));
            }
            next.embedding.batch_size = batch_size;
        }
        if let Some(image_enabled) = group.image_enabled {
            next.embedding.image_enabled = image_enabled;
        }
    }
    if let Some(group) = patch.parse {
        if let Some(mode) = group.mineru_mode {
            next.parse.mineru_mode = mode;
        }
        if let Some(cache_enabled) = group.cache_enabled {
            next.parse.cache_enabled = cache_enabled;
        }
        if let Some(keep) = group.keep_cache_on_export {
            next.parse.keep_cache_on_export = keep;
        }
    }
    if let Some(search) = patch.search {
        if let Some(rrf_k) = search.overrides.rrf_k {
            if !(10..=200).contains(&rrf_k) {
                return Err(invalid("search.overrides.rrf_k must be within 10..=200"));
            }
        }
        if let Some(spec) = search.overrides.default_hybrid.as_ref() {
            validate_hybrid(spec)?;
        }
        next.search = search;
    }

    let reasons = collect_rebuild_reasons(&current, &next);
    let reason = if reasons.is_empty() {
        None
    } else {
        Some(reason_for(&reasons))
    };
    Ok(KbPatchOutcome {
        settings: next,
        requires_rebuild: !reasons.is_empty(),
        reason,
        reasons,
    })
}

/// `data-model.md` §4.4 的“触发重建”字段差异。
pub fn collect_rebuild_reasons(
    current: &KbSettings,
    next: &KbSettings,
) -> Vec<RebuildReasonDetail> {
    let mut reasons = Vec::new();
    if current.chunk.strategy != next.chunk.strategy {
        reasons.push(detail(
            "chunk.strategy",
            label(&current.chunk.strategy),
            label(&next.chunk.strategy),
        ));
    }
    if current.chunk.max_chars != next.chunk.max_chars {
        reasons.push(detail(
            "chunk.max_chars",
            current.chunk.max_chars.to_string(),
            next.chunk.max_chars.to_string(),
        ));
    }
    if current.chunk.overlap_chars != next.chunk.overlap_chars {
        reasons.push(detail(
            "chunk.overlap_chars",
            current.chunk.overlap_chars.to_string(),
            next.chunk.overlap_chars.to_string(),
        ));
    }
    if current.embedding.model_id != next.embedding.model_id {
        reasons.push(detail(
            "embedding.model_id",
            current.embedding.model_id.clone(),
            next.embedding.model_id.clone(),
        ));
    }
    if current.embedding.dim != next.embedding.dim {
        reasons.push(detail(
            "embedding.dim",
            current.embedding.dim.to_string(),
            next.embedding.dim.to_string(),
        ));
    }
    if current.parse.mineru_mode != next.parse.mineru_mode {
        reasons.push(detail(
            "parse.mineru_mode",
            label(&current.parse.mineru_mode),
            label(&next.parse.mineru_mode),
        ));
    }
    reasons
}

fn detail(field: &str, old: String, new: String) -> RebuildReasonDetail {
    RebuildReasonDetail {
        field: field.to_owned(),
        old,
        new,
    }
}

fn reason_for(reasons: &[RebuildReasonDetail]) -> RebuildReason {
    if reasons.iter().any(|item| item.field.starts_with("chunk.")) {
        RebuildReason::ChunkStrategy
    } else if reasons
        .iter()
        .any(|item| item.field.starts_with("embedding."))
    {
        RebuildReason::EmbeddingModel
    } else {
        RebuildReason::ParseMode
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults::{default_app_settings, default_kb_settings};
    use perknow_contracts::{
        AppSettingsPatch, ChunkCfgPatch, ChunkStrategy, KbSettingsPatch, WatchSettingsPatch,
    };

    fn app_fixture() -> AppSettings {
        default_app_settings(std::path::Path::new("/tmp/perknowbase-test"))
    }

    #[test]
    fn watch_interval_is_bounded() {
        let patch = AppSettingsPatch {
            watch: Some(WatchSettingsPatch {
                interval_secs: Some(5),
                active_sync: None,
            }),
            ..AppSettingsPatch::default()
        };
        let error = apply_app_patch(app_fixture(), patch).expect_err("interval 5 is invalid");
        assert_eq!(error.code, ErrorCode::SettingsInvalid);
    }

    #[test]
    fn chunk_strategy_change_requires_rebuild() {
        let current = default_kb_settings(&app_fixture());
        let patch = KbSettingsPatch {
            chunk: Some(ChunkCfgPatch {
                strategy: Some(ChunkStrategy::Semantic),
                max_chars: None,
                overlap_chars: None,
                code_aware: None,
            }),
            ..KbSettingsPatch::default()
        };
        let outcome = apply_kb_patch(current, patch).expect("patch applies");
        assert!(outcome.requires_rebuild);
        assert_eq!(outcome.reason, Some(RebuildReason::ChunkStrategy));
        assert_eq!(outcome.reasons.len(), 1);
        assert_eq!(outcome.reasons[0].field, "chunk.strategy");
    }

    #[test]
    fn empty_patch_keeps_settings_unrebuilt() {
        let current = default_kb_settings(&app_fixture());
        let outcome = apply_kb_patch(current, KbSettingsPatch::default()).expect("empty patch");
        assert!(!outcome.requires_rebuild);
        assert!(outcome.reason.is_none());
        assert!(outcome.reasons.is_empty());
    }
}
