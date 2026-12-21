//! W1 建库后的解析/分块/索引编排（`interface-contracts.md` §7.1 的前半段）。
//!
//! 范围：把 `<root>/files/` 下的文件写成 `file_node`，调用 C 的 `DocumentParser`/`Chunker`
//! 产出块，再交 B 的 `IndexService` 建索引。W2 起：有 `Embedder` 时先算向量再写
//! `IndexItem.vector`（Qdrant 通道），没有时 `vector=[]` 只建 BM25（明确降级）。
//! 缓存复用、并发上限与取消点随 W2 的同步任务补齐。
//!
//! 失败口径：单个文件失败不中止整库；写 `file_node.error` 并计入 `failed`，其余文件继续。

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use perknow_contracts::{
    AppError, AppResult, ChunkOptions, ChunkStrategy, ChunkType, Distance, DocumentChunk,
    FileError, FileKind, FileNode, FileRef, ImageRef, IndexItem, IndexStatus, MineruMode,
    ParseOptions, ParseStatus, SourceLocation, VectorCfg,
};
use perknow_core::{
    io_error, new_file_id, now_ms, now_rfc3339_ms, sha256_file, to_rfc3339_ms, CancelToken,
};
use perknow_index::IndexService;
use perknow_pipeline::{extension_of, kind_from_extension, Chunker, DocumentParser, Embedder};
use perknow_storage::{MetadataRepo, SqliteKbRepo};

/// 一次建库入库的统计。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IngestSummary {
    /// 已写入索引的文件数。
    pub indexed: u32,
    /// 解析/分块/索引失败的文件数。
    pub failed: u32,
    /// 类型不支持、跳过的文件数。
    pub skipped: u32,
}

/// 入库：写 `file_node` → 解析 → 分块 → BM25 索引。
///
/// `root` 是最终库目录（含 `files/` 与 `kb.sqlite3`）；调用方保证建库已完成注册。
#[allow(clippy::too_many_arguments)]
pub async fn ingest_files(
    kb_id: &str,
    root: &Path,
    parser: &dyn DocumentParser,
    chunker: &dyn Chunker,
    index: &dyn IndexService,
    embedder: Option<&dyn Embedder>,
    cancel: &CancelToken,
    progress: &dyn Fn(u32, u32),
) -> AppResult<IngestSummary> {
    let files_root = root.join("files");
    let mut files = Vec::new();
    collect_files(&files_root, &files_root, &mut files)?;
    let rel_paths: Vec<String> = files.into_iter().map(|(rel_path, _)| rel_path).collect();
    ingest_paths(
        kb_id, root, &rel_paths, parser, chunker, index, embedder, cancel, progress,
    )
    .await
}

/// 只入库指定相对路径（融合/覆盖单个文件时用；调用方保证文件已在 `<root>/files/` 下）。
///
/// 与 `ingest_files` 同一套口径；同一 `rel_path` 再次入库会替换旧节点、旧块与旧索引项。
#[allow(clippy::too_many_arguments)]
pub async fn ingest_paths(
    kb_id: &str,
    root: &Path,
    rel_paths: &[String],
    parser: &dyn DocumentParser,
    chunker: &dyn Chunker,
    index: &dyn IndexService,
    embedder: Option<&dyn Embedder>,
    cancel: &CancelToken,
    progress: &dyn Fn(u32, u32),
) -> AppResult<IngestSummary> {
    let repo = SqliteKbRepo::open(kb_id, &root.join("kb.sqlite3"))?;
    let settings = repo.settings_get()?;
    let files_root = root.join("files");

    // 先确保 Tantivy（与 Qdrant）的 collection 就绪：幂等；Qdrant 未配置时只建 Tantivy。
    let cfg = VectorCfg {
        collection: perknow_index::collection_name(kb_id),
        dim: settings.embedding.dim,
        distance: Distance::Cosine,
        on_disk: true,
    };
    index.ensure_collection(kb_id, &cfg).await?;

    let mut summary = IngestSummary::default();
    let total = rel_paths.len() as u32;
    for (position, rel_path) in rel_paths.iter().enumerate() {
        cancel.check()?;
        let abs_path = files_root.join(rel_path);
        if !abs_path.is_file() {
            summary.failed += 1;
            progress((position + 1).min(u32::MAX as usize) as u32, total);
            continue;
        }
        match ingest_one(
            kb_id,
            &repo,
            parser,
            chunker,
            index,
            embedder,
            &settings,
            &files_root,
            rel_path,
            &abs_path,
        )
        .await
        {
            Ok(FileOutcome::Indexed) => summary.indexed += 1,
            Ok(FileOutcome::Skipped) => summary.skipped += 1,
            Ok(FileOutcome::Failed) => summary.failed += 1,
            Err(error) => {
                // 单文件的基础状态写入失败（如 SQLite 错）仍不中止整库，计失败并继续。
                summary.failed += 1;
                let _ = error;
            }
        }
        progress((position + 1).min(u32::MAX as usize) as u32, total);
    }

    if summary.indexed > 0 {
        repo.kb_meta_incr_index_version(kb_id)?;
    }
    Ok(summary)
}

