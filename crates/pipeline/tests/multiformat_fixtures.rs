//! W4-C1 多格式 fixtures 回归（真实 Python sidecar → ParsedDocument → RecursiveChunker）。
//!
//! 读取 `tests/integration/fixtures/manifest.json` 的契约级期望，对 12 个 fixture 逐个断言：
//! block_types（exact/包含）、text_contains、page_count、warnings、table（csv/xlsx）、images（IMAGE 块/定位符）、
//! 以及 RecursiveChunker 的 `chunk.min_chunks` 与 `chunk.content_must_include`；并验证第二次 parse 命中缓存。
//!
//! 环境依赖：与 `sidecar_roundtrip.rs` 相同（Python 能 import perknow_parsers，且已按
//! `python/parsers/pyproject.toml` 安装 W4 依赖 pypdf/python-docx/openpyxl）。
//! - 解释器缺失/起不来（PARSER_UNAVAILABLE）→ 打印 skip 并返回；
//! - sidecar 报 `parser_dependency_missing`（如 CI rust 作业未 pip install）→ 打印 skip 并返回
//!   （W4 解析回归由 CI 的 python 作业 `test_integration_fixtures.py` 保证必跑）；
//! - 其余错误一律失败。

use std::path::{Path, PathBuf};

use perknow_contracts::{
    BlockType, ChunkOptions, FileKind, FileRef, ParseOptions, ParseWarningCode, ParsedDocument,
    SourceLocation,
};
use perknow_core::CancelToken;
use perknow_pipeline::{
    Chunker, DocumentParser, ParserConfig, RecursiveChunker, SidecarConfig, SidecarParser,
};
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixtures_root() -> PathBuf {
    repo_root().join("tests/integration/fixtures")
}

fn python_src() -> Option<PathBuf> {
    let path = repo_root().join("python/parsers/src");
    path.is_dir().then_some(path)
}

fn python_program() -> String {
    std::env::var("PERKNOW_PARSERS_PROGRAM")
        .unwrap_or_else(|_| if cfg!(windows) { "python" } else { "python3" }.to_owned())
}

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("multiformat-fixtures")
}

fn file_kind(slug: &str) -> FileKind {
    match slug {
        "text" => FileKind::Text,
        "markdown" => FileKind::Markdown,
        "pdf" => FileKind::Pdf,
        "docx" => FileKind::Docx,
        "html" => FileKind::Html,
        "csv" => FileKind::Csv,
        "xlsx" => FileKind::Xlsx,
        "json" => FileKind::Json,
        "notebook" => FileKind::Notebook,
        "code" => FileKind::Code,
        "image" => FileKind::Image,
        _ => FileKind::Other,
    }
}

fn block_type_slug(block_type: BlockType) -> &'static str {
    match block_type {
        BlockType::Text => "TEXT",
        BlockType::Title => "TITLE",
        BlockType::Table => "TABLE",
        BlockType::Code => "CODE",
        BlockType::Image => "IMAGE",
        BlockType::List => "LIST",
    }
}

fn warning_slug(code: ParseWarningCode) -> &'static str {
    match code {
        ParseWarningCode::Encrypted => "ENCRYPTED",
        ParseWarningCode::Partial => "PARTIAL",
        ParseWarningCode::EmptyText => "EMPTY_TEXT",
        ParseWarningCode::TooLarge => "TOO_LARGE",
        ParseWarningCode::OcrRequired => "OCR_REQUIRED",
        ParseWarningCode::Fallback => "FALLBACK",
    }
}

/// 把解析产物里可供检索的文本聚起来（块 text + 表格渲染行），对应 manifest.text_contains。
fn aggregate_text(doc: &ParsedDocument) -> String {
    let mut parts: Vec<String> = Vec::new();
    for block in &doc.blocks {
        if let Some(text) = &block.text {
            parts.push(text.clone());
        }
        if let Some(table) = &block.table {
            for row in &table.rows {
                parts.push(row.join(" | "));
            }
        }
    }
    parts.join("\n")
}

fn options() -> ParseOptions {
    ParseOptions {
        mineru_mode: "standard".to_owned(),
        cache_enabled: true,
        ocr: false,
        page_range: None,
    }
}

