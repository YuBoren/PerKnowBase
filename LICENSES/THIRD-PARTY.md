# 第三方依赖许可清单

> 规则（BAN-20 / NFR-09）：**新增第三方依赖前**先在 `decisions.md` 写 DEC，再登记到本文件，最后才改 `Cargo.toml`/`package.json`。
> 本文件由 `scripts/check-licenses.ps1` 校验：清单里声明的依赖必须都能在这里找到对应行。
> 登记内容：包名 / 版本约束（与 workspace 锁定一致）/ 许可 / 用途 / 引入者。

## 1. Rust（当前已声明）

| 依赖 | 版本 | 许可 | 用途 | 引入者 |
|---|---|---|---|---|
| serde | 1.0 | MIT OR Apache-2.0 | 序列化/反序列化（全部契约类型） | A |
| serde_json | 1.0 | MIT OR Apache-2.0 | JSON、事件载荷、设置快照 | A |
| uuid | 1.10 | MIT OR Apache-2.0 | UUIDv7 主键与关联 id | A |
| thiserror | 2.0 | MIT OR Apache-2.0 | 错误类型派生（crate 内部错误） | A |
| sha2 | 0.10 | MIT OR Apache-2.0 | SHA-256（文件与块哈希） | A |
| tokio | 1.40 | MIT | `CancelToken` 的 `Notify`；后续异步运行时 | A |
| async-trait | 0.1 | MIT OR Apache-2.0 | 服务 trait 的 async 方法（P-1 起用） | A |
| tracing | 0.1 | MIT | 结构化日志（脱敏后） | A |
| ts-rs | 10.1 | MIT | Rust → TS 类型生成（`crates/contracts` 的 `ts` feature） | A |
| rusqlite | 0.32 | MIT | SQLite 访问（唯一出口 `crates/storage`，bundled 编译） | A |
| tauri | 2 | MIT OR Apache-2.0 | 桌面外壳与 IPC（仅 `apps/desktop`） | A |
| tauri-build | 2 | MIT OR Apache-2.0 | 外壳构建脚本与资源生成 | A |
| tauri-plugin-dialog | 2 | MIT OR Apache-2.0 | 原生文件/文件夹选择对话框（导入文件/文件夹，DEC-20261219-43） | A |
| open | 5.4.5 | MIT | 系统默认应用打开与资源管理器定位（非 Windows；DEC-20261219-45） | C |
| windows-sys | 0.59.0 | MIT OR Apache-2.0 | Windows `ShellExecuteW` 进程内系统打开/定位（`crates/fs`，目标平台限定；DEC-20261219-46） | C |
| ort | =2.0.0-rc.15 | MIT OR Apache-2.0 | ONNX Runtime 绑定（`crates/pipeline` 的 `OnnxEmbedder`；`load-dynamic`，构建期不下载） | C（DEC-20261211-34） |
| ort-sys | =2.0.0-rc.15（ort 直接锁定） | MIT OR Apache-2.0 | ort 的 FFI 层（传递依赖） | C |
| libloading | 0.9.1 | ISC | ort `load-dynamic` 运行期加载 onnxruntime 动态库 | C |
| tantivy | 0.26.2 | MIT | BM25 全文索引（唯一出口 `crates/index`） | B（DEC-20261208-32） |
| tantivy-jieba | 0.21.0 | MIT | 中文分词（DEC-20261026-13） | B（DEC-20261208-32） |
| keyring | 3.6.3 | MIT OR Apache-2.0 | LLM 密钥存系统凭据库（`crates/settings`，仅 windows-native/apple-native/linux-native） | A（DEC-20261220-47） |
| zip | 2.6.1 | MIT | 导入导出 ZIP 读写（`crates/kb`，仅 deflate） | A（DEC-20261213-36） |
| notify | 8.2.2（`crates/sync` 约束 8.2.0，caret 解析） | CC0-1.0 | 被动文件监听（W3-C1；默认特征） | C（DEC-20261221-51） |
| image | 0.25 | MIT OR Apache-2.0 | 图片解码/缩放（PNG/JPEG；`crates/pipeline` 图片向量化预处理，仅 `png`/`jpeg` 特征） | B（DEC-20261221-53） |

> **ort 的 lock 级传递依赖**（未直接使用，随特征解析出现）：`ndarray`、`num-complex`、`num-integer`、`matrixmultiply`、`rawpointer`、`autocfg`，许可均为 MIT OR Apache-2.0。引入记录见 DEC-20261211-34。
>
> **notify 的 lock 级传递依赖**（未直接使用，随默认特征/平台解析出现）：notify-types 2.3.1、walkdir 2.5.1（Unlicense/MIT）、bitflags（MIT OR Apache-2.0）、mio（MIT）、log（MIT OR Apache-2.0）、libc（MIT OR Apache-2.0）、windows-sys 0.61.2（MIT OR Apache-2.0）；Linux：inotify 0.11.5 / inotify-sys（ISC）；macOS：kqueue / kqueue-sys（MIT）、objc2-core-foundation / objc2-core-services 0.3.2（Zlib OR Apache-2.0 OR MIT）。引入记录见 DEC-20261221-51。
>
> **image 的 lock 级传递依赖**（未直接使用）：png 0.18（MIT OR Apache-2.0）、zune-jpeg 0.5（MIT OR Apache-2.0）、zune-core 0.5（MIT OR Apache-2.0）、moxcms 0.8（BSD-3-Clause OR Apache-2.0）、byteorder-lite 0.1（Unlicense OR MIT）、pxfm 0.2（MIT）、num-traits 0.2（MIT OR Apache-2.0）等（仅 png/jpeg 解码路径，`default-features=false` 关闭多余格式）。引入记录见 DEC-20261221-53。

