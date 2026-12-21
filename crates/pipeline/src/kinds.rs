//! 文件类型与 wire 取值映射（`data-model.md` §5.2；`format` 取值见评审项 C-9）。

use perknow_contracts::FileKind;

/// FileKind 的线上取值（snake_case，与 `data-model.md` §5.2 一致）。
pub const fn kind_slug(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Text => "text",
        FileKind::Markdown => "markdown",
        FileKind::Pdf => "pdf",
        FileKind::Docx => "docx",
        FileKind::Html => "html",
        FileKind::Csv => "csv",
        FileKind::Xlsx => "xlsx",
        FileKind::Json => "json",
        FileKind::Notebook => "notebook",
        FileKind::Code => "code",
        FileKind::Image => "image",
        FileKind::Other => "other",
    }
}

/// 由 sidecar 的 native 解析器处理的类型。
///
/// W1：text/markdown/json/notebook/code；W4-C1（DEC-20261221-56）新增
/// pdf/docx/html/csv/xlsx/image → 除 `other` 外全部 FileKind 都走 native sidecar。
pub const fn supports_native(kind: FileKind) -> bool {
    !matches!(kind, FileKind::Other)
}

/// 常见源码扩展名（归入 `FileKind::Code`）。
const CODE_EXTENSIONS: &[&str] = &[
    "py", "rs", "js", "jsx", "ts", "tsx", "c", "h", "cc", "cpp", "hpp", "cxx", "java", "kt", "go",
    "rb", "php", "sh", "bash", "zsh", "ps1", "bat", "sql", "toml", "yaml", "yml", "lua", "swift",
    "cs", "m", "mm", "r", "pl", "scala",
];

/// 扩展名（不含点，大小写不敏感）→ FileKind；未知返回 `None`。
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

/// `rel_path` 的最后一段扩展名（小写、不含点）。
pub fn extension_of(rel_path: &str) -> Option<String> {
    let file_name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    let (_, ext) = file_name.rsplit_once('.')?;
    if ext.is_empty() {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_mapping() {
        assert_eq!(kind_from_extension("MD"), Some(FileKind::Markdown));
        assert_eq!(kind_from_extension(".ipynb"), Some(FileKind::Notebook));
        assert_eq!(kind_from_extension("py"), Some(FileKind::Code));
        assert_eq!(kind_from_extension("exe"), None);
    }

    #[test]
    fn extension_of_path() {
        assert_eq!(extension_of("optics/basics.md"), Some("md".to_owned()));
        assert_eq!(extension_of("no-extension"), None);
    }

    #[test]
    fn native_matrix() {
        assert!(supports_native(FileKind::Markdown));
        assert!(supports_native(FileKind::Notebook));
        // W4-C1：pdf/docx/html/csv/xlsx/image 改由 native sidecar 解析；只有 other 不支持。
        assert!(supports_native(FileKind::Pdf));
        assert!(supports_native(FileKind::Docx));
        assert!(supports_native(FileKind::Html));
        assert!(supports_native(FileKind::Csv));
        assert!(supports_native(FileKind::Xlsx));
        assert!(supports_native(FileKind::Image));
        assert!(!supports_native(FileKind::Other));
    }
}
