//! `DocumentParser` 的 sidecar 实现 + 解析缓存（`contracts/data-model.md` §7）。
//!
//! 流程（`interface-contracts.md` §3.5）：
//!
//! 1. 校验类型（W4-C1 起 native sidecar 支持除 other 外的全部 FileKind：txt/md/pdf/docx/html/csv/xlsx/json/ipynb/code/image）；
//! 2. 算 `content_hash`，命中缓存直接返回（不启动 sidecar）；
//! 3. 未命中原样委托 sidecar `parse_file`（缓存由 sidecar 写，§6.4.7）；
//! 4. 校验返回的 `file_id/rel_path` 与请求一致（防止串档）。
//!
//! 缓存键与层级严格按 §7：`<kb_root>/cache/<file_id>/<parser_version>-<options_hash>/<content_hash>/`。
//! `kb_root` 从 `abs_path` 反推（`.../files/<rel_path>` 去掉后缀），因此建库暂存目录
//! （`<kb_id>.tmp/`）里的解析也会把缓存放进同一暂存目录，随后随 rename 一起搬走。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, ErrorCode, FileKind, FileRef, ParseOptions, ParsedDocument, ParserHealth,
};
use perknow_core::{internal_error, io_error, sha256_file, CancelToken};
use serde_json::{json, Value};

use crate::kinds::{kind_slug, supports_native};
use crate::ports::DocumentParser;
use crate::sidecar::{SidecarConfig, SidecarTransport};

/// 缓存目录里 options 哈希的长度（16 hex；与 Python 侧无关，只在 Rust 侧用于拼路径）。
const OPTIONS_HASH_LEN: usize = 16;

/// 解析器配置：由外壳组装（不读全局配置，便于测试替换）。
#[derive(Debug, Clone)]
pub struct ParserConfig {
    /// sidecar 进程配置。
    pub sidecar: SidecarConfig,
    /// `AppSettings.storage_root`：KB 根 = `storage_root/<kb_id>`（abs_path 反推失败时的兜底）。
    pub storage_root: PathBuf,
    /// native 解析器版本（缓存键；与 `ParsedDocument.parser.version` 对应）。
    pub native_parser_version: String,
    /// MinerU 版本（W4 起由 initialize 结果覆盖；W1 为 `None`）。
    pub mineru_parser_version: Option<String>,
}

impl ParserConfig {
    /// 用 sidecar 配置与存储根构造；native 版本取 `native-2`（DOCX 页级定位使旧缓存失效）。
    pub fn new(sidecar: SidecarConfig, storage_root: PathBuf) -> Self {
        Self {
            sidecar,
            storage_root,
            native_parser_version: "native-2".to_owned(),
            mineru_parser_version: None,
        }
    }
}

/// `DocumentParser` 的 sidecar 实现。
pub struct SidecarParser {
    config: ParserConfig,
    transport: Arc<Mutex<SidecarTransport>>,
}

impl SidecarParser {
    /// 构造（不启动进程；首个 `parse`/`health` 时才 spawn）。
    pub fn new(config: ParserConfig) -> Self {
        let transport = SidecarTransport::new(config.sidecar.clone());
        Self {
            config,
            transport: Arc::new(Mutex::new(transport)),
        }
    }

    /// 当前配置（只读）。
    pub fn config(&self) -> &ParserConfig {
        &self.config
    }

    /// 主动关闭 sidecar（应用退出时调用；`Drop` 也会尽力关闭）。
    pub async fn shutdown(&self) -> AppResult<()> {
        let transport = Arc::clone(&self.transport);
        tokio::task::spawn_blocking(move || {
            let mut guard = transport
                .lock()
                .map_err(|_| internal_error("parser transport poisoned"))?;
            guard.shutdown();
            Ok(())
        })
        .await
        .map_err(|_| internal_error("parser shutdown task join failed"))?
    }

    /// 缓存目录（供编排层清理/导出使用）。
    pub fn cache_dir_for(
        &self,
        kb_root: &Path,
        file_id: &str,
        parser_version: &str,
        opts: &ParseOptions,
        content_hash: &str,
    ) -> PathBuf {
        let token = format!("{}-{}", sanitize_token(parser_version), options_hash(opts));
        kb_root
            .join("cache")
            .join(sanitize_token(file_id))
            .join(token)
            .join(sanitize_token(content_hash))
    }

