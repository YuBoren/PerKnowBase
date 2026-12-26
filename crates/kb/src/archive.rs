//! 知识库导出/导入（`data-model.md` §2.12/§6；`interface-contracts.md` §3.1）。
//!
//! 导出包布局：
//! ```text
//! manifest.json
//! checksums.sha256          // "<sha256>  <相对路径>"，覆盖除 manifest/checksums 外的全部文件
//! kb/kb.sqlite3             // 先 checkpoint WAL
//! kb/files/**               // 完整副本
//! kb/cache/**               // include_cache=true 时
//! ```
//!
//! W2-A1 骨架暂不打包索引快照（DEC-20261213-37）：`manifest.index.tantivy=false`，
//! 导入后由服务层重建 BM25。
//!
//! 校验顺序（§2.12）：format → format_version → contract_version → schema_version →
//! checksums 全量 → 文件数一致；任何一步失败都不得污染已有库（全部在 `.import-tmp` 内完成）。

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use perknow_contracts::{
    AppError, AppResult, ErrorCode, ExportManifest, ExportRequest, ManifestChecksums,
    ManifestCounts, ManifestFile, ManifestIndex, ManifestKb, CONTRACT_VERSION, EXPORT_FORMAT_ID,
    EXPORT_FORMAT_VERSION, SCHEMA_VERSION,
};
use perknow_core::{io_error, now_rfc3339_ms, sha256_file, to_rfc3339_ms, CancelToken};
use perknow_storage::{MetadataRepo, SqliteKbRepo};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// 清单文件名（包根）。
pub const MANIFEST_ENTRY: &str = "manifest.json";
/// 校验和文件名（包根）。
pub const CHECKSUMS_ENTRY: &str = "checksums.sha256";
/// 库目录在包内的前缀。
const KB_PREFIX: &str = "kb/";

/// 导出结果（写进 `kb://op-done` 的 `result`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportOutcome {
    /// 打包的文件数（含 `kb.sqlite3`）。
    pub files: u64,
    /// 打包的原始字节数。
    pub bytes: u64,
    /// 清单里的块数。
    pub chunks: u64,
    /// 是否打包了索引快照（`kb/index/**`；`manifest.index.tantivy` 同值）。
    pub index_included: bool,
}

/// 导入结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedKb {
    /// 新库 id。
    pub kb_id: String,
    /// 新库根目录。
    pub root_dir: PathBuf,
    /// 显示名（`target_name` 覆盖后）。
    pub name: String,
    /// 文件数。
    pub files: u64,
    /// 解压出的字节数。
    pub size_bytes: u64,
    /// 包内是否带索引快照（`manifest.index.tantivy`）。
    pub has_index: bool,
}

struct Payload {
    entry: String,
    path: PathBuf,
    size: u64,
    hash: String,
}

