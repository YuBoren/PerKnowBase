//! Qdrant 向量通道（W2-B1）：基于 HTTP REST 的最小客户端 + 索引语义。
//!
//! 决策：不引 `qdrant-client`（tonic/protobuf 依赖树对桌面端太重，BAN-20 也要求先 DEC）；
//! 复用 W1 探针的原生 `TcpStream` 方案，只实现本阶段需要的 5 个端点。
//!
//! 契约依据：`data-model.md` §3.1（collection 命名、命名向量 `content`、payload 11 字段、
//! 批大小 64、`wait=true`）、`interface-contracts.md` §3.7。

use std::fs::File;
use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

use perknow_contracts::{
    AppError, AppResult, ChunkType, ErrorCode, FileKind, IndexItem, PathUpdate, ScoredChunk,
    SearchFilters, SourceLocation, VectorCfg, VectorQuery,
};
use serde_json::{json, Value};

use crate::model::VectorHit;

/// 单次请求超时（本地回环，足够）。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// 写入批大小（契约 §3.1）。
const UPSERT_BATCH: usize = 64;
/// 文本向量命名（distiluse，`KbSettings.embedding.dim` = 768）。
pub const CONTENT_VECTOR_NAME: &str = "content";
/// 图片向量命名（多语种 CLIP，512 维；与文本向量同一 collection，W4-B2 / DEC-20261221-52）。
pub const IMAGE_VECTOR_NAME: &str = "image";
/// 图片向量维度（CLIP ViT-B/32 输出）。
pub const IMAGE_VECTOR_DIM: u32 = 512;
/// 快照上传/下载可能传输数百 MB 字节，放宽读写超时（本地回环仍应远小于此值）。
const SNAPSHOT_IO_TIMEOUT: Duration = Duration::from_secs(300);
/// 小库 collection 的段数目标（W5-B 性能修复）：Qdrant 默认 `0` 会按 CPU 核数自动选段，
/// 每个段都会为 `on_disk` 向量与 payload 预分配 32MiB 稀疏页文件；tar 快照不保留稀疏性，
/// 小库也会产出数百 MiB 零页。固定 1 段可把快照从约 856MiB 降到约 107MiB（默认 2 命名向量）。
pub(crate) const COMPACT_DEFAULT_SEGMENT_NUMBER: u64 = 1;
/// 新建 collection 的 WAL 段大小（Qdrant 默认 32MiB × 2 个打开段 = 64MiB）；4MiB 不影响持久性。
const COMPACT_WAL_CAPACITY_MB: u64 = 4;
/// 导出前等待旧 collection 合并到目标段数的上限（超时不阻断导出，只是快照可能偏大）。
const COMPACT_WAIT: Duration = Duration::from_secs(15);

/// `kb_id` → Qdrant collection 名：`kb_<去掉连字符>`（契约 §3.1）。
pub fn collection_name(kb_id: &str) -> String {
    format!("kb_{}", kb_id.replace('-', ""))
}

/// 极简 HTTP JSON 客户端：只连回环、只做同步请求（索引调用本身在同步路径上）。
pub(crate) fn request(
    port: u16,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> AppResult<(u16, String)> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, REQUEST_TIMEOUT)
        .map_err(|error| perknow_core::io_error("cannot connect to qdrant", &error))?;
    stream
        .set_read_timeout(Some(REQUEST_TIMEOUT))
        .map_err(|error| perknow_core::io_error("cannot configure qdrant socket", &error))?;
    stream
        .set_write_timeout(Some(REQUEST_TIMEOUT))
        .map_err(|error| perknow_core::io_error("cannot configure qdrant socket", &error))?;

    let payload = match body {
        Some(value) => serde_json::to_vec(value)
            .map_err(|_| perknow_core::internal_error("cannot encode qdrant request body"))?,
        None => Vec::new(),
    };
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nAccept: application/json\r\n"
    );
    if !payload.is_empty() {
        head.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        ));
    }
    head.push_str("\r\n");
    stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(&payload))
        .and_then(|_| stream.flush())
        .map_err(|error| perknow_core::io_error("cannot send qdrant request", &error))?;

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|error| perknow_core::io_error("cannot read qdrant response", &error))?;
    parse_response(&raw)
}