/// 单文件结果。
enum FileOutcome {
    Indexed,
    Skipped,
    Failed,
}

#[allow(clippy::too_many_arguments)]
async fn ingest_one(
    kb_id: &str,
    repo: &SqliteKbRepo,
    parser: &dyn DocumentParser,
    chunker: &dyn Chunker,
    index: &dyn IndexService,
    embedder: Option<&dyn Embedder>,
    settings: &perknow_contracts::KbSettings,
    files_root: &Path,
    rel_path: &str,
    abs_path: &Path,
) -> AppResult<FileOutcome> {
    let metadata =
        std::fs::metadata(abs_path).map_err(|error| io_error("read file metadata", &error))?;
    let ext = extension_of(rel_path);
    let kind = ext
        .as_deref()
        .and_then(kind_from_extension)
        .unwrap_or(FileKind::Other);
    let content_hash = sha256_file(abs_path).map_err(|error| io_error("hash file", &error))?;
    // 同一 rel_path 再次入库（融合覆盖 / 重建）：先删旧块与旧索引项，避免 file_id 变化留下孤儿。
    if let Some(existing) = repo.file_get(kb_id, rel_path)? {
        if !existing.is_dir {
            let old_ids = repo
                .chunk_ids_by_file(kb_id, &existing.file_id)
                .unwrap_or_default();
            if !old_ids.is_empty() {
                let _ = index.delete(kb_id, &old_ids).await;
            }
            repo.file_delete(kb_id, &[rel_path.to_owned()])?;
        }
    }
    let file_id = new_file_id();
    let now = now_rfc3339_ms();
    let parent_id = perknow_fs::tree::ensure_dir_node(
        repo,
        kb_id,
        files_root,
        perknow_fs::tree::parent_of(rel_path),
    )?;
    let mut node = FileNode {
        file_id: file_id.clone(),
        kb_id: kb_id.to_owned(),
        parent_id,
        rel_path: rel_path.to_owned(),
        name: rel_path.rsplit('/').next().unwrap_or(rel_path).to_owned(),
        kind,
        is_dir: false,
        ext: ext.clone(),
        size: metadata.len(),
        mtime: mtime_rfc3339(&metadata),
        content_hash: Some(content_hash.clone()),
        parse_status: ParseStatus::Pending,
        index_status: IndexStatus::Pending,
        error: None,
        metadata: None,
        created_at: now.clone(),
        updated_at: now.clone(),
    };
    repo.file_upsert(std::slice::from_ref(&node))?;

    if !parser.supports(kind, ext.as_deref().unwrap_or("")) {
        node.parse_status = ParseStatus::Unsupported;
        node.index_status = IndexStatus::Pending;
        node.updated_at = now_rfc3339_ms();
        repo.file_upsert(std::slice::from_ref(&node))?;
        return Ok(FileOutcome::Skipped);
    }

    let file = FileRef {
        kb_id: kb_id.to_owned(),
        file_id: file_id.clone(),
        rel_path: rel_path.to_owned(),
        abs_path: abs_path.to_string_lossy().to_string(),
        kind,
        size: metadata.len(),
        content_hash: Some(content_hash),
    };
    let document = match parser
        .parse(file, parse_options(settings), CancelToken::new())
        .await
    {
        Ok(document) => document,
        Err(error) => {
            mark_failed(repo, &mut node, error)?;
            return Ok(FileOutcome::Failed);
        }
    };

    let chunks = match chunker.chunk(kb_id, &document, &chunk_options(settings)) {
        Ok(chunks) => chunks,
        Err(error) => {
            mark_failed(repo, &mut node, error)?;
            return Ok(FileOutcome::Failed);
        }
    };
    if let Err(error) = repo.chunk_replace_file(kb_id, &file_id, &chunks) {
        mark_failed(repo, &mut node, error)?;
        return Ok(FileOutcome::Failed);
    }

    // 嵌入：有 Embedder 就批量算向量；文本块走文本语义模型，图片块走图片塔（W4-B2）。
    // 模型不可用/失败 → 本文件失败并写错误（明确暴露，不静默写空向量）。
    let mut vectors: Vec<Vec<f32>> = vec![Vec::new(); chunks.len()];
    let mut item_model_ids: Vec<String> = vec![settings.embedding.model_id.clone(); chunks.len()];
    if let Some(embedder) = embedder {
        let text_chunks: Vec<DocumentChunk> = chunks
            .iter()
            .filter(|chunk| chunk.chunk_type != ChunkType::Image)
            .cloned()
            .collect();
        if !text_chunks.is_empty() {
            match embedder.embed_chunks(&text_chunks).await {
                Ok(embedded) if embedded.len() == text_chunks.len() => {
                    let mut embedded = embedded.into_iter();
                    for (position, chunk) in chunks.iter().enumerate() {
                        if chunk.chunk_type == ChunkType::Image {
                            continue;
                        }
                        if let Some(item) = embedded.next() {
                            vectors[position] = item.vector;
                            item_model_ids[position] = embedder.model_id().to_owned();
                        }
                    }
                }
                Ok(_) => {
                    mark_failed(
                        repo,
                        &mut node,
                        perknow_core::internal_error("embedder returned a mismatched vector count"),
                    )?;
                    return Ok(FileOutcome::Failed);
                }
                Err(error) => {
                    mark_failed(repo, &mut node, error)?;
                    return Ok(FileOutcome::Failed);
                }
            }
        }
        let image_chunks: Vec<(usize, &DocumentChunk)> = chunks
            .iter()
            .enumerate()
            .filter(|(_, chunk)| chunk.chunk_type == ChunkType::Image)
            .collect();
        if !image_chunks.is_empty() {
            let cache_root = document.cache_path.as_deref().map(PathBuf::from);
            let mut images = Vec::with_capacity(image_chunks.len());
            for (_, chunk) in &image_chunks {
                let image_file = match &chunk.source_location {
                    SourceLocation::Image { file } => file.clone(),
                    _ => rel_path.to_owned(),
                };
                let abs_path = if image_file == rel_path {
                    files_root.join(rel_path)
                } else if let Some(cache_root) = cache_root.as_ref() {
                    cache_root.join(&image_file)
                } else {
                    files_root.join(&image_file)
                };
                images.push(ImageRef {
                    kb_id: kb_id.to_owned(),
                    file_id: chunk.file_id.clone(),
                    chunk_id: chunk.chunk_id.clone(),
                    rel_path: image_file,
                    abs_path: abs_path.to_string_lossy().to_string(),
                    content_hash: chunk.content_hash.clone(),
                });
            }
            match embedder.embed_image_chunks(&images).await {
                Ok(embedded) if embedded.len() == images.len() => {
                    let image_model_id = embedder.image_model_id().to_owned();
                    for ((position, _), item) in image_chunks.iter().zip(embedded) {
                        vectors[*position] = item.vector;
                        item_model_ids[*position] = image_model_id.clone();
                    }
                }
                Ok(_) => {
                    mark_failed(
                        repo,
                        &mut node,
                        perknow_core::internal_error(
                            "image embedder returned a mismatched vector count",
                        ),
                    )?;
                    return Ok(FileOutcome::Failed);
                }
                Err(error) => {
                    mark_failed(repo, &mut node, error)?;
                    return Ok(FileOutcome::Failed);
                }
            }
        }
    }

    let items: Vec<IndexItem> = chunks
        .iter()
        .enumerate()
        .map(|(position, chunk)| IndexItem {
            chunk_id: chunk.chunk_id.clone(),
            kb_id: kb_id.to_owned(),
            file_id: file_id.clone(),
            rel_path: rel_path.to_owned(),
            file_type: kind,
            chunk_type: chunk.chunk_type,
            content: chunk.content.clone(),
            content_hash: chunk.content_hash.clone(),
            model_id: item_model_ids[position].clone(),
            seq: chunk.seq,
            source_location: chunk.source_location.clone(),
            vector: vectors.get(position).cloned().unwrap_or_default(),
        })
        .collect();
    if let Err(error) = index.upsert(kb_id, &items).await {
        // 索引写入失败：解析是成功的，标 `index_status=stale`（契约 §3.7），不标解析失败。
        mark_index_failed(repo, &mut node, error)?;
        return Ok(FileOutcome::Failed);
    }

    node.parse_status = ParseStatus::Parsed;
    node.index_status = IndexStatus::Indexed;
    node.error = None;
    node.updated_at = now_rfc3339_ms();
    repo.file_upsert(std::slice::from_ref(&node))?;
    Ok(FileOutcome::Indexed)
}

