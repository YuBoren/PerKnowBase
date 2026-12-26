//! 向量索引重建（W3-B5）：嵌入模型或维度变更后重新嵌入一个知识库的全部块。
//!
//! 背景：W2 用 `HashingEmbedder` 占位、W3 换成真实多语种语义模型（768 维，model_id 变化）；
//! 旧库的 Qdrant 向量与新查询向量不在同一语义空间，必须重建。重建**不重新解析文档**：
//! 直接读元数据库里已解析的 `chunk`，用新嵌入器重算向量，重建 Qdrant collection，
//! 同步重写 Tantivy 同 id 文档（内容不变，仅保证双写一致），最后回写 `kb_meta.vector_model`。

use std::path::PathBuf;

use perknow_contracts::{
    AppError, AppResult, ChunkType, Distance, DocumentChunk, ErrorCode, FileNode, ImageRef,
    IndexItem, SourceLocation, VectorCfg,
};
use perknow_index::{collection_name, IndexService, IndexStore};
use perknow_pipeline::Embedder;
use perknow_storage::MetadataRepo;

/// 每页文件数（契约分页上限 200）。
const PAGE_LIMIT: u32 = 200;

/// 重建一个知识库的向量索引；返回重新嵌入的块数。
///
/// 前置条件：Qdrant 向量通道已启用；未启用直接 `INDEX_UNAVAILABLE`（不静默跳过）。
/// 副作用：重建 Qdrant collection、重写同 id 的 Tantivy 文档、`kb_meta.vector_model/vector_dim`
/// 更新为新嵌入器、`index_version` +1。
pub async fn rebuild_vectors<R: MetadataRepo>(
    repo: &R,
    index: &IndexStore,
    embedder: &dyn Embedder,
    kb_id: &str,
) -> AppResult<u32> {
    let meta = repo
        .kb_meta_get(kb_id)?
        .ok_or_else(|| AppError::new(ErrorCode::KbNotFound, "knowledge base is not registered"))?;
    if !index.has_vector_channel() {
        return Err(AppError::new(
            ErrorCode::IndexUnavailable,
            "vector channel is not enabled; cannot rebuild vectors",
        ));
    }
    let cfg = VectorCfg {
        collection: collection_name(kb_id),
        dim: embedder.dim(),
        distance: Distance::Cosine,
        on_disk: true,
    };
    index.recreate_collection(kb_id, &cfg).await?;

    let mut total_chunks = 0u32;
    let mut rebuilt_files = 0u32;
    let files = collect_files(repo, kb_id)?;
    for file in files {
        let chunk_ids = repo.chunk_ids_by_file(kb_id, &file.file_id)?;
        if chunk_ids.is_empty() {
            continue;
        }
        let mut chunks = Vec::with_capacity(chunk_ids.len());
        for chunk_id in chunk_ids {
            if let Some(chunk) = repo.chunk_get(kb_id, &chunk_id)? {
                chunks.push(chunk);
            }
        }
        if chunks.is_empty() {
            continue;
        }
        // 文本块走文本语义模型，图片块走图片塔（W4-B2）；缺视觉塔且库里有图片块 → 明确失败。
        let mut vectors: Vec<Vec<f32>> = vec![Vec::new(); chunks.len()];
        let mut model_ids: Vec<String> = vec![embedder.model_id().to_owned(); chunks.len()];
        let text_chunks: Vec<DocumentChunk> = chunks
            .iter()
            .filter(|chunk| chunk.chunk_type != ChunkType::Image)
            .cloned()
            .collect();
        if !text_chunks.is_empty() {
            let embedded = embedder.embed_chunks(&text_chunks).await?;
            if embedded.len() != text_chunks.len() {
                return Err(AppError::new(
                    ErrorCode::EmbedFailed,
                    "embedder returned a mismatched vector count while rebuilding",
                ));
            }
            let mut embedded = embedded.into_iter();
            for (position, chunk) in chunks.iter().enumerate() {
                if chunk.chunk_type == ChunkType::Image {
                    continue;
                }
                if let Some(item) = embedded.next() {
                    vectors[position] = item.vector;
                }
            }
        }
        let image_chunks: Vec<(usize, &DocumentChunk)> = chunks
            .iter()
            .enumerate()
            .filter(|(_, chunk)| chunk.chunk_type == ChunkType::Image)
            .collect();
        if !image_chunks.is_empty() {
            let mut images = Vec::with_capacity(image_chunks.len());
            for (_, chunk) in &image_chunks {
                let image_file = match &chunk.source_location {
                    SourceLocation::Image { file } => file.clone(),
                    _ => file.rel_path.clone(),
                };
                let abs_path = resolve_image_path(&meta.root_dir, &file, &image_file);
                images.push(ImageRef {
                    kb_id: kb_id.to_owned(),
                    file_id: chunk.file_id.clone(),
                    chunk_id: chunk.chunk_id.clone(),
                    rel_path: image_file,
                    abs_path: abs_path.to_string_lossy().to_string(),
                    content_hash: chunk.content_hash.clone(),
                });
            }
            let embedded = embedder.embed_image_chunks(&images).await?;
            if embedded.len() != images.len() {
                return Err(AppError::new(
                    ErrorCode::EmbedFailed,
                    "image embedder returned a mismatched vector count while rebuilding",
                ));
            }
            let image_model = embedder.image_model_id().to_owned();
            for ((position, _), item) in image_chunks.iter().zip(embedded) {
                vectors[*position] = item.vector;
                model_ids[*position] = image_model.clone();
            }
        }
        let items: Vec<IndexItem> = chunks
            .iter()
            .enumerate()
            .map(|(position, chunk)| IndexItem {
                chunk_id: chunk.chunk_id.clone(),
                kb_id: kb_id.to_owned(),
                file_id: chunk.file_id.clone(),
                rel_path: file.rel_path.clone(),
                file_type: file.kind,
                chunk_type: chunk.chunk_type,
                content: chunk.content.clone(),
                content_hash: chunk.content_hash.clone(),
                model_id: model_ids[position].clone(),
                seq: chunk.seq,
                source_location: chunk.source_location.clone(),
                vector: vectors[position].clone(),
            })
            .collect();
        index.upsert(kb_id, &items).await?;
        total_chunks += items.len() as u32;
        rebuilt_files += 1;
    }

    repo.kb_meta_set_vector(kb_id, embedder.model_id(), embedder.dim())?;
    let version = repo.kb_meta_incr_index_version(kb_id)?;
    eprintln!(
        "[rebuild] kb={kb_id} model={} (was {}) files={rebuilt_files} chunks={total_chunks} index_version={version}",
        embedder.model_id(),
        meta.vector_model
    );
    Ok(total_chunks)
}

