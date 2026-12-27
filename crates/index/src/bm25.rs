//! Tantivy 索引：建库、写入、删除、移动、BM25 查询（`data-model.md` §3.2）。
//!
//! 目录布局：`<root>/<kb_id>/`，每个知识库一套索引（契约 §3.2）。
//! 语料铁律：`content` 只能来自 `IndexItem.content`（即元数据库里的 `chunk.content`，BAN-07），
//! 本模块不读解析产物、不读原文文件。
//!
//! 两条容易踩的规则，写在这里避免后来者重复踩：
//! - **读路径不建索引**：`search`/`doc_count` 走 `handle(create=false)`，索引不存在直接
//!   `INDEX_UNAVAILABLE`，不伪造「0 命中」。
//! - **首访串行化**：`handle` 的「建目录 → create/open → reader」整段持 `create_lock`，
//!   否则并发首访同一库会撞 Tantivy 的 `META_LOCK`（`LockFailure`）。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use perknow_contracts::{
    AppError, AppResult, ErrorCode, IndexItem, PathUpdate, SearchFilters, SourceLocation,
};
use tantivy::collector::{DocSetCollector, TopDocs};
use tantivy::query::{AllQuery, BooleanQuery, BoostQuery, Occur, RegexQuery, TermQuery};
use tantivy::schema::{IndexRecordOption, TantivyDocument, Value};
use tantivy::tokenizer::{TokenStream, Tokenizer};
use tantivy::{doc, Index, IndexReader, IndexWriter, TantivyError, Term};
use tantivy_jieba::JiebaTokenizer;

use crate::model::{
    build_schema, decode, encode, validate_kb_id, Bm25Fields, Bm25Hit, JIEBA_TOKENIZER,
};

/// 打开索引/reader 的重试次数与间隔：Tantivy 用 `META_LOCK` 串行化元数据写入，
/// 与另一个 writer/reader 的创建窗口重叠时会短暂失败。
const OPEN_ATTEMPTS: u32 = 3;
const OPEN_RETRY_DELAY: Duration = Duration::from_millis(100);

/// 每个知识库的已打开句柄（索引 + reader + 字段表）。
struct Handle {
    index: Index,
    reader: IndexReader,
    fields: Bm25Fields,
}

/// Tantivy 索引门面（仅本 crate 与 `perknow-search` 使用）。
pub struct TantivyIndex {
    root: PathBuf,
    handles: Mutex<HashMap<String, Arc<Handle>>>,
    /// 首访「建目录 + open + reader」串行化（避免 Tantivy `META_LOCK` 抖动）。
    create_lock: Mutex<()>,
    /// 写串行化：Tantivy 同一目录只允许一个 writer 持锁，这里保证进程内不撞。
    write_lock: Mutex<()>,
}