fn parse_response(raw: &[u8]) -> AppResult<(u16, String)> {
    let text = String::from_utf8_lossy(raw);
    let Some((head, rest)) = text.split_once("\r\n\r\n") else {
        return Err(perknow_core::internal_error(
            "malformed qdrant response: missing header terminator",
        ));
    };
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| perknow_core::internal_error("malformed qdrant response: bad status"))?;

    let chunked = head.lines().any(|line| {
        line.to_ascii_lowercase().starts_with("transfer-encoding:")
            && line.to_ascii_lowercase().contains("chunked")
    });
    if chunked {
        return Ok((status, decode_chunked(rest)));
    }
    Ok((status, rest.to_owned()))
}

/// 解码 `Transfer-Encoding: chunked`（极简版；Qdrant/actix 在部分响应上会用它）。
fn decode_chunked(mut rest: &str) -> String {
    let mut out = String::new();
    while let Some((size_line, tail)) = rest.split_once("\r\n") {
        let Ok(size) = usize::from_str_radix(size_line.trim().split(';').next().unwrap_or(""), 16)
        else {
            break;
        };
        if size == 0 {
            break;
        }
        if tail.len() < size {
            out.push_str(tail);
            break;
        }
        out.push_str(&tail[..size]);
        rest = tail[size..].strip_prefix("\r\n").unwrap_or(&tail[size..]);
    }
    out
}

fn json_body(body: &str) -> Value {
    serde_json::from_str(body).unwrap_or(Value::Null)
}

fn error_text(status: u16, body: &str) -> String {
    let detail = json_body(body)
        .pointer("/status/error")
        .and_then(|value| value.as_str())
        .unwrap_or("qdrant request failed")
        .chars()
        .take(160)
        .collect::<String>();
    format!("HTTP {status}: {detail}")
}

/// collection 的向量配置（契约 §3.1 + W4-B2：命名向量 `content`(dim) 与 `image`(512)，Cosine）。
fn vectors_spec(dim: u32) -> Value {
    json!({
        CONTENT_VECTOR_NAME: { "size": dim, "distance": "Cosine", "on_disk": true },
        IMAGE_VECTOR_NAME: { "size": IMAGE_VECTOR_DIM, "distance": "Cosine", "on_disk": true }
    })
}

/// collection 是否已收敛到紧凑段配置（`default_segment_number == 1`）。
fn collection_is_compact(value: &Value) -> bool {
    value
        .pointer("/result/config/optimizer_config/default_segment_number")
        .and_then(Value::as_u64)
        == Some(COMPACT_DEFAULT_SEGMENT_NUMBER)
}

