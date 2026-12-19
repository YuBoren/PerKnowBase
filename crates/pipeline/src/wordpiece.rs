//! BERT WordPiece 分词（`distiluse-base-multilingual-cased-v2` 用；纯 Rust、无额外依赖）。
//!
//! 复刻 HuggingFace `BertNormalizer(clean_text=true, handle_chinese_chars=true, lowercase=false)`
//! + `BertPreTokenizer` + `WordPiece(max_input_chars_per_word=100, prefix="##")` 的行为：
//! 1. 清理控制字符、空白折叠为单个空格；CJK 汉字两侧补空格（逐字成词）；
//! 2. 按空白与标点切分（标点单独成 token）；
//! 3. 贪心最长匹配词表，未命中词首的续接片段加 `##`，整词失败回退 `[UNK]`；
//! 4. 首尾加 `[CLS]`/`[SEP]`，超长按 `max_length` 截断（默认 512）。
//!
//! 词表文件是 HuggingFace 的 `vocab.txt`（每行一个 token，行号即 id）。

use std::collections::HashMap;
use std::path::Path;

use perknow_contracts::{AppError, AppResult, ErrorCode};

/// 模型最大位置数（`max_position_embeddings=512`，含 `[CLS]`/`[SEP]`）。
pub const MAX_POSITION_EMBEDDINGS: usize = 512;
/// WordPiece 单个词的字符上限（与 `tokenizer.json` 的 `max_input_chars_per_word` 一致）。
const MAX_INPUT_CHARS_PER_WORD: usize = 100;
/// 续接子词前缀（`tokenizer.json` 的 `continuing_subword_prefix`）。
const CONTINUING_PREFIX: &str = "##";

/// `[CLS]`/`[SEP]` 等特殊 token 的 id（来自词表，加载时校验）。
#[derive(Debug, Clone, Copy)]
pub struct SpecialTokens {
    /// `[PAD]`。
    pub pad: u32,
    /// `[UNK]`。
    pub unk: u32,
    /// `[CLS]`。
    pub cls: u32,
    /// `[SEP]`。
    pub sep: u32,
}

/// 编码结果：定长（含 padding）的 `input_ids` 与 `attention_mask`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedSequence {
    /// token id 序列（已按 batch 内最大长度右补 `pad`）。
    pub ids: Vec<i64>,
    /// 1=有效 token，0=padding。
    pub attention_mask: Vec<i64>,
}

/// BERT WordPiece 分词器。
#[derive(Debug, Clone)]
pub struct BertWordPiece {
    vocab: HashMap<String, u32>,
    specials: SpecialTokens,
    max_length: usize,
}

