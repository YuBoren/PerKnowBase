//! W6 验收修复：轻量中英双语术语/人名别名表，用于 **BM25 查询扩展**（不改索引/模型/契约）。
//!
//! 背景：多语言嵌入 distiluse 对跨语言专有名词/术语（图论↔graph theory、爱丽丝↔Alice）偏弱，
//! 中文查询常常找不到英文原文（反之亦然）。这里在检索时把等价别名追加到 BM25 查询串
//! （向量仍用原查询）；索引结构不变，老库无需重建。表可按需扩充。
//!
//! 限制：这是经验性别名表，不覆盖任意跨语言语义；更通用的跨语言召回需更强嵌入模型或翻译层。

/// (中文, 英文别名)。两边任一命中即补充另一边的别名。
pub const BILINGUAL_ALIASES: &[(&str, &str)] = &[
    ("图论", "graph theory"),
    ("群论", "group theory"),
    ("离散数学", "discrete mathematics"),
    ("组合数学", "combinatorics"),
    ("线性代数", "linear algebra"),
    ("概率论", "probability theory"),
    ("微积分", "calculus"),
    ("拓扑学", "topology"),
    ("高斯过程", "gaussian process"),
    ("随机过程", "stochastic process"),
    ("折射率", "refractive index"),
    ("光学", "optics"),
    ("半导体", "semiconductor"),
    ("机器学习", "machine learning"),
    ("神经网络", "neural network"),
    ("傅里叶变换", "fourier transform"),
    ("爱丽丝", "Alice"),
];

fn capitalize_word(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn title_case(text: &str) -> String {
    text.split_whitespace()
        .map(capitalize_word)
        .collect::<Vec<_>>()
        .join(" ")
}

fn push_unique(out: &mut Vec<String>, value: String) {
    if !value.is_empty() && !out.iter().any(|existing| existing == &value) {
        out.push(value);
    }
}

/// 返回追加了双语别名后的 BM25 查询串（无命中别名时返回原串）。
pub fn expand_bilingual_query(query: &str) -> String {
    let lower_query = query.to_lowercase();
    let mut extra: Vec<String> = Vec::new();
    for (zh, en) in BILINGUAL_ALIASES {
        if query.contains(zh) {
            push_unique(&mut extra, (*en).to_owned());
            push_unique(&mut extra, en.to_lowercase());
            push_unique(&mut extra, title_case(en));
        }
        if lower_query.contains(&en.to_lowercase()) {
            push_unique(&mut extra, (*zh).to_owned());
        }
    }
    if extra.is_empty() {
        query.to_owned()
    } else {
        format!("{query} {}", extra.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::expand_bilingual_query;

    #[test]
    fn expands_chinese_terms_to_english() {
        let expanded = expand_bilingual_query("图论");
        assert!(expanded.contains("graph theory"));
        assert!(expanded.contains("Graph Theory"));
        assert!(expand_bilingual_query("爱丽丝").contains("Alice"));
    }

    #[test]
    fn expands_english_terms_to_chinese() {
        assert!(expand_bilingual_query("graph theory").contains("图论"));
        assert_eq!(expand_bilingual_query("unrelated words"), "unrelated words");
    }
}