/// collection 当前段数（缺失按 0）。
fn collection_segments(value: &Value) -> u64 {
    value
        .pointer("/result/segments_count")
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

/// 把已有 collection 的优化器目标段数改为 1（不需要重建；优化器随后自动合并段）。
fn patch_compact_collection(port: u16, collection: &str) -> AppResult<()> {
    let path = format!("/collections/{collection}");
    let body = json!({
        "optimizers_config": { "default_segment_number": COMPACT_DEFAULT_SEGMENT_NUMBER }
    });
    let (status, response) = request(port, "PATCH", &path, Some(&body))?;
    if status == 404 || (200..300).contains(&status) {
        Ok(())
    } else {
        Err(AppError::new(
            ErrorCode::IndexUnavailable,
            error_text(status, &response),
        ))
    }
}

/// 快照前确保 collection 已收敛到 1 段（旧库先 PATCH 优化器配置，再等合并完成，最多 [`COMPACT_WAIT`]）。
///
/// 超时不报错（导出仍可继续，只是快照体积可能偏大）；collection 不存在同样视为已完成。
pub(crate) fn compact_collection_for_snapshot(port: u16, collection: &str) -> AppResult<()> {
    let path = format!("/collections/{collection}");
    let deadline = Instant::now() + COMPACT_WAIT;
    let mut patched = false;
    loop {
        let (status, body) = request(port, "GET", &path, None)?;
        if status == 404 {
            return Ok(());
        }
        if !(200..300).contains(&status) {
            return Err(AppError::new(
                ErrorCode::IndexUnavailable,
                error_text(status, &body),
            ));
        }
        let value = json_body(&body);
        if !collection_is_compact(&value) {
            if patched {
                return Ok(());
            }
            patch_compact_collection(port, collection)?;
            patched = true;
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        let optimizer_idle = value
            .pointer("/result/optimizer_status")
            .map(|status| status.as_str() == Some("ok"))
            .unwrap_or(true);
        if collection_segments(&value) <= COMPACT_DEFAULT_SEGMENT_NUMBER && optimizer_idle {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// 建 collection（幂等）并校验维度；不一致 → `INDEX_VERSION_MISMATCH`。
pub fn ensure_collection(port: u16, cfg: &VectorCfg) -> AppResult<()> {
    let path = format!("/collections/{}", cfg.collection);
    let (status, body) = request(port, "GET", &path, None)?;
    match status {
        200 => {
            let value = json_body(&body);
            if !collection_is_compact(&value) {
                // 旧版本创建的 collection（默认按核数分段）：就地收敛为 1 段，后台优化器会合并段；
                // 尽力而为，失败不阻断检索（快照前还会再尝试一次）。
                let _ = patch_compact_collection(port, &cfg.collection);
            }
            let vectors = value.pointer("/result/config/params/vectors");
            let content_size = vectors
                .and_then(|vectors| {
                    vectors
                        .get(CONTENT_VECTOR_NAME)
                        .and_then(|v| v.get("size"))
                        .or_else(|| vectors.get("size"))
                })
                .and_then(|size| size.as_u64());
            if content_size != Some(u64::from(cfg.dim)) {
                return Err(AppError::new(
                    ErrorCode::IndexVersionMismatch,
                    "qdrant collection dimension does not match settings; rebuild required",
                ));
            }
            let image_size = vectors
                .and_then(|vectors| vectors.get(IMAGE_VECTOR_NAME))
                .and_then(|v| v.get("size"))
                .and_then(|size| size.as_u64());
            if image_size != Some(u64::from(IMAGE_VECTOR_DIM)) {
                return Err(AppError::new(
                    ErrorCode::IndexVersionMismatch,
                    "qdrant collection is missing the image vector (W4); rebuild required",
                ));
            }
            Ok(())
        }
        404 => {
            let request_body = json!({
                "vectors": vectors_spec(cfg.dim),
                "hnsw_config": { "m": 16, "ef_construct": 100 },
                "optimizers_config": { "default_segment_number": COMPACT_DEFAULT_SEGMENT_NUMBER },
                "wal_config": { "wal_capacity_mb": COMPACT_WAL_CAPACITY_MB },
            });
            let (created, created_body) = request(port, "PUT", &path, Some(&request_body))?;
            if (200..300).contains(&created) {
                Ok(())
            } else {
                Err(AppError::new(
                    ErrorCode::IndexUnavailable,
                    error_text(created, &created_body),
                ))
            }
        }
        other => Err(AppError::new(
            ErrorCode::IndexUnavailable,
            error_text(other, &body),
        )),
    }
}

/// 删除整个 collection（不存在视为成功；用于嵌入模型/维度变更后的索引重建）。
pub fn delete_collection(port: u16, collection: &str) -> AppResult<()> {
    let path = format!("/collections/{collection}");
    let (status, body) = request(port, "DELETE", &path, None)?;
    if status == 404 || (200..300).contains(&status) {
        Ok(())
    } else {
        Err(AppError::new(
            ErrorCode::IndexUnavailable,
            error_text(status, &body),
        ))
    }
}

/// payload 的 11 个字段（`data-model.md` §3.1）。
fn payload_of(item: &IndexItem, created_at: i64) -> AppResult<Value> {
    let file_type = serde_json::to_value(item.file_type)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .ok_or_else(|| perknow_core::internal_error("cannot encode file_type"))?;
    let chunk_type = serde_json::to_value(item.chunk_type)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .ok_or_else(|| perknow_core::internal_error("cannot encode chunk_type"))?;
    let source_location = serde_json::to_string(&item.source_location)
        .map_err(|_| perknow_core::internal_error("cannot encode source_location"))?;
    Ok(json!({
        "kb_id": item.kb_id,
        "file_id": item.file_id,
        "chunk_id": item.chunk_id,
        "rel_path": item.rel_path,
        "file_type": file_type,
        "chunk_type": chunk_type,
        "source_location": source_location,
        "content_hash": item.content_hash,
        "model_id": item.model_id,
        "seq": item.seq,
        "created_at": created_at,
    }))
}

/// 批量写入点（批大小 64，`wait=true`）。
pub fn upsert_points(port: u16, collection: &str, items: &[IndexItem]) -> AppResult<()> {
    let created_at = perknow_core::now_ms();
    for batch in items.chunks(UPSERT_BATCH) {
        let mut points = Vec::with_capacity(batch.len());
        for item in batch {
            if item.vector.is_empty() {
                return Err(AppError::new(
                    ErrorCode::IndexUnavailable,
                    "vector is empty; cannot write to the qdrant channel",
                ));
            }
            let vector_name = if item.chunk_type == ChunkType::Image {
                if item.vector.len() != IMAGE_VECTOR_DIM as usize {
                    return Err(AppError::new(
                        ErrorCode::IndexUnavailable,
                        "image vector must be 512-dimensional",
                    ));
                }
                IMAGE_VECTOR_NAME
            } else {
                CONTENT_VECTOR_NAME
            };
            let mut vector = serde_json::Map::new();
            vector.insert(vector_name.to_owned(), json!(item.vector));
            points.push(json!({
                "id": item.chunk_id,
                "vector": Value::Object(vector),
                "payload": payload_of(item, created_at)?,
            }));
        }
        let path = format!("/collections/{collection}/points?wait=true");
        let (status, body) = request(port, "PUT", &path, Some(&json!({ "points": points })))?;
        if !(200..300).contains(&status) {
            return Err(AppError::new(
                ErrorCode::IndexUnavailable,
                error_text(status, &body),
            ));
        }
    }
    Ok(())
}

/// 按 `chunk_id` 删除点；collection 不存在视为 no-op。
pub fn delete_points(port: u16, collection: &str, ids: &[String]) -> AppResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let path = format!("/collections/{collection}/points/delete?wait=true");
    let (status, body) = request(port, "POST", &path, Some(&json!({ "points": ids })))?;
    if status == 404 {
        return Ok(());
    }
    if !(200..300).contains(&status) {
        return Err(AppError::new(
            ErrorCode::IndexUnavailable,
            error_text(status, &body),
        ));
    }
    Ok(())
}

/// 移动：只改 payload 里的 `rel_path`（契约 §3.1「移动时只改此字段」）。
pub fn update_rel_path(port: u16, collection: &str, items: &[PathUpdate]) -> AppResult<()> {
    for item in items {
        let path = format!("/collections/{collection}/points/payload?wait=true");
        let body = json!({
            "payload": { "rel_path": item.rel_path },
            "points": [item.chunk_id],
        });
        let (status, response) = request(port, "POST", &path, Some(&body))?;
        if status == 404 {
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(AppError::new(
                ErrorCode::IndexUnavailable,
                error_text(status, &response),
            ));
        }
    }
    Ok(())
}

/// 向量检索（文本 `content` 命名向量）：返回带 payload 元信息的命中。
///
/// W4-B2：`filters` 中可下推的 `file_types`/`chunk_types` 进 Qdrant Filter；
/// `rel_path_prefix`/`mtime_after` 由 `SearchService` 结合元数据库在融合前补过滤。
pub fn search(port: u16, collection: &str, q: &VectorQuery) -> AppResult<Vec<VectorHit>> {
    search_named(port, collection, q, CONTENT_VECTOR_NAME)
}

/// 向量检索（图片 `image` 命名向量，W4-B2 以文搜图）。
pub fn search_image(port: u16, collection: &str, q: &VectorQuery) -> AppResult<Vec<VectorHit>> {
    search_named(port, collection, q, IMAGE_VECTOR_NAME)
}

fn enum_slug<T: serde::Serialize>(value: &T) -> Option<String> {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
}

/// 把 `SearchFilters` 中可由 payload 直接判定（file_types/chunk_types）的条件下推为 Qdrant Filter。
fn qdrant_filter(filters: Option<&SearchFilters>) -> Option<Value> {
    let filters = filters?;
    let mut must = Vec::new();
    if !filters.file_types.is_empty() {
        let values: Vec<String> = filters.file_types.iter().filter_map(enum_slug).collect();
        if !values.is_empty() {
            must.push(json!({
                "key": "file_type",
                "match": { "any": values }
            }));
        }
    }
    if !filters.chunk_types.is_empty() {
        let values: Vec<String> = filters.chunk_types.iter().filter_map(enum_slug).collect();
        if !values.is_empty() {
            must.push(json!({
                "key": "chunk_type",
                "match": { "any": values }
            }));
        }
    }
    if must.is_empty() {
        None
    } else {
        Some(json!({ "must": must }))
    }
}

fn search_named(
    port: u16,
    collection: &str,
    q: &VectorQuery,
    vector_name: &str,
) -> AppResult<Vec<VectorHit>> {
    let path = format!("/collections/{collection}/points/search");
    let mut body = json!({
        "vector": { "name": vector_name, "vector": q.vector },
        "limit": q.top_k.max(1),
        "with_payload": true,
    });
    if let Some(filter) = qdrant_filter(q.filters.as_ref()) {
        body["filter"] = filter;
    }
    let (status, response) = request(port, "POST", &path, Some(&body))?;
    if status == 404 {
        return Ok(Vec::new());
    }
    if !(200..300).contains(&status) {
        return Err(AppError::new(
            ErrorCode::IndexUnavailable,
            error_text(status, &response),
        ));
    }
    let value = json_body(&response);
    let Some(result) = value.get("result").and_then(|r| r.as_array()) else {
        return Ok(Vec::new());
    };
    let mut hits = Vec::with_capacity(result.len());
    for point in result {
        let Some(hit) = parse_point(point) else {
            continue;
        };
        hits.push(hit);
    }
    Ok(hits)
}

fn parse_point(point: &Value) -> Option<VectorHit> {
    let chunk_id = point.get("id")?.as_str()?.to_owned();
    let score = point.get("score")?.as_f64()? as f32;
    let payload = point.get("payload")?;
    let rel_path = payload.get("rel_path")?.as_str()?.to_owned();
    let file_type: FileKind = serde_json::from_value(payload.get("file_type")?.clone()).ok()?;
    let location_raw = payload.get("source_location")?.as_str()?;
    let source_location: SourceLocation = serde_json::from_str(location_raw).ok()?;
    let kb_id = payload
        .get("kb_id")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();
    let file_id = payload
        .get("file_id")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();
    Some(VectorHit {
        chunk_id,
        kb_id,
        file_id,
        rel_path,
        file_type,
        source_location,
        score,
    })
}

/// `VectorHit` → 契约 `ScoredChunk`。
pub fn to_scored(hits: Vec<VectorHit>) -> Vec<ScoredChunk> {
    hits.into_iter()
        .map(|hit| ScoredChunk {
            chunk_id: hit.chunk_id,
            score: hit.score,
            retriever: perknow_contracts::Retriever::Vector,
        })
        .collect()
}

/// 列出已有 collection 名（健康检查用）。
pub fn list_collections(port: u16) -> AppResult<Vec<String>> {
    let (status, body) = request(port, "GET", "/collections", None)?;
    if !(200..300).contains(&status) {
        return Err(AppError::new(
            ErrorCode::IndexUnavailable,
            error_text(status, &body),
        ));
    }
    let value = json_body(&body);
    let names = value
        .pointer("/result/collections")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|c| c.get("name").and_then(|n| n.as_str()).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    Ok(names)
}

// ---- 快照 / 恢复（W4-B1） ----
//
// Qdrant 1.20 端点（实测）：
// - `POST /collections/{c}/snapshots` → `{result:{name, size, checksum}}`（checksum 是文件 sha256）
// - `GET  /collections/{c}/snapshots/{name}` → 二进制快照（Content-Length）
// - `POST /collections/{c}/snapshots/upload?priority=snapshot` → multipart 字段 `snapshot`
// - `DELETE /collections/{c}/snapshots/{name}` → 清理服务端临时快照
// - `POST /collections/{c}/points/scroll` + `POST /collections/{c}/points/payload` → 恢复后对齐 kb_id

/// Qdrant collection 快照元信息（创建接口返回值）。
#[derive(Debug, Clone)]
pub struct SnapshotInfo {
    /// 服务端快照文件名。
    pub name: String,
    /// 字节数（服务端报告；用于下载后校验）。
    pub size: Option<u64>,
    /// 文件 sha256（服务端报告）。
    pub checksum: Option<String>,
}

/// 响应头解析结果：状态码、头字段与已读到的正文前缀。
struct ResponseHead {
    status: u16,
    headers: Vec<(String, String)>,
    prefix: Vec<u8>,
}

/// 连接并读取响应头。
fn read_head(stream: &mut TcpStream) -> AppResult<ResponseHead> {
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let read = stream
            .read(&mut chunk)
            .map_err(|error| perknow_core::io_error("cannot read qdrant response", &error))?;
        if read == 0 {
            return Err(perknow_core::internal_error(
                "malformed qdrant response: connection closed before headers",
            ));
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buffer[..position]).to_string();
            let mut lines = head.lines();
            let status = lines
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .and_then(|code| code.parse::<u16>().ok())
                .ok_or_else(|| {
                    perknow_core::internal_error("malformed qdrant response: bad status")
                })?;
            let mut headers = Vec::new();
            for line in lines {
                if let Some((name, value)) = line.split_once(':') {
                    headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
                }
            }
            let rest = buffer[position + 4..].to_vec();
            return Ok(ResponseHead {
                status,
                headers,
                prefix: rest,
            });
        }
        if buffer.len() > 64 * 1024 {
            return Err(perknow_core::internal_error(
                "malformed qdrant response: headers too large",
            ));
        }
    }
}

fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn is_chunked(headers: &[(String, String)]) -> bool {
    header_value(headers, "transfer-encoding")
        .map(|value| value.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false)
}

/// 创建 collection 快照；collection 不存在（404）返回 `Ok(None)`。
pub fn create_collection_snapshot(port: u16, collection: &str) -> AppResult<Option<SnapshotInfo>> {
    let path = format!("/collections/{collection}/snapshots?wait=true");
    let (status, body) = request(port, "POST", &path, None)?;
    if status == 404 {
        return Ok(None);
    }
    if !(200..300).contains(&status) {
        return Err(AppError::new(
            ErrorCode::IndexUnavailable,
            error_text(status, &body),
        ));
    }
    let value = json_body(&body);
    let Some(name) = value
        .pointer("/result/name")
        .and_then(|name| name.as_str())
        .map(str::to_owned)
    else {
        return Err(AppError::new(
            ErrorCode::IndexUnavailable,
            "qdrant snapshot response is missing the snapshot name",
        ));
    };
    Ok(Some(SnapshotInfo {
        name,
        size: value.pointer("/result/size").and_then(|size| size.as_u64()),
        checksum: value
            .pointer("/result/checksum")
            .and_then(|checksum| checksum.as_str())
            .map(str::to_owned),
    }))
}

/// 删除服务端临时快照（best-effort：清理失败不影响已下载的快照文件）。
pub fn delete_collection_snapshot(port: u16, collection: &str, snapshot_name: &str) {
    let path = format!("/collections/{collection}/snapshots/{snapshot_name}");
    let _ = request(port, "DELETE", &path, None);
}

/// 下载 collection 快照到本地文件（流式写盘，不把整份快照读进内存）。
pub fn download_collection_snapshot(
    port: u16,
    collection: &str,
    snapshot_name: &str,
    dest: &Path,
) -> AppResult<(u64, String)> {
    let path = format!("/collections/{collection}/snapshots/{snapshot_name}");
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, SNAPSHOT_IO_TIMEOUT)
        .map_err(|error| perknow_core::io_error("cannot connect to qdrant", &error))?;
    stream
        .set_read_timeout(Some(SNAPSHOT_IO_TIMEOUT))
        .map_err(|error| perknow_core::io_error("cannot configure qdrant socket", &error))?;
    stream
        .set_write_timeout(Some(SNAPSHOT_IO_TIMEOUT))
        .map_err(|error| perknow_core::io_error("cannot configure qdrant socket", &error))?;
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nAccept: application/octet-stream\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|error| perknow_core::io_error("cannot send qdrant request", &error))?;

    let ResponseHead {
        status,
        headers,
        prefix,
    } = read_head(&mut stream)?;
    if status != 200 {
        let mut remainder = prefix;
        let _ = stream.read_to_end(&mut remainder);
        let body = String::from_utf8_lossy(&remainder);
        // 快照接口 404 说明 collection 快照已不在；统一按可重试的索引不可用上报。
        return Err(AppError::new(
            ErrorCode::IndexUnavailable,
            format!(
                "download qdrant snapshot failed: {}",
                error_text(status, &body)
            ),
        ));
    }

    let mut file = File::create(dest)
        .map_err(|error| perknow_core::io_error("create snapshot file", &error))?;
    let mut written: u64 = 0;
    let mut hasher = perknow_core::Sha256Context::new();
    let mut reader = BufReader::new(Cursor::new(prefix).chain(stream));
    if is_chunked(&headers) {
        loop {
            let mut size_line = String::new();
            reader
                .read_line(&mut size_line)
                .map_err(|error| perknow_core::io_error("read qdrant snapshot", &error))?;
            let size = usize::from_str_radix(
                size_line
                    .trim()
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .trim(),
                16,
            )
            .map_err(|_| {
                perknow_core::internal_error("malformed chunked qdrant snapshot response")
            })?;
            if size == 0 {
                break;
            }
            let mut remaining = size;
            let mut buffer = [0u8; 64 * 1024];
            while remaining > 0 {
                let want = remaining.min(buffer.len());
                reader
                    .read_exact(&mut buffer[..want])
                    .map_err(|error| perknow_core::io_error("read qdrant snapshot", &error))?;
                file.write_all(&buffer[..want])
                    .map_err(|error| perknow_core::io_error("write snapshot file", &error))?;
                hasher.update(&buffer[..want]);
                written += want as u64;
                remaining -= want;
            }
            let mut crlf = [0u8; 2];
            reader
                .read_exact(&mut crlf)
                .map_err(|error| perknow_core::io_error("read qdrant snapshot", &error))?;
        }
    } else {
        let expected = header_value(&headers, "content-length")
            .and_then(|value| value.parse::<u64>().ok())
            .ok_or_else(|| {
                perknow_core::internal_error(
                    "qdrant snapshot download has neither chunked encoding nor content-length",
                )
            })?;
        let mut remaining = expected;
        let mut buffer = [0u8; 64 * 1024];
        while remaining > 0 {
            let want = remaining.min(buffer.len() as u64) as usize;
            reader
                .read_exact(&mut buffer[..want])
                .map_err(|error| perknow_core::io_error("read qdrant snapshot", &error))?;
            file.write_all(&buffer[..want])
                .map_err(|error| perknow_core::io_error("write snapshot file", &error))?;
            hasher.update(&buffer[..want]);
            written += want as u64;
            remaining -= want as u64;
        }
        debug_assert_eq!(written, expected);
    }
    file.flush()
        .map_err(|error| perknow_core::io_error("flush snapshot file", &error))?;
    // W5-B1：流式下载时同步算 SHA-256，调用方无需再读一遍 800+MB 快照文件。
    Ok((written, hasher.finish()))
}

