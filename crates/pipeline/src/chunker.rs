//! 确定性分块（`contracts/interface-contracts.md` §3.5、`contracts/data-model.md` §2.5）。
//!
//! 口径：
//!
//! - 纯函数：同 `kb_id + ParsedDocument + ChunkOptions` → 相同的块内容/定位/顺序；
//!   `chunk_id` 每次解析新生成（UUIDv7），身份由 `content_hash` 保证（§2.5）。
//! - `content` 是唯一送入 BM25/嵌入的文本（BAN-07）：先 `normalize_content`（CRLF→LF、去首尾空白）
//!   再算 `content_hash`。
//! - 切分优先段落（`\n\n`）→ 换行 → 硬切；代码块（`chunk_type=code` 且 `code_aware`）只按行切，
//!   不把一行代码劈开（除非单行超过 `max_chars`）。
//! - 图片块产生一个 `chunk_type=image` 的块：`content` 是图片 `rel_path`（仅用于预览/定位，
//!   语义向量由 `Embedder::embed_image_chunks` 从图片像素计算，W4-B2）。
//! - `strategy` 的 `semantic|parent_child|ast` 在 W1 与 `recursive` 等价；差异在 W4 引入。

use perknow_contracts::{
    AppResult, Block, BlockType, ChunkOptions, ChunkType, DocumentChunk, ParsedDocument,
    SourceLocation,
};
use perknow_core::{content_hash, internal_error, new_chunk_id, normalize_content};

use crate::ports::Chunker;

/// 递归分块器（无状态，可复制共享）。
#[derive(Debug, Default, Clone, Copy)]
pub struct RecursiveChunker;

impl Chunker for RecursiveChunker {
    fn chunk(
        &self,
        kb_id: &str,
        doc: &ParsedDocument,
        opts: &ChunkOptions,
    ) -> AppResult<Vec<DocumentChunk>> {
        if opts.max_chars == 0 {
            return Err(internal_error("ChunkOptions.max_chars must be >= 1"));
        }
        let max_chars = opts.max_chars as usize;
        let overlap = (opts.overlap_chars as usize).min(max_chars.saturating_sub(1));

        let mut chunks: Vec<DocumentChunk> = Vec::new();
        let mut heading_path: Vec<(u32, String)> = Vec::new();
        for block in &doc.blocks {
            if block.block_type == BlockType::Title {
                let level = block.level.unwrap_or(1).max(1);
                while heading_path
                    .last()
                    .map(|(existing, _)| *existing >= level)
                    .unwrap_or(false)
                {
                    heading_path.pop();
                }
                if let Some(text) = block.text.as_ref().filter(|text| !text.trim().is_empty()) {
                    heading_path.push((level, text.trim().to_owned()));
                }
            }

            if block.block_type == BlockType::Image {
                let Some(image) = block.image.as_ref() else {
                    continue;
                };
                let normalized = normalize_content(&image.rel_path);
                if normalized.is_empty() {
                    continue;
                }
                let seq = chunks.len() as u32;
                let location = match &block.source_location {
                    SourceLocation::Image { .. } => block.source_location.clone(),
                    _ => SourceLocation::Image {
                        file: image.rel_path.clone(),
                    },
                };
                let heading: Vec<String> = heading_path
                    .iter()
                    .map(|(_, title)| title.clone())
                    .collect();
                chunks.push(DocumentChunk {
                    chunk_id: new_chunk_id(),
                    kb_id: kb_id.to_owned(),
                    file_id: doc.file_id.clone(),
                    seq,
                    content_hash: content_hash(&normalized),
                    content: normalized,
                    source_location: location,
                    chunk_type: ChunkType::Image,
                    parent_id: None,
                    token_count: Some(0),
                    metadata: metadata_for(block, &heading),
                });
                continue;
            }

            let Some(text) = block_text(block) else {
                continue;
            };
            let chars: Vec<char> = text.chars().collect();
            if chars.is_empty() {
                continue;
            }
            let chunk_type = chunk_type_of(block.block_type);
            let ranges = windows(&chars, max_chars, overlap, chunk_type != ChunkType::Code);
            for (start, end) in ranges {
                let raw: String = chars[start..end].iter().collect();
                let normalized = normalize_content(&raw);
                if normalized.is_empty() {
                    continue;
                }
                // 定位符与 content 对齐：去掉窗口两端空白后再数行（normalize_content 会 trim）。
                let mut content_start = start;
                while content_start < end && chars[content_start].is_whitespace() {
                    content_start += 1;
                }
                let mut content_end = end;
                while content_end > content_start && chars[content_end - 1].is_whitespace() {
                    content_end -= 1;
                }
                let heading: Vec<String> = heading_path
                    .iter()
                    .map(|(_, title)| title.clone())
                    .collect();
                let seq = chunks.len() as u32;
                chunks.push(DocumentChunk {
                    chunk_id: new_chunk_id(),
                    kb_id: kb_id.to_owned(),
                    file_id: doc.file_id.clone(),
                    seq,
                    content_hash: content_hash(&normalized),
                    content: normalized,
                    source_location: location_for(block, &chars, content_start, content_end),
                    chunk_type,
                    parent_id: None,
                    token_count: Some(estimate_tokens(&raw)),
                    metadata: metadata_for(block, &heading),
                });
            }
        }
        Ok(chunks)
    }
}

