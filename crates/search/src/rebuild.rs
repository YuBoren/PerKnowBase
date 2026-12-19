//! 向量索引重建（W3-B5）：嵌入模型或维度变更后重新嵌入一个知识库的全部块。
//!
//! 背景：W2 用 `HashingEmbedder` 占位、W3 换成真实多语种语义模型（768 维，model_id 变化）；
//! 旧库的 Qdrant 向量与新查询向量不在同一语义空间，必须重建。重建**不重新解析文档**：
//! 直接读元数据库里已解析的 `chunk`，用新嵌入器重算向量，重建 Qdrant collection，
//! 同步重写 Tantivy 同 id 文档（内容不变，仅保证双写一致），最后回写 `kb_meta.vector_model`。

use perknow_contracts::{AppError, AppResult, Distance, ErrorCode, FileNode, IndexItem, VectorCfg};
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
        let embedded = embedder.embed_chunks(&chunks).await?;
        if embedded.len() != chunks.len() {
            return Err(AppError::new(
                ErrorCode::EmbedFailed,
                "embedder returned a mismatched vector count while rebuilding",
            ));
        }
        let items: Vec<IndexItem> = chunks
            .iter()
            .zip(embedded)
            .map(|(chunk, embedded)| IndexItem {
                chunk_id: chunk.chunk_id.clone(),
                kb_id: kb_id.to_owned(),
                file_id: chunk.file_id.clone(),
                rel_path: file.rel_path.clone(),
                file_type: file.kind,
                chunk_type: chunk.chunk_type,
                content: chunk.content.clone(),
                content_hash: chunk.content_hash.clone(),
                model_id: embedder.model_id().to_owned(),
                seq: chunk.seq,
                source_location: chunk.source_location.clone(),
                vector: embedded.vector,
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
