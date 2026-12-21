# perknow-settings（L3）

> owner：A　|　状态：Phase-1 / W3 已实现（设置读写 + 系统凭据库密钥）　|　契约：见下

## 职责

`SettingsService`：应用级/库级设置、密钥加密存储、导入导出、`requires_rebuild` 判定。

## 边界

- 允许依赖：`contracts`、`core`、`storage`（外部：`keyring`，DEC-20261220-47）
- 禁止：`tauri`、`index`、`pipeline`
- 依赖方向与禁令：`contracts/architecture-boundaries.md` §2/§3.2；违规由 `scripts/check-deps.ps1`、`scripts/check-boundaries.ps1` 拦截。

## 契约指针

- `contracts/interface-contracts.md` §3.2
- `contracts/data-model.md` §2.14/§4.4
- 本 crate 依赖的外部库：`async-trait`、`serde_json`、`keyring`（仅 windows-native/apple-native/linux-native）

## Phase-1 / W3 实现状态

| 方法 | 状态 |
|---|---|
| `get_app` / `update_app` | 已实现：缺行返回默认值；patch 字段级校验；写单行 |
| `get_kb` / `update_kb` | 已实现：不要求库已打开；`settings` 缺行 → `KB_CORRUPTED` |
| `requires_rebuild` | 按 `data-model.md` §4.4 的触发字段比对，返回 `plan`（`requires_confirm=true`），**不自动重建** |
| `export_json` / `import_json` | 已实现（W4-A3 补测）：导出脱敏不含密钥；导入拒绝未知字段（含手写 `api_key`）、`has_key` 以现有状态为准、坏 JSON → `SETTINGS_INVALID`、不覆盖已存密钥 |
| `set_llm_secret` | 已实现：`SecretStore`（默认 `KeyringSecretStore`，系统凭据库）写入/清除；空串清除；只回写 `has_key` 位；不写日志/事件；`provider` 必须是 `LlmProvider` 字面值 |
| `SecretProvider`（Rust-only） | 已实现：`get_llm_secret`/`has_llm_secret`；未配置 → `LLM_NOT_CONFIGURED`；供 B 的 `LlmGateway` 注入使用（0.1.5 / DEC-20261220-49） |

默认值集中在 `src/defaults.rs`，与 `contracts/schemas/app-settings.schema.json` 同 PR 维护。

## 测试

`cargo test -p perknow-settings`（单测写在 `src/` 的 `#[cfg(test)]`：patch 校验 + 密钥用 `MemorySecretStore` 的写入/清除/不回显测试；不访问真实凭据库）。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`。
- 日志不含正文、密钥、绝对路径（BAN-16）。
