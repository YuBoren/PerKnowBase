# PerKnowBase

本地优先、离线可用的个人语义知识库桌面应用：把本地文件夹变成可检索的知识库（副本隔离），支持多格式解析、混合检索（BM25 + 向量）、以文搜图、总结 / 测试 / 极简三种检索模式、检索历史、增量同步、导入导出与本地 LLM（OpenAI 兼容接口）。

- 桌面壳：Tauri 2 + Rust（`apps/desktop/src-tauri`）
- 前端：React 19 + TypeScript（`apps/ui`）
- 解析 sidecar：Python（`python/parsers`，独立进程，stdio JSON-RPC）
- 契约版本：0.1.7；测试数据与验收证据见 [docs/w6-acceptance-report.md](docs/w6-acceptance-report.md)

---

## 1. 环境要求

| 依赖 | 版本 | 说明 |
|---|---|---|
| Rust | stable（`rustup`） | 工具链由 `rust-toolchain.toml` 固定（含 rustfmt、clippy） |
| Node.js / pnpm | Node ≥ 20，pnpm 9.12 | `corepack enable` 或 `npm i -g pnpm@9.12.0` |
| Python | ≥ 3.11（实测 3.12） | 安装解析依赖：`python -m pip install -e python/parsers`（PDF/docx/xlsx 必需） |
| PowerShell 7（`pwsh`） | 7+ | 运行 `scripts/*.ps1`（Windows 自带 5.1 也可；Linux 需安装 pwsh） |

**Windows 额外要求**：Microsoft C++ Build Tools（Desktop development with C++）；WebView2 Runtime（Windows 11 自带，Win10 安装 Evergreen Runtime）。
**Linux（Ubuntu 22.04/24.04）额外要求**：

```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
  patchelf libxdo-dev libssl-dev build-essential
```

运行时资源（不入库，首次运行前准备）：

| 资源 | 版本 | 获取方式 |
|---|---|---|
| ONNX Runtime 动态库 | **1.17.3** | 下载后设 `ORT_DYLIB_PATH`（见下） |
| 文本嵌入模型 distiluse | int8 768 维，约 135 MB | `pwsh scripts/fetch-embedding-model.ps1` 自动下载并校验 SHA-256 |
| 图片/跨语种模型 CLIP | int8 512 维，约 602 MB | 同上 |
| Qdrant（可选） | 1.20.4 | 放进 `<app_data>/qdrant/bin/`；缺失时自动退化为 BM25-only |

---

## 2. Windows：编译、运行、打包

```powershell
# 1) 前端与解析依赖（仓库根目录）
pnpm install
pnpm --dir apps/ui build
python -m pip install -e python/parsers

# 2) 下载模型（默认放到 <repo>\.tmp\appdata\models）
pwsh -NoProfile -File scripts\fetch-embedding-model.ps1

# 3) ONNX Runtime 1.17.3：解压 onnxruntime-win-x64-1.17.3.zip 到 .tmp\ort-win\（脚本会自动找 lib\onnxruntime.dll）
#    或手动设置：$env:ORT_DYLIB_PATH = "C:\path\onnxruntime.dll"

# 4) 本地开发运行（构建 UI + debug exe，复制到 %LOCALAPPDATA%\PerKnowBase 并以普通完整性启动）
powershell -ExecutionPolicy Bypass -File scripts\run-desktop.ps1
```

> 也可直接 `cargo run -p perknow-desktop`（先执行 `pnpm --dir apps/ui build`），但普通模式验收请用 `run-desktop.ps1`（避免低完整性导致的打开文件/AppData 权限问题）。

### 打包（便携包）

```powershell
# 完整便携包（含 ORT 1.17.3 + Qdrant + 两个模型）+ 自检冒烟
powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1 -Smoke

# 瘦包（不含模型；首次运行前把模型放到 <app_data>\models\ 或设 PKE_EMBED_MODEL_DIR / PKE_IMAGE_MODEL_DIR）
powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1 -NoModels

# 其它开关：-SkipBuild（复用 target\release\perknow-desktop.exe）、-OutDir <dir>、-Version <ver>
```