impl BertWordPiece {
    /// 从 `vocab.txt` 加载（缺失/损坏/缺特殊 token → `MODEL_NOT_READY`）。
    pub fn from_vocab_file(path: impl AsRef<Path>) -> AppResult<Self> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|_| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "embedding vocab.txt is missing or unreadable",
            )
        })?;
        Self::from_vocab_text(&text)
    }

    /// 从词表文本加载（每行一个 token，按行号分配 id）。
    pub fn from_vocab_text(text: &str) -> AppResult<Self> {
        let mut vocab: HashMap<String, u32> = HashMap::new();
        for (index, line) in text.lines().enumerate() {
            let token = line.trim_end_matches(['\r', '\n']);
            if token.is_empty() {
                continue;
            }
            vocab.entry(token.to_owned()).or_insert(index as u32);
        }
        let lookup = |name: &str| -> AppResult<u32> {
            vocab.get(name).copied().ok_or_else(|| {
                AppError::new(
                    ErrorCode::ModelNotReady,
                    "embedding vocab.txt is missing required special tokens",
                )
            })
        };
        let specials = SpecialTokens {
            pad: lookup("[PAD]")?,
            unk: lookup("[UNK]")?,
            cls: lookup("[CLS]")?,
            sep: lookup("[SEP]")?,
        };
        if vocab.is_empty() {
            return Err(AppError::new(
                ErrorCode::ModelNotReady,
                "embedding vocab.txt is empty",
            ));
        }
        Ok(Self {
            vocab,
            specials,
            max_length: MAX_POSITION_EMBEDDINGS,
        })
    }

    /// 特殊 token id。
    pub fn specials(&self) -> SpecialTokens {
        self.specials
    }

    /// 词表大小。
    pub fn vocab_size(&self) -> usize {
        self.vocab.len()
    }

    /// 把文本切成 WordPiece 片段（不含 `[CLS]`/`[SEP]`，用于测试与调试）。
    pub fn tokenize(&self, text: &str) -> Vec<String> {
        let normalized = normalize_text(text);
        let basic = basic_tokenize(&normalized);
        let mut pieces = Vec::new();
        for word in basic {
            self.wordpiece(word, &mut pieces);
        }
        pieces
    }

    /// 编码文本：`[CLS] + pieces（截断到 max_length-2）+ [SEP]`，长度不超过 `max_length`。
    pub fn encode(&self, text: &str, max_length: usize) -> (Vec<i64>, Vec<i64>) {
        let limit = max_length.clamp(3, self.max_length);
        let pieces = self.tokenize(text);
        let keep = pieces.len().min(limit - 2);
        let mut ids = Vec::with_capacity(keep + 2);
        let mut mask = Vec::with_capacity(keep + 2);
        ids.push(i64::from(self.specials.cls));
        mask.push(1);
        for piece in pieces.iter().take(keep) {
            ids.push(i64::from(
                self.vocab.get(piece).copied().unwrap_or(self.specials.unk),
            ));
            mask.push(1);
        }
        ids.push(i64::from(self.specials.sep));
        mask.push(1);
        (ids, mask)
    }

    /// 批量编码为等长张量（右补 `[PAD]`）；空批返回空。
    pub fn encode_batch(&self, texts: &[String], max_length: usize) -> Vec<EncodedSequence> {
        if texts.is_empty() {
            return Vec::new();
        }
        let encoded: Vec<(Vec<i64>, Vec<i64>)> = texts
            .iter()
            .map(|text| self.encode(text, max_length))
            .collect();
        let width = encoded.iter().map(|(ids, _)| ids.len()).max().unwrap_or(0);
        encoded
            .into_iter()
            .map(|(mut ids, mut mask)| {
                while ids.len() < width {
                    ids.push(i64::from(self.specials.pad));
                    mask.push(0);
                }
                EncodedSequence {
                    ids,
                    attention_mask: mask,
                }
            })
            .collect()
    }

    fn wordpiece(&self, word: String, out: &mut Vec<String>) {
        let chars: Vec<char> = word.chars().collect();
        if chars.len() > MAX_INPUT_CHARS_PER_WORD {
            out.push("[UNK]".to_owned());
            return;
        }
        let mut start = 0usize;
        let mut pieces: Vec<String> = Vec::new();
        while start < chars.len() {
            let mut end = chars.len();
            let mut matched: Option<String> = None;
            while start < end {
                let mut candidate: String = chars[start..end].iter().collect();
                if start > 0 {
                    candidate.insert_str(0, CONTINUING_PREFIX);
                }
                if self.vocab.contains_key(&candidate) {
                    matched = Some(candidate);
                    break;
                }
                end -= 1;
            }
            match matched {
                Some(piece) => {
                    pieces.push(piece);
                    start = end;
                }
                None => {
                    pieces.clear();
                    pieces.push("[UNK]".to_owned());
                    break;
                }
            }
        }
        out.extend(pieces);
    }
}

