//! `fs_*` 命令的入参 DTO（`contracts/interface-contracts.md` §4，载荷键固定为 `payload`）。
//!
//! 规则：DTO 用 `deny_unknown_fields`，前端多传字段立即报错（§1.8）；领域类型（`MoveOp`、
//! `SourceLocation`）直接复用 `perknow-contracts`，不另立字段。

use perknow_contracts::{MoveOp, SourceLocation};
use serde::Deserialize;

/// `fs_list_children`：`offset` 默认 0、`limit` 默认 200（超过 200 由服务层夹紧）。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsListChildrenPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 相对目录；空串表示根。
    pub rel_dir: String,
    /// 偏移（默认 0）。
    #[serde(default)]
    pub offset: Option<u32>,
    /// 页大小（默认 200，最大 200）。
    #[serde(default)]
    pub limit: Option<u32>,
}

/// `fs_add_files`：外部文件复制进 `target_rel_dir`。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsAddFilesPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 目标相对目录（必须已存在）。
    pub target_rel_dir: String,
    /// 源文件绝对路径列表。
    pub source_paths: Vec<String>,
}

/// `fs_add_folder`：递归复制文件夹。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsAddFolderPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 目标相对目录（必须已存在）。
    pub target_rel_dir: String,
    /// 源文件夹绝对路径。
    pub source_path: String,
}

/// `fs_remove`：删除文件/目录。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsRemovePayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 要删除的相对路径列表。
    pub rel_paths: Vec<String>,
}

/// `fs_move`：同库内移动/重命名。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsMovePayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 移动操作列表。
    pub ops: Vec<MoveOp>,
}

/// `fs_open`：用系统默认应用打开；`at` 为跳转提示。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsOpenPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 相对文件路径。
    pub rel_path: String,
    /// 跳转提示（行/页/图片）；本期不传给外部应用。
    #[serde(default)]
    pub at: Option<SourceLocation>,
}

/// `fs_reveal`：在系统资源管理器中定位。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsRevealPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 要定位的相对路径列表。
    pub rel_paths: Vec<String>,
}

/// `fs_read_text`：读取库内文件文本预览（0.1.4）。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsReadTextPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 相对文件路径。
    pub rel_path: String,
    /// 最多读取字节数；缺省 512 KiB，服务层夹到 1..=2 MiB。
    #[serde(default)]
    pub max_bytes: Option<u32>,
}

/// `fs_refresh`：对账（`rel_dir` 缺省为全库）。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsRefreshPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 只对账该相对目录；缺省/空串表示全库。
    #[serde(default)]
    pub rel_dir: Option<String>,
}
