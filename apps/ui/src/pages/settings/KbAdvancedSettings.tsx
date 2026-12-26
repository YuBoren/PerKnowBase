import { useCallback, useEffect, useState } from "react";

import { toAppError } from "../../lib/errors";
import { useAppStore } from "../../lib/store/app-store";
import { commands } from "../../lib/tauri-api";
import type { AppError, ChunkStrategy, KbSettings } from "../../lib/tauri-api";

const STRATEGIES: ReadonlyArray<{ value: ChunkStrategy; label: string }> = [
  { value: "recursive", label: "递归切分（默认）" },
  { value: "semantic", label: "语义切分" },
  { value: "parent_child", label: "父子分块" },
  { value: "ast", label: "AST 感知" },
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
  const [error, setError] = useState<AppError | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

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
        const rebuild = window.confirm("分块配置已保存，需要重建索引后才能用于检索。现在开始重建吗？");
        if (rebuild) {
          await commands.kb_rebuild({ kb_id: kbId });
          setNotice("配置已保存，已在后台提交索引重建。");
        } else {
          setNotice("配置已保存；尚未重建索引，可在之后手动执行重建。");
        }
      } else {
        setNotice("当前知识库高级配置已保存。");
      }
    } catch (failure) {
      setError(toAppError(failure));
    } finally {
      setSaving(false);
    }
  }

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
          <label className="settings-row">
            <span className="settings-row__label" title="分块策略决定文档如何切分为检索块；修改后需要重建索引生效">分块策略</span>
            <select
              className="settings-row__control"
              value={strategy}
              onChange={(event) => setStrategy(event.target.value as ChunkStrategy)}
            >
              {STRATEGIES.map((item) => (
                <option key={item.value} value={item.value}>{item.label}</option>
              ))}
            </select>
          </label>
          <label className="settings-row">
            <span className="settings-row__label">单块最大字符数</span>
            <input
              className="settings-row__control"
              value={maxChars}
              onChange={(event) => setMaxChars(event.target.value)}
              inputMode="numeric"
            />
          </label>
          <label className="settings-row">
            <span className="settings-row__label">重叠字符数</span>
            <input
              className="settings-row__control"
              value={overlapChars}
              onChange={(event) => setOverlapChars(event.target.value)}
              inputMode="numeric"
            />
          </label>
          <label className="settings-row settings-row--check">
            <input
              type="checkbox"
              checked={codeAware}
              onChange={(event) => setCodeAware(event.target.checked)}
            />
            <span>代码感知分块（code_aware）</span>
          </label>
          <p className="muted">
            Embedding 模型（只读）：库配置记录为 {settings.embedding.model_id} · {settings.embedding.dim} 维 · 图片检索
            {settings.embedding.image_enabled ? "已启用" : "未启用"}。当前运行时固定加载
            distiluse-base-multilingual-cased-v2-int8（768 维文本）+ multilingual-clip-vit-b32-int8（CLIP 图片，512 维）；
            模型切换需 W5 多模型运行时与分发支持。
          </p>
          {error ? (
            <p className="kb-alert" role="alert">
              {error.message} [{error.code}]
            </p>
          ) : null}
          {notice ? <p className="kb-notice">{notice}</p> : null}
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
