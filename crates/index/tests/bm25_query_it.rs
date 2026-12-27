//! W6 检索质量回归：BM25 析取召回 + 文件名/相对路径参与检索。
use perknow_contracts::{ChunkType, FileKind, IndexItem, SourceLocation, VectorCfg};
use perknow_index::{Bm25Searcher, IndexService, IndexStore};

fn cid(n: u32) -> String {
    format!("0199a1f0-0000-7000-8000-{n:012}")
}

fn item(kb_id: &str, n: u32, rel_path: &str, content: &str) -> IndexItem {
    IndexItem {
        chunk_id: cid(n),
        kb_id: kb_id.to_owned(),
        file_id: format!("file-{n}"),
        rel_path: rel_path.to_owned(),
        file_type: FileKind::Markdown,
        chunk_type: ChunkType::Text,
        content: content.to_owned(),
        content_hash: format!("h-{n}"),
        model_id: "test-model".to_owned(),
        seq: n,
        source_location: SourceLocation::Text {
            line_start: 1,
            line_end: 1,
            col_start: 0,
            col_end: 0,
        },
        vector: Vec::new(),
    }
}

fn cfg(kb_id: &str) -> VectorCfg {
    VectorCfg {
        collection: perknow_index::collection_name(kb_id),
        dim: 4,
        distance: perknow_contracts::Distance::Cosine,
        on_disk: true,
    }
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pke-w6-bm25-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[tokio::test(flavor = "current_thread")]
async fn natural_language_query_matches_with_disjunction() {
    let root = temp_dir("disjunction");
    let store = IndexStore::bm25_only(root.join("tantivy"));
    let kb = "kb-w6";
    store.ensure_collection(kb, &cfg(kb)).await.expect("ensure");
    store
        .upsert(
            kb,
            &[
                item(kb, 1, "notes/signals.md", "随机过程 高斯过程定义与平稳序列"),
                item(kb, 2, "notes/optics.md", "折射率 薄膜 光学材料"),
            ],
        )
        .await
        .expect("upsert");
    // 修复前（QueryParser 默认合取）：查询含“的”“？”等虚词，BM25 命中为 0。
    let hits = store
        .search_bm25_hits(kb, "高斯过程的定义？", 10)
        .expect("search");
    assert!(
        !hits.is_empty(),
        "disjunction should match gaussian-process chunk"
    );
    assert_eq!(hits[0].rel_path, "notes/signals.md");
    cleanup(root);
}

#[tokio::test(flavor = "current_thread")]
async fn query_tokens_match_rel_path_for_title_search() {
    let root = temp_dir("path");
    let store = IndexStore::bm25_only(root.join("tantivy"));
    let kb = "kb-w6";
    store.ensure_collection(kb, &cfg(kb)).await.expect("ensure");
    store
        .upsert(
            kb,
            &[
                item(
                    kb,
                    1,
                    "其他类型/常见光学材料折射率.csv",
                    "Material | Wavelength_nm | Refractive_Index_n\nSi | 450 | 4.676",
                ),
                item(
                    kb,
                    2,
                    "其他类型/研究生选课-课程表.xlsx",
                    "开课院系 | 课程编号 | 课程名称 | 教师名称",
                ),
            ],
        )
        .await
        .expect("upsert");
    let optics = store
        .search_bm25_hits(kb, "硅的折射率", 10)
        .expect("search optics");
    assert!(
        optics
            .iter()
            .any(|h| h.rel_path.ends_with("常见光学材料折射率.csv")),
        "文件名含“折射率”的 CSV 应可被检索：{:?}",
        optics.iter().map(|h| &h.rel_path).collect::<Vec<_>>()
    );
    let courses = store
        .search_bm25_hits(kb, "选课表", 10)
        .expect("search courses");
    assert!(
        courses
            .iter()
            .any(|h| h.rel_path.ends_with("研究生选课-课程表.xlsx")),
        "文件名含“选课/课程表”的 XLSX 应可被检索：{:?}",
        courses.iter().map(|h| &h.rel_path).collect::<Vec<_>>()
    );
    cleanup(root);
}

#[tokio::test(flavor = "current_thread")]
async fn bilingual_alias_terms_match_english_content() {
    let root = temp_dir("bilingual");
    let store = IndexStore::bm25_only(root.join("tantivy"));
    let kb = "kb-w6";
    store.ensure_collection(kb, &cfg(kb)).await.expect("ensure");
    store
        .upsert(
            kb,
            &[
                item(
                    kb,
                    1,
                    "其他类型/Discrete+Mathematical+Structures.pdf",
                    "Topics in Graph Theory\nThis chapter introduces graph theory.",
                ),
                item(
                    kb,
                    2,
                    "其他类型/character.json",
                    "{\"name\": \"Alice\", \"age\": 25}",
                ),
            ],
        )
        .await
        .expect("upsert");
    // 与 perknow-search glossary::expand_bilingual_query 生成的扩展查询同形：
    // 中文词 → 英文别名（原样/小写/Title Case 由调用方拼接）。验证 BM25 端能命中英文正文。
    let graph = store
        .search_bm25_hits(kb, "图论 graph theory Graph Theory", 10)
        .expect("search graph");
    assert!(
        graph.iter().any(|h| h.rel_path.ends_with(".pdf")),
        "图论+graph theory 应命中 Graph Theory 段落"
    );
    let alice = store
        .search_bm25_hits(kb, "爱丽丝 Alice alice", 10)
        .expect("search alice");
    assert!(
        alice.iter().any(|h| h.rel_path.ends_with("character.json")),
        "爱丽丝+Alice 应命中 character.json"
    );
    cleanup(root);
}

fn cleanup(root: std::path::PathBuf) {
    let _ = std::fs::remove_dir_all(root);
}