impl TantivyIndex {
    /// `root` 是 `<app_data>/tantivy`（`data-model.md` §1.1）。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            handles: Mutex::new(HashMap::new()),
            create_lock: Mutex::new(()),
            write_lock: Mutex::new(()),
        }
    }

    /// 索引根目录。
    pub fn root(&self) -> &Path {
        self.root.as_path()
    }

    /// 单个知识库的索引目录（调用前必须已通过 `validate_kb_id`）。
    pub fn index_dir(&self, kb_id: &str) -> PathBuf {
        self.root.join(kb_id)
    }

    /// 把单个知识库的 Tantivy 索引复制到 `dest`（`<kb_id>` 下的全部索引文件）。
    ///
    /// 持写锁保证复制期间没有新 commit；锁文件（`.lock`）不复制，由恢复侧重新生成。
    pub fn snapshot_to(&self, kb_id: &str, dest: &Path) -> AppResult<()> {
        validate_kb_id(kb_id)?;
        let _ = self.handle(kb_id, false)?;
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| perknow_core::internal_error("tantivy write lock poisoned"))?;
        let source = self.index_dir(kb_id);
        copy_index_dir(&source, dest)
    }

    /// 把快照里的 Tantivy 目录恢复到临时暂存目录并校验 schema；返回暂存路径。
    ///
    /// 只做校验、拷贝与必要的 `kb_id` 重写（导入后 rekey），不动现有索引；
    /// 调用方在 Qdrant 恢复成功后再 [`Self::commit_restore`] 交换目录。
    /// 快照缺失/损坏/旧 schema → `INDEX_VERSION_MISMATCH`（需重建）。
    pub fn stage_restore(&self, kb_id: &str, src: &Path) -> AppResult<PathBuf> {
        validate_kb_id(kb_id)?;
        if !src.is_dir() || !src.join("meta.json").is_file() {
            return Err(AppError::new(
                ErrorCode::IndexVersionMismatch,
                "index snapshot is missing its tantivy meta.json; rebuild required",
            ));
        }
        fs::create_dir_all(&self.root)
            .map_err(|error| perknow_core::io_error("cannot prepare index root", &error))?;
        let staging = self.root.join(format!(
            ".restore-{kb_id}-{}",
            perknow_core::new_id().replace('-', "")
        ));
        if staging.exists() {
            fs::remove_dir_all(&staging)
                .map_err(|error| perknow_core::io_error("clean stale restore dir", &error))?;
        }
        fs::create_dir_all(&staging)
            .map_err(|error| perknow_core::io_error("create restore staging dir", &error))?;
        let result = (|| -> AppResult<()> {
            copy_index_dir(src, &staging)?;
            let index = open_with_retry(&staging)?;
            index
                .tokenizers()
                .register(JIEBA_TOKENIZER, JiebaTokenizer::new());
            let fields = Bm25Fields::from_schema(&index.schema())?;
            rekey_snapshot_docs(&index, &fields, kb_id)?;
            Ok(())
        })();
        match result {
            Ok(()) => Ok(staging),
            Err(error) => {
                let _ = fs::remove_dir_all(&staging);
                Err(error)
            }
        }
    }

    /// 交换暂存目录为当前索引目录（调用方保证无并发写/读）。
    pub fn commit_restore(&self, kb_id: &str, staged: &Path) -> AppResult<()> {
        validate_kb_id(kb_id)?;
        let _creating = self
            .create_lock
            .lock()
            .map_err(|_| perknow_core::internal_error("tantivy create lock poisoned"))?;
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| perknow_core::internal_error("tantivy write lock poisoned"))?;
        // 先释放缓存句柄（mmap/reader），否则 Windows 无法删除旧目录。
        let old = self
            .handles
            .lock()
            .map_err(|_| perknow_core::internal_error("tantivy handle lock poisoned"))?
            .remove(kb_id);
        drop(old);
        let target = self.index_dir(kb_id);
        if target.exists() {
            fs::remove_dir_all(&target)
                .map_err(|error| perknow_core::io_error("remove old tantivy index", &error))?;
        }
        if let Err(error) = fs::rename(staged, &target) {
            let _ = fs::remove_dir_all(staged);
            return Err(perknow_core::io_error(
                "activate restored tantivy index",
                &error,
            ));
        }
        Ok(())
    }

    /// 丢弃暂存的恢复目录（恢复中途失败时清理）。
    pub fn discard_staged(&self, staged: &Path) {
        let _ = fs::remove_dir_all(staged);
    }

    /// 建索引（幂等）：目录不存在则创建并写入 schema。
    pub fn ensure(&self, kb_id: &str) -> AppResult<()> {
        self.handle(kb_id, true).map(|_| ())
    }

    /// 索引里的文档数（健康检查与测试用）；索引不存在 → `INDEX_UNAVAILABLE`。
    pub fn doc_count(&self, kb_id: &str) -> AppResult<u64> {
        let handle = self.handle(kb_id, false)?;
        handle.reader.reload().map_err(|error| {
            perknow_core::internal_error(&format!("cannot reload tantivy reader: {error}"))
        })?;
        Ok(handle.reader.searcher().num_docs())
    }

    /// 批量写入：按 `chunk_id` 先删后加，`commit` 后 `reload`（契约 §3.2「每批 upsert 后 commit」）。
    ///
    /// 调用方须按批调用（建议 ≥100 条/批）：每批会新建 writer + 全量 commit，
    /// 逐条调用在 10 万块规模下会慢到不可用。
    pub fn upsert(&self, kb_id: &str, items: &[IndexItem]) -> AppResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        let handle = self.handle(kb_id, true)?;
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| perknow_core::internal_error("tantivy write lock poisoned"))?;
        let mut writer = self.writer(&handle)?;
        let fields = handle.fields.clone();

        for item in items {
            // 幂等：同一 chunk_id 重放不会产生重复文档。
            writer.delete_term(Term::from_field_text(fields.chunk_id, &item.chunk_id));
            writer
                .add_document(doc!(
                    fields.chunk_id => item.chunk_id.clone(),
                    fields.kb_id => item.kb_id.clone(),
                    fields.file_id => item.file_id.clone(),
                    fields.content => item.content.clone(),
                    fields.rel_path => item.rel_path.clone(),
                    fields.file_type => encode(&item.file_type)?,
                    fields.source_location => encode(&item.source_location)?,
                    fields.seq => u64::from(item.seq),
                ))
                .map_err(|error| index_error("cannot add tantivy document", &error))?;
        }

        self.commit(&mut writer, &handle)?;
        Ok(())
    }

    /// 按 `chunk_id` 删除；不存在的 id 忽略（幂等）。
    pub fn delete(&self, kb_id: &str, chunk_ids: &[String]) -> AppResult<()> {
        if chunk_ids.is_empty() {
            return Ok(());
        }
        let handle = self.handle(kb_id, true)?;
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| perknow_core::internal_error("tantivy write lock poisoned"))?;
        let mut writer = self.writer(&handle)?;
        let field = handle.fields.chunk_id;
        for id in chunk_ids {
            writer.delete_term(Term::from_field_text(field, id));
        }
        self.commit(&mut writer, &handle)?;
        Ok(())
    }

    /// 移动：Tantivy 无 update API，只能「删旧 + 用新路径重建文档」（`content` 由调用方传入）。
    ///
    /// 若旧文档不存在（元数据已写、索引尚未落盘的中间态），本方法跳过该条：
    /// Tantivy 侧没有 `content` 之外的字段可重建整条文档，交由上层重试（W2 由同步任务负责）。
    pub fn update_path(&self, kb_id: &str, items: &[PathUpdate]) -> AppResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        let handle = self.handle(kb_id, true)?;
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| perknow_core::internal_error("tantivy write lock poisoned"))?;
        let mut writer = self.writer(&handle)?;
        let fields = handle.fields.clone();

        for item in items {
            // 先取旧文档的元信息（kb_id/file_id/seq/file_type/source_location），只改 rel_path。
            let old = self.fetch_by_chunk_id(&handle, &item.chunk_id)?;
            let Some(old) = old else { continue };
            writer.delete_term(Term::from_field_text(fields.chunk_id, &item.chunk_id));
            writer
                .add_document(doc!(
                    fields.chunk_id => item.chunk_id.clone(),
                    fields.kb_id => old.kb_id,
                    fields.file_id => old.file_id,
                    fields.content => item.content.clone(),
                    fields.rel_path => item.rel_path.clone(),
                    fields.file_type => old.file_type_raw,
                    fields.source_location => old.source_location_raw,
                    fields.seq => old.seq,
                ))
                .map_err(|error| index_error("cannot rebuild tantivy document", &error))?;
        }

        self.commit(&mut writer, &handle)?;
        Ok(())
    }

    /// BM25 检索；返回按分数降序的命中（含路径与定位符）。
    ///
    /// 索引不存在时返回 `INDEX_UNAVAILABLE`（读路径不建索引、不返回假空结果）。
    pub fn search(&self, kb_id: &str, query_text: &str, limit: u32) -> AppResult<Vec<Bm25Hit>> {
        self.search_filtered(kb_id, query_text, limit, None)
    }

    /// 带过滤条件的 BM25 检索（W4-B2）：`file_types` 与 `rel_path_prefix` 下推为
    /// Tantivy 的 FILTER 子句；`chunk_types`/`mtime_after` 不在 schema 内，由检索服务补过滤。
    pub fn search_filtered(
        &self,
        kb_id: &str,
        query_text: &str,
        limit: u32,
        filters: Option<&SearchFilters>,
    ) -> AppResult<Vec<Bm25Hit>> {
        let handle = self.handle(kb_id, false)?;
        handle.reader.reload().map_err(|error| {
            perknow_core::internal_error(&format!("cannot reload tantivy reader: {error}"))
        })?;
        let searcher = handle.reader.searcher();

        // W6：逐词析取（disjunction）查询。
        // QueryParser 会把无空格的连续词当 PhraseQuery（必须按序连续出现），且默认合取——
        // “高斯过程的定义？”“硅的折射率”这类自然语言中文查询 BM25 命中为 0。
        // 这里用 jieba 切词后为每个词构造 TermQuery(Should)（去重），BM25 排序 + RRF 融合负责相关性；
        // 全角标点/语法字符先替换为空格避免解析问题。
        let cleaned = sanitize_query_text(query_text);
        let mut tokenizer = JiebaTokenizer::new();
        let mut stream = tokenizer.token_stream(&cleaned);
        let mut seen: Vec<String> = Vec::new();
        let mut term_clauses: Vec<(Occur, Box<dyn tantivy::query::Query>)> = Vec::new();
        while let Some(token) = stream.next() {
            let word = token.text.trim();
            if word.is_empty() || seen.iter().any(|existing| existing == word) {
                continue;
            }
            seen.push(word.to_owned());
            let term = Term::from_field_text(handle.fields.content, word);
            term_clauses.push((
                Occur::Should,
                Box::new(TermQuery::new(
                    term,
                    IndexRecordOption::WithFreqsAndPositions,
                )),
            ));
        }
        if term_clauses.is_empty() {
            return Ok(Vec::new());
        }
        let mut base_boolean = BooleanQuery::new(term_clauses);
        base_boolean.set_minimum_number_should_match(1);
        let base_query = Box::new(base_boolean) as Box<dyn tantivy::query::Query>;
        // W6：文件名/相对路径也参与 BM25（中文用户常按文档名找人：选课表、常见光学材料折射率…）。
        // rel_path 字段是 raw 分词（整串一个 term），这里对查询词做子串正则并加权，与正文命中共用 RRF。
        let mut clauses: Vec<(Occur, Box<dyn tantivy::query::Query>)> =
            vec![(Occur::Should, base_query)];
        if let Some(path_query) = rel_path_query(&handle, query_text) {
            clauses.push((Occur::Should, path_query));
        }
        let mut combined = BooleanQuery::new(clauses);
        combined.set_minimum_number_should_match(1);
        let query = apply_tantivy_filters(&handle, Box::new(combined), filters)?;

        let top = searcher
            .search(
                query.as_ref(),
                &TopDocs::with_limit(limit.max(1) as usize).order_by_score(),
            )
            .map_err(|error| index_error("bm25 search failed", &error))?;

        let mut hits = Vec::with_capacity(top.len());
        for (score, address) in top {
            let stored: TantivyDocument = searcher
                .doc(address)
                .map_err(|error| index_error("cannot read tantivy document", &error))?;
            let text = |field| {
                stored
                    .get_first(field)
                    .and_then(|value| value.as_str())
                    .unwrap_or_default()
                    .to_owned()
            };
            let file_type_raw = text(handle.fields.file_type);
            let location_raw = text(handle.fields.source_location);
            // 脏文档（字段被外部破坏）直接跳过，不让整次检索失败。
            let (Some(file_type), Some(source_location)) = (
                decode(&file_type_raw),
                decode::<SourceLocation>(&location_raw),
            ) else {
                continue;
            };
            hits.push(Bm25Hit {
                chunk_id: text(handle.fields.chunk_id),
                kb_id: text(handle.fields.kb_id),
                file_id: text(handle.fields.file_id),
                rel_path: text(handle.fields.rel_path),
                file_type,
                source_location,
                score,
            });
        }
        Ok(hits)
    }

    // ---- 内部 ----

    fn cached(&self, kb_id: &str) -> AppResult<Option<Arc<Handle>>> {
        Ok(self
            .handles
            .lock()
            .map_err(|_| perknow_core::internal_error("tantivy handle lock poisoned"))?
            .get(kb_id)
            .cloned())
    }

    /// 取句柄；`create=false` 时索引不存在直接报错（读路径不能有写副作用）。
    fn handle(&self, kb_id: &str, create: bool) -> AppResult<Arc<Handle>> {
        validate_kb_id(kb_id)?;
        if let Some(handle) = self.cached(kb_id)? {
            return Ok(handle);
        }

        // 串行化「建目录 + create/open + reader」：并发首访同一库会撞 META_LOCK。
        let _creating = self
            .create_lock
            .lock()
            .map_err(|_| perknow_core::internal_error("tantivy create lock poisoned"))?;
        if let Some(handle) = self.cached(kb_id)? {
            return Ok(handle);
        }

        let dir = self.index_dir(kb_id);
        if !dir.join("meta.json").exists() {
            if !create {
                return Err(AppError::new(
                    ErrorCode::IndexUnavailable,
                    "tantivy index does not exist for this knowledge base",
                ));
            }
            fs::create_dir_all(&dir)
                .map_err(|error| perknow_core::io_error("cannot create index directory", &error))?;
            let (schema, _) = build_schema();
            Index::create_in_dir(&dir, schema)
                .map_err(|error| index_error("cannot create tantivy index", &error))?;
        }

        let index = open_with_retry(&dir)?;
        // 开库后必须重新注册分词器，否则 QueryParser 找不到 `jieba`。
        index
            .tokenizers()
            .register(JIEBA_TOKENIZER, JiebaTokenizer::new());
        let fields = Bm25Fields::from_schema(&index.schema())?;
        let reader = open_reader_with_retry(&index)?;

        let handle = Arc::new(Handle {
            index,
            reader,
            fields,
        });
        self.handles
            .lock()
            .map_err(|_| perknow_core::internal_error("tantivy handle lock poisoned"))?
            .insert(kb_id.to_owned(), handle.clone());
        Ok(handle)
    }

    fn writer(&self, handle: &Handle) -> AppResult<IndexWriter<TantivyDocument>> {
        // 每批独立 writer：Tantivy 同一目录只允许一个 writer，进程内已由 write_lock 串行化。
        // 仍做少量重试：reader 创建窗口会短暂持有 META_LOCK。
        let mut last: Option<TantivyError> = None;
        for _ in 0..OPEN_ATTEMPTS {
            match handle.index.writer_with_num_threads(1, 50_000_000) {
                Ok(writer) => return Ok(writer),
                Err(error) => {
                    last = Some(error);
                    std::thread::sleep(OPEN_RETRY_DELAY);
                }
            }
        }
        Err(match last {
            Some(error) => index_error("cannot open tantivy writer", &error),
            None => perknow_core::internal_error("cannot open tantivy writer"),
        })
    }

    fn commit(&self, writer: &mut IndexWriter<TantivyDocument>, handle: &Handle) -> AppResult<()> {
        writer
            .commit()
            .map_err(|error| index_error("cannot commit tantivy batch", &error))?;
        handle.reader.reload().map_err(|error| {
            perknow_core::internal_error(&format!("cannot reload tantivy reader: {error}"))
        })?;
        Ok(())
    }

    fn fetch_by_chunk_id(&self, handle: &Handle, chunk_id: &str) -> AppResult<Option<StoredMeta>> {
        let searcher = handle.reader.searcher();
        let term = Term::from_field_text(handle.fields.chunk_id, chunk_id);
        let query = tantivy::query::TermQuery::new(term, tantivy::schema::IndexRecordOption::Basic);
        let top = searcher
            .search(&query, &TopDocs::with_limit(1).order_by_score())
            .map_err(|error| index_error("cannot locate tantivy document", &error))?;
        let Some((_, address)) = top.first() else {
            return Ok(None);
        };
        let stored: TantivyDocument = searcher
            .doc(*address)
            .map_err(|error| index_error("cannot read tantivy document", &error))?;
        let text = |field| {
            stored
                .get_first(field)
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_owned()
        };
        let seq = stored
            .get_first(handle.fields.seq)
            .and_then(|value| value.as_u64())
            .unwrap_or(0);
        Ok(Some(StoredMeta {
            kb_id: text(handle.fields.kb_id),
            file_id: text(handle.fields.file_id),
            file_type_raw: text(handle.fields.file_type),
            source_location_raw: text(handle.fields.source_location),
            seq,
        }))
    }
}