/// BERT 清理：去控制字符（`\t`/`\n`/`\r` 保留为空白）、空白折叠为空格、CJK 汉字两侧补空格。
fn normalize_text(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        if ch == '\u{0000}' || ch == '\u{FFFD}' {
            continue;
        }
        if is_control(ch) {
            continue;
        }
        if ch.is_whitespace() {
            cleaned.push(' ');
            continue;
        }
        cleaned.push(ch);
    }
    let mut out = String::with_capacity(cleaned.len() + 8);
    for ch in cleaned.chars() {
        if is_chinese_char(ch) {
            out.push(' ');
            out.push(ch);
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out
}

/// 控制字符（`\t`/`\n`/`\r` 不算，交给空白处理）。
fn is_control(ch: char) -> bool {
    if matches!(ch, '\t' | '\n' | '\r') {
        return false;
    }
    ch.is_control()
}

/// BERT 认定的 CJK 汉字区段（与 HuggingFace `_is_chinese_char` 一致）。
fn is_chinese_char(ch: char) -> bool {
    let code = ch as u32;
    matches!(
        code,
        0x4E00..=0x9FFF
            | 0x3400..=0x4DBF
            | 0x20000..=0x2A6DF
            | 0x2A700..=0x2B73F
            | 0x2B740..=0x2B81F
            | 0x2B820..=0x2CEAF
            | 0xF900..=0xFAFF
            | 0x2F800..=0x2FA1F
    )
}

/// 常见 Unicode 标点区段（覆盖 ASCII、Latin-1 标点、通用标点、CJK 标点与全角标点）。
fn is_punctuation(ch: char) -> bool {
    if ch.is_ascii() {
        return ch.is_ascii_punctuation();
    }
    let code = ch as u32;
    matches!(
        code,
        0x00A1
            | 0x00AB
            | 0x00B7
            | 0x00BB
            | 0x00BF
            | 0x2010..=0x2027
            | 0x2030..=0x205E
            | 0x2E00..=0x2E7F
            | 0x3001..=0x303F
            | 0xFE10..=0xFE1F
            | 0xFE30..=0xFE4F
            | 0xFE50..=0xFE6F
            | 0xFF01..=0xFF0F
            | 0xFF1A..=0xFF20
            | 0xFF3B..=0xFF40
            | 0xFF5B..=0xFF65
            | 0xFFE0..=0xFFEE
    )
}

/// BERT 预分词：按空白拆分，标点单独成词。
fn basic_tokenize(normalized: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in normalized.chars() {
        if ch.is_whitespace() {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            continue;
        }
        if is_punctuation(ch) {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            out.push(ch.to_string());
            continue;
        }
        current.push(ch);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 用仓库外下载的 `vocab.txt` 构造分词器；文件不存在时跳过（CI 无模型）。
    fn tokenizer() -> Option<BertWordPiece> {
        let path = std::env::var("PKE_EMBED_MODEL_DIR")
            .ok()
            .map(|dir| std::path::Path::new(&dir).join("vocab.txt"))?;
        BertWordPiece::from_vocab_file(path).ok()
    }

    #[test]
    fn special_tokens_and_piece_splitting_work_without_model_file() {
        // 小词表也能验证算法：贪心最长匹配、续接前缀、未登录词回退。
        let vocab = "[PAD]\n[UNK]\n[CLS]\n[SEP]\nhello\n##s\nwor\n##ld\n你\n好\n";
        let tokenizer = BertWordPiece::from_vocab_text(vocab).expect("tokenizer");
        assert_eq!(tokenizer.tokenize("hello"), vec!["hello"]);
        assert_eq!(tokenizer.tokenize("hellos"), vec!["hello", "##s"]);
        assert_eq!(
            tokenizer.tokenize("hello world"),
            vec!["hello", "wor", "##ld"]
        );
        assert_eq!(
            tokenizer.tokenize("你好，世界"),
            vec!["你", "好", "[UNK]", "[UNK]", "[UNK]"]
        );
        let (ids, mask) = tokenizer.encode("hello", 512);
        assert_eq!(ids, vec![2, 4, 3]);
        assert_eq!(mask, vec![1, 1, 1]);
        let batch = tokenizer.encode_batch(&["hello".to_owned(), "hello world".to_owned()], 512);
        assert_eq!(batch[0].ids.len(), 5);
        assert_eq!(batch[0].ids, vec![2, 4, 3, 0, 0]);
        assert_eq!(batch[0].attention_mask, vec![1, 1, 1, 0, 0]);
        assert_eq!(batch[1].attention_mask, vec![1, 1, 1, 1, 1]);
        // 截断：max_length=4 → [CLS] + 2 个词 + [SEP]
        let (ids, _) = tokenizer.encode("hello world", 4);
        assert_eq!(ids.len(), 4);
        assert_eq!(ids[0], 2);
        assert_eq!(ids[3], 3);
    }

    #[test]
    fn rejects_missing_specials() {
        let error = BertWordPiece::from_vocab_text("hello\nworld\n").expect_err("missing specials");
        assert_eq!(error.code, ErrorCode::ModelNotReady);
    }

    #[test]
    fn matches_reference_tokenization_with_real_vocab() {
        // 参考输出由 HuggingFace tokenizers 0.23 对同一 tokenizer.json 生成。
        let Some(tokenizer) = tokenizer() else {
            eprintln!("[skip] tokenizer test: set PKE_EMBED_MODEL_DIR to a semantic model dir");
            return;
        };
        let cases: &[(&str, &[&str])] = &[
            (
                "硅的折射率约为 3.5。",
                &[
                    "[CLS]", "硅", "的", "折", "射", "率", "约", "为", "3", ".", "5", "。", "[SEP]",
                ],
            ),
            ("doctors", &["[CLS]", "doctors", "[SEP]"]),
            (
                "apple is a fruit",
                &["[CLS]", "app", "##le", "is", "a", "fruit", "[SEP]"],
            ),
            (
                "Hello, world! 你好，世界。",
                &[
                    "[CLS]", "Hello", ",", "world", "!", "你", "好", "，", "世", "界", "。",
                    "[SEP]",
                ],
            ),
            (
                "The quick brown fox jumps over the lazy dog.",
                &[
                    "[CLS]", "The", "quick", "brown", "f", "##ox", "jump", "##s", "over", "the",
                    "la", "##zy", "dog", ".", "[SEP]",
                ],
            ),
            ("😀 test", &["[CLS]", "[UNK]", "test", "[SEP]"]),
            (
                "  多空格\t换行\n测试  ",
                &["[CLS]", "多", "空", "格", "换", "行", "测", "试", "[SEP]"],
            ),
            (
                "BM25 与向量检索的取舍",
                &[
                    "[CLS]", "BM", "##25", "与", "向", "量", "检", "索", "的", "取", "舍", "[SEP]",
                ],
            ),
        ];
        for (text, expected) in cases {
            let (ids, mask) = tokenizer.encode(text, 512);
            let pieces = tokenizer.tokenize(text);
            let mut with_specials = vec!["[CLS]".to_owned()];
            with_specials.extend(pieces);
            with_specials.push("[SEP]".to_owned());
            assert_eq!(
                with_specials.iter().map(String::as_str).collect::<Vec<_>>(),
                *expected,
                "token mismatch for {text:?}"
            );
            assert_eq!(ids.len(), expected.len());
            assert_eq!(mask, vec![1; ids.len()]);
        }
        // 参考 id 序列（HuggingFace tokenizers）
        assert_eq!(
            tokenizer.encode("硅的折射率约为 3.5。", 512).0,
            vec![101, 5846, 5718, 4040, 3450, 5476, 6308, 2110, 124, 119, 126, 1882, 102]
        );
        assert_eq!(
            tokenizer.encode("apple is a fruit", 512).0,
            vec![101, 72894, 10284, 10124, 169, 31595, 102]
        );
        assert_eq!(tokenizer.encode("doctors", 512).0, vec![101, 82782, 102]);
    }

    #[test]
    fn long_text_is_truncated_to_max_length() {
        let Some(tokenizer) = tokenizer() else {
            return;
        };
        let long = "硅的折射率约为 3.5。".repeat(100);
        let (ids, mask) = tokenizer.encode(&long, 512);
        assert_eq!(ids.len(), 512);
        assert_eq!(mask.len(), 512);
        assert_eq!(ids[0], 101);
        assert_eq!(ids[511], 102);
    }
}