    fn cache_dir(
        &self,
        file: &FileRef,
        opts: &ParseOptions,
        content_hash: &str,
    ) -> AppResult<PathBuf> {
        let parser_version = if supports_native(file.kind) {
            self.config.native_parser_version.clone()
        } else {
            self.config.mineru_parser_version.clone().ok_or_else(|| {
                AppError::new(
                    ErrorCode::ParseUnsupported,
                    "MinerU parser version is not configured yet",
                )
            })?
        };
        let fallback = self.config.storage_root.join(&file.kb_id);
        let kb_root = kb_root_of(&file.abs_path, &file.rel_path, &fallback);
        Ok(self.cache_dir_for(&kb_root, &file.file_id, &parser_version, opts, content_hash))
    }

    fn parse_params(&self, file: &FileRef, opts: &ParseOptions, cache_dir: Option<&Path>) -> Value {
        let mut options = serde_json::Map::new();
        options.insert("mode".to_owned(), json!(&opts.mineru_mode));
        options.insert("keep_cache".to_owned(), json!(opts.cache_enabled));
        options.insert("ocr".to_owned(), json!(opts.ocr));
        if let Some(range) = &opts.page_range {
            options.insert(
                "page_range".to_owned(),
                json!({ "start": range.start, "end": range.end }),
            );
        }
        json!({
            "file_id": &file.file_id,
            "kb_id": &file.kb_id,
            "rel_path": &file.rel_path,
            "abs_path": &file.abs_path,
            "format": kind_slug(file.kind),
            "cache_dir": cache_dir
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default(),
            "options": Value::Object(options),
        })
    }
}

#[async_trait]
impl DocumentParser for SidecarParser {
    async fn parse(
        &self,
        file: FileRef,
        opts: ParseOptions,
        cancel: CancelToken,
    ) -> AppResult<ParsedDocument> {
        if !supports_native(file.kind) {
            return Err(AppError::new(
                ErrorCode::ParseUnsupported,
                "file type is not supported by the native parser",
            ));
        }

        let content_hash_value = match file.content_hash.clone() {
            Some(hash) => hash,
            None => sha256_file(Path::new(&file.abs_path))
                .map_err(|error| io_error("hash file for cache key", &error))?,
        };
        let cache_dir = if opts.cache_enabled {
            Some(self.cache_dir(&file, &opts, &content_hash_value)?)
        } else {
            None
        };
        if let Some(dir) = &cache_dir {
            if let Some(document) = read_cached(dir, &file) {
                return Ok(document);
            }
        }

        let params = self.parse_params(&file, &opts, cache_dir.as_deref());
        let transport = Arc::clone(&self.transport);
        let timeout = self.config.sidecar.request_timeout;
        let cancel_for_task = cancel.clone();
        let result = tokio::task::spawn_blocking(move || {
            let mut guard = transport
                .lock()
                .map_err(|_| internal_error("parser transport poisoned"))?;
            guard.call("parse_file", params, Some(&cancel_for_task), timeout)
        })
        .await
        .map_err(|_| internal_error("parser task join failed"))??;

        if cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let mut document: ParsedDocument = serde_json::from_value(result).map_err(|_| {
            AppError::new(
                ErrorCode::ParseFailed,
                "sidecar returned an invalid ParsedDocument",
            )
        })?;
        if document.file_id != file.file_id || document.rel_path != file.rel_path {
            return Err(AppError::new(
                ErrorCode::ParseFailed,
                "sidecar returned a document for another file",
            ));
        }
        if document.cache_path.is_none() {
            document.cache_path = cache_dir.map(|path| path.to_string_lossy().to_string());
        }
        Ok(document)
    }

    fn supports(&self, kind: FileKind, ext: &str) -> bool {
        let _ = ext;
        supports_native(kind)
    }

    async fn health(&self) -> AppResult<ParserHealth> {
        let transport = Arc::clone(&self.transport);
        let value = tokio::task::spawn_blocking(move || {
            let mut guard = transport
                .lock()
                .map_err(|_| internal_error("parser transport poisoned"))?;
            guard.health()
        })
        .await
        .map_err(|_| internal_error("parser health task join failed"))??;
        serde_json::from_value(value).map_err(|_| {
            AppError::new(
                ErrorCode::ParserUnavailable,
                "sidecar returned an invalid ParserHealth",
            )
        })
    }
}