/// `update_path` 重建文档时需要的旧元信息。
struct StoredMeta {
    kb_id: String,
    file_id: String,
    file_type_raw: String,
    source_location_raw: String,
    seq: u64,
}

/// 打开索引，带重试（`META_LOCK` 抖动是短暂失败，不该冒泡成用户可见错误）。
fn open_with_retry(dir: &Path) -> AppResult<Index> {
    let mut last: Option<TantivyError> = None;
    for _ in 0..OPEN_ATTEMPTS {
        match Index::open_in_dir(dir) {
            Ok(index) => return Ok(index),
            Err(error) => {
                last = Some(error);
                std::thread::sleep(OPEN_RETRY_DELAY);
            }
        }
    }
    Err(match last {
        Some(error) => index_error("cannot open tantivy index", &error),
        None => perknow_core::internal_error("cannot open tantivy index"),
    })
}

/// 打开 reader，带重试（同上）。
fn open_reader_with_retry(index: &Index) -> AppResult<IndexReader> {
    let mut last: Option<TantivyError> = None;
    for _ in 0..OPEN_ATTEMPTS {
        match index.reader() {
            Ok(reader) => return Ok(reader),
            Err(error) => {
                last = Some(error);
                std::thread::sleep(OPEN_RETRY_DELAY);
            }
        }
    }
    Err(match last {
        Some(error) => index_error("cannot open tantivy reader", &error),
        None => perknow_core::internal_error("cannot open tantivy reader"),
    })
}