## 1b. Python sidecar（python/parsers，C；版本与 `python/parsers/pyproject.toml` 精确 pin 一致）

| 依赖 | 版本 | 许可 | 用途 | 引入者 |
|---|---|---|---|---|
| pypdf | 7.4.2 | BSD-3-Clause | PDF 文本层抽取/页数（W4-C1，native sidecar） | C（DEC-20261221-56） |
| python-docx | 1.2.0 | MIT | DOCX 段落/表格/内嵌图读取（W4-C1） | C（DEC-20261221-56） |
| openpyxl | 3.1.5 | MIT | XLSX 按 sheet 读取（W4-C1） | C（DEC-20261221-56） |
| lxml | 5.3.0 | BSD-3-Clause | python-docx 的 XML 解析（传递依赖） | C（DEC-20261221-56） |
| typing_extensions | 4.16.0 | PSF-2.0 | python-docx 的依赖（传递） | C（DEC-20261221-56） |
| et-xmlfile | 2.0.0 | MIT | openpyxl 的依赖（传递） | C（DEC-20261221-56） |

> 以上仅运行在独立 Python sidecar 进程（stdio JSON-RPC），不链接进 Rust 二进制；HTML/CSV 用 Python 标准库（html.parser/csv），不新增依赖。

## 2. 前端（apps/ui，D；版本与 `pnpm-lock.yaml` 一致）

| 依赖 | 版本 | 许可 | 用途 | 引入者 |
|---|---|---|---|---|
| react | 19.3.1 | MIT | UI 框架 | D |
| react-dom | 19.3.1 | MIT | 渲染 | D |
| react-router-dom | 7.18.7 | MIT | 路由（hash 路由，适配 Tauri 生产态 `file://`） | D |
| zustand | 5.1.0 | MIT | 按 tab 分域的状态切片（BAN-21） | D |
| @tauri-apps/api | 2.13.0 | MIT OR Apache-2.0 | `invoke`/`listen`（仅在 `lib/tauri-api`） | D |
| @tauri-apps/plugin-dialog | 2.9.0 | MIT OR Apache-2.0 | 原生文件/文件夹选择对话框（导入文件/文件夹） | A（DEC-20261219-43） |
| vite | 6.4.6 | MIT | 构建与开发服务器（Vite 7 需 Node ≥20.19，故锁 6.x） | D |
| @vitejs/plugin-react | 4.7.0 | MIT | React JSX 转换 | D |
| typescript | 5.7.3（apps/ui）、7.0.2（根） | Apache-2.0 | 类型检查 | D |
| @types/react | 19.3.3 | MIT | React 类型 | D |
| @types/react-dom | 19.3.0 | MIT | ReactDOM 类型 | D |
| eslint | 9.39.5 | MIT | 静态检查（flat config） | D |
| @eslint/js | 9.39.5 | MIT | ESLint 推荐规则集 | D |
| typescript-eslint | 8.74.0 | MIT | TypeScript 规则 | D |
| eslint-plugin-react-hooks | 5.2.0 | MIT | hooks 规则 | D |
| eslint-plugin-react-refresh | 0.4.26 | MIT | 组件热更新导出规则 | D |
| globals | 15.15.0 | MIT | ESLint 全局变量表 | D |
| vitest | 3.2.7 | MIT | 单元测试 | D |
| @playwright/test | 1.65.2 | Apache-2.0 | E2E（W5-D1 实跑；Chromium 由 `playwright install chromium` 安装，不入库） | D |

> 版本取自 `pnpm-lock.yaml`（2026-12-05，PD-02 落地）；升级依赖须同步本表并写 DEC（BAN-20）。


## 3. Phase-1 计划引入（Rust，需在引入前确认许可并补 DEC）

| 依赖 | 计划用途 | 引入者 | 许可（待确认） |
|---|---|---|---|
| walkdir | 目录遍历（`crates/fs`） | C | 待确认 |
| reqwest | LLM HTTP 客户端（`crates/llm`，0.12 rustls-tls，已确认，DEC-20261219-47） | B | MIT OR Apache-2.0 |
| image | 图片解码（`crates/pipeline`） | B | 已引入（0.25，MIT OR Apache-2.0，见 §1，DEC-20261221-53） |

### 1c. 便携包内嵌 Python 运行时（W6）

