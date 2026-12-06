# perknow-settings（L3）

> owner：A　|　状态：Phase-1 / W1 已实现（应用级/库级设置读写）　|　契约：见下

## 职责

`SettingsService`：应用级/库级设置、密钥加密存储、导入导出、`requires_rebuild` 判定。

## 边界

- 允许依赖：`contracts`、`core`、`storage`
- 禁止：`tauri`、`index`、`pipeline`
- 依赖方向与禁令：`contracts/architecture-boundaries.md` §2/§3.2；违规由 `scripts/check-deps.ps1`、`scripts/check-boundaries.ps1` 拦截。

## 契约指针

- `contracts/interface-contracts.md` §3.2
- `contracts/data-model.md` §2.14/§4.4
- 本 crate 依赖的外部库：`async-trait`、`serde_json`（密钥存储待 W3 按 DEC 引入 keyring/aes-gcm）

## Phase-1 / W1 实现状态

| 方法 | 状态 |
|---|---|
| `get_app` / `update_app` | 已实现：缺行返回默认值；patch 字段级校验；写单行 |
| `get_kb` / `update_kb` | 已实现：不要求库已打开；`settings` 缺行 → `KB_CORRUPTED` |
| `requires_rebuild` | 按 `data-model.md` §4.4 的触发字段比对，返回 `plan`（`requires_confirm=true`），**不自动重建** |
| `export_json` / `import_json` | 已实现：导入拒绝未知字段、不覆盖已存密钥 |
| `set_llm_secret` | **未实现**（W3 设置面板接系统凭据库；现在返回 `INTERNAL`，命令未注册） |

默认值集中在 `src/defaults.rs`，与 `contracts/schemas/app-settings.schema.json` 同 PR 维护。

## 测试

`cargo test -p perknow-settings`（单测写在 `src/` 的 `#[cfg(test)]`；本机若受 MSVC/CL 限制以 CI 为准）。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`。
- 日志不含正文、密钥、绝对路径（BAN-16）。