/// 导出：持“忙”状态由调用方负责，本函数只做打包。
pub fn export_kb(
    kb_id: &str,
    root: &Path,
    repo: &SqliteKbRepo,
    request: &ExportRequest,
    index_snapshot: Option<&Path>,
    cancel: &CancelToken,
    progress: &dyn Fn(&str, u32, u32),
) -> AppResult<ExportOutcome> {
    let meta = repo.kb_meta_get(kb_id)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::KbCorrupted,
            "kb_meta row is missing (knowledge base was not initialised)",
        )
    })?;
    let settings = repo.settings_get()?;
    let target = PathBuf::from(request.zip_path.trim());
    if target.as_os_str().is_empty() {
        return Err(AppError::new(
            ErrorCode::PathNotFound,
            "zip_path must not be empty",
        ));
    }
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| io_error("create export directory", &error))?;
        }
    }
    if target.is_dir() {
        return Err(AppError::new(
            ErrorCode::PathConflict,
            "zip_path points at a directory",
        ));
    }

    // WAL 合并后再打包，保证 kb.sqlite3 自包含。
    repo.checkpoint_wal()?;
    cancel.check()?;

    let mut files: Vec<ManifestFile> = Vec::new();
    let mut payloads: Vec<Payload> = Vec::new();
    collect_payload(&root.join("kb.sqlite3"), "kb/kb.sqlite3", &mut payloads)?;
    collect_dir_payloads(&root.join("files"), "kb/files", &mut payloads)?;
    if request.include_cache {
        collect_dir_payloads(&root.join("cache"), "kb/cache", &mut payloads)?;
    }
    // 索引快照（W4-A1）：调用方用 IndexService::snapshot 产出到临时目录，内容按 §6 布局打进 kb/index/**。
    if let Some(snapshot_dir) = index_snapshot {
        collect_dir_payloads(snapshot_dir, "kb/index", &mut payloads)?;
    }
    let total = payloads.len() as u32;

    for payload in &mut payloads {
        cancel.check()?;
        payload.hash = hash_file(&payload.path)?;
        if payload.entry.starts_with("kb/files/") {
            let rel_path = payload.entry.trim_start_matches("kb/files/").to_owned();
            let expected = repo.file_hash_get(kb_id, &rel_path)?;
            if let Some(expected) = expected {
                if expected.content_hash != payload.hash {
                    return Err(AppError::new(
                        ErrorCode::ExportInvalid,
                        format!("file hash mismatch for '{rel_path}': database is stale"),
                    ));
                }
            }
            let mtime = file_mtime(&payload.path)?;
            files.push(ManifestFile {
                rel_path,
                size: payload.size,
                content_hash: payload.hash.clone(),
                mtime,
            });
        }
    }
    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    progress("hashing", total, total);

    let manifest = ExportManifest {
        format: EXPORT_FORMAT_ID.to_owned(),
        format_version: EXPORT_FORMAT_VERSION,
        contract_version: CONTRACT_VERSION.to_owned(),
        schema_version: SCHEMA_VERSION,
        app_version: meta.app_version.clone(),
        created_at: now_rfc3339_ms(),
        kb: ManifestKb {
            kb_id: kb_id.to_owned(),
            name: meta.name.clone(),
            created_at: to_rfc3339_ms(meta.created_at),
            settings_snapshot: settings,
        },
        index: ManifestIndex {
            engine: "qdrant".to_owned(),
            collection: format!("kb_{}", kb_id.replace('-', "")),
            vector_model: meta.vector_model.clone(),
            dim: meta.vector_dim,
            index_version: meta.index_version,
            tantivy: index_snapshot.is_some(),
        },
        counts: ManifestCounts {
            files: files.len() as u64,
            chunks: meta.stats_chunks,
            vectors: meta.stats_vectors,
        },
        files,
        includes_cache: request.include_cache
            && payloads.iter().any(|p| p.entry.starts_with("kb/cache/")),
        checksums: ManifestChecksums {
            algorithm: "sha256".to_owned(),
            file: CHECKSUMS_ENTRY.to_owned(),
        },
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|error| AppError::internal(format!("serialise manifest: {error}")))?;
    let mut checksums = String::new();
    for payload in &payloads {
        checksums.push_str(&payload.hash);
        checksums.push_str("  ");
        checksums.push_str(&payload.entry);
        checksums.push('\n');
    }

    let temp_path = target.with_file_name(format!(
        "{}.tmp",
        target
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "export.zip".to_owned())
    ));
    let _ = fs::remove_file(&temp_path);
    let packed = (|| -> AppResult<ExportOutcome> {
        let file =
            File::create(&temp_path).map_err(|error| io_error("create export zip", &error))?;
        let mut writer = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer
            .start_file(MANIFEST_ENTRY, options)
            .map_err(zip_error)?;
        writer
            .write_all(manifest_json.as_bytes())
            .map_err(|error| io_error("write manifest into zip", &error))?;
        writer
            .start_file(CHECKSUMS_ENTRY, options)
            .map_err(zip_error)?;
        writer
            .write_all(checksums.as_bytes())
            .map_err(|error| io_error("write checksums into zip", &error))?;

        let mut packed_bytes: u64 = 0;
        for (index, payload) in payloads.iter().enumerate() {
            cancel.check()?;
            writer
                .start_file(&payload.entry, options)
                .map_err(zip_error)?;
            let written = copy_and_verify(&mut writer, &payload.path, &payload.hash)?;
            if written != payload.size {
                return Err(AppError::new(
                    ErrorCode::ExportInvalid,
                    format!("file '{}' changed size during export", payload.entry),
                ));
            }
            packed_bytes += written;
            progress("packing", (index + 1) as u32, total);
        }
        writer.finish().map_err(zip_error)?;
        cancel.check()?;

        Ok(ExportOutcome {
            files: payloads.len() as u64,
            bytes: packed_bytes,
            chunks: manifest.counts.chunks,
            index_included: index_snapshot.is_some(),
        })
    })();
    // 契约 §3.1：取消/失败后清理临时产物（不留半成品 zip）。
    if packed.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    let outcome = packed?;

    if target.exists() {
        fs::remove_file(&target)
            .map_err(|error| io_error("replace existing export zip", &error))?;
    }
    fs::rename(&temp_path, &target).map_err(|error| io_error("finalise export zip", &error))?;
    Ok(outcome)
}