/// 清洗查询串：只保留字母/数字/汉字等 `is_alphanumeric()` 字符，其余（标点、QueryParser 语法字符）
/// 替换为空格。避免“高斯过程的定义？”这类自然语言查询解析失败退化为短语查询。
fn sanitize_query_text(query: &str) -> String {
    query
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { ' ' })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// W6：把查询切成词，对 `rel_path`（raw 分词，整串一个 term）做子串正则匹配。
///
/// 仅使用含非 ASCII 字符（CJK）的词——英文词由正文检索负责，避免大小写/短词噪声。
/// 命中加 3x boost：标题/文件名命中通常是强相关信号（如“选课表”→“研究生选课-课程表.xlsx”）。
fn rel_path_query(handle: &Handle, query_text: &str) -> Option<Box<dyn tantivy::query::Query>> {
    let mut tokenizer = JiebaTokenizer::new();
    let mut stream = tokenizer.token_stream(query_text);
    let mut clauses: Vec<(Occur, Box<dyn tantivy::query::Query>)> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    while let Some(token) = stream.next() {
        let word = token.text.trim().to_owned();
        if word.is_empty() || word.is_ascii() || seen.contains(&word) {
            continue;
        }
        seen.push(word.clone());
        let pattern = format!(".*{}.*", regex_escape(&word));
        if let Ok(regex) = RegexQuery::from_pattern(&pattern, handle.fields.rel_path) {
            clauses.push((
                Occur::Should,
                Box::new(BoostQuery::new(Box::new(regex), 3.0)),
            ));
        }
        if seen.len() >= 8 {
            break;
        }
    }
    if clauses.is_empty() {
        return None;
    }
    let mut boolean = BooleanQuery::new(clauses);
    boolean.set_minimum_number_should_match(1);
    Some(Box::new(boolean))
}