/// 上传快照恢复到指定 collection（流式 multipart，不把快照读进内存）。
///
/// 目标 collection 已存在时由调用方先删除；恢复成功后 collection 内 payload 的 `kb_id`
/// 由 `set_payload_kb_id` 对齐到目标库。
pub fn upload_collection_snapshot(
    port: u16,
    collection: &str,
    snapshot_path: &Path,
) -> AppResult<()> {
    let metadata = std::fs::metadata(snapshot_path)
        .map_err(|error| perknow_core::io_error("read snapshot metadata", &error))?;
    if !metadata.is_file() || metadata.len() < 512 {
        return Err(AppError::new(
            ErrorCode::IndexVersionMismatch,
            "qdrant snapshot file is missing or too short; rebuild required",
        ));
    }
    // Qdrant collection 快照是 POSIX tar（首块 257..262 为 `ustar`）；先做结构校验，
    // 损坏/截断文件直接按不可用快照失败，不把垃圾字节传给 Qdrant 浪费上传。
    let mut header = [0u8; 512];
    {
        let mut probe = File::open(snapshot_path)
            .map_err(|error| perknow_core::io_error("open snapshot file", &error))?;
        probe
            .read_exact(&mut header)
            .map_err(|error| perknow_core::io_error("read snapshot header", &error))?;
    }
    if &header[257..262] != b"ustar" {
        return Err(AppError::new(
            ErrorCode::IndexVersionMismatch,
            "qdrant snapshot is corrupt (not a tar archive); rebuild required",
        ));
    }
    let boundary = format!(
        "----PerKnowBaseSnapshot{}",
        perknow_core::new_id().replace('-', "")
    );
    let prefix = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"snapshot\"; filename=\"qdrant.snapshot\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    let suffix = format!("\r\n--{boundary}--\r\n");
    let content_length = prefix.len() as u64 + metadata.len() + suffix.len() as u64;
    let path = format!("/collections/{collection}/snapshots/upload?priority=snapshot");

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, SNAPSHOT_IO_TIMEOUT)
        .map_err(|error| perknow_core::io_error("cannot connect to qdrant", &error))?;
    stream
        .set_read_timeout(Some(SNAPSHOT_IO_TIMEOUT))
        .map_err(|error| perknow_core::io_error("cannot configure qdrant socket", &error))?;
    stream
        .set_write_timeout(Some(SNAPSHOT_IO_TIMEOUT))
        .map_err(|error| perknow_core::io_error("cannot configure qdrant socket", &error))?;
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nAccept: application/json\r\nContent-Type: multipart/form-data; boundary={boundary}\r\nContent-Length: {content_length}\r\n\r\n"
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(prefix.as_bytes()))
        .map_err(|error| perknow_core::io_error("cannot send qdrant request", &error))?;

    let mut file = File::open(snapshot_path)
        .map_err(|error| perknow_core::io_error("open snapshot file", &error))?;
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| perknow_core::io_error("read snapshot file", &error))?;
        if read == 0 {
            break;
        }
        stream
            .write_all(&buffer[..read])
            .map_err(|error| perknow_core::io_error("send snapshot to qdrant", &error))?;
    }
    stream
        .write_all(suffix.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|error| perknow_core::io_error("finish qdrant snapshot upload", &error))?;

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|error| perknow_core::io_error("read qdrant response", &error))?;
    let (status, body) = parse_response(&raw)?;
    if (200..300).contains(&status) {
        return Ok(());
    }
    let mapped = match status {
        400 | 409 | 415 | 422 => AppError::new(
            ErrorCode::IndexVersionMismatch,
            "qdrant rejected the snapshot (corrupt or incompatible); rebuild required",
        ),
        _ => AppError::new(
            ErrorCode::IndexUnavailable,
            format!(
                "restore qdrant snapshot failed: {}",
                error_text(status, &body)
            ),
        ),
    };
    Err(mapped)
}