fn mark_failed(repo: &SqliteKbRepo, node: &mut FileNode, error: AppError) -> AppResult<()> {
    node.parse_status = ParseStatus::Failed;
    node.index_status = IndexStatus::Failed;
    node.error = Some(FileError {
        code: error.code.as_str().to_owned(),
        message: error.message.clone(),
    });
    node.updated_at = now_rfc3339_ms();
    repo.file_upsert(std::slice::from_ref(node))?;
    Ok(())
}

/// 索引失败（解析已成功）：按契约标 `index_status=stale`，等待重试/重建。
fn mark_index_failed(repo: &SqliteKbRepo, node: &mut FileNode, error: AppError) -> AppResult<()> {
    node.parse_status = ParseStatus::Parsed;
    node.index_status = IndexStatus::Stale;
    node.error = Some(FileError {
        code: error.code.as_str().to_owned(),
        message: error.message.clone(),
    });
    node.updated_at = now_rfc3339_ms();
    repo.file_upsert(std::slice::from_ref(node))?;
    Ok(())
}

fn parse_options(settings: &perknow_contracts::KbSettings) -> ParseOptions {
    ParseOptions {
        mineru_mode: match settings.parse.mineru_mode {
            MineruMode::Flash => "flash",
            MineruMode::Basic => "basic",
            MineruMode::Standard => "standard",
            MineruMode::Advanced => "advanced",
        }
        .to_owned(),
        cache_enabled: settings.parse.cache_enabled,
        ocr: false,
        page_range: None,
    }
}

