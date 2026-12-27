import { useCallback, useEffect, useState } from "react";

import { toAppError } from "../../lib/errors";
import { useAppStore } from "../../lib/store/app-store";
import { commands } from "../../lib/tauri-api";
import type { AppError, ChunkStrategy, KbSettings, RebuildReasonDetail } from "../../lib/tauri-api";

const STRATEGIES: ReadonlyArray<{ value: ChunkStrategy; label: string; hint: string }> = [
  {
    value: "recursive",
    label: "递归切分（默认）",
    hint: "按段落 → 换行 → 固定长度递归切分；当前版本唯一实际生效的切分策略。",
  },
  {
    value: "semantic",
    label: "语义切分",
    hint: "按语义边界切分；当前版本与递归切分等价（仅记录策略偏好）。",
  },
  {
    value: "parent_child",
    label: "父子分块",
    hint: "小块用于检索、大块提供上下文；当前版本与递归切分等价（仅记录策略偏好）。",
  },
  {
    value: "ast",
    label: "AST 感知",
    hint: "按语法树切分代码；当前版本与递归切分等价（仅记录策略偏好）。",
  },
];

/** 当前知识库的 W4 高级配置：分块策略/嵌入信息；保存后需要时触发 kb_rebuild。 */
export function KbAdvancedSettings() {
  const kbId = useAppStore((state) => state.kbId);
  const [settings, setSettings] = useState<KbSettings | null>(null);
  const [strategy, setStrategy] = useState<ChunkStrategy>("recursive");
  const [maxChars, setMaxChars] = useState("800");
  const [overlapChars, setOverlapChars] = useState("120");
  const [codeAware, setCodeAware] = useState(true);
  const [saving, setSaving] = useState(false);
  const [rebuilding, setRebuilding] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [pendingRebuild, setPendingRebuild] = useState<RebuildReasonDetail[] | null>(null);
  const [showEmbeddingHelp, setShowEmbeddingHelp] = useState(false);

  const load = useCallback(async () => {
    if (!kbId) {
      setSettings(null);
      return;
    }
    try {
      const current = await commands.settings_get_kb({ kb_id: kbId });
      setSettings(current);
      setStrategy(current.chunk.strategy);
      setMaxChars(String(current.chunk.max_chars));
      setOverlapChars(String(current.chunk.overlap_chars));
      setCodeAware(current.chunk.code_aware);
      setError(null);
    } catch (failure) {
      setError(toAppError(failure));
    }
  }, [kbId]);

  useEffect(() => {
    void load();
  }, [load]);

  async function save() {
    if (!kbId) {
      return;
    }
    const max = Number(maxChars);
    const overlap = Number(overlapChars);
    if (!Number.isInteger(max) || max <= 0) {
      setError({ code: "SETTINGS_INVALID", message: "单块最大字符数需为正整数。", details: null, retryable: false, correlation_id: "", user_message_key: "error.settings.invalid" });
      return;
    }
    if (!Number.isInteger(overlap) || overlap < 0 || overlap >= max) {
      setError({ code: "SETTINGS_INVALID", message: "重叠字符数需为非负整数且小于单块最大字符数。", details: null, retryable: false, correlation_id: "", user_message_key: "error.settings.invalid" });
      return;
    }
    setSaving(true);
    setError(null);
    setNotice(null);
    setPendingRebuild(null);
    try {
      const result = await commands.settings_update_kb({
        kb_id: kbId,
        patch: {
          chunk: {
            strategy,
            max_chars: max,
            overlap_chars: overlap,
            code_aware: codeAware,
          },
          embedding: null,
          parse: null,
          search: null,
        },
      });
      setSettings(result.settings);
      if (result.requires_rebuild) {
        // W6：不再用 window.confirm（提示易错过）；改为页内常驻提示 + 两个按钮。
        setPendingRebuild(result.plan?.reasons_detail ?? []);
        setNotice("配置已保存；索引尚未重建（旧索引仍在，检索按旧分块生效）。请选择“立即重建索引”或稍后处理。");
      } else {
        setPendingRebuild(null);
        setNotice("当前知识库高级配置已保存（无需重建索引）。");
      }
    } catch (failure) {
      setError(toAppError(failure));
    } finally {
      setSaving(false);
    }
  }

  async function startRebuild() {
    if (!kbId || rebuilding) {
      return;
    }
    setRebuilding(true);
    setError(null);
    try {
      await commands.kb_rebuild({ kb_id: kbId });
      setPendingRebuild(null);
      setNotice("已提交索引重建：底部状态栏会显示“索引中”，完成后恢复“就绪”（失败则为“索引需重建”）。重建期间当前库仍保持打开状态，可继续浏览。");
    } catch (failure) {
      setError(toAppError(failure));
    } finally {
      setRebuilding(false);
    }
  }

  function skipRebuild() {
    setPendingRebuild(null);
    setNotice("配置已保存，但尚未重建索引；检索仍按旧分块生效，可稍后保存时再重建。");
  }

  const strategyHint = STRATEGIES.find((item) => item.value === strategy)?.hint ?? "";

  return (
    <div className="settings-group">
      <h2 className="settings-group__title">当前知识库高级配置</h2>
      {!kbId ? (
        <p className="muted">请先在“知识库”页打开一个知识库；分块策略与 Embedding 配置按库生效。</p>
      ) : !settings ? (
        <p className="muted">加载中…</p>
      ) : (
        <>
          <p className="muted">当前库：{kbId}</p>
          <label className="settings-row" title="分块策略决定文档如何切分为检索块；修改后需要重建索引生效">
            <span className="settings-row__label">分块策略</span>
            <select
              className="settings-row__control"
              value={strategy}
              onChange={(event) => setStrategy(event.target.value as ChunkStrategy)}
            >
              {STRATEGIES.map((item) => (
                <option key={item.value} value={item.value} title={item.hint}>{item.label}</option>
              ))}
            </select>
          </label>
          <p className="muted" data-testid="chunk-strategy-hint">
            {strategyHint} 注意：当前版本 semantic / parent_child / ast 与递归切分等价（仅记录偏好）；切换它们会触发整库重建，但切分结果不变，建议保持“递归切分（默认）”。
          </p>
          <label className="settings-row" title="每个检索块的最大字符数；越大上下文越完整、但检索精度和嵌入成本下降。修改会触发重建。">
            <span className="settings-row__label">单块最大字符数</span>
            <input
              className="settings-row__control"
              value={maxChars}
              onChange={(event) => setMaxChars(event.target.value)}
              inputMode="numeric"
            />
          </label>
          <label className="settings-row" title="相邻块之间重叠的字符数（0 表示不重叠，必须小于单块最大字符数）；用于避免关键句被切断。修改会触发重建。">
            <span className="settings-row__label">重叠字符数</span>
            <input
              className="settings-row__control"
              value={overlapChars}
              onChange={(event) => setOverlapChars(event.target.value)}
              inputMode="numeric"
            />
          </label>
          <label className="settings-row settings-row--check" title="开启后，代码块只按行切分、尽量不在一行代码中间截断。">
            <input
              type="checkbox"
              checked={codeAware}
              onChange={(event) => setCodeAware(event.target.checked)}
            />
            <span>代码感知分块（code_aware）：代码块按行切分，不劈开单行代码</span>
          </label>
          <p className="muted">
            说明：分块设置保存后不会自动生效，需要重建索引（下方会给出“立即重建索引”按钮）。重建会清理缓存、重新解析/分块/嵌入全部文件，大库耗时较长。
          </p>
          <div className="settings-row" style={{ alignItems: "flex-start", gap: 8 }}>
            <span className="settings-row__label">Embedding 模型</span>
            <div className="settings-row__control">
              <p className="muted" style={{ marginTop: 0 }}>
                当前库记录：{settings.embedding.model_id} · {settings.embedding.dim} 维 · 图片检索
                {settings.embedding.image_enabled ? "已启用" : "未启用"}。默认安装仅随附一套模型：文本
                distiluse-base-multilingual-cased-v2-int8（768 维）+ 图片 multilingual-clip-vit-b32-int8（CLIP，512 维）。
              </p>
              <button type="button" className="kb-action" onClick={() => setShowEmbeddingHelp((value) => !value)}>
                {showEmbeddingHelp ? "收起更换说明" : "更换 Embedding 模型…"}
              </button>
            </div>
          </div>
          {showEmbeddingHelp ? (
            <div className="kb-notice" role="note">
              <p>
                <strong>如何更换 Embedding 模型（安装包只带默认一套模型）</strong>
              </p>
              <ol style={{ margin: "4px 0", paddingLeft: 20 }}>
                <li>把兼容的 ONNX 模型目录放到 &lt;app_data&gt;/models/&lt;新目录&gt;/（文本：model_quantized.onnx + vocab.txt；图片：vision_model_quantized.onnx + text_model.onnx + vocab.txt）。</li>
                <li>设置环境变量后<strong>重启应用</strong>：文本 PKE_EMBED_MODEL_DIR / PKE_EMBED_MODEL_ID / PKE_EMBED_DIM；图片 PKE_IMAGE_MODEL_DIR / PKE_IMAGE_MODEL_ID。</li>
                <li>启动时（或 --self-check）会校验声明维度与模型实际输出一致；本库设置里的 Embedding 信息需与之一致，旧库首次检索发现模型/维度变化会自动重建向量索引（也可重建索引）。</li>
              </ol>
              <p className="muted" style={{ marginBottom: 0 }}>
                限制：当前版本尚不支持“应用内热切换”模型——更换需放置模型文件 + 设置环境变量并重启；本页面提供入口与说明，保存/重建仍需按上述步骤进行。
              </p>
            </div>
          ) : null}
          {pendingRebuild ? (
            <div className="kb-alert" role="alert">
              <p style={{ marginTop: 0 }}>以下设置变更需要重建索引后才能用于检索：</p>
              <ul style={{ margin: "4px 0", paddingLeft: 20 }}>
                {pendingRebuild.map((reason) => (
                  <li key={reason.field}>{reason.field}: {reason.old} → {reason.new}</li>
                ))}
              </ul>
              <div className="settings-actions" style={{ display: "flex", gap: 8 }}>
                <button type="button" className="kb-form__submit" disabled={rebuilding} onClick={() => void startRebuild()}>
                  {rebuilding ? "提交中…" : "立即重建索引"}
                </button>
                <button type="button" className="kb-action" disabled={rebuilding} onClick={skipRebuild}>
                  稍后再说
                </button>
              </div>
            </div>
          ) : null}
          {error ? (
            <p className="kb-alert" role="alert">
              {error.message} [{error.code}]
            </p>
          ) : null}
          {notice ? <p className="kb-notice" role="status">{notice}</p> : null}
          <div className="settings-actions">
            <button type="button" className="kb-form__submit" disabled={saving} onClick={() => void save()}>
              {saving ? "保存中…" : "保存知识库高级配置"}
            </button>
          </div>
        </>
      )}
    </div>
  );
}
