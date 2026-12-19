//! Qdrant 向量通道（W2-B1）：基于 HTTP REST 的最小客户端 + 索引语义。
//!
//! 决策：不引 `qdrant-client`（tonic/protobuf 依赖树对桌面端太重，BAN-20 也要求先 DEC）；
//! 复用 W1 探针的原生 `TcpStream` 方案，只实现本阶段需要的 5 个端点。
//!
//! 契约依据：`data-model.md` §3.1（collection 命名、命名向量 `content`、payload 11 字段、
//! 批大小 64、`wait=true`）、`interface-contracts.md` §3.7。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use perknow_contracts::{
    AppError, AppResult, ErrorCode, FileKind, IndexItem, PathUpdate, ScoredChunk, SourceLocation,
    VectorCfg, VectorQuery,
};
use serde_json::{json, Value};

use crate::model::VectorHit;

/// 单次请求超时（本地回环，足够）。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// 写入批大小（契约 §3.1）。
const UPSERT_BATCH: usize = 64;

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

/// collection 的向量配置（契约 §3.1：命名向量 `content`，Cosine，size=dim）。
fn vectors_spec(dim: u32) -> Value {
    json!({
        "content": { "size": dim, "distance": "Cosine", "on_disk": true }
    })
}

/// 建 collection（幂等）并校验维度；不一致 → `INDEX_VERSION_MISMATCH`。
pub fn ensure_collection(port: u16, cfg: &VectorCfg) -> AppResult<()> {
    let path = format!("/collections/{}", cfg.collection);
    let (status, body) = request(port, "GET", &path, None)?;
    match status {
        200 => {
            let value = json_body(&body);
            let size = value
                .pointer("/result/config/params/vectors")
                .and_then(|vectors| {
                    vectors
                        .get("content")
                        .and_then(|v| v.get("size"))
                        .or_else(|| vectors.get("size"))
                })
                .and_then(|size| size.as_u64());
            if size != Some(u64::from(cfg.dim)) {
                return Err(AppError::new(
                    ErrorCode::IndexVersionMismatch,
                    "qdrant collection dimension does not match settings; rebuild required",
                ));
            }
            Ok(())
        }
        404 => {
            let request_body = json!({
                "vectors": vectors_spec(cfg.dim),
                "hnsw_config": { "m": 16, "ef_construct": 100 },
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
            points.push(json!({
                "id": item.chunk_id,
                "vector": { "content": item.vector },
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

/// 向量检索：返回带 payload 元信息的命中（`VectorHit`）与契约视图（`ScoredChunk`）。
///
/// 注意：`VectorQuery.filters` 暂不在此下推（payload 字段未建索引，属于 W4「过滤条件」）；
/// W2 由 `SearchService` 在融合后做内存过滤（见 §4.4.2 F6 与 DEC-20261219-39）。
pub fn search(port: u16, collection: &str, q: &VectorQuery) -> AppResult<Vec<VectorHit>> {
    let path = format!("/collections/{collection}/points/search");
    let body = json!({
        "vector": { "name": "content", "vector": q.vector },
        "limit": q.top_k.max(1),
        "with_payload": true,
    });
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