/// 把可下推的过滤条件包在 BM25 查询外层（FILTER：不影响打分，只裁剪命中集）。
fn apply_tantivy_filters(
    handle: &Handle,
    base: Box<dyn tantivy::query::Query>,
    filters: Option<&SearchFilters>,
) -> AppResult<Box<dyn tantivy::query::Query>> {
    let Some(filters) = filters else {
        return Ok(base);
    };
    let mut clauses: Vec<(Occur, Box<dyn tantivy::query::Query>)> = Vec::new();
    clauses.push((Occur::Must, base));
    if !filters.file_types.is_empty() {
        let mut file_terms = Vec::new();
        for file_type in &filters.file_types {
            let raw = encode(file_type)?;
            let term = Term::from_field_text(handle.fields.file_type, &raw);
            file_terms.push((
                Occur::Should,
                Box::new(TermQuery::new(term, IndexRecordOption::Basic))
                    as Box<dyn tantivy::query::Query>,
            ));
        }
        let mut file_query = BooleanQuery::new(file_terms);
        file_query.set_minimum_number_should_match(1);
        clauses.push((Occur::Must, Box::new(file_query)));
    }
    if let Some(prefix) = filters
        .rel_path_prefix
        .as_deref()
        .map(str::trim)
        .filter(|prefix| !prefix.is_empty())
    {
        let pattern = format!("{}.*", regex_escape(prefix));
        let regex = RegexQuery::from_pattern(&pattern, handle.fields.rel_path)
            .map_err(|_| perknow_core::internal_error("cannot build rel_path_prefix filter"))?;
        clauses.push((Occur::Must, Box::new(regex)));
    }
    if clauses.len() == 1 {
        return Ok(clauses.pop().map(|(_, query)| query).expect("base query"));
    }
    Ok(Box::new(BooleanQuery::new(clauses)))
}

