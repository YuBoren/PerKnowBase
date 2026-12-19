//! 提示词构造与引用校验（W2-B3 的最小实现，W3 继续打磨）。
//!
//! 纯函数：不读写库、不调 LLM。`PromptBuilder::build` 只吃 `SearchResult`（其中 `preview`
//! 已在检索时由 `chunk.content` 取好），因此这里不再回头访问仓库。
//!
//! 预算：按粗略 token 估算（CJK 每字 ≈ 1 token，ASCII 约 4 字符 ≈ 1 token），
//! 超预算从低排名块开始丢弃，必要时截断末块正文，并把 `truncated` 置真。

use perknow_contracts::{
    AppError, AppResult, Citation, ContextBlock, ErrorCode, PromptPackage, SearchMode,
    SearchResult, SummaryResponse,
};

use crate::ports::PromptBuilder;

/// 上下文预算（粗略 token 数）。契约没有给具体数值，取一个保守值并在此固定。
const DEFAULT_BUDGET_TOKENS: u32 = 3000;
/// 单条 `Citation.quote` 上限（契约 §2.8：≤200 字）。
const MAX_QUOTE_CHARS: usize = 200;

/// 提示词构造器实现。
#[derive(Debug, Clone)]
pub struct PromptBuilderImpl {
    budget_tokens: u32,
}

impl Default for PromptBuilderImpl {
    fn default() -> Self {
        Self {
            budget_tokens: DEFAULT_BUDGET_TOKENS,
        }
    }
}

impl PromptBuilderImpl {
    /// 自定义预算（测试用）。
    pub fn with_budget(budget_tokens: u32) -> Self {
        Self { budget_tokens }
    }
}

/// 粗略 token 估算：CJK/非 ASCII 按 1 token/字，ASCII 按 4 字符 1 token。
pub fn estimate_tokens(text: &str) -> u32 {
    let mut cjk = 0u32;
    let mut ascii = 0u32;
    for ch in text.chars() {
        if ch.is_ascii() {
            ascii += 1;
        } else {
            cjk += 1;
        }
    }
    cjk + ascii.div_ceil(4)
}

const INSTRUCTIONS_SUMMARY: &str =
    "你是一个知识库问答助手。请仅依据下面给出的「参考资料」回答问题，不要使用参考资料之外的知识。\
回答时用 [n] 的形式标注引用（n 为资料编号，如 [1]、[2]），每个结论都应能对应到至少一条资料。\
如果资料不足以回答，请直接说明无法从资料中得出结论。";

const INSTRUCTIONS_TEST: &str = "你是一个检索增强生成（RAG）助手。请仅依据下面给出的「参考资料」回答问题，不要使用参考资料之外的知识。\
回答时用 [n] 的形式标注引用（n 为资料编号，如 [1]、[2]）。";

impl PromptBuilder for PromptBuilderImpl {
    fn build(&self, r: &SearchResult, mode: SearchMode) -> AppResult<PromptPackage> {
        let instructions = match mode {
            SearchMode::Summary => INSTRUCTIONS_SUMMARY,
            SearchMode::Test => INSTRUCTIONS_TEST,
            SearchMode::Minimal => {
                return Err(AppError::new(
                    ErrorCode::SearchInvalidRequest,
                    "PromptBuilder only supports summary/test modes",
                ))
            }
        };

        let mut blocks: Vec<ContextBlock> = Vec::new();
        let mut hit_refs: Vec<String> = Vec::new();
        let mut used: u32 = estimate_tokens(instructions);
        let mut truncated = false;

        for hit in &r.hits {
            if hit.preview.trim().is_empty() {
                continue;
            }
            let header_tokens = estimate_tokens(&hit.rel_path) + 8;
            let remaining = self.budget_tokens.saturating_sub(used + header_tokens);
            if remaining == 0 {
                truncated = true;
                break;
            }
            let text_tokens = estimate_tokens(&hit.preview);
            let text = if text_tokens <= remaining {
                hit.preview.clone()
            } else {
                truncated = true;
                truncate_to_tokens(&hit.preview, remaining)
            };
            let ref_no = blocks.len() as u32 + 1;
            used += header_tokens + estimate_tokens(&text);
            blocks.push(ContextBlock {
                ref_no,
                rel_path: hit.rel_path.clone(),
                source_location: hit.source_location.clone(),
                text,
            });
            hit_refs.push(hit.chunk_id.clone());
            if truncated {
                break;
            }
        }

        let rendered_prompt = render(mode, instructions, &blocks, &r.query);
        let token_estimate = estimate_tokens(&rendered_prompt);
        Ok(PromptPackage {
            query: r.query.clone(),
            mode,
            context_blocks: blocks,
            instructions: instructions.to_owned(),
            rendered_prompt,
            hit_refs,
            token_estimate,
            truncated,
        })
    }
}