产物：`dist/PerKnowBase-<version>-win-x64.zip`（含 `PerKnowBase.exe`、`onnxruntime.dll`、`resources/qdrant`、`resources/models`、`resources/manifest.json`、`self-check.cmd`、`README.txt`）。

便携包还内嵌 `resources/python/`（Python 3.12 运行时 + `perknow_parsers` 及解析依赖），**无需另装 Python**。`<app_data>` 指应用数据目录，Windows 默认 `%APPDATA%\com.perknowbase.desktop`（即 `C:\Users\<用户名>\AppData\Roaming\com.perknowbase.desktop`，**不是** `%LOCALAPPDATA%`），可用 `PERKNOW_APP_DATA` 覆盖。便携包未做代码签名：若被 SmartScreen 拦截，先 `Unblock-File` zip 再解压，或点“更多信息 → 仍要运行”；若解压目录带 Low Mandatory Level（exe 会继承低完整性，WebView2 无法建窗 → 双击无反应、仅管理员能启动），请双击包内 `启动 PerKnowBase.cmd`（复制 exe 到 `%LOCALAPPDATA%\PerKnowBase` 以普通完整性启动）或解压到普通目录；完整说明（含模型格式、环境变量、排错）见包内 `README.txt`（模板 [docs/portable-readme.txt](docs/portable-readme.txt)）。
**安装/使用**：解压后双击 `PerKnowBase.exe` 即可（免安装）。首次启动会把 `qdrant.exe` 复制到用户数据目录；可用 `self-check.cmd` 做自检（退出码 0 表示通过）。
如需指定数据目录：`set PERKNOW_APP_DATA=<可写目录>` 后再启动。

---

## 3. Linux：编译与运行

```bash
# 1) 系统依赖见上（apt-get 一行）
# 2) 前端与解析依赖
pnpm install
pnpm --dir apps/ui build
python -m pip install -e python/parsers

# 3) 运行时资源：模型（可用 PowerShell 7，或按脚本里的 URL/SHA-256 手动下载）
export PERKNOW_APP_DATA="$HOME/.local/share/com.perknowbase.desktop"
pwsh scripts/fetch-embedding-model.ps1

# ONNX Runtime 1.17.3（Linux x64）
curl -fsSL -o /tmp/onnxruntime.tgz \
  https://github.com/microsoft/onnxruntime/releases/download/v1.17.3/onnxruntime-linux-x64-1.17.3.tgz
mkdir -p .ort && tar -xzf /tmp/onnxruntime.tgz --strip-components=1 -C .ort
export ORT_DYLIB_PATH="$PWD/.ort/lib/libonnxruntime.so"

# 4) Qdrant（可选，启用向量通道）：下载 Linux 版二进制并放到：
#    $PERKNOW_APP_DATA/qdrant/bin/qdrant  （chmod +x）

# 5) 构建并运行（需要图形桌面环境：X11 或 Wayland）
pnpm --dir apps/ui build
cargo run --release -p perknow-desktop
```

- 目前 **Linux 未提供官方安装包**（无 deb/AppImage），请按上面从源码构建运行；`rust (ubuntu-latest)` CI 覆盖编译与测试，桌面实机验收以 Windows 为主。
- macOS 未验证，不在本阶段支持范围。
- Linux 上也可用 `pwsh` 跑 `scripts/validate-contracts.ps1` 等校验脚本；没有 `pwsh` 时可跳过。

---

## 4. 使用指南