/// 转义正则元字符（`rel_path_prefix` 按字面前缀匹配）。
fn regex_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(
            ch,
            '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// 复制 Tantivy 索引目录内的文件到目标目录（跳过锁文件；目标目录必须存在）。
fn copy_index_dir(src: &Path, dest: &Path) -> AppResult<()> {
    if !src.is_dir() {
        return Err(AppError::new(
            ErrorCode::IndexUnavailable,
            "tantivy index directory does not exist",
        ));
    }
    fs::create_dir_all(dest)
        .map_err(|error| perknow_core::io_error("create index copy directory", &error))?;
    let mut entries: Vec<PathBuf> = fs::read_dir(src)
        .map_err(|error| perknow_core::io_error("read index directory", &error))?
        .map(|entry| entry.map(|item| item.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| perknow_core::io_error("read index entry", &error))?;
    entries.sort();
    let mut meta_file: Option<PathBuf> = None;
    for path in entries {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !path.is_file() || name.ends_with(".lock") {
            continue;
        }
        if name == "meta.json" {
            meta_file = Some(path);
            continue;
        }
        fs::copy(&path, dest.join(name))
            .map_err(|error| perknow_core::io_error("copy index file", &error))?;
    }
    // meta.json 最后复制：它指向的段文件先就位。
    if let Some(meta) = meta_file {
        fs::copy(&meta, dest.join("meta.json"))
            .map_err(|error| perknow_core::io_error("copy index metadata", &error))?;
    }
    Ok(())
}

/// 单个 Tantivy 文档的 8 个 STORED 字段（恢复 rekey 时原样保留）。
struct SnapshotDoc {
    chunk_id: String,
    file_id: String,
    content: String,
    rel_path: String,
    file_type: String,
    source_location: String,
    seq: u64,
}

/// 导入后 kb_id 被 rekey：把快照内文档的 `kb_id` 字段改写成目标库。
fn rekey_snapshot_docs(index: &Index, fields: &Bm25Fields, kb_id: &str) -> AppResult<()> {
    let reader = open_reader_with_retry(index)?;
    let searcher = reader.searcher();
    let addresses = searcher
        .search(&AllQuery, &DocSetCollector)
        .map_err(|error| index_error("cannot scan snapshot documents", &error))?;
    if addresses.is_empty() {
        return Ok(());
    }
    let mut docs: Vec<SnapshotDoc> = Vec::with_capacity(addresses.len());
    let mut needs_rekey = false;
    for address in addresses {
        let stored: TantivyDocument = searcher
            .doc(address)
            .map_err(|error| index_error("cannot read snapshot document", &error))?;
        let text = |field| {
            stored
                .get_first(field)
                .and_then(|value| value.as_str())
                .map(str::to_owned)
        };
        let missing = |field: &str| {
            AppError::new(
                ErrorCode::IndexVersionMismatch,
                format!("snapshot document is missing stored field `{field}`; rebuild required"),
            )
        };
        let chunk_id = text(fields.chunk_id).ok_or_else(|| missing("chunk_id"))?;
        let old_kb_id = text(fields.kb_id).ok_or_else(|| missing("kb_id"))?;
        let file_id = text(fields.file_id).ok_or_else(|| missing("file_id"))?;
        let content = text(fields.content).ok_or_else(|| missing("content"))?;
        let rel_path = text(fields.rel_path).ok_or_else(|| missing("rel_path"))?;
        let file_type = text(fields.file_type).ok_or_else(|| missing("file_type"))?;
        let source_location =
            text(fields.source_location).ok_or_else(|| missing("source_location"))?;
        let seq = stored
            .get_first(fields.seq)
            .and_then(|value| value.as_u64())
            .ok_or_else(|| missing("seq"))?;
        if old_kb_id != kb_id {
            needs_rekey = true;
        }
        docs.push(SnapshotDoc {
            chunk_id,
            file_id,
            content,
            rel_path,
            file_type,
            source_location,
            seq,
        });
    }
    drop(searcher);
    drop(reader);
    if !needs_rekey {
        return Ok(());
    }
    let mut writer = open_writer_retry(index)?;
    writer
        .delete_all_documents()
        .map_err(|error| index_error("cannot clear snapshot documents", &error))?;
    for doc in docs {
        writer
            .add_document(doc!(
                fields.chunk_id => doc.chunk_id,
                fields.kb_id => kb_id.to_owned(),
                fields.file_id => doc.file_id,
                fields.content => doc.content,
                fields.rel_path => doc.rel_path,
                fields.file_type => doc.file_type,
                fields.source_location => doc.source_location,
                fields.seq => doc.seq,
            ))
            .map_err(|error| index_error("cannot rewrite snapshot document", &error))?;
    }
    writer
        .commit()
        .map_err(|error| index_error("cannot commit rekeyed snapshot", &error))?;
    Ok(())
}

fn open_writer_retry(index: &Index) -> AppResult<IndexWriter<TantivyDocument>> {
    let mut last: Option<TantivyError> = None;
    for _ in 0..OPEN_ATTEMPTS {
        match index.writer_with_num_threads(1, 50_000_000) {
            Ok(writer) => return Ok(writer),
            Err(error) => {
                last = Some(error);
                std::thread::sleep(OPEN_RETRY_DELAY);
            }
        }
    }
    Err(match last {
        Some(error) => index_error("cannot open tantivy writer", &error),
        None => perknow_core::internal_error("cannot open tantivy writer"),
    })
}

/// Tantivy 错误 → `AppError`。
///
/// 索引读写抖动（锁/IO/目录不存在）按 `INDEX_UNAVAILABLE`（可重试）返回；
/// 其余归类为内部错误，且**只取变体名**，不把 `Display` 拼进 message——
/// `IndexDoesNotExist`/`PathDoesNotExist` 等变体自带绝对路径，会撞 BAN-16。
fn index_error(context: &str, error: &TantivyError) -> AppError {
    match error {
        TantivyError::LockFailure(_, _)
        | TantivyError::IoError(_)
        | TantivyError::OpenDirectoryError(_)
        | TantivyError::OpenReadError(_)
        | TantivyError::OpenWriteError(_) => {
            AppError::new(ErrorCode::IndexUnavailable, format!("{context}: retryable"))
        }
        other => perknow_core::internal_error(&format!("{context}: {}", variant_name(other))),
    }
}

/// 取错误变体名（不含参数，避免路径/正文泄漏）。
fn variant_name(error: &TantivyError) -> &'static str {
    match error {
        TantivyError::ErrorInThread(_) => "error_in_thread",
        TantivyError::Poisoned => "poisoned",
        TantivyError::InvalidArgument(_) => "invalid_argument",
        TantivyError::SchemaError(_) => "schema_error",
        TantivyError::SystemError(_) => "system_error",
        TantivyError::DataCorruption(_) => "data_corruption",
        TantivyError::DeserializeError(_) => "deserialize_error",
        TantivyError::AggregationError(_) => "aggregation_error",
        TantivyError::IncompatibleIndex(_) => "incompatible_index",
        TantivyError::InternalError(_) => "internal_error",
        TantivyError::FieldNotFound(_) => "field_not_found",
        TantivyError::IndexAlreadyExists => "index_already_exists",
        TantivyError::IndexBuilderMissingArgument(_) => "index_builder_missing_argument",
        _ => "tantivy_error",
    }
}
