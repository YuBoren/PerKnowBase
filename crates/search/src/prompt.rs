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
