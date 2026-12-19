//! 文件树维护（目录节点 + `parent_id`）与路径工具。
//!
//! `file_node` 没有 `is_dir` 列（0.1.3 / DEC-20261206-31 待 A）；本模块把“目录节点”约定为：
//! `kind = other`、`ext = null`、`content_hash = null`、`size = 0`、`parse_status = skipped`
//! （`is_dir_node` 判定）。0.1.3 落地后只需在 `dir_node` 里补 `is_dir = true` 并替换判定。
//!
//! W1 的 `ingest_files` 给所有文件写 `parent_id = null` 且没有目录节点；`ensure_dir_node`
//! 在任意写路径（fs 增删移、同步任务）上按需补建目录节点并**修正**现有节点的父指针（自愈）。

use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::time::UNIX_EPOCH;

use perknow_contracts::{AppResult, FileKind, FileNode, IndexStatus, ParseStatus};
use perknow_core::{new_file_id, now_ms, now_rfc3339_ms, to_rfc3339_ms};
use perknow_storage::MetadataRepo;

/// `rel_path` 的最后一段（名称）。
pub fn name_of(rel_path: &str) -> &str {
    rel_path.rsplit('/').next().unwrap_or(rel_path)
}

/// 父目录的相对路径；根级条目返回空串。
pub fn parent_of(rel_path: &str) -> &str {
    match rel_path.rsplit_once('/') {
        Some((parent, _)) => parent,
        None => "",
    }
}