/// 导入：全部校验与解压在 `<storage_root>/.import-tmp/` 内完成，成功后 rename 为最终库目录。
pub fn import_kb(
    zip_path: &Path,
    storage_root: &Path,
    new_kb_id: &str,
    target_name: Option<&str>,
    cancel: &CancelToken,
    progress: &dyn Fn(&str, u32, u32),
) -> AppResult<ImportedKb> {
    if !zip_path.is_file() {
        return Err(AppError::new(
            ErrorCode::PathNotFound,
            "export zip does not exist",
        ));
    }
    let file = File::open(zip_path).map_err(|error| io_error("open export zip", &error))?;
    let mut archive = ZipArchive::new(file).map_err(zip_error)?;

    let manifest_text = read_entry(&mut archive, MANIFEST_ENTRY)?.ok_or_else(|| {
        AppError::new(ErrorCode::ExportInvalid, "export zip has no manifest.json")
    })?;
    let manifest: ExportManifest = serde_json::from_str(&manifest_text)
        .map_err(|_| AppError::new(ErrorCode::ExportInvalid, "manifest.json is not valid JSON"))?;
    validate_manifest(&manifest)?;
    let checksums_text = read_entry(&mut archive, CHECKSUMS_ENTRY)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::ExportInvalid,
            "export zip has no checksums.sha256",
        )
    })?;
    let checksums = parse_checksums(&checksums_text)?;

    let tmp_root = storage_root
        .join(".import-tmp")
        .join(format!("{new_kb_id}.tmp"));
    if tmp_root.exists() {
        fs::remove_dir_all(&tmp_root)
            .map_err(|error| io_error("clean stale import directory", &error))?;
    }
    fs::create_dir_all(&tmp_root).map_err(|error| io_error("create import directory", &error))?;

    let outcome = extract_and_verify(
        &mut archive,
        &tmp_root,
        &manifest,
        &checksums,
        cancel,
        progress,
    )
    .and_then(|extracted| {
        finish_import(
            tmp_root.as_path(),
            storage_root,
            new_kb_id,
            target_name,
            &manifest,
            &extracted,
        )
    });
    let result = match outcome {
        Ok(imported) => {
            // 临时目录里的 `kb/` 已 rename 为正式库目录，清掉空的 `.import-tmp/<id>.tmp` 与父目录。
            let _ = fs::remove_dir(&tmp_root);
            Ok(imported)
        }
        Err(error) => {
            let _ = fs::remove_dir_all(&tmp_root);
            Err(error)
        }
    };
    let _ = fs::remove_dir(storage_root.join(".import-tmp"));
    result
}

fn validate_manifest(manifest: &ExportManifest) -> AppResult<()> {
    let unsupported = |message: String| AppError::new(ErrorCode::ExportVersionUnsupported, message);
    if manifest.format != EXPORT_FORMAT_ID {
        return Err(unsupported(format!(
            "unsupported export format '{}'",
            manifest.format
        )));
    }
    if manifest.format_version != EXPORT_FORMAT_VERSION {
        return Err(unsupported(format!(
            "format_version {} is not supported (expected {})",
            manifest.format_version, EXPORT_FORMAT_VERSION
        )));
    }
    if !version_le(&manifest.contract_version, CONTRACT_VERSION) {
        return Err(unsupported(format!(
            "package contract_version {} is newer than {}",
            manifest.contract_version, CONTRACT_VERSION
        )));
    }
    if manifest.schema_version > SCHEMA_VERSION {
        return Err(unsupported(format!(
            "package schema_version {} is newer than {}",
            manifest.schema_version, SCHEMA_VERSION
        )));
    }
    Ok(())
}

struct Extracted {
    size_bytes: u64,
    files_count: u64,
}

