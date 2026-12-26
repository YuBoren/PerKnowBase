import { useState } from "react";

import { PromptPackageView } from "./PromptPackageView";
import { SummaryAnswer } from "./SummaryAnswer";
import { TextPreviewModal } from "./TextPreviewModal";
import { UnsupportedPreviewModal } from "./UnsupportedPreviewModal";
import { formatSourceLocation, formatTimestamp } from "../lib/format/format";
import { toAppError } from "../lib/errors";
import { isTextPreviewable } from "../lib/format/file-kind";
import { useAppStore } from "../lib/store/app-store";
import { commands } from "../lib/tauri-api";
import type { HistoryHit, HistoryRecord, TextPreview } from "../lib/tauri-api";
import { t } from "../locales/zh-CN";

const MODE_LABEL: Record<HistoryRecord["mode"], string> = {
  minimal: t("search.modeMinimal"),
  summary: t("search.modeSummary"),
  test: t("search.modeTest"),
};

/**
 * 单条检索历史卡片：可展开命中快照；「复现」在页内加载保存的完整回答/提示词包，
 * 不重新检索、不占用检索标签；命中点击与检索页一致：文本走内置预览，非文本先走保护/操作页。
 */
export function HistoryRecordCard({
  record,
  onDelete,
  onChanged,
}: {
  record: HistoryRecord;
  onDelete: (record: HistoryRecord) => void;
  onChanged?: () => void;
}) {
  const kbId = useAppStore((state) => state.kbId);
  const [expanded, setExpanded] = useState(false);
  const [detail, setDetail] = useState<HistoryRecord | null>(null);
  const [loadingDetail, setLoadingDetail] = useState(false);
  const [detailError, setDetailError] = useState<string | null>(null);
  const [openError, setOpenError] = useState<string | null>(null);
  const [loadingHit, setLoadingHit] = useState<string | null>(null);
  const [preview, setPreview] = useState<{ hit: HistoryHit; data: TextPreview } | null>(null);
  const [gatedHit, setGatedHit] = useState<HistoryHit | null>(null);

  const full = detail ?? record;
  const fullSummary = expanded && record.mode === "summary" ? full.summary : null;
  const fullPrompt = expanded && record.mode === "test" ? full.prompt : null;
  const needsDetail = record.mode === "summary" || record.mode === "test";

  async function handleReproduce() {
    setOpenError(null);
    setExpanded(true);
    if (!kbId || !needsDetail || detail || loadingDetail) {
      return;
    }
    setLoadingDetail(true);
    setDetailError(null);
    try {
      setDetail(await commands.history_get({ kb_id: kbId, id: record.history_id }));
    } catch (error) {
      setDetailError(toAppError(error).code);
    } finally {
      setLoadingDetail(false);
    }
  }

  async function handleOpenHit(hit: HistoryHit) {
    if (!kbId || !hit.alive) {
      return;
    }
    setOpenError(null);
    setLoadingHit(hit.chunk_id);
    try {
      if (isTextPreviewable(hit.file_type)) {
        const result = await commands.fs_read_text({
          kb_id: kbId,
          rel_path: hit.rel_path,
          max_bytes: 512 * 1024,
        });
        setPreview({ hit, data: result });
      } else {
        setGatedHit(hit);
      }
    } catch (error) {
      setOpenError(toAppError(error).code);
    } finally {
      setLoadingHit(null);
    }
  }

  async function forcePreview(hit: HistoryHit) {
    if (!kbId) {
      throw new Error("KB_NOT_FOUND");
    }
    const result = await commands.fs_read_text({
      kb_id: kbId,
      rel_path: hit.rel_path,
      max_bytes: 512 * 1024,
    });
    setPreview({ hit, data: result });
    setGatedHit(null);
  }

  return (
    <article className="history-card">
      <div className="history-card__header">
        <button
          type="button"
          className="history-card__toggle"
          aria-expanded={expanded}
          onClick={() => setExpanded((value) => !value)}
        >
          <span className="history-card__query">{record.query}</span>
          <span className="history-card__mode">{MODE_LABEL[record.mode]}</span>
          {record.degraded ? <span className="history-card__badge">{t("history.degraded")}</span> : null}
        </button>
        <div className="history-card__actions">
          <button
            type="button"
            className="kb-action"
            aria-pressed={expanded}
            onClick={() => void handleReproduce()}
          >
            {t("history.reproduce")}
          </button>
          <button type="button" className="kb-action kb-action--danger" onClick={() => onDelete(record)}>
            {t("history.delete")}
          </button>
        </div>
      </div>

      <div className="history-card__meta">
        <span>{formatTimestamp(record.created_at)}</span>
        <span>
          {t("history.hitCount")} {record.hit_count}
        </span>
      </div>

      {fullSummary ? (
        <SummaryAnswer summary={fullSummary} />
      ) : fullPrompt ? (
        <PromptPackageView prompt={fullPrompt} />
      ) : (
        record.result_summary ? <p className="history-card__summary">{record.result_summary}</p> : null
      )}
      {expanded && needsDetail && loadingDetail ? <p className="muted">加载当时完整快照…</p> : null}
      {expanded && detailError && !detail ? (
        <p className="history-hit__warn">历史详情读取失败 [{detailError}]，仅显示摘要与命中快照。</p>
      ) : null}
      {expanded && needsDetail && !loadingDetail && detail && !fullSummary && !fullPrompt ? (
        <p className="muted">该记录由旧版本生成，未保存完整回答；以下为当时的摘要与命中快照。</p>
      ) : null}

      {expanded ? (
        <ul className="history-hits">
          {record.hits.length === 0 ? (
            <li className="muted">{t("history.noSnapshot")}</li>
          ) : (
            record.hits.map((hit) => (
              <li key={hit.chunk_id} className="history-hit">
                <button
                  type="button"
                  className="history-hit__open"
                  disabled={!hit.alive || loadingHit === hit.chunk_id}
                  onClick={() => void handleOpenHit(hit)}
                >
                  <span className="history-hit__path">{hit.rel_path}</span>
                  <span className="history-hit__loc">{formatSourceLocation(hit.source_location, hit.file_type)}</span>
                </button>
                {!hit.alive ? <span className="history-hit__dead">{t("history.dead")}</span> : null}
                {hit.preview ? <p className="history-hit__preview">{hit.preview}</p> : null}
                <div className="history-hit__meta">
                  <span>#{hit.rank}</span>
                  <span>score {hit.score.toFixed(3)}</span>
                  <span>{hit.file_type}</span>
                </div>
              </li>
            ))
          )}
          {openError ? (
            <li className="history-hit__warn">
              {openError === "PATH_NOT_FOUND"
                ? t("search.openFailedPathChanged")
                : `${t("search.openFailed")} [${openError}]`}
            </li>
          ) : null}
        </ul>
      ) : null}

      {preview ? (
        <TextPreviewModal
          relPath={preview.hit.rel_path}
          preview={preview.data}
          location={preview.hit.source_location}
          onClose={() => setPreview(null)}
          onChanged={onChanged}
        />
      ) : null}
      {gatedHit ? (
        <UnsupportedPreviewModal
          relPath={gatedHit.rel_path}
          kind={gatedHit.file_type}
          location={gatedHit.source_location}
          onForce={() => forcePreview(gatedHit)}
          onClose={() => setGatedHit(null)}
          onChanged={onChanged}
        />
      ) : null}
    </article>
  );
}