1. **新建/打开知识库**：进入“知识库管理” → 新建知识库并选择来源文件夹。应用会把原文件夹**复制一份副本**到 `<app_data>/kbs/<kb_id>/`，原文件夹不会被修改。
2. **添加/同步文件**：可在“知识依据”浏览页增删/移动/打开文件；打开知识库后文件监听（`notify`）会自动同步外部资源管理器中的增删改，也可手动刷新。单文件变更通常秒级完成（≤30s 预算）。
3. **检索**：在检索工作区选择模式：
   - **极简**：返回命中片段、分数、文件与行号/页码/图片定位，可点击跳转预览；
   - **总结**：调用已配置的 LLM 生成带引用的回答（未配置/失败时自动降级）；
   - **测试**：输出可复制的 RAG 提示词包。
   最多 5 个标签页并行检索，各自保留查询/模式/结果；检索历史自动记录，可在历史页筛选与“复现”。
4. **类型筛选**：新标签默认 **“文本”**；要检索图片/以文搜图，把类型筛选切到 **“全部”** 或 **“图片”**。CLIP 图片塔延迟加载：首次图片操作约多等 2–3 秒，之后为热态。
5. **配置 LLM（可选）**：设置 → LLM → provider 选 `openai_compat`，填 base_url / model / API Key，并启用。API Key 存入系统凭据库，不会写入导出配置。
   - 本地模型示例：`base_url = http://localhost:8080/v1`，model 用 `/v1/models` 返回的 id（如 `qwen3-5-4B-Q4_K_M.gguf`）。本地无鉴权的服务可填任意非空占位 Key。带“思考”输出的模型建议把 `max_tokens` 设为 ≥512。
6. **导入 / 导出**：知识库导出为 ZIP（含副本、索引快照、元数据、manifest），可导入恢复；设置也可导出/导入（不含密钥）。
7. **其它设置**：存储位置、历史上限、混合检索权重、RRF、返回条数、预览字符数、分块策略（改分块需重建索引：`kb_rebuild`）。

---

## 5. 环境变量（常用）

| 变量 | 作用 |
|---|---|
| `PERKNOW_APP_DATA` | 指定应用数据目录（默认 `%APPDATA%\com.perknowbase.desktop` / `~/.local/share/com.perknowbase.desktop`） |
| `ORT_DYLIB_PATH` 或 `PERKNOW_ORT_DYLIB` | ONNX Runtime 1.17.3 动态库路径（便携包自动用 exe 旁的 `onnxruntime.dll`） |
| `PKE_EMBED_MODEL_DIR` / `PKE_IMAGE_MODEL_DIR` | 覆盖文本 / 图片模型目录（默认 `<app_data>/models/<name>`，便携包回退到 `resources/models/<name>`） |
| `PKE_EMBED_MODEL_ID` / `PKE_EMBED_DIM` / `PKE_IMAGE_MODEL_ID` | 声明自定义模型的 id / 文本维度（默认 distiluse 768 + CLIP 512）；输出维度不一致会报错 |
| `WEBVIEW2_USER_DATA_FOLDER` | Windows：WebView2 用户数据目录（启动报 `0x8000FFFF` 时指向一个可写目录） |
| `PERKNOW_RESOURCES_DIR` | 便携包资源根目录（默认 `<exe 目录>/resources`） |
| `PKE_LLM_BASE_URL` / `PKE_LLM_MODEL` / `PKE_LLM_API_KEY` | 仅开发兜底（正式配置在设置页；密钥建议走设置页凭据库） |

应用数据目录（`<app_data>`）大致内容：`app.sqlite3`（应用库）、`kbs/<kb>/`（知识库副本、`kb.sqlite3`、索引）、`models/`、`qdrant/bin/`、`logs/`、`tmp/`。

---

## 6. 测试与质量门禁

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm --dir apps/ui typecheck && pnpm --dir apps/ui lint && pnpm --dir apps/ui test
python -m unittest discover -s python/parsers/tests -t python/parsers -v
pnpm --dir apps/ui test:e2e          # 需先：pnpm --dir apps/ui exec playwright install chromium（mock IPC 的 UI E2E）