fn block_text(block: &Block) -> Option<String> {
    if let Some(text) = &block.text {
        if !text.trim().is_empty() {
            return Some(text.clone());
        }
    }
    if let Some(table) = &block.table {
        let mut output = String::new();
        for row in &table.rows {
            output.push_str(&row.join(" | "));
            output.push('\n');
        }
        let trimmed = output.trim_end().to_owned();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    None
}

fn chunk_type_of(block_type: BlockType) -> ChunkType {
    match block_type {
        BlockType::Title => ChunkType::Heading,
        BlockType::Table => ChunkType::Table,
        BlockType::Code => ChunkType::Code,
        BlockType::Image => ChunkType::Image,
        BlockType::Text | BlockType::List => ChunkType::Text,
    }
}

fn location_for(block: &Block, chars: &[char], start: usize, end: usize) -> SourceLocation {
    match &block.source_location {
        SourceLocation::Text { line_start, .. } => {
            let skipped = chars[..start].iter().filter(|ch| **ch == '\n').count() as u32;
            let inside = chars[start..end].iter().filter(|ch| **ch == '\n').count() as u32;
            let first_line = line_start.saturating_add(skipped).max(1);
            SourceLocation::Text {
                line_start: first_line,
                line_end: first_line + inside,
                col_start: 0,
                col_end: 0,
            }
        }
        other => other.clone(),
    }
}

fn metadata_for(block: &Block, heading: &[String]) -> Option<serde_json::Value> {
    let mut map = serde_json::Map::new();
    if !heading.is_empty() {
        map.insert("heading_path".to_owned(), serde_json::json!(heading));
    }
    if let Some(table) = &block.table {
        map.insert("sheet".to_owned(), serde_json::json!(table.sheet));
    }
    if map.is_empty() {
        None
    } else {
        Some(serde_json::Value::Object(map))
    }
}

fn windows(
    chars: &[char],
    max_chars: usize,
    overlap: usize,
    prefer_paragraph: bool,
) -> Vec<(usize, usize)> {
    let total = chars.len();
    let mut ranges = Vec::new();
    let mut start = 0usize;
    while start < total {
        let mut end = (start + max_chars).min(total);
        if end < total {
            end = adjust_boundary(chars, start, end, max_chars, prefer_paragraph);
        }
        if end <= start {
            end = (start + 1).min(total);
        }
        ranges.push((start, end));
        if end >= total {
            break;
        }
        let next = end.saturating_sub(overlap);
        start = if next <= start { start + 1 } else { next };
    }
    ranges
}

fn adjust_boundary(
    chars: &[char],
    start: usize,
    end: usize,
    max_chars: usize,
    prefer_paragraph: bool,
) -> usize {
    let floor = start + (max_chars / 2).max(1);
    if prefer_paragraph {
        let mut index = end;
        while index > floor {
            if chars[index - 1] == '\n' && index >= 2 && chars[index - 2] == '\n' {
                return index;
            }
            index -= 1;
        }
    }
    let mut index = end;
    while index > floor {
        if chars[index - 1] == '\n' {
            return index;
        }
        index -= 1;
    }
    end
}

fn estimate_tokens(text: &str) -> u32 {
    let mut cjk = 0u32;
    let mut other = 0u32;
    for ch in text.chars() {
        if is_cjk(ch) {
            cjk += 1;
        } else if !ch.is_whitespace() {
            other += 1;
        }
    }
    cjk + other.div_ceil(4)
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use perknow_contracts::{FileKind, ParserInfo};

    fn document(blocks: Vec<Block>) -> ParsedDocument {
        ParsedDocument {
            file_id: "f1".to_owned(),
            rel_path: "a.md".to_owned(),
            kind: FileKind::Markdown,
            parser: ParserInfo {
                name: "native".to_owned(),
                version: "1".to_owned(),
                mode: "raw".to_owned(),
            },
            blocks,
            warnings: vec![],
            page_count: None,
            cache_path: None,
            parsed_at: "2026-12-11T00:00:00.000Z".to_owned(),
            elapsed_ms: 1,
        }
    }

    fn block(
        order: u32,
        block_type: BlockType,
        text: &str,
        line_start: u32,
        line_end: u32,
    ) -> Block {
        Block {
            block_id: format!("b{order}"),
            order,
            block_type,
            text: Some(text.to_owned()),
            source_location: SourceLocation::Text {
                line_start,
                line_end,
                col_start: 0,
                col_end: 0,
            },
            level: if block_type == BlockType::Title {
                Some(2)
            } else {
                None
            },
            table: None,
            image: None,
            metadata: None,
        }
    }

    fn options(max_chars: u32, overlap_chars: u32) -> ChunkOptions {
        ChunkOptions {
            strategy: "recursive".to_owned(),
            max_chars,
            overlap_chars,
            code_aware: true,
        }
    }

    #[test]
    fn deterministic_except_ids() {
        let doc = document(vec![block(0, BlockType::Text, "第一段\n\n第二段", 1, 3)]);
        let chunker = RecursiveChunker;
        let first = chunker.chunk("kb1", &doc, &options(400, 40)).unwrap();
        let second = chunker.chunk("kb1", &doc, &options(400, 40)).unwrap();
        assert_eq!(first.len(), second.len());
        for (left, right) in first.iter().zip(second.iter()) {
            assert_eq!(left.seq, right.seq);
            assert_eq!(left.content, right.content);
            assert_eq!(left.content_hash, right.content_hash);
            assert_eq!(left.source_location, right.source_location);
            assert_eq!(left.metadata, right.metadata);
        }
    }

    #[test]
    fn respects_max_chars_and_keeps_lines() {
        let text = (1..=40)
            .map(|line| format!("第 {line} 行：硅的折射率约为 3.5"))
            .collect::<Vec<_>>()
            .join("\n");
        let doc = document(vec![block(0, BlockType::Text, &text, 1, 40)]);
        let chunks = RecursiveChunker
            .chunk("kb1", &doc, &options(120, 20))
            .unwrap();
        assert!(chunks.len() > 1);
        for chunk in &chunks {
            assert!(
                chunk.content.chars().count() <= 120,
                "chunk too long: {}",
                chunk.content.chars().count()
            );
        }
        for pair in chunks.windows(2) {
            if let (
                SourceLocation::Text {
                    line_end: left_end, ..
                },
                SourceLocation::Text {
                    line_start: right_start,
                    ..
                },
            ) = (&pair[0].source_location, &pair[1].source_location)
            {
                assert!(
                    right_start <= left_end,
                    "chunk lines must not jump backwards"
                );
            }
        }
    }

    #[test]
    fn heading_path_is_attached() {
        let doc = document(vec![
            block(0, BlockType::Title, "光学基础", 1, 1),
            block(1, BlockType::Text, "正文", 3, 3),
        ]);
        let chunks = RecursiveChunker
            .chunk("kb1", &doc, &options(400, 0))
            .unwrap();
        let text_chunk = chunks
            .iter()
            .find(|chunk| chunk.content == "正文")
            .expect("text chunk");
        assert_eq!(
            text_chunk.metadata.as_ref().unwrap()["heading_path"][0],
            "光学基础"
        );
    }

    #[test]
    fn code_chunk_type_and_empty_document() {
        let doc = document(vec![block(
            0,
            BlockType::Code,
            "let a = 1;\nlet b = 2;",
            1,
            2,
        )]);
        let chunks = RecursiveChunker
            .chunk("kb1", &doc, &options(400, 0))
            .unwrap();
        assert_eq!(chunks[0].chunk_type, ChunkType::Code);
        assert_eq!(chunks[0].seq, 0);

        let empty = document(vec![]);
        assert!(RecursiveChunker
            .chunk("kb1", &empty, &options(400, 0))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn blank_blocks_are_skipped() {
        let doc = document(vec![block(0, BlockType::Text, "   ", 1, 1)]);
        assert!(RecursiveChunker
            .chunk("kb1", &doc, &options(400, 0))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn overlapping_windows_move_forward() {
        let text = "a".repeat(100);
        let doc = document(vec![block(0, BlockType::Text, &text, 1, 1)]);
        let chunks = RecursiveChunker
            .chunk("kb1", &doc, &options(40, 10))
            .unwrap();
        assert!(chunks.len() >= 3);
        assert_eq!(chunks[0].content.len(), 40);
        assert_eq!(chunks[1].content.len(), 40);
    }
}