| 组件 | 版本 | 许可 | 用途 |
|---|---|---|---|
| Python（内嵌运行时，Windows embeddable 3.12.1） | 3.12.1（python.org `python-3.12.1-embed-amd64.zip`，约 11MB；解压后放进便携包 `resources\python\`） | PSF-2.0 | 文档解析 sidecar 的 Python 解释器；随包一起去重分发（W6，DEC-20261227-69） |

## 4. 打包与运行时

| 组件 | 版本 | 许可 | 用途 |
|---|---|---|---|
| Qdrant | 1.20.4（Windows x64 `qdrant.exe`，90,550,784 B；W5-A1 便携包 `resources/qdrant/bin/`，首次启动复制到 `<app_data>/qdrant/bin/`） | Apache-2.0 | 向量库进程（手写 HTTP REST 通道；不引入 qdrant-client） |
| MinerU | 随 sidecar 分发（版本由 C 定） | AGPL-3.0 | PDF/Office 解析（独立进程、只经 JSON-RPC 调用） |
| ONNX Runtime（onnxruntime 动态库） | 1.17.3（Windows x64 `onnxruntime.dll`，10,953,136 B；与 `ort` 的 `api-17` 对齐；W5-A1 便携包放在 exe 同目录，运行时写 `ORT_DYLIB_PATH`） | MIT | 文本/图片嵌入推理（`crates/pipeline`，DEC-20261211-34/48/53；DEC-20261226-61） |
| ONNX 嵌入模型（W1 占位） | `hash-project-64-768-v1`（自产，见 `crates/pipeline/models/generate_text_projection.py`） | 本项目许可 | 仅用于跑通 ONNX 通路/兼容测试，生产装配已停用（DEC-20261219-48） |
| ONNX 嵌入模型（W3 语义，默认） | `distiluse-base-multilingual-cased-v2-int8`：`Xenova/distiluse-base-multilingual-cased-v2` 的 int8 量化导出（源模型 `sentence-transformers/distiluse-base-multilingual-cased-v2`，Apache-2.0）；`model_quantized.onnx`（135,317,281 B，SHA-256 `1724c10b…72bf`）+ `vocab.txt`（995,526 B，SHA-256 `fe0fda7c…310c`） | Apache-2.0 | 多语种文本语义嵌入（768 维，`crates/pipeline`，DEC-20261219-48）；**不入库**，由 `scripts/fetch-embedding-model.ps1` 下载校验 |
| ONNX 图片模型（W4 以文搜图，默认） | `multilingual-clip-vit-b32-int8`（512 维共享空间）：文本塔 `sentence-transformers/clip-ViT-B-32-multilingual-v1`（Apache-2.0；ONNX 导出 `canavar/clip-ViT-B-32-multilingual-v1-ONNX`，`text_model.onnx` 540,650,752 B，SHA-256 `7f3129e7…bbeb` + `vocab.txt` 995,526 B，SHA-256 `fe0fda7c…310c`）；视觉塔 OpenAI CLIP ViT-B/32（MIT；`Xenova/clip-vit-base-patch32` 的 `vision_model_quantized.onnx` 89,117,001 B，SHA-256 `583fd111…9299`） | Apache-2.0（文本塔）+ MIT（视觉塔 CLIP 权重） | 图片向量化与中文/多语种以文搜图（`crates/pipeline`，DEC-20261221-53）；**不入库**，由 `scripts/fetch-embedding-model.ps1` 下载校验到 `<app_data>/models/multilingual-clip-vit-b32/` |

> MinerU 为 AGPL：以**独立进程 + 进程间协议**方式使用，不链接进 Rust 二进制；如未来改为链接，
> 必须重开 DEC 评估对本项目许可（MIT OR Apache-2.0）的影响。
>
> **W5-A1 便携包随包组件复核（2026-12-26）**：`PerKnowBase.exe`（本项目 MIT OR Apache-2.0）+ `onnxruntime.dll` 1.17.3（MIT）+ `resources/qdrant/bin/qdrant.exe` 1.20.4（Apache-2.0）+ `resources/models/**`（文本塔/视觉塔许可与上表一致）。
> 这些二进制与模型**不入库**，由 `scripts/package-windows.ps1` 从本机缓存（`.tmp/ort-win`、`.tmp/qdrant-dist`、`.tmp/appdata/models`）或环境变量指定的路径暂存；包内 `resources/manifest.json` 记录每个文件的 size + SHA-256。
> Python sidecar（pypdf/python-docx/openpyxl/lxml 等，§1b）与 MinerU 不在便携包内：W4 支持格式走 native 解析（`crates/pipeline`），不链接 MinerU。
> W6 便携包内嵌 Python 运行时（python-3.12.1-embed-amd64，PSF-2.0）及解析依赖（§1b 同版本：pypdf/python-docx/openpyxl/lxml/et_xmlfile/typing_extensions，装进 `resources/python/Lib/site-packages`）+ `perknow_parsers` 源码包（本项目许可）；共 6 个 Python 依赖随包分发。
> 许可复核结论：§1 Rust、§1b Python、§2 前端、§4 运行时表均无缺失条目；`qdrant-client` 从未引入（已从计划表删除）。