fn expected_strings(expect: &Value, key: &str) -> Vec<String> {
    expect
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn is_dependency_missing(error: &perknow_contracts::AppError) -> bool {
    error
        .details
        .as_ref()
        .and_then(|details| details.get("reason"))
        .and_then(Value::as_str)
        == Some("parser_dependency_missing")
}

fn build_parser(python_path: PathBuf) -> SidecarParser {
    let mut config = SidecarConfig::development(Some(python_path));
    config.program = python_program();
    config.start_timeout = std::time::Duration::from_secs(20);
    SidecarParser::new(ParserConfig::new(config, workspace()))
}

#[tokio::test]
async fn all_manifest_fixtures_parse_chunk_and_hit_cache() {
    let Some(python_path) = python_src() else {
        eprintln!("skip: python/parsers/src is missing");
        return;
    };
    let manifest_path = fixtures_root().join("manifest.json");
    let manifest: Value = serde_json::from_str(
        &std::fs::read_to_string(&manifest_path).expect("read fixtures manifest"),
    )
    .expect("parse fixtures manifest");
    let entries = manifest["fixtures"].as_array().expect("fixtures array");
    assert!(entries.len() >= 12, "expected all 12 manifest fixtures");

    let parser = build_parser(python_path);
    let chunker = RecursiveChunker;
    let chunk_options = ChunkOptions {
        strategy: "recursive".to_owned(),
        max_chars: 800,
        overlap_chars: 120,
        code_aware: true,
    };

    for (index, entry) in entries.iter().enumerate() {
        let rel_path = entry["path"].as_str().expect("fixture path");
        let kind_slug = entry["kind"].as_str().expect("fixture kind");
        let kind = file_kind(kind_slug);
        let abs_path: PathBuf = fixtures_root().join(rel_path);
        let file = FileRef {
            kb_id: "kb-fixtures".to_owned(),
            file_id: perknow_core::new_file_id(),
            rel_path: rel_path.to_owned(),
            abs_path: abs_path.to_string_lossy().to_string(),
            kind,
            size: std::fs::metadata(&abs_path)
                .expect("fixture metadata")
                .len(),
            content_hash: None,
        };
        let document = match parser
            .parse(file.clone(), options(), CancelToken::new())
            .await
        {
            Ok(document) => document,
            Err(error) => {
                if error.code == perknow_contracts::ErrorCode::ParserUnavailable
                    || is_dependency_missing(&error)
                {
                    eprintln!(
                        "skip: python sidecar unavailable or W4 deps missing ({}); \
                         run pip install -e python/parsers to run this fixture regression",
                        error.message
                    );
                    let _ = parser.shutdown().await;
                    return;
                }
                panic!(
                    "parse failed for {rel_path} (#{index}): {}: {}",
                    error.code.as_str(),
                    error.message
                );
            }
        };

        assert_eq!(document.kind, kind, "{rel_path}: kind");
        assert_eq!(document.rel_path, rel_path, "{rel_path}: rel_path");

        let expect = &entry["expect"];
        let actual_types: Vec<&str> = document
            .blocks
            .iter()
            .map(|block| block_type_slug(block.block_type))
            .collect();
        let expected_types = expected_strings(expect, "block_types");
        if !expected_types.is_empty() {
            let exact = expect
                .get("block_types_exact")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if exact {
                assert_eq!(
                    actual_types, expected_types,
                    "{rel_path}: block types (exact)"
                );
            } else {
                for expected in &expected_types {
                    assert!(
                        actual_types.iter().any(|actual| actual == expected),
                        "{rel_path}: block types {actual_types:?} missing {expected}"
                    );
                }
            }
        }

        let aggregate = aggregate_text(&document);
        for needle in expected_strings(expect, "text_contains") {
            assert!(
                aggregate.contains(&needle),
                "{rel_path}: text_contains missing {needle:?} in {aggregate:?}"
            );
        }
        if let Some(page_count) = expect.get("page_count") {
            if page_count.is_null() {
                assert_eq!(document.page_count, None, "{rel_path}: page_count");
            } else {
                assert_eq!(
                    document.page_count.map(u64::from),
                    page_count.as_u64(),
                    "{rel_path}: page_count"
                );
            }
        }

        let actual_warnings: Vec<&str> = document
            .warnings
            .iter()
            .map(|warning| warning_slug(warning.code))
            .collect();
        if expect.get("warnings").is_some() {
            let expected_warnings = expected_strings(expect, "warnings");
            assert_eq!(actual_warnings, expected_warnings, "{rel_path}: warnings");
        }
        if let Some(minimum) = expect.get("warnings_min").and_then(Value::as_array) {
            for code in minimum.iter().filter_map(Value::as_str) {
                assert!(
                    actual_warnings.contains(&code),
                    "{rel_path}: warnings {actual_warnings:?} missing {code}"
                );
            }
        }

        if let Some(table_expect) = expect.get("table") {
            let table_blocks: Vec<_> = document
                .blocks
                .iter()
                .filter(|block| block.block_type == BlockType::Table)
                .collect();
            if let Some(sheets) = table_expect.get("sheets").and_then(Value::as_array) {
                let expected_sheets: Vec<&str> = sheets.iter().filter_map(Value::as_str).collect();
                let actual_sheets: Vec<&str> = table_blocks
                    .iter()
                    .filter_map(|block| block.table.as_ref().map(|table| table.sheet.as_str()))
                    .collect();
                assert_eq!(actual_sheets, expected_sheets, "{rel_path}: xlsx sheets");
                for block in &table_blocks {
                    let Some(table) = block.table.as_ref() else {
                        continue;
                    };
                    assert!(!table.rows.is_empty(), "{rel_path}: sheet rows");
                    match &block.source_location {
                        SourceLocation::Table { sheet, .. } => {
                            assert_eq!(sheet, &table.sheet, "{rel_path}: table location sheet")
                        }
                        other => panic!("{rel_path}: expected table location, got {other:?}"),
                    }
                }
            } else {
                assert_eq!(table_blocks.len(), 1, "{rel_path}: single TABLE block");
                let table = table_blocks[0].table.as_ref().expect("table data");
                assert_eq!(
                    table.sheet,
                    table_expect["sheet"].as_str().unwrap_or_default(),
                    "{rel_path}: csv sheet"
                );
                assert_eq!(
                    table.rows.len() as u64,
                    table_expect["rows"].as_u64().unwrap_or(u64::MAX),
                    "{rel_path}: csv rows"
                );
                if let Some(cols) = table_expect.get("cols").and_then(Value::as_u64) {
                    assert!(
                        table.rows.iter().all(|row| row.len() as u64 == cols),
                        "{rel_path}: csv cols"
                    );
                }
                match &table_blocks[0].source_location {
                    SourceLocation::Table { sheet, .. } => {
                        assert_eq!(sheet, &table.sheet, "{rel_path}: table location sheet")
                    }
                    other => panic!("{rel_path}: expected table location, got {other:?}"),
                }
            }
        }

        if let Some(images) = expect.get("images").and_then(Value::as_array) {
            for image_expect in images {
                let expected_rel = image_expect["rel_path"].as_str().expect("image rel_path");
                let matches: Vec<_> = document
                    .blocks
                    .iter()
                    .filter(|block| {
                        block.block_type == BlockType::Image
                            && block
                                .image
                                .as_ref()
                                .map(|image| image.rel_path == expected_rel)
                                .unwrap_or(false)
                    })
                    .collect();
                assert_eq!(
                    matches.len(),
                    1,
                    "{rel_path}: one IMAGE block for {expected_rel}"
                );
                let block = matches[0];
                assert_eq!(block.text, None, "{rel_path}: image block has no text");
                match &block.source_location {
                    SourceLocation::Image { file } => {
                        assert_eq!(file, expected_rel, "{rel_path}: image location")
                    }
                    other => panic!("{rel_path}: expected image location, got {other:?}"),
                }
            }
        }

        // RecursiveChunker：manifest 的 chunk 期望（min_chunks / content_must_include）。
        let chunks = chunker
            .chunk("kb-fixtures", &document, &chunk_options)
            .expect("chunk fixture");
        if let Some(chunk_expect) = expect.get("chunk") {
            if let Some(minimum) = chunk_expect.get("min_chunks").and_then(Value::as_u64) {
                assert!(
                    chunks.len() as u64 >= minimum,
                    "{rel_path}: chunks {} < min_chunks {minimum}",
                    chunks.len()
                );
            }
            let chunk_text = chunks
                .iter()
                .map(|chunk| chunk.content.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            for needle in expected_strings(chunk_expect, "content_must_include") {
                assert!(
                    chunk_text.contains(&needle),
                    "{rel_path}: chunk content missing {needle:?}"
                );
            }
        }
        // 所有 chunk 的 content_hash 必须是 64 位十六进制（内容非空）。
        for chunk in &chunks {
            assert_eq!(
                chunk.content_hash.len(),
                64,
                "{rel_path}: chunk hash length"
            );
            assert!(
                !chunk.content.trim().is_empty(),
                "{rel_path}: empty chunk content"
            );
        }

        // 第二次 parse：命中解析缓存（不重启 sidecar；结果一致；cache_path 指向缓存目录）。
        let cached = parser
            .parse(file.clone(), options(), CancelToken::new())
            .await
            .unwrap_or_else(|error| panic!("{rel_path}: cache hit failed: {}", error.message));
        let cache_path = cached.cache_path.clone().expect("cache_path on hit");
        assert!(
            Path::new(&cache_path).join("parsed.json").is_file(),
            "{rel_path}: parsed.json missing in cache"
        );
        assert_eq!(
            cached.blocks.len(),
            document.blocks.len(),
            "{rel_path}: cached block count"
        );
        assert_eq!(cached.kind, document.kind);
    }

    parser.shutdown().await.expect("shutdown sidecar");
}