fn render(mode: SearchMode, instructions: &str, blocks: &[ContextBlock], query: &str) -> String {
    let mut out = String::new();
    out.push_str(instructions);
    out.push_str("\n\n## 参考资料\n");
    if blocks.is_empty() {
        out.push_str("（无可用资料）\n");
    } else {
        for block in blocks {
            out.push_str(&format!(
                "[{}] {} • {}\n{}\n\n",
                block.ref_no,
                block.rel_path,
                location_label(&block.source_location),
                block.text
            ));
        }
    }
    out.push_str("## 问题\n");
    out.push_str(query);
    if matches!(mode, SearchMode::Summary) {
        out.push_str("\n\n请给出回答，并用 [n] 标注引用。");
    }
    out
}

/// 定位符的短标签（给人看的，不是机器格式）。
fn location_label(location: &perknow_contracts::SourceLocation) -> String {
    use perknow_contracts::SourceLocation;
    match location {
        SourceLocation::Text {
            line_start,
            line_end,
            ..
        } => {
            if line_start == line_end {
                format!("L{line_start}")
            } else {
                format!("L{line_start}-L{line_end}")
            }
        }
        SourceLocation::Pdf { page, .. } => format!("p.{page}"),
        SourceLocation::Image { file } => file.clone(),
        SourceLocation::Table { sheet, row, .. } => match row {
            Some(row) => format!("{sheet} r{row}"),
            None => sheet.clone(),
        },
        SourceLocation::Notebook { cell, .. } => format!("cell {cell}"),
    }
}

/// 按 token 预算截断文本（字符边界安全）。
fn truncate_to_tokens(text: &str, budget: u32) -> String {
    if budget == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut ascii = 0u32;
    let mut cjk = 0u32;
    for ch in text.chars() {
        let next_ascii = if ch.is_ascii() { ascii + 1 } else { ascii };
        let next_cjk = if ch.is_ascii() { cjk } else { cjk + 1 };
        if next_cjk + next_ascii.div_ceil(4) > budget {
            break;
        }
        out.push(ch);
        ascii = next_ascii;
        cjk = next_cjk;
    }
    out
}