/// 拼接相对路径（`dir` 为空表示根）。
pub fn join_rel(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// `rel_path` 是否严格位于目录 `dir` 之下（`dir` 为空表示全库的任意非空路径）。
pub fn is_strictly_under(rel_path: &str, dir: &str) -> bool {
    if dir.is_empty() {
        return !rel_path.is_empty();
    }
    rel_path.len() > dir.len() + 1
        && rel_path.starts_with(dir)
        && rel_path.as_bytes().get(dir.len()) == Some(&b'/')
}

/// 是否把该节点当作目录节点（见模块注释；0.1.3 起改用 `is_dir`）。
pub fn is_dir_node(node: &FileNode) -> bool {
    node.kind == FileKind::Other
        && node.ext.is_none()
        && node.content_hash.is_none()
        && node.size == 0
        && node.parse_status == ParseStatus::Skipped
}

/// 副本 mtime（epoch 毫秒）。
pub fn mtime_ms(metadata: &std::fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_else(now_ms)
}

/// 副本 mtime（RFC 3339 UTC 毫秒）。
pub fn mtime_rfc3339(metadata: &std::fs::Metadata) -> String {
    to_rfc3339_ms(mtime_ms(metadata))
}

/// 构造目录节点。
pub fn dir_node(
    kb_id: &str,
    rel_path: &str,
    parent_id: Option<String>,
    mtime: String,
    now: &str,
) -> FileNode {
    FileNode {
        file_id: new_file_id(),
        kb_id: kb_id.to_owned(),
        parent_id,
        rel_path: rel_path.to_owned(),
        name: name_of(rel_path).to_owned(),
        kind: FileKind::Other,
        ext: None,
        size: 0,
        mtime,
        content_hash: None,
        parse_status: ParseStatus::Skipped,
        index_status: IndexStatus::Pending,
        error: None,
        metadata: None,
        created_at: now.to_owned(),
        updated_at: now.to_owned(),
    }
}

/// 构造一个“待解析”的文件节点（fs 新增文件用；同步任务随后填内容）。
pub fn pending_file_node(
    kb_id: &str,
    rel_path: &str,
    parent_id: Option<String>,
    metadata: &std::fs::Metadata,
    content_hash: String,
    now: &str,
) -> FileNode {
    let ext = extension_of(rel_path);
    let kind = ext
        .as_deref()
        .and_then(kind_from_extension)
        .unwrap_or(FileKind::Other);
    FileNode {
        file_id: new_file_id(),
        kb_id: kb_id.to_owned(),
        parent_id,
        rel_path: rel_path.to_owned(),
        name: name_of(rel_path).to_owned(),
        kind,
        ext,
        size: metadata.len(),
        mtime: mtime_rfc3339(metadata),
        content_hash: Some(content_hash),
        parse_status: ParseStatus::Pending,
        index_status: IndexStatus::Pending,
        error: None,
        metadata: None,
        created_at: now.to_owned(),
        updated_at: now.to_owned(),
    }
}

/// 确保目录 `rel_dir` 及其所有祖先都有目录节点，返回 `rel_dir` 节点的 `file_id`（根返回 `None`）。
///
/// 顺带修正已有节点的 `parent_id`（W1 遗留的扁平树在第一次写路径时自愈）。
/// 只写 `file_node`，不动 `files/` 下的磁盘内容。
pub fn ensure_dir_node<R: MetadataRepo + ?Sized>(
    repo: &R,
    kb_id: &str,
    files_root: &Path,
    rel_dir: &str,
) -> AppResult<Option<String>> {
    if rel_dir.is_empty() {
        return Ok(None);
    }
    let now = now_rfc3339_ms();
    let mut parent: Option<String> = None;
    let mut current = String::new();
    for segment in rel_dir.split('/') {
        if segment.is_empty() {
            continue;
        }
        current = join_rel(&current, segment);
        match repo.file_get(kb_id, &current)? {
            Some(node) => {
                if node.parent_id != parent {
                    let mut fixed = node.clone();
                    fixed.parent_id = parent.clone();
                    fixed.updated_at = now.clone();
                    repo.file_upsert(std::slice::from_ref(&fixed))?;
                }
                parent = Some(node.file_id);
            }
            None => {
                let abs = files_root.join(&current);
                let mtime = std::fs::metadata(&abs)
                    .map(|metadata| mtime_rfc3339(&metadata))
                    .unwrap_or_else(|_| now.clone());
                let node = dir_node(kb_id, &current, parent.clone(), mtime, &now);
                repo.file_upsert(std::slice::from_ref(&node))?;
                parent = Some(node.file_id);
            }
        }
    }
    Ok(parent)
}

/// 一个目录的直接子节点（自动翻页取全量，`file_children` 的稳定序即 `rel_path` 升序）。
pub fn all_children<R: MetadataRepo + ?Sized>(
    repo: &R,
    kb_id: &str,
    rel_dir: &str,
) -> AppResult<Vec<FileNode>> {
    const PAGE: u32 = 200;
    let mut out = Vec::new();
    let mut offset: u32 = 0;
    loop {
        let page = repo.file_children(kb_id, rel_dir, offset, PAGE)?;
        let count = page.len() as u32;
        out.extend(page);
        if count < PAGE {
            break;
        }
        offset = offset.saturating_add(count);
        if offset >= 10_000_000 {
            break;
        }
    }
    Ok(out)
}

/// 全库数据库节点（从根按 `parent_id` 链 BFS；W1 的扁平节点在根一层即可被枚举到）。
pub fn all_nodes<R: MetadataRepo + ?Sized>(repo: &R, kb_id: &str) -> AppResult<Vec<FileNode>> {
    let mut out: Vec<FileNode> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    queue.push_back(String::new());
    seen.insert(String::new());
    while let Some(dir) = queue.pop_front() {
        for node in all_children(repo, kb_id, &dir)? {
            let rel = node.rel_path.clone();
            let is_dir = is_dir_node(&node);
            out.push(node);
            if is_dir && seen.insert(rel.clone()) {
                queue.push_back(rel);
            }
        }
    }
    out.sort_by(|left, right| left.rel_path.cmp(&right.rel_path));
    Ok(out)
}

/// 数据库里位于 `dir_rel` 之下（含自身）的全部节点，按 `rel_path` 升序。
pub fn db_nodes_under<R: MetadataRepo + ?Sized>(
    repo: &R,
    kb_id: &str,
    dir_rel: &str,
) -> AppResult<Vec<FileNode>> {
    let mut nodes: Vec<FileNode> = all_nodes(repo, kb_id)?
        .into_iter()
        .filter(|node| node.rel_path == dir_rel || is_strictly_under(&node.rel_path, dir_rel))
        .collect();
    nodes.sort_by(|left, right| left.rel_path.cmp(&right.rel_path));
    Ok(nodes)
}

/// `rel_path` 最后一段的扩展名（小写、不含点）。
pub fn extension_of(rel_path: &str) -> Option<String> {
    let file_name = name_of(rel_path);
    let (_, ext) = file_name.rsplit_once('.')?;
    if ext.is_empty() {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

/// 常见源码扩展名（归入 `FileKind::Code`，与 `perknow-pipeline::kind_from_extension` 同表）。
const CODE_EXTENSIONS: &[&str] = &[
    "py", "rs", "js", "jsx", "ts", "tsx", "c", "h", "cc", "cpp", "hpp", "cxx", "java", "kt", "go",
    "rb", "php", "sh", "bash", "zsh", "ps1", "bat", "sql", "toml", "yaml", "yml", "lua", "swift",
    "cs", "m", "mm", "r", "pl", "scala",
];

/// 扩展名（不含点，大小写不敏感）→ `FileKind`（与 pipeline 的映射保持同表）。
pub fn kind_from_extension(ext: &str) -> Option<FileKind> {
    let value = ext.trim_start_matches('.').to_ascii_lowercase();
    let kind = match value.as_str() {
        "txt" | "log" => FileKind::Text,
        "md" | "markdown" => FileKind::Markdown,
        "pdf" => FileKind::Pdf,
        "docx" => FileKind::Docx,
        "html" | "htm" => FileKind::Html,
        "csv" => FileKind::Csv,
        "xlsx" | "xls" => FileKind::Xlsx,
        "json" => FileKind::Json,
        "ipynb" => FileKind::Notebook,
        "jpg" | "jpeg" | "png" => FileKind::Image,
        other => {
            if CODE_EXTENSIONS.contains(&other) {
                return Some(FileKind::Code);
            }
            return None;
        }
    };
    Some(kind)
}

/// 磁盘上某目录下的全部文件（POSIX 相对路径，升序）；目录不存在返回空。
pub fn walk_files(files_root: &Path, rel_dir: &str) -> AppResult<Vec<String>> {
    let start = if rel_dir.is_empty() {
        files_root.to_path_buf()
    } else {
        files_root.join(rel_dir)
    };
    let mut out = Vec::new();
    if !start.is_dir() {
        return Ok(out);
    }
    let mut stack = vec![(start, rel_dir.to_owned())];
    while let Some((directory, rel)) = stack.pop() {
        let entries = match std::fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let child_rel = join_rel(&rel, &name);
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => continue,
            };
            if file_type.is_dir() {
                stack.push((entry.path(), child_rel));
            } else if file_type.is_file() {
                out.push(child_rel);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// 磁盘上某目录下的全部目录（含 `rel_dir` 自身；若 `rel_dir` 为空则从根开始，升序）。
pub fn walk_dirs(files_root: &Path, rel_dir: &str) -> AppResult<Vec<String>> {
    let start = if rel_dir.is_empty() {
        files_root.to_path_buf()
    } else {
        files_root.join(rel_dir)
    };
    let mut out = Vec::new();
    if !start.is_dir() {
        return Ok(out);
    }
    if !rel_dir.is_empty() {
        out.push(rel_dir.to_owned());
    }
    let mut stack = vec![(start, rel_dir.to_owned())];
    while let Some((directory, rel)) = stack.pop() {
        let entries = match std::fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let child_rel = join_rel(&rel, &name);
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => continue,
            };
            if file_type.is_dir() {
                out.push(child_rel.clone());
                stack.push((entry.path(), child_rel));
            }
        }
    }
    out.sort();
    Ok(out)
}