/// 把 collection 中所有 points 的 payload `kb_id` 对齐到目标知识库（导入后 rekey）。
///
/// 用 scroll 分页取 id 再批量 set payload：不依赖 payload 索引，空 collection no-op。
pub fn set_payload_kb_id(port: u16, collection: &str, kb_id: &str) -> AppResult<()> {
    let mut offset: Value = Value::Null;
    loop {
        let scroll_body = json!({
            "limit": 256,
            "offset": offset,
            "with_payload": false,
            "with_vector": false,
        });
        let path = format!("/collections/{collection}/points/scroll");
        let (status, response) = request(port, "POST", &path, Some(&scroll_body))?;
        if status == 404 {
            return Ok(());
        }
        if !(200..300).contains(&status) {
            return Err(AppError::new(
                ErrorCode::IndexUnavailable,
                error_text(status, &response),
            ));
        }
        let value = json_body(&response);
        let ids: Vec<String> = value
            .pointer("/result/points")
            .and_then(|points| points.as_array())
            .map(|points| {
                points
                    .iter()
                    .filter_map(|point| point.get("id").and_then(|id| id.as_str()))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        if !ids.is_empty() {
            let payload_path = format!("/collections/{collection}/points/payload?wait=true");
            let body = json!({ "payload": { "kb_id": kb_id }, "points": ids });
            let (set_status, set_response) = request(port, "POST", &payload_path, Some(&body))?;
            if !(200..300).contains(&set_status) {
                return Err(AppError::new(
                    ErrorCode::IndexUnavailable,
                    error_text(set_status, &set_response),
                ));
            }
        }
        let next = value.pointer("/result/next_page_offset").cloned();
        match next {
            Some(next) if !next.is_null() => offset = next,
            _ => break,
        }
    }
    Ok(())
}
