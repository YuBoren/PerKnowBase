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

use perknow_contracts::{AppError, AppResult, ErrorCode, IndexItem, PathUpdate, SourceLocation};
use tantivy::collector::TopDocs;
use tantivy::query::QueryParser;
use tantivy::schema::{TantivyDocument, Value};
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
        let handle = self.handle(kb_id, false)?;
        handle.reader.reload().map_err(|error| {
            perknow_core::internal_error(&format!("cannot reload tantivy reader: {error}"))
        })?;
        let searcher = handle.reader.searcher();

        let mut parser = QueryParser::for_index(&handle.index, vec![handle.fields.content]);
        parser.set_conjunction_by_default();
        // 用户输入可能含 `:`/`(`等语法字符；解析失败时退化为「整串短语」再试一次。
        let parsed = parser
            .parse_query(query_text)
            .or_else(|_| parser.parse_query(&quote_phrase(query_text)));

        let query = match parsed {
            Ok(query) => query,
            // 空查询或只含分隔符：无命中，不是错误。
            Err(_) => return Ok(Vec::new()),
        };

        let top = searcher
            .search(
                &query,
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

/// 把可能含语法字符的查询串包成短语。
fn quote_phrase(query: &str) -> String {
    let cleaned = query.replace('"', " ");
    format!("\"{}\"", cleaned.trim())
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
