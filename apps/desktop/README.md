# apps/desktop（Tauri 壳，A）

> 目录结构与规则见 [`docs/project-structure.md`](../../docs/project-structure.md) §4.1；命令清单见 [`contracts/interface-contracts.md`](../../contracts/interface-contracts.md) §4。

## 1. 职责

只做四件事：**参数反序列化 → 调 L3 服务 trait → `AppError` 映射 → 返回 DTO**。
不写解析、分块、拼 prompt、算 hash、重试编排（BAN-06），也不直接依赖 `qdrant-client`/`rusqlite`/`tantivy`/`ort`。

## 2. 目录

```
src-tauri/
├─ Cargo.toml
├─ build.rs                 # tauri_build::build()
├─ tauri.conf.json          # 窗口、CSP、bundle
├─ capabilities/default.json# 最小权限：仅 core:default
├─ icons/                   # 占位图标（发布前替换为正式素材）
└─ src/
   ├─ main.rs               # 进程入口（windows_subsystem 属性）
   ├─ lib.rs                # Builder、setup 装配服务、invoke_handler 注册、run
   ├─ services.rs           # 装配：AppPaths、app.sqlite3、SettingsService、KbService
   ├─ commands/
   │  ├─ mod.rs             # 命令模块入口（A 独占）：注册说明与模块声明
   │  ├─ table.rs           # 39 条命令的清单（name/owner/status），供校验脚本比对
   │  ├─ app_info.rs        # 版本与契约版本
   │  ├─ kb.rs              # kb_list/kb_create/kb_open/kb_close/kb_switch/kb_delete
   │  └─ settings.rs        # settings_get/update(app|kb)、settings_export/import
   ├─ dto/
   │  ├─ mod.rs             # DTO 规则（deny_unknown_fields）
   │  ├─ kb.rs              # {kb_id}、{kb_id, keep_export?}
   │  └─ settings.rs        # {kb_id, patch}、{json}、{provider, secret}
   ├─ error.rs              # AppError → 前端结构（1:1，字段已在契约层定义）
   ├─ events.rs             # EventSink 实现：唯一 emit 点
   └─ state.rs              # 预留：在途操作与会话状态（打开中的库由 KbService 持有）
```

## 3. 命令新增流程

1. 先改 `contracts/interface-contracts.md` §4 + `crates/contracts`（MINOR/MAJOR 按 `contracts/README.md` §2）；
2. 在 `commands/table.rs` 增一行 `CommandSpec`（`status: Pending`）；
3. 实现 `commands/<域>.rs`（DTO 放 `dto/`），在 `lib.rs` 的 `.invoke_handler(tauri::generate_handler![...])` 里加一行，状态改 `Implemented`；
4. 跑 `pwsh scripts/validate-contracts.ps1`（会比对文档表与 `table.rs`）；
5. 由 D 跑 `scripts/gen-types` 重新生成 `apps/ui/src/lib/tauri-api`（生成物禁止手改，BAN-08）。

## 4. 权限

`capabilities/default.json` 只给 `core:default`。文件打开/资源管理器不通过 `shell`/全量 `fs` 插件，
而是由 `crates/fs` 调 OS API（`contracts/architecture-boundaries.md` §6）。新增权限必须在 PR 说明原因并同步本文件。

## 5. 本地运行

```powershell
pnpm --dir apps/ui install   # 前端依赖（D 维护）
pnpm dev                     # 起 Vite + Tauri
cargo run -p perknow-desktop # 只跑 Rust 侧（需要 apps/ui 的 devUrl 或 dist）
```

## 6. Phase-1 / W1 状态

- 已注册 13 条命令：`app_info`、6 条 `kb_*`、6 条 `settings_*`（清单以 `commands/table.rs` 为准，其余 26 条为 `Pending`）。
- 启动时在 `setup` 里：解析 `<app_data>` → 建 `kbs/logs/tmp` 目录 → 打开 `app.sqlite3`（跑迁移）→ 装配设置/知识库服务。
- 事件：`kb://changed`（打开、建库完成）、`kb://op-done`（建库/删除的成功与失败）。
- 全部 40 条契约命令已注册并接通（含 W3 的 `history_*`/`llm_probe`、W4 的 `settings_set_llm_secret`/`kb_merge`/`kb_rebuild`；W5 的 `kb_cancel_op` 复用取消转发，无新增命令/DTO）。

## 7. 打包与随包资源（W5-A1）

- 便携包：`powershell -ExecutionPolicy Bypass -File scripts/package-windows.ps1 [-Smoke] [-NoModels]` → `dist/PerKnowBase-<ver>-win-x64.zip`。
  布局：`PerKnowBase.exe` + `onnxruntime.dll`（exe 同目录）+ `resources/qdrant/bin/qdrant.exe` + `resources/models/<name>/**` + `resources/manifest.json`（size+sha256）+ `self-check.cmd` + `README.txt`。
- 应用侧解析顺序（`src/services.rs`）：
  - 模型目录：`PKE_EMBED_MODEL_DIR`/`PKE_IMAGE_MODEL_DIR` → `<app_data>/models/<name>` → 随包 `resources/models/<name>`；
  - ORT：`PERKNOW_ORT_DYLIB`/`ORT_DYLIB_PATH` → exe 同目录 `onnxruntime.dll` → `resources/onnxruntime.dll`（`ensure_bundled_ort` 写入 `ORT_DYLIB_PATH`）；
  - Qdrant：首次启动 `seed_qdrant` 把随包 `resources/qdrant/bin/qdrant.exe` 复制到 `<app_data>/qdrant/bin/`（`IndexStore::with_qdrant_if_installed` 的固定探测位置）。
- 自检：`PerKnowBase.exe --self-check [--self-check-out <file>]`（不启动窗口；真正加载 ORT+文本/图片模型并写 JSON 报告；退出码 0 通过 / 2 不可用）。
- 资源与模型不入库；详见 `scripts/README.md` 的打包小节与 DEC-20261226-61。