/// 解析图片块的实际文件路径（W5-B1）。
///
/// - 独立图片：`files/<rel_path>`；
/// - 文档抽取图（`assets/...`）：解析缓存 `<kb_root>/cache/<file_id>/<parser-version-hash>/<content_hash>/assets/...`
///   （重建不重解析，按缓存目录布局探测；优先与 `file.content_hash` 匹配的目录）。
///
/// 都找不到时回退 `files/<image_file>`，由嵌入器明确报 `EMBED_FAILED`（不静默跳过）。
fn resolve_image_path(kb_root: &str, file: &FileNode, image_file: &str) -> PathBuf {
    let kb_root = PathBuf::from(kb_root);
    let files_root = kb_root.join("files");
    if image_file == file.rel_path {
        return files_root.join(&file.rel_path);
    }
    let direct = files_root.join(image_file);
    if direct.is_file() {
        return direct;
    }
    let file_cache = kb_root.join("cache").join(&file.file_id);
    if let Ok(levels) = std::fs::read_dir(&file_cache) {
        let mut candidates: Vec<PathBuf> = Vec::new();
        for level in levels.flatten() {
            let level_path = level.path();
            if !level_path.is_dir() {
                continue;
            }
            if let Ok(hashes) = std::fs::read_dir(&level_path) {
                for hash_dir in hashes.flatten() {
                    let hash_path = hash_dir.path();
                    if hash_path.is_dir() {
                        candidates.push(hash_path.join(image_file));
                    }
                }
            }
        }
        if let Some(hash) = file.content_hash.as_deref() {
            if let Some(found) = candidates.iter().find(|path| {
                path.is_file()
                    && path
                        .components()
                        .any(|component| component.as_os_str() == hash)
            }) {
                return found.clone();
            }
        }
        if let Some(found) = candidates.iter().find(|path| path.is_file()) {
            return found.clone();
        }
    }
    direct
}