fn extract_and_verify(
    archive: &mut ZipArchive<File>,
    tmp_root: &Path,
    manifest: &ExportManifest,
    checksums: &BTreeMap<String, String>,
    cancel: &CancelToken,
    progress: &dyn Fn(&str, u32, u32),
) -> AppResult<Extracted> {
    let total = archive.len() as u32;
    let mut extracted: BTreeMap<String, (String, u64)> = BTreeMap::new();
    let mut size_bytes: u64 = 0;
    let mut count: u32 = 0;

    for index in 0..archive.len() {
        cancel.check()?;
        let mut entry = archive.by_index(index).map_err(zip_error)?;
        let entry_name = entry.name().to_owned();
        if entry_name == MANIFEST_ENTRY || entry_name == CHECKSUMS_ENTRY || entry.is_dir() {
            continue;
        }
        if !entry_name.starts_with(KB_PREFIX) {
            return Err(AppError::new(
                ErrorCode::ExportInvalid,
                format!("unexpected entry '{entry_name}' in export zip"),
            ));
        }
        let relative = entry_name.trim_start_matches(KB_PREFIX);
        if relative.is_empty() || relative.contains("..") {
            return Err(AppError::new(
                ErrorCode::ExportInvalid,
                format!("unsafe entry path '{entry_name}'"),
            ));
        }
        let expected = checksums.get(&entry_name).ok_or_else(|| {
            AppError::new(
                ErrorCode::ExportInvalid,
                format!("entry '{entry_name}' is missing from checksums.sha256"),
            )
        })?;
        let destination = tmp_root.join(KB_PREFIX).join(relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| io_error("create import directory", &error))?;
        }
        let mut out =
            File::create(&destination).map_err(|error| io_error("write imported file", &error))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        let mut written: u64 = 0;
        loop {
            let read = entry
                .read(&mut buffer)
                .map_err(|error| io_error("read export entry", &error))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            out.write_all(&buffer[..read])
                .map_err(|error| io_error("write imported file", &error))?;
            written += read as u64;
        }
        out.flush()
            .map_err(|error| io_error("flush imported file", &error))?;
        let actual = hex_digest(&hasher.finalize());
        if &actual != expected {
            return Err(AppError::new(
                ErrorCode::ExportInvalid,
                format!("checksum mismatch for '{entry_name}'"),
            ));
        }
        size_bytes += written;
        extracted.insert(entry_name, (actual, written));
        count += 1;
        progress("extracting", count, total);
    }

    for name in checksums.keys() {
        if !extracted.contains_key(name) {
            return Err(AppError::new(
                ErrorCode::ExportInvalid,
                format!("checksums.sha256 lists missing entry '{name}'"),
            ));
        }
    }

    let files_count = extracted
        .keys()
        .filter(|name| name.starts_with("kb/files/"))
        .count() as u64;
    if files_count != manifest.counts.files || files_count != manifest.files.len() as u64 {
        return Err(AppError::new(
            ErrorCode::ExportInvalid,
            format!(
                "file count mismatch: archive {files_count}, manifest {}",
                manifest.files.len()
            ),
        ));
    }
    for file in &manifest.files {
        let entry = format!("kb/files/{}", file.rel_path);
        let (hash, size) = extracted.get(&entry).ok_or_else(|| {
            AppError::new(
                ErrorCode::ExportInvalid,
                format!("manifest lists missing file '{}'", file.rel_path),
            )
        })?;
        if *hash != file.content_hash || *size != file.size {
            return Err(AppError::new(
                ErrorCode::ExportInvalid,
                format!("manifest entry '{}' does not match archive", file.rel_path),
            ));
        }
    }
    if !extracted.contains_key("kb/kb.sqlite3") {
        return Err(AppError::new(
            ErrorCode::ExportInvalid,
            "export zip has no kb/kb.sqlite3",
        ));
    }
    if manifest.index.tantivy && !extracted.contains_key("kb/index/tantivy/meta.json") {
        return Err(AppError::new(
            ErrorCode::ExportInvalid,
            "manifest.index.tantivy=true but kb/index/tantivy is missing",
        ));
    }

    Ok(Extracted {
        size_bytes,
        files_count,
    })
}

