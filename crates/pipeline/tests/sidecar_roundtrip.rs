//! 集成测试：真实 Python sidecar（txt/md/ipynb）→ `ParsedDocument` + 缓存命中 + 分块。
//!
//! 环境依赖：`python`/`python3` 能 import `perknow_parsers`（`PYTHONPATH` 由本测试指向
//! `python/parsers/src`）。找不到解释器或 sidecar 起不来时 **跳过**（打印原因），
//! 其余错误一律失败——避免把“协议/解析回归”当成环境问题吞掉。

use std::path::PathBuf;

use perknow_contracts::{BlockType, ChunkOptions, FileKind, FileRef, ParseOptions, ParsedDocument};
use perknow_core::CancelToken;
use perknow_pipeline::{
    Chunker, DocumentParser, ParserConfig, RecursiveChunker, SidecarConfig, SidecarParser,
};

fn python_src() -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("python")
        .join("parsers")
        .join("src");
    path.is_dir().then_some(path)
}

fn python_program() -> String {
    std::env::var("PERKNOW_PARSERS_PROGRAM")
        .unwrap_or_else(|_| if cfg!(windows) { "python" } else { "python3" }.to_owned())
}

fn options() -> ParseOptions {
    ParseOptions {
        mineru_mode: "standard".to_owned(),
        cache_enabled: true,
        ocr: false,
        page_range: None,
    }
}

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sidecar-roundtrip")
}

fn build_parser(python_path: PathBuf, workspace: PathBuf) -> SidecarParser {
    let mut config = SidecarConfig::development(Some(python_path));
    config.program = python_program();
    // 测试里缩短失败等待，避免 CI 在“没装 python”时卡满 20s。
    config.start_timeout = std::time::Duration::from_secs(15);
    SidecarParser::new(ParserConfig::new(config, workspace))
}

/// 准备一个 `<kb_root>/files/<rel_path>` 文件，返回 FileRef 与 kb_id。
fn stage_file(kb_id: &str, file_id: &str, rel_path: &str, content: &str) -> FileRef {
    let kb_root = workspace().join(kb_id);
    let abs_path = kb_root.join("files").join(rel_path);
    if let Some(parent) = abs_path.parent() {
        std::fs::create_dir_all(parent).expect("create fixture dirs");
    }
    std::fs::write(&abs_path, content).expect("write fixture");
    let size = std::fs::metadata(&abs_path)
        .expect("fixture metadata")
        .len();
    FileRef {
        kb_id: kb_id.to_owned(),
        file_id: file_id.to_owned(),
        rel_path: rel_path.to_owned(),
        abs_path: abs_path.to_string_lossy().to_string(),
        kind: FileKind::Markdown,
        size,
        content_hash: None,
    }
}

async fn parse_or_skip(
    parser: &SidecarParser,
    file: FileRef,
    opts: ParseOptions,
) -> Option<ParsedDocument> {
    match parser.parse(file, opts, CancelToken::new()).await {
        Ok(document) => Some(document),
        Err(error) => {
            if error.code == perknow_contracts::ErrorCode::ParserUnavailable {
                eprintln!(
                    "skip: parser sidecar unavailable ({}); set PERKNOW_PARSERS_PROGRAM if needed",
                    error.message
                );
                None
            } else {
                panic!("parse failed: {}: {}", error.code.as_str(), error.message);
            }
        }
    }
}