/// 深度优先收集全部文件节点（跳过目录节点）。
fn collect_files<R: MetadataRepo>(repo: &R, kb_id: &str) -> AppResult<Vec<FileNode>> {
    let mut pending = vec![String::new()];
    let mut files = Vec::new();
    while let Some(dir) = pending.pop() {
        let mut offset = 0u32;
        loop {
            let page = repo.file_children(kb_id, &dir, offset, PAGE_LIMIT)?;
            let count = page.len();
            for node in page {
                if node.is_dir {
                    pending.push(node.rel_path.clone());
                } else {
                    files.push(node);
                }
            }
            if (count as u32) < PAGE_LIMIT {
                break;
            }
            offset += PAGE_LIMIT;
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::resolve_image_path;
    use perknow_contracts::{FileKind, FileNode, IndexStatus, ParseStatus};

    fn node(rel: &str, content_hash: Option<&str>) -> FileNode {
        FileNode {
            file_id: "f-1".to_owned(),
            kb_id: "kb-1".to_owned(),
            parent_id: None,
            rel_path: rel.to_owned(),
            name: rel.rsplit('/').next().unwrap_or(rel).to_owned(),
            kind: FileKind::Docx,
            is_dir: false,
            ext: Some("docx".to_owned()),
            size: 10,
            mtime: "2026-01-01T00:00:00.000Z".to_owned(),
            content_hash: content_hash.map(str::to_owned),
            parse_status: ParseStatus::Parsed,
            index_status: IndexStatus::Indexed,
            error: None,
            metadata: None,
            created_at: "2026-01-01T00:00:00.000Z".to_owned(),
            updated_at: "2026-01-01T00:00:00.000Z".to_owned(),
        }
    }

    #[test]
    fn resolve_image_path_handles_standalone_extracted_and_missing() {
        let root = std::env::temp_dir().join(format!("pke-rebuild-img-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // 独立图片：files/<rel_path>
        let png = root.join("files").join("pics").join("diagram.png");
        std::fs::create_dir_all(png.parent().expect("parent")).expect("mkdir");
        std::fs::write(&png, b"png").expect("write");
        let standalone = node("pics/diagram.png", Some("h1"));
        assert_eq!(
            resolve_image_path(
                root.to_str().expect("root"),
                &standalone,
                "pics/diagram.png"
            ),
            png
        );

        // 抽取图：files 下不存在 → 解析缓存 <root>/cache/<file_id>/<parser-v>/<content_hash>/assets/...
        let doc = node("notes/report.docx", Some("hash-doc"));
        let cached = root
            .join("cache")
            .join("f-1")
            .join("native-2-abc")
            .join("hash-doc")
            .join("assets")
            .join("docx-0.png");
        std::fs::create_dir_all(cached.parent().expect("parent")).expect("mkdir");
        std::fs::write(&cached, b"png").expect("write");
        assert_eq!(
            resolve_image_path(root.to_str().expect("root"), &doc, "assets/docx-0.png"),
            cached
        );

        // 找不到时回退 files/<image_file>（由嵌入器明确报错，不静默跳过）。
        let fallback = resolve_image_path(root.to_str().expect("root"), &doc, "assets/missing.png");
        assert_eq!(
            fallback,
            root.join("files").join("assets").join("missing.png")
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