fn chunk_options(settings: &perknow_contracts::KbSettings) -> ChunkOptions {
    ChunkOptions {
        strategy: match settings.chunk.strategy {
            ChunkStrategy::Recursive => "recursive",
            ChunkStrategy::Semantic => "semantic",
            ChunkStrategy::ParentChild => "parent_child",
            ChunkStrategy::Ast => "ast",
        }
        .to_owned(),
        max_chars: settings.chunk.max_chars,
        overlap_chars: settings.chunk.overlap_chars,
        code_aware: settings.chunk.code_aware,
    }
}

fn mtime_rfc3339(metadata: &std::fs::Metadata) -> String {
    let millis = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_else(now_ms);
    to_rfc3339_ms(millis)
}

fn collect_files(root: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) -> AppResult<()> {
    let entries =
        std::fs::read_dir(root).map_err(|error| io_error("read files directory", &error))?;
    for entry in entries {
        let entry = entry.map_err(|error| io_error("read files entry", &error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| io_error("inspect files entry", &error))?;
        let path = entry.path();
        if file_type.is_dir() {
            collect_files(&path, base, out)?;
        } else if file_type.is_file() {
            let relative = path
                .strip_prefix(base)
                .map_err(|_| perknow_core::internal_error("files path escaped root"))?;
            let rel_path = relative.to_string_lossy().replace('\\', "/");
            out.push((rel_path, path));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use perknow_contracts::{
        Block, BlockType, KbMetaRow, KbStatus, ParsedDocument, ParserHealth, ParserInfo,
        SourceLocation, CONTRACT_VERSION,
    };
    use perknow_index::{Bm25Searcher, IndexStore};
    use perknow_pipeline::RecursiveChunker;
    use perknow_settings::{default_app_settings, default_kb_settings, APP_VERSION};

    struct FakeParser;

    #[async_trait]
    impl DocumentParser for FakeParser {
        async fn parse(
            &self,
            file: FileRef,
            _opts: ParseOptions,
            _cancel: CancelToken,
        ) -> AppResult<ParsedDocument> {
            Ok(ParsedDocument {
                file_id: file.file_id,
                rel_path: file.rel_path,
                kind: file.kind,
                parser: ParserInfo {
                    name: "fake".to_owned(),
                    version: "1".to_owned(),
                    mode: "raw".to_owned(),
                },
                blocks: vec![Block {
                    block_id: "b0".to_owned(),
                    order: 0,
                    block_type: BlockType::Text,
                    text: Some("hello world".to_owned()),
                    source_location: SourceLocation::Text {
                        line_start: 1,
                        line_end: 1,
                        col_start: 0,
                        col_end: 0,
                    },
                    level: None,
                    table: None,
                    image: None,
                    metadata: None,
                }],
                warnings: Vec::new(),
                page_count: None,
                cache_path: None,
                parsed_at: perknow_core::now_rfc3339_ms(),
                elapsed_ms: 0,
            })
        }

        fn supports(&self, kind: FileKind, _ext: &str) -> bool {
            kind == FileKind::Markdown
        }

        async fn health(&self) -> AppResult<ParserHealth> {
            Err(AppError::new(
                perknow_contracts::ErrorCode::ParserUnavailable,
                "fake parser is not a process",
            ))
        }
    }

    fn temp_root() -> PathBuf {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("ingest-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("files")).expect("create test root");
        root
    }

    #[tokio::test]
    async fn files_are_parsed_chunked_and_indexed() {
        let root = temp_root();
        let kb_id = "kb-test";
        let settings = default_kb_settings(&default_app_settings(&root));
        let repo = SqliteKbRepo::open(kb_id, &root.join("kb.sqlite3")).expect("open repo");
        repo.meta_put(&KbMetaRow {
            kb_id: kb_id.to_owned(),
            name: "test".to_owned(),
            root_dir: root.to_string_lossy().to_string(),
            status: KbStatus::Ready,
            created_at: now_ms(),
            updated_at: now_ms(),
            schema_version: 1,
            contract_version: CONTRACT_VERSION.to_owned(),
            app_version: APP_VERSION.to_owned(),
            index_version: 0,
            vector_model: settings.embedding.model_id.clone(),
            vector_dim: settings.embedding.dim,
            settings_snapshot: settings.clone(),
            stats_files: 0,
            stats_chunks: 0,
            stats_vectors: 0,
            stats_failed: 0,
        })
        .expect("put meta");
        repo.settings_put(&settings).expect("put settings");
        std::fs::write(root.join("files/note.md"), "# hello\n\nworld\n").expect("write file");
        std::fs::create_dir_all(root.join("files/sub")).expect("create dir");
        std::fs::write(root.join("files/sub/child.md"), "# child\n\nhello nested\n")
            .expect("write nested file");

        let index = IndexStore::bm25_only(root.join("tantivy"));
        let parser = FakeParser;
        let chunker = RecursiveChunker;
        let summary = ingest_files(
            kb_id,
            &root,
            &parser,
            &chunker,
            &index,
            None,
            &CancelToken::new(),
            &|_, _| {},
        )
        .await
        .expect("ingest");
        assert_eq!(summary.indexed, 2);
        assert_eq!(summary.failed, 0);
        let dir = repo
            .file_get(kb_id, "sub")
            .expect("read dir node")
            .expect("dir node exists");
        assert!(dir.is_dir);
        assert_eq!(dir.parent_id, None);
        let child = repo
            .file_get(kb_id, "sub/child.md")
            .expect("read child node")
            .expect("child node exists");
        assert!(!child.is_dir);
        assert_eq!(child.parent_id.as_deref(), Some(dir.file_id.as_str()));
        let node = repo
            .file_get(kb_id, "note.md")
            .expect("read file node")
            .expect("file node exists");
        assert_eq!(node.parse_status, ParseStatus::Parsed);
        assert_eq!(node.index_status, IndexStatus::Indexed);
        assert_eq!(
            repo.chunk_ids_by_file(kb_id, &node.file_id).unwrap().len(),
            1
        );
        let hits = index.search_bm25_hits(kb_id, "hello", 10).expect("search");
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().any(|hit| hit.rel_path == "note.md"));

        drop(repo);
        let _ = std::fs::remove_dir_all(&root);
    }
}
