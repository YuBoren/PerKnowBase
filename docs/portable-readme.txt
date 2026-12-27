PerKnowBase {{VERSION}} — Windows x64 便携包

━━ 一、启动 ━━
解压到任意可写目录后：
  · 推荐：双击本包的 “启动 PerKnowBase.cmd”（把 exe 复制到 %LOCALAPPDATA%\PerKnowBase 以普通完整性启动，资源仍指向本包目录）；
  · 或：把包解压到普通目录（如 D:\PerKnowBase\）后双击 PerKnowBase.exe。
本包已包含：ONNX Runtime 1.17.3、Qdrant 1.20.4、嵌入模型（文本 distiluse + 图片 CLIP）、内嵌 Python 3.12 运行时与文档解析组件（pypdf / python-docx / openpyxl / lxml），无需另装 Python 或其它运行库。
首次启动会把随包的 qdrant.exe 复制到数据目录的 qdrant\bin\（约 90MB），之后启用向量检索通道。

━━ 二、双击 exe 没反应 / 被 Windows 提示拦截怎么办 ━━

情况 A：Windows Defender SmartScreen 提示“Windows 已保护你的电脑”
  本便携包未做代码签名（代码签名需要向受信任 CA 购买证书）。从网上传输/下载的 zip 会带“来自其他计算机”标记，所以会被提示。
  确认来源可信、SHA-256 一致后：
    1) 解压前在 zip 上右键 → 属性 → 勾选“解除锁定” → 确定；或 PowerShell：Unblock-File .\PerKnowBase-{{VERSION}}-win-x64.zip
    2) 双击 exe 若仍提示：点“更多信息” → “仍要运行”。
    3) 校验：Get-FileHash .\PerKnowBase-{{VERSION}}-win-x64.zip -Algorithm SHA256 与发布方数值一致。

情况 B：点了“仍要运行”后仍没有任何界面（或者只有“以管理员身份运行”才能打开）
  原因：解压目录带“低完整性级别”（Low Mandatory Level）。常见于受限的仓库/下载目录；用 icacls <目录> 可以看到 “Mandatory Label\Low Mandatory Level”。
        exe 会继承该级别，低完整性进程无法创建 WebView2 窗口 → 看起来“没反应”；管理员身份绕过限制所以能启动。这不是 SmartScreen，也不是程序损坏。
  解决（任选其一）：
    1) 双击本包自带的 “启动 PerKnowBase.cmd”——它把 exe 复制到 %LOCALAPPDATA%\PerKnowBase\ 以普通完整性启动，模型/资源仍使用本包目录；
    2) 把整个包解压到普通目录（如 D:\PerKnowBase\ 或 %USERPROFILE%\PerKnowBase\，不要放在带 Low 标签的目录/仓库目录）后双击 PerKnowBase.exe；
    3) 临时用：右键 exe → 以管理员身份运行（可用但不推荐长期这样）。
提示：脚本无法绕过 SmartScreen；要彻底消除 SmartScreen 提示，只能由发布方使用受信任的代码签名证书签名 exe。

━━ 三、目录说明：<app_data> 到底是什么 ━━
本说明中的 <app_data> 指“应用数据目录”，Windows 上默认是：
    %APPDATA%\com.perknowbase.desktop
  即 C:\Users\<你的用户名>\AppData\Roaming\com.perknowbase.desktop
  （%APPDATA% = Roaming；不是 %LOCALAPPDATA%。两者不是同一个目录。）
可以在启动前用环境变量 PERKNOW_APP_DATA 改成任意可写目录，例如：
    set PERKNOW_APP_DATA=D:\PerKnowBaseData
    PerKnowBase.exe
self-check.cmd 会把 PERKNOW_APP_DATA 设为 <本包解压目录>\data。
数据目录内容：app.sqlite3（应用库）、kbs\（知识库副本与索引）、models\、qdrant\bin\、logs\、tmp\。

