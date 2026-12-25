import { useState } from "react";

import { formatSourceLocation, formatTimestamp } from "../lib/format/format";
import { toAppError } from "../lib/errors";
import { useAppStore } from "../lib/store/app-store";
import { commands } from "../lib/tauri-api";
import type { HistoryHit, HistoryRecord } from "../lib/tauri-api";
import { t } from "../locales/zh-CN";

const MODE_LABEL: Record<HistoryRecord["mode"], string> = {
  minimal: t("search.modeMinimal"),
  summary: t("search.modeSummary"),
  test: t("search.modeTest"),
};

/**
 * 单条检索历史卡片：可展开命中快照；「复现」只展开本页保存的当次快照，
 * 不重新检索、不占用检索标签；命中 `alive=false` 置灰禁跳。
 */
export function HistoryRecordCard({
  record,
  onDelete,
}: {
  record: HistoryRecord;
  onDelete: (record: HistoryRecord) => void;
}) {
  const kbId = useAppStore((state) => state.kbId);
  const [expanded, setExpanded] = useState(false);
  const [openError, setOpenError] = useState<string | null>(null);

  async function handleOpenHit(hit: HistoryHit) {
    if (!kbId || !hit.alive) {
      return;
    }
    setOpenError(null);
    try {
      await commands.fs_open({ kb_id: kbId, rel_path: hit.rel_path, at: hit.source_location });
    } catch (error) {
      setOpenError(toAppError(error).code);
    }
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
            onClick={() => {
              setOpenError(null);
              setExpanded(true);
            }}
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

      {record.result_summary ? <p className="history-card__summary">{record.result_summary}</p> : null}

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
                  disabled={!hit.alive}
                  onClick={() => void handleOpenHit(hit)}
                >
                  <span className="history-hit__path">{hit.rel_path}</span>
                  <span className="history-hit__loc">{formatSourceLocation(hit.source_location)}</span>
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
    </article>
  );
}
