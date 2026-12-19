//! 查询扩展（W2 无真实语义模型时的确定性兜底）：
//! - 英文常见复数词形互扩（doctors ↔ doctor）；
//! - 小型双语概念表（apple ↔ 苹果 等）做双向替换。
//!
//! 真实多语种 embedding 模型接入后，本模块仍可作为查询侧的词形召回补充；
//! 它不改变索引内容或契约字段。

/// 双语概念对（仅用于查询扩展，不代表完整词典/翻译系统）。
const CONCEPTS: &[(&str, &str)] = &[
    ("apple", "苹果"),
    ("doctor", "医生"),
    ("car", "汽车"),
    ("book", "书"),
    ("computer", "电脑"),
    ("teacher", "老师"),
    ("student", "学生"),
    ("water", "水"),
    ("love", "爱"),
];

/// 英文轻量词形归一/扩展：返回原词之外的候选。
fn english_forms(word: &str) -> Vec<String> {
    if !word.is_ascii() || word.len() < 3 {
        return Vec::new();
    }
    let lower = word.to_ascii_lowercase();
    let mut out = Vec::new();
    if lower.ends_with("ies") && lower.len() > 3 {
        out.push(format!("{}y", &lower[..lower.len() - 3]));
    } else if lower.ends_with("es") && lower.len() > 2 {
        out.push(lower[..lower.len() - 2].to_owned());
    } else if lower.ends_with('s') && !lower.ends_with("ss") && lower.len() > 3 {
        out.push(lower[..lower.len() - 1].to_owned());
    }
    // 单数 → 常见复数候选
    if !lower.ends_with('s') {
        out.push(format!("{lower}s"));
    }
    out.sort();
    out.dedup();
    out
}

/// 生成查询变体：原始查询永远在第一位，结果去重、保持稳定顺序。
pub fn query_variants(query: &str) -> Vec<String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut push = |value: String| {
        if !value.is_empty() && !out.iter().any(|existing| existing == &value) {
            out.push(value);
        }
    };
    push(trimmed.to_owned());

    // 1) 英文按词做词形扩展 + 概念词替换。
    let mut words: Vec<String> = Vec::new();
    let mut has_ascii_word = false;
    for token in trimmed.split_whitespace() {
        let clean = token.trim_matches(|c: char| !c.is_alphanumeric());
        let lower = clean.to_ascii_lowercase();
        words.push(token.to_owned());
        if clean.is_ascii() && clean.len() >= 3 {
            has_ascii_word = true;
            for form in english_forms(&lower) {
                push(form.clone());
                for (left, right) in CONCEPTS {
                    if left == &lower || left == &form {
                        push((*right).to_owned());
                    }
                }
            }
            for (left, right) in CONCEPTS {
                if left == &lower {
                    push((*right).to_owned());
                } else if right == &lower {
                    push((*left).to_owned());
                }
            }
        }
    }
    // 原查询中的词被替换后的整句变体（保留其它词/标点）。
    if has_ascii_word {
        for token in &words {
            let lower = token.to_ascii_lowercase();
            for (left, right) in CONCEPTS {
                if lower == *left {
                    push(trimmed.replace(token, right));
                } else if lower == *right {
                    push(trimmed.replace(token, left));
                }
            }
        }
    }

    // 2) 中文概念词：包含关系（如 "苹果" → "apple"），以及整句替换。
    for (left, right) in CONCEPTS {
        if trimmed.contains(right) {
            push(trimmed.replace(right, left));
            push((*left).to_owned());
        }
        if trimmed.to_ascii_lowercase().contains(left) {
            push(trimmed.replace(left, right));
            push((*right).to_owned());
        }
    }
    out.truncate(12);
    out
}

#[cfg(test)]
mod tests {
    use super::query_variants;

    #[test]
    fn expands_plural_to_singular_and_back() {
        assert!(query_variants("doctors").iter().any(|v| v == "doctor"));
        assert!(query_variants("doctor").iter().any(|v| v == "doctors"));
    }

    #[test]
    fn expands_bilingual_concepts_both_ways() {
        assert!(query_variants("apple").iter().any(|v| v == "苹果"));
        assert!(query_variants("苹果").iter().any(|v| v == "apple"));
    }
}