━━ 四、模型：随包位置、瘦包补模型所需格式 ━━
完整包已自带模型（resources\models\...），无需任何配置。
使用瘦包（-NoModels）或更换模型时，把模型放到 <app_data>\models\ 下（默认数据目录见第三节），或放到任意目录并设置环境变量：
  A) 文本嵌入模型目录：<app_data>\models\distiluse-base-multilingual-cased-v2\
       - model_quantized.onnx：BERT 风格 WordPiece 文本编码器（ONNX）；输入必须含 input_ids、attention_mask（int64 [batch, seq]）；输出 last_hidden_state [batch, seq, 768]（应用做 attention-mask 加权平均池化 + L2 归一化）；默认 768 维、int8 量化。
       - vocab.txt：WordPiece 词表（BERT 格式，每行一个 token）。
     自定义目录/模型：PKE_EMBED_MODEL_DIR=<目录>  PKE_EMBED_MODEL_ID=<模型标识>  PKE_EMBED_DIM=<输出维度>
  B) 图片/跨语种模型目录：<app_data>\models\multilingual-clip-vit-b32\
       - vision_model_quantized.onnx：CLIP 视觉塔；输入 pixel_values（float32 [batch, 3, 224, 224]）；输出 512 维图片向量。
       - text_model.onnx：多语种 CLIP 文本塔；输入 input_ids、attention_mask；第 2 个输出 sentence_embedding 为 512 维文本向量（与图片同一空间）。
       - vocab.txt：WordPiece 词表。
     自定义：PKE_IMAGE_MODEL_DIR=<目录>  PKE_IMAGE_MODEL_ID=<模型标识>
  - 以上文件必须齐全；缺失或与声明维度不符时应用会明确报错（不会退化）。
  - 默认模型来源与校验：仓库 scripts/fetch-embedding-model.ps1（校验 SHA-256）；若在离线机器上，可把完整包 resources\models\ 下两个目录复制到 <app_data>\models\。
  - 模型文件较大：文本模型约 135MB；图片模型约 600MB。

━━ 五、自检与常见问题 ━━
自检：双击 self-check.cmd（或 PerKnowBase.exe --self-check --self-check-out self-check.json）。
  退出码 0=通过，2=资源/模型不可用；JSON 报告包含 model_id、dim、supports_images、probe_dim、qdrant_present 等。
常见问题：
  - 启动报 embedding model is unavailable / MODEL_NOT_READY → 模型目录/文件缺失或目录不对（见第四节）。
  - 只能 BM25 检索、没有向量命中 → <app_data>\qdrant\bin\qdrant.exe 不存在（完整包首次启动会自动复制；也可手动放入）。
  - Windows 启动报 WebView2 error 0x8000FFFF → 设置可写目录后重试：set WEBVIEW2_USER_DATA_FOLDER=%LOCALAPPDATA%\PerKnowBase\webview2
  - 第一次以文搜图/选“图片/全部”会慢约 2-3 秒 → CLIP 图片塔按需首次加载，之后为热态。
  - 修改知识库高级配置（分块策略等）后需按提示“立即重建索引”才会用于检索。

━━ 六、环境变量（在“命令提示符”里 set 变量=值 后启动） ━━
  PERKNOW_APP_DATA=<目录>            数据目录（默认 %APPDATA%\com.perknowbase.desktop）
  ORT_DYLIB_PATH=<dll> 或 PERKNOW_ORT_DYLIB=<dll>   ONNX Runtime 动态库（默认用 exe 同目录 onnxruntime.dll）
  PKE_EMBED_MODEL_DIR / PKE_IMAGE_MODEL_DIR   自定义文本/图片模型目录
  PKE_EMBED_MODEL_ID / PKE_EMBED_DIM / PKE_IMAGE_MODEL_ID   自定义模型标识 / 文本维度（默认 768 / CLIP 512）
  PERKNOW_RESOURCES_DIR=<目录>       随包资源根（默认 <exe目录>\resources）
  WEBVIEW2_USER_DATA_FOLDER=<目录>   WebView2 用户数据目录（启动异常时可指定）
  PERKNOW_PARSERS_PYTHONPATH=<目录>  高级：改用指定的 perknow_parsers 源码目录（覆盖随包 Python）

━━ 七、文档解析由什么完成 ━━
文档解析运行在独立的本机子进程中：本包内嵌 Python 3.12 运行时（resources\python\）与解析组件 perknow_parsers（pypdf/python-docx/openpyxl/lxml）。
支持格式：txt、md、json、代码文件、ipynb、pdf、docx、html、csv、xlsx、图片（png/jpg）。
本应用不使用也不包含 MinerU 解析引擎（第三方 PDF/文档解析工具，AGPL-3.0 许可）。

━━ 八、许可 ━━
PerKnowBase 代码：MIT OR Apache-2.0；ONNX Runtime：MIT；Qdrant：Apache-2.0；
distiluse-base-multilingual-cased-v2：Apache-2.0；multilingual-clip-vit-b32（CLIP ViT-B/32 视觉塔 + clip-ViT-B-32-multilingual-v1 文本塔）：Apache-2.0 / MIT；
内嵌 Python 3.12：PSF-2.0；pypdf：BSD-3-Clause；python-docx：MIT；openpyxl：MIT；lxml：BSD-3-Clause；et_xmlfile：MIT；typing_extensions：PSF-2.0。
第三方清单见项目仓库 LICENSES/THIRD-PARTY.md。