/// 降级总结：无 LLM 时按契约返回「拼接上下文 + 原样引用」，`degraded=true`。
pub fn degraded_summary(r: &SearchResult, elapsed_ms: u64) -> SummaryResponse {
    let mut answer = String::new();
    let mut citations = Vec::new();
    for hit in &r.hits {
        let ref_no = hit.rank + 1;
        answer.push_str(&format!(
            "[{ref_no}] {} • {}\n{}\n\n",
            hit.rel_path,
            location_label(&hit.source_location),
            hit.preview
        ));
        citations.push(Citation {
            ref_no,
            chunk_id: hit.chunk_id.clone(),
            file_id: hit.file_id.clone(),
            rel_path: hit.rel_path.clone(),
            source_location: hit.source_location.clone(),
            quote: Some(hit.preview.chars().take(MAX_QUOTE_CHARS).collect()),
        });
    }
    SummaryResponse {
        request_id: r.request_id.clone(),
        answer: answer.trim_end().to_owned(),
        citations,
        degraded: true,
        degrade_reason: Some("llm gateway is not configured yet (W3)".to_owned()),
        usage: None,
        elapsed_ms,
        model: String::new(),
        warnings: vec![perknow_contracts::SearchWarning {
            code: "LLM_NOT_CONFIGURED".to_owned(),
            message: "no LLM gateway configured; returned concatenated context instead".to_owned(),
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use perknow_contracts::{
        ChunkType, FileKind, RetrievalStats, RetrieverScores, SearchHit, SearchMode, SourceLocation,
    };

    fn hit(rank: u32, path: &str, preview: &str) -> SearchHit {
        SearchHit {
            chunk_id: format!("chunk-{rank}"),
            file_id: format!("file-{rank}"),
            rel_path: path.to_owned(),
            file_type: FileKind::Markdown,
            source_location: SourceLocation::Text {
                line_start: rank + 1,
                line_end: rank + 2,
                col_start: 0,
                col_end: 0,
            },
            highlight_ranges: Vec::new(),
            preview: preview.to_owned(),
            preview_truncated: false,
            score: 0.5,
            rank,
            retriever_scores: RetrieverScores {
                bm25: Some(0.5),
                vector: None,
            },
            chunk_type: ChunkType::Text,
        }
    }

    fn result(mode: SearchMode, hits: Vec<SearchHit>) -> SearchResult {
        SearchResult {
            request_id: "req-1".to_owned(),
            kb_id: "kb-1".to_owned(),
            mode,
            query: "硅的折射率".to_owned(),
            retrieval: RetrievalStats {
                bm25_candidates: hits.len() as u32,
                vector_candidates: 0,
                fused: hits.len() as u32,
                degraded: false,
            },
            hits,
            elapsed_ms: 3,
            index_version: 1,
            warnings: Vec::new(),
        }
    }

    #[test]
    fn estimate_tokens_handles_cjk_and_ascii() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
        assert_eq!(estimate_tokens("折射率"), 3);
        assert_eq!(estimate_tokens("折射率abcd"), 4);
    }

    #[test]
    fn builder_rejects_minimal_mode() {
        let error = PromptBuilderImpl::default()
            .build(&result(SearchMode::Minimal, vec![]), SearchMode::Minimal)
            .expect_err("minimal is not a prompt mode");
        assert_eq!(error.code, ErrorCode::SearchInvalidRequest);
    }

    #[test]
    fn builder_assembles_summary_and_test_packages() {
        let source = result(
            SearchMode::Summary,
            vec![
                hit(0, "optics/silicon.md", "硅的折射率约为 3.5。"),
                hit(1, "optics/weekly.md", "本周讨论了光学实验。"),
            ],
        );
        let summary = PromptBuilderImpl::default()
            .build(&source, SearchMode::Summary)
            .expect("summary package");
        assert_eq!(summary.query, "硅的折射率");
        assert_eq!(summary.mode, SearchMode::Summary);
        assert!(!summary.truncated);
        assert_eq!(summary.context_blocks.len(), 2);
        assert_eq!(summary.hit_refs, vec!["chunk-0", "chunk-1"]);
        for (index, block) in summary.context_blocks.iter().enumerate() {
            assert_eq!(block.ref_no, index as u32 + 1);
            assert_eq!(block.rel_path, source.hits[index].rel_path);
            assert_eq!(block.source_location, source.hits[index].source_location);
        }
        assert!(summary.instructions.contains("[n]"));
        assert!(summary.rendered_prompt.starts_with(&summary.instructions));
        assert!(summary
            .rendered_prompt
            .contains("[1] optics/silicon.md • L1-L2"));
        assert!(summary
            .rendered_prompt
            .contains("[2] optics/weekly.md • L2-L3"));
        assert!(summary.rendered_prompt.contains("## 问题\n硅的折射率"));
        assert!(summary
            .rendered_prompt
            .contains("请给出回答，并用 [n] 标注引用。"));
        assert_eq!(
            summary.token_estimate,
            estimate_tokens(&summary.rendered_prompt)
        );

        let test = PromptBuilderImpl::default()
            .build(&source, SearchMode::Test)
            .expect("test package");
        assert_eq!(test.mode, SearchMode::Test);
        assert_eq!(test.hit_refs, summary.hit_refs);
        assert!(test.instructions.contains("[n]"));
        assert!(!test
            .rendered_prompt
            .contains("请给出回答，并用 [n] 标注引用。"));
        assert_eq!(test.token_estimate, estimate_tokens(&test.rendered_prompt));

        let empty_source = result(SearchMode::Test, vec![]);
        let empty = PromptBuilderImpl::default()
            .build(&empty_source, SearchMode::Test)
            .expect("empty package");
        assert!(empty.context_blocks.is_empty());
        assert!(empty.hit_refs.is_empty());
        assert!(!empty.truncated);
        assert!(empty.rendered_prompt.contains("（无可用资料）"));
    }

    #[test]
    fn builder_skips_blank_previews() {
        let source = result(
            SearchMode::Test,
            vec![hit(0, "a.md", "   "), hit(1, "b.md", "有效内容")],
        );
        let package = PromptBuilderImpl::default()
            .build(&source, SearchMode::Test)
            .expect("package");
        assert_eq!(package.context_blocks.len(), 1);
        assert_eq!(package.context_blocks[0].rel_path, "b.md");
        assert_eq!(package.context_blocks[0].ref_no, 1);
        assert_eq!(package.hit_refs, vec!["chunk-1"]);
        assert!(!package.rendered_prompt.contains("a.md"));
    }

    #[test]
    fn builder_drops_lower_ranked_blocks_when_budget_is_exhausted() {
        let long = "甲".repeat(120);
        let source = result(
            SearchMode::Test,
            vec![
                hit(0, "a.md", &long),
                hit(1, "b.md", &long),
                hit(2, "c.md", &long),
            ],
        );
        // 指令本身约 60 token；每块头约 10 token + 正文 120 token。
        // 预算 240：第 1 块完整放入后剩余不足以放第 2 块。
        let package = PromptBuilderImpl::with_budget(240)
            .build(&source, SearchMode::Test)
            .expect("truncated package");
        assert!(package.truncated);
        assert!(!package.context_blocks.is_empty());
        assert!(package.context_blocks.len() < 3);
        assert_eq!(package.context_blocks[0].ref_no, 1);
        assert_eq!(package.context_blocks[0].text, long);
        assert_eq!(
            package.hit_refs.len(),
            package.context_blocks.len(),
            "hit_refs must stay aligned with context_blocks"
        );
        assert!(package.token_estimate <= 240 + 40);
    }

    #[test]
    fn builder_truncates_last_block_on_char_boundary() {
        // 混合 CJK 与 ASCII/emoji，确保按 token 预算截断时不会切断 UTF-8 字符。
        let long = "硅的折射率约为 3.5 😀 abcdefghij".repeat(4);
        let source = result(SearchMode::Test, vec![hit(0, "a.md", &long)]);
        let instructions_tokens = estimate_tokens(INSTRUCTIONS_TEST);
        let header_tokens = estimate_tokens("a.md") + 8;
        let budget = instructions_tokens + header_tokens + 30;
        let package = PromptBuilderImpl::with_budget(budget)
            .build(&source, SearchMode::Test)
            .expect("package");
        assert!(package.truncated);
        assert_eq!(package.context_blocks.len(), 1);
        let text = &package.context_blocks[0].text;
        assert!(!text.is_empty());
        assert!(text.chars().count() < long.chars().count());
        assert!(long.starts_with(text));
        assert!(!text.contains('\u{FFFD}'));
        assert_eq!(package.hit_refs, vec!["chunk-0"]);
    }
}