#[tokio::test]
async fn markdown_parse_writes_cache_and_hits_it() {
    let Some(python_path) = python_src() else {
        eprintln!("skip: python/parsers/src is missing");
        return;
    };
    let parser = build_parser(python_path, workspace());
    let kb_id = perknow_core::new_kb_id();
    let file_id = perknow_core::new_file_id();
    let file = stage_file(
        &kb_id,
        &file_id,
        "optics/basics.md",
        "# 光学基础\n\n硅的折射率约为 3.5。\n\n```python\nn = 3.5\n```\n",
    );

    let Some(first) = parse_or_skip(&parser, file.clone(), options()).await else {
        let _ = parser.shutdown().await;
        return;
    };
    assert_eq!(first.rel_path, "optics/basics.md");
    assert_eq!(first.parser.name, "native");
    let types: Vec<BlockType> = first.blocks.iter().map(|block| block.block_type).collect();
    assert_eq!(
        types,
        vec![BlockType::Title, BlockType::Text, BlockType::Code]
    );
    assert_eq!(first.blocks[2].text.as_deref(), Some("n = 3.5"));
    let cache_dir = PathBuf::from(first.cache_path.clone().expect("cache_path"));
    assert!(
        cache_dir.join("parsed.json").is_file(),
        "cache file missing"
    );
    assert!(cache_dir.join("meta.json").is_file(), "cache meta missing");

    // 第二次：缓存命中（不再调用 sidecar，结果应与首次一致）。
    let second = parser
        .parse(file.clone(), options(), CancelToken::new())
        .await
        .expect("cache hit");
    assert_eq!(second.blocks.len(), first.blocks.len());
    assert_eq!(second.blocks[2].text, first.blocks[2].text);

    // 分块：确定性 + 定位符 + 64 位哈希。
    let chunker = RecursiveChunker;
    let chunk_options = ChunkOptions {
        strategy: "recursive".to_owned(),
        max_chars: 200,
        overlap_chars: 40,
        code_aware: true,
    };
    let chunks = chunker
        .chunk(&kb_id, &second, &chunk_options)
        .expect("chunk");
    assert!(!chunks.is_empty());
    assert!(chunks.iter().all(|chunk| chunk.content_hash.len() == 64));
    assert!(chunks.iter().all(|chunk| !chunk.content.trim().is_empty()));
    let again = chunker
        .chunk(&kb_id, &second, &chunk_options)
        .expect("chunk again");
    assert_eq!(chunks.len(), again.len());
    for (left, right) in chunks.iter().zip(again.iter()) {
        assert_eq!(left.content, right.content);
        assert_eq!(left.source_location, right.source_location);
    }

    parser.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn notebook_cells_keep_cell_locations() {
    let Some(python_path) = python_src() else {
        eprintln!("skip: python/parsers/src is missing");
        return;
    };
    let parser = build_parser(python_path, workspace());
    let kb_id = perknow_core::new_kb_id();
    let file_id = perknow_core::new_file_id();
    let notebook = r#"{
  "cells": [
    {"cell_type": "markdown", "metadata": {}, "source": ["标题说明\n", "先读数据。"]},
    {"cell_type": "code", "execution_count": null, "metadata": {}, "outputs": [], "source": ["x = 1"]}
  ],
  "metadata": {},
  "nbformat": 4,
  "nbformat_minor": 5
}"#;
    let kb_root = workspace().join(&kb_id);
    let path = kb_root.join("files").join("analysis.ipynb");
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    std::fs::write(&path, notebook).expect("write notebook");
    let file = FileRef {
        kb_id: kb_id.clone(),
        file_id,
        rel_path: "analysis.ipynb".to_owned(),
        abs_path: path.to_string_lossy().to_string(),
        kind: FileKind::Notebook,
        size: std::fs::metadata(&path).expect("notebook metadata").len(),
        content_hash: None,
    };

    let Some(document) = parse_or_skip(&parser, file, options()).await else {
        let _ = parser.shutdown().await;
        return;
    };
    assert_eq!(document.kind, FileKind::Notebook);
    assert!(document.blocks.iter().any(|block| matches!(
        block.source_location,
        perknow_contracts::SourceLocation::Notebook { .. }
    )));
    assert!(document
        .blocks
        .iter()
        .any(|block| block.block_type == BlockType::Code));
    parser.shutdown().await.expect("shutdown");
}