# 契约/边界/迁移/许可校验（Linux 用 pwsh）
pwsh -NoProfile -File scripts/validate-contracts.ps1
pwsh -NoProfile -File scripts/check-deps.ps1
pwsh -NoProfile -File scripts/check-boundaries.ps1
pwsh -NoProfile -File scripts/check-migrations.ps1
pwsh -NoProfile -File scripts/check-licenses.ps1
```

性能基准（需要 `ORT_DYLIB_PATH`、`PKE_EMBED_MODEL_DIR`、`PKE_IMAGE_MODEL_DIR`、`PKE_QDRANT_BIN`）：`pwsh bench/run-perf.ps1`；真实窗口启动/空闲内存：`pwsh bench/measure-window.ps1`。详见 [bench/README.md](bench/README.md) 与 [docs/w6-acceptance-report.md](docs/w6-acceptance-report.md)。

---

## 7. 常见问题

| 现象 | 处理 |
|---|---|
| 启动报 `embedding model is unavailable` / `MODEL_NOT_READY` | 模型未下载或缺文件：运行 `scripts/fetch-embedding-model.ps1`，或设置 `PKE_EMBED_MODEL_DIR` / `PKE_IMAGE_MODEL_DIR`（应用不降级到占位模型） |
| 向量检索不生效 / 只有 BM25 | 没有 Qdrant：把 `qdrant(.exe)` 放到 `<app_data>/qdrant/bin/`（Windows 也可直接使用已含 Qdrant 的便携包） |
| Windows 启动报 `WebView2 error 0x8000FFFF` | 设 `WEBVIEW2_USER_DATA_FOLDER` 到一个可写目录（如 `%LOCALAPPDATA%\PerKnowBase\webview2`）后重试 |
| 首次以文搜图/检索图片较慢 | 正常：CLIP 图片塔（约 600MB）首次使用时才加载（约 2–3s），之后复用；纯文本检索不受影响 |
| 首次打开旧库/升级后首次检索慢 | 首次检索会触发向量索引自动重建（旧 collection 布局/模型维度变化）与模型/Qdrant 预热，后续变快 |
| 改了分块策略没有生效 | 分块/嵌入配置变更需要执行重建（`kb_rebuild`，界面在知识库高级设置中） |
| PowerShell 5.1 下脚本乱码/报错 | 用 `pwsh` 7；Windows 脚本需保留 UTF-8 BOM（修改脚本时注意） |

---

## 8. 目录与延伸阅读

```
apps/desktop/src-tauri/   Tauri 壳：命令注册、DTO、事件转发、装配（Rust）
apps/ui/                  React 前端（检索工作区、知识依据、历史、设置、知识库管理）
crates/                   Rust workspace：contracts / core / storage / kb / settings / pipeline / index / search / llm / history / fs / sync
python/parsers/           解析 sidecar（txt/md/pdf/docx/xlsx/html/csv/json/code/图片）
scripts/                  模型下载、打包、校验、启动脚本
bench/                    性能基准（run-perf.ps1、measure-window.ps1）
tests/                    e2e（Playwright mock）与集成测试
contracts/                接口 / 数据模型 / 架构边界契约（0.1.7）
docs/                     验收报告、追溯矩阵、项目结构、手动验收清单
```

- [STATUS.md](STATUS.md) — 当前进度、下一步、风险
- [docs/w6-acceptance-report.md](docs/w6-acceptance-report.md) — 验收报告（NFR 实测、未达标/未验证项、手动清单）
- [docs/project-structure.md](docs/project-structure.md) — 目录/模块职责
- [contracts/README.md](contracts/README.md) — 契约与变更流程
- [decisions.md](decisions.md) — 设计决策日志
- [AGENTS.md](AGENTS.md) — 协作约定与运行约定（§11）

## 9. 许可

项目代码以 **MIT OR Apache-2.0** 许可。第三方依赖、模型与随包组件（ONNX Runtime、Qdrant、distiluse、CLIP 等）的许可与版本见 [LICENSES/THIRD-PARTY.md](LICENSES/THIRD-PARTY.md)。