fn finish_import(
    tmp_root: &Path,
    storage_root: &Path,
    new_kb_id: &str,
    target_name: Option<&str>,
    manifest: &ExportManifest,
    extracted: &Extracted,
) -> AppResult<ImportedKb> {
    let old_kb_id = manifest.kb.kb_id.clone();
    let root_dir = storage_root.join(new_kb_id);
    if root_dir.exists() {
        return Err(AppError::new(
            ErrorCode::PathConflict,
            "target knowledge base directory already exists",
        ));
    }
    let name = target_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(&manifest.kb.name)
        .to_owned();

    let database = tmp_root.join("kb").join("kb.sqlite3");
    let mut repo = SqliteKbRepo::open(&old_kb_id, &database)?;
    repo.rekey(new_kb_id, &root_dir.to_string_lossy(), &name)?;
    drop(repo);

    let staged_root = tmp_root.join("kb");
    fs::rename(&staged_root, &root_dir)
        .map_err(|error| io_error("move imported kb into place", &error))?;
    fs::create_dir_all(storage_root).map_err(|error| io_error("ensure storage root", &error))?;

    Ok(ImportedKb {
        kb_id: new_kb_id.to_owned(),
        root_dir,
        name,
        files: extracted.files_count,
        size_bytes: extracted.size_bytes,
        has_index: manifest.index.tantivy,
    })
}

fn collect_payload(path: &Path, entry: &str, out: &mut Vec<Payload>) -> AppResult<()> {
    let metadata =
        fs::metadata(path).map_err(|error| io_error("read export source metadata", &error))?;
    out.push(Payload {
        entry: entry.to_owned(),
        path: path.to_owned(),
        size: metadata.len(),
        hash: String::new(),
    });
    Ok(())
}

fn collect_dir_payloads(dir: &Path, prefix: &str, out: &mut Vec<Payload>) -> AppResult<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|error| io_error("read export directory", &error))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| io_error("read export entry", &error))?;
    entries.sort();
    for path in entries {
        let metadata =
            fs::metadata(&path).map_err(|error| io_error("read export entry metadata", &error))?;
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if metadata.is_dir() {
            collect_dir_payloads(&path, &format!("{prefix}/{name}"), out)?;
        } else if metadata.is_file() {
            out.push(Payload {
                entry: format!("{prefix}/{name}"),
                path,
                size: metadata.len(),
                hash: String::new(),
            });
        }
    }
    Ok(())
}

fn copy_and_verify<W: Write + std::io::Seek>(
    writer: &mut ZipWriter<W>,
    source: &Path,
    expected: &str,
) -> AppResult<u64> {
    let mut file = File::open(source).map_err(|error| io_error("open export source", &error))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut written: u64 = 0;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| io_error("read export source", &error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        writer
            .write_all(&buffer[..read])
            .map_err(|error| io_error("write export zip entry", &error))?;
        written += read as u64;
    }
    if hex_digest(&hasher.finalize()) != expected {
        return Err(AppError::new(
            ErrorCode::ExportInvalid,
            "source file changed while packing the export zip",
        ));
    }
    Ok(written)
}

fn read_entry(archive: &mut ZipArchive<File>, name: &str) -> AppResult<Option<String>> {
    let mut entry = match archive.by_name(name) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(zip_error(error)),
    };
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|error| io_error("read export entry", &error))?;
    Ok(Some(text))
}

fn parse_checksums(text: &str) -> AppResult<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (hash, rest) = line.split_once(' ').ok_or_else(|| {
            AppError::new(ErrorCode::ExportInvalid, "malformed checksums.sha256 line")
        })?;
        let path = rest.trim_start();
        if hash.len() != 64 || path.is_empty() {
            return Err(AppError::new(
                ErrorCode::ExportInvalid,
                "malformed checksums.sha256 line",
            ));
        }
        map.insert(path.to_owned(), hash.to_lowercase());
    }
    if map.is_empty() {
        return Err(AppError::new(
            ErrorCode::ExportInvalid,
            "checksums.sha256 is empty",
        ));
    }
    Ok(map)
}

fn hash_file(path: &Path) -> AppResult<String> {
    sha256_file(path).map_err(|error| io_error("hash export file", &error))
}

fn file_mtime(path: &Path) -> AppResult<String> {
    let metadata = fs::metadata(path).map_err(|error| io_error("read file metadata", &error))?;
    let modified = metadata
        .modified()
        .map_err(|error| io_error("read file mtime", &error))?;
    let millis = modified
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0);
    Ok(to_rfc3339_ms(millis))
}

fn hex_digest(digest: &[u8]) -> String {
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

fn version_le(left: &str, right: &str) -> bool {
    fn parse(text: &str) -> Option<(u32, u32, u32)> {
        let mut parts = text.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        Some((major, minor, patch))
    }
    match (parse(left), parse(right)) {
        (Some(left), Some(right)) => left <= right,
        _ => false,
    }
}

fn zip_error(error: zip::result::ZipError) -> AppError {
    AppError::new(ErrorCode::ExportInvalid, format!("zip: {error}"))
}
