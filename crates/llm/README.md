# perknow-llm（L2）

> owner：B　|　状态：W3 已实现 OpenAI 兼容网关（`OpenAiCompatGateway`，DeepSeek 实测）　|　契约：见下

## 职责

OpenAI 兼容客户端、超时/重试/降级、Prompt 渲染工具。

## 已实现（W3）

| 模块 | 说明 |
|---|---|
| `gateway.rs` | `LlmGateway` trait：`complete` / `probe`（逐字对齐 `interface-contracts.md` §3.8） |
| `openai.rs` | `OpenAiCompatGateway`：`POST {base_url}/chat/completions` + `GET {base_url}/models`；请求超时可配；最多 4 次尝试（1 次首调 + ≤3 次退避 250/500/1000ms）；错误映射 `LLM_AUTH_FAILED` / `LLM_RATE_LIMITED` / `LLM_TIMEOUT` / `LLM_RESPONSE_INVALID`；错误详情密钥替换为 `[redacted]` |

**密钥**：只经构造函数注入（`OpenAiCompatGateway::new(&cfg, key)`），不进入 `LlmCfg`/日志/错误文本；不实现 `Debug`。
本机开发用环境变量 `PKE_LLM_BASE_URL` / `PKE_LLM_MODEL` / `PKE_LLM_API_KEY`（仓库外 `E:/dev/llm.env`，不入库）；
A 的 `settings_set_llm_secret` 凭据库落地后改为从密钥库读取。

## 边界

- 允许依赖：`perknow-contracts`、`perknow-core`
- 禁止：`tauri`、`rusqlite`、`qdrant-client`、`tantivy`、任一 L3
- 依赖方向与禁令：`contracts/architecture-boundaries.md` §2/§3.2；违规由 `scripts/check-deps.ps1`、`scripts/check-boundaries.ps1` 拦截。

## 契约指针

- `contracts/interface-contracts.md` §3.8
- `contracts/data-model.md` §2.9
- 外部依赖：`reqwest 0.12`（rustls，见 `DEC-20261219-40`）、`tokio`、`serde_json`、`async-trait`。

## 测试

```bash
cargo test -p perknow-llm                      # mock 用例（CI 走这条）
set -a && . E:/dev/llm.env && set +a && cargo test -p perknow-llm -- --nocapture   # 含真实 DeepSeek 用例
```

- `tests/llm_it.rs`：本地 `TcpListener` mock 覆盖解析/401 不重试/429 重试/超时/非 JSON/密钥脱敏/`probe`；
  真实 DeepSeek 用例（`real_deepseek_*`）在未设 `PKE_LLM_*` 时自动 `[skip]`。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`。
- 日志不含正文、密钥、绝对路径（BAN-16）。
