# tests/mocks — 协议级 mock（契约样例的唯一来源）

> 依据：docs/project-structure.md §5（“mock sidecar 必须复用 interface-contracts.md §6 的报文样例，避免 mock 与真实协议漂移”）、STATUS.md §2（PC-02）。
> owner：`sidecar/` 归 C；`llm/` 归 B（Phase-1）；消费方：Rust 侧（A 的进程管理）、D 的集成测试、C 自己的单测。

## 1. 目录

| 路径 | 内容 | 状态 |
|---|---|---|
| `sidecar/` | sidecar NDJSON 帧的黄金报文（请求/响应/6 个错误码） | 完成（PC-02） |
| `llm/` | mock LLM 的请求/响应样例 | Phase-1 由 B 提供（尚未建立） |

输入侧的**样例文件**（md/pdf/docx/...）不在这里，在 `tests/integration/fixtures/`（PC-03）。

## 2. 命名与文件格式

- 一个文件 = **一行**协议帧（内容是一个 JSON 对象，文件末尾一个换行），UTF-8 无 BOM。
- 序列化口径与 `python/parsers` 一致：`json.dumps(obj, ensure_ascii=False, separators=(",", ":"))`；回放输出与样例**逐字节一致**（`test_server.py::test_replay_frames_are_byte_identical` 守着这条）。因此 `cat <request.json> | PYTHONPATH=python/parsers/src python -m perknow_parsers --mode golden` 可直接喂协议。
- `<method>.request.json`：请求帧；`<method>.response.json`：成功响应帧；`<method>.error.<reason>.json`：错误响应帧。
- `error.<reason>.json`（无方法前缀）用于不分方法的内部错误。
- 帧形态必须与 `contracts/schemas/sidecar.schema.json` 的 `oneOf` 一致；错误码与 app_code 只允许 §6.3 的 6 个映射。

## 3. 覆盖表（16 个样例）

| 样例 | 覆盖 |
|---|---|
| `initialize.request/response.json` | 协议协商：protocol_version/app_version/cache_root/log_level/max_parallel → protocol_version/mineru_version/supported_formats/device。**W1 取值**：`mineru_version=unavailable`、`supported_formats` 只列 native 能处理的 FileKind（`text/markdown/json/notebook/code`） |
| `health.request/response.json` | 探活：ok/uptime_ms/inflight + §2.16 ParserHealth 字段 |
| `parse_file.request/response.json` | 解析请求与 ParsedDocument（TITLE/TEXT/CODE 三种块、行号定位、空 warnings） |
| `cancel.request/response.json` | 取消：params.id 指向被取消的 parse_file 请求 → `{cancelled}` |
| `shutdown.request/response.json` | 优雅关闭 → `{ok}` 后进程退出 |
| `initialize.error.protocol-mismatch.json` | -32001 → `PARSER_UNAVAILABLE`（`retryable=false`，理由见评审项 C-7） |
| `parse_file.error.cancelled.json` | -32002 → `CANCELLED` |
| `parse_file.error.parse-failed.json` | -32010 → `PARSE_FAILED`（带 page） |
| `parse_file.error.parse-unsupported.json` | -32011 → `PARSE_UNSUPPORTED` |
| `parse_file.error.path-not-found.json` | -32012 → `PATH_NOT_FOUND` |
| `error.internal.json` | -32099 → `INTERNAL` |

## 4. 怎么用

```bash
# 用黄金报文当 mock sidecar：请求帧从 stdin 进，响应帧从 stdout 出
PYTHONPATH=python/parsers/src python -m perknow_parsers --mode golden
```

- 回放时 `parse_file` 的 `file_id`/`rel_path`/`kind` 会按请求替换，其余字段与样例逐字节一致（Rust 侧可据此断言字段与取值）。
- 单元测试：`cd python/parsers && python -m unittest discover -s tests -t . -v`（含“样例 ↔ schema/§2.4 一致”与“回放逐字节一致”两条断言）。

## 5. 规则

1. **改样例 = 改契约**：先改 `contracts/*.md`（走 PR + DEC），再改这里的样例，最后改 `python/parsers/tests/test_golden.py`；三者不同步视为未完成。
2. **禁止本机绝对路径/用户名**（BAN-19）：样例里的 `abs_path`/`cache_root` 用 `/app_data/PerKnowBase/...` 这类占位 POSIX 路径。
3. **禁止正文与密钥**（BAN-16）：样例正文用无意义的短句；`cache_path` 允许出现（内部字段），但不得出现用户目录。
4. **版本号不是承诺**：`mineru_version` 等取值是示例值，真实值由 initialize 返回（W4 前为 `unavailable`）。
5. **`format` 取值**：样例按 FileKind 字面（`markdown`/`notebook`…）；扩展名兼容读法见 DEC-20261211-33。
5. 新增方法/错误码 → 同步 `models.METHODS`、`protocol.APP_CODE_BY_JSONRPC` 与本文档 §3 表。