fn read_cached(dir: &Path, file: &FileRef) -> Option<ParsedDocument> {
    let text = std::fs::read_to_string(dir.join("parsed.json")).ok()?;
    let mut document: ParsedDocument = serde_json::from_str(&text).ok()?;
    if document.file_id != file.file_id || document.rel_path != file.rel_path {
        return None;
    }
    document.cache_path = Some(dir.to_string_lossy().to_string());
    Some(document)
}

fn kb_root_of(abs_path: &str, rel_path: &str, fallback: &Path) -> PathBuf {
    if !rel_path.is_empty() {
        let posix = abs_path.replace('\\', "/");
        let suffix = format!("/files/{rel_path}");
        if posix.ends_with(&suffix) {
            let root = &posix[..posix.len() - suffix.len()];
            if !root.is_empty() {
                return PathBuf::from(root.replace('/', std::path::MAIN_SEPARATOR_STR));
            }
        }
    }
    fallback.to_path_buf()
}

fn options_hash(opts: &ParseOptions) -> String {
    let page = match &opts.page_range {
        Some(range) => format!("{}-{}", range.start, range.end),
        None => "none".to_owned(),
    };
    let canonical = format!(
        "mode={};keep_cache={};ocr={};page={}",
        opts.mineru_mode, opts.cache_enabled, opts.ocr, page
    );
    perknow_core::sha256_hex(canonical.as_bytes())
        .chars()
        .take(OPTIONS_HASH_LEN)
        .collect()
}

fn sanitize_token(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "unknown".to_owned()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kb_root_from_abs_path() {
        let root = kb_root_of(
            "/app_data/kbs/kb1/files/a.md",
            "a.md",
            Path::new("/fallback"),
        );
        assert!(root.to_string_lossy().ends_with("kb1"), "{root:?}");
        let nested = kb_root_of(
            "/app_data/kbs/kb1/files/x/y.md",
            "x/y.md",
            Path::new("/fallback"),
        );
        assert!(nested.to_string_lossy().ends_with("kb1"), "{nested:?}");
    }

    #[test]
    fn kb_root_falls_back_when_shape_differs() {
        let root = kb_root_of("/tmp/source/file.md", "file.md", Path::new("/fallback"));
        assert_eq!(root, PathBuf::from("/fallback"));
    }

    #[test]
    fn options_hash_is_stable_and_sensitive() {
        let base = ParseOptions {
            mineru_mode: "standard".to_owned(),
            cache_enabled: true,
            ocr: false,
            page_range: None,
        };
        let mut other = base.clone();
        other.mineru_mode = "flash".to_owned();
        assert_eq!(options_hash(&base), options_hash(&base.clone()));
        assert_ne!(options_hash(&base), options_hash(&other));
        assert_eq!(options_hash(&base).len(), OPTIONS_HASH_LEN);
    }

    #[test]
    fn cache_dir_layout() {
        let parser = SidecarParser::new(ParserConfig::new(
            SidecarConfig::default(),
            PathBuf::from("/kbs"),
        ));
        let dir = parser.cache_dir_for(
            Path::new("/kbs/kb1"),
            "f1",
            "native-1",
            &ParseOptions {
                mineru_mode: "standard".to_owned(),
                cache_enabled: true,
                ocr: false,
                page_range: None,
            },
            "abc",
        );
        let parts: Vec<String> = dir
            .components()
            .map(|part| part.as_os_str().to_string_lossy().to_string())
            .collect();
        assert!(parts.iter().any(|part| part == "cache"));
        assert!(parts.iter().any(|part| part == "f1"));
        assert!(parts.iter().any(|part| part == "abc"));
        assert!(parts.iter().any(|part| part.starts_with("native-1-")));
    }

    #[test]
    fn sanitize_keeps_tokens_safe() {
        assert_eq!(sanitize_token("native-1/x"), "native-1_x");
        assert_eq!(sanitize_token(""), "unknown");
    }
}
