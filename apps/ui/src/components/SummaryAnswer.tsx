import { useMemo } from "react";

import { TextPreviewModal } from "./TextPreviewModal";
import { parseAnswerSegments } from "../features/search/citations";
import { useTextPreview } from "../features/search/use-text-preview";
import { formatDuration, formatSourceLocation } from "../lib/format/format";
import type { Citation, SummaryResponse } from "../lib/tauri-api";
import { t } from "../locales/zh-CN";

/**
 * 总结模式结果：把 `answer` 里的 `[n]` 引用渲染成可点击按钮（跳转到源位置），
 * 下方列出全部引用；`degraded=true` 时显示降级提示。点击跳转失败（原文件已变更）给出提示。
 */
export function SummaryAnswer({ summary }: { summary: SummaryResponse }) {
  const { state, loading, error, open, close } = useTextPreview();

  const citationsByRef = useMemo(() => {
    const map = new Map<number, Citation>();
    for (const citation of summary.citations) {
      map.set(citation.ref_no, citation);
    }
    return map;
  }, [summary.citations]);

  const segments = useMemo(() => parseAnswerSegments(summary.answer), [summary.answer]);

  function jump(refNo: number) {
    const citation = citationsByRef.get(refNo);
    if (citation) {
      void open(citation.rel_path, citation.source_location);
    }
  }

  return (
    <div className="summary-answer">
      {summary.degraded ? (
        <p className="kb-notice">
          {t("search.summaryDegraded")}
          {summary.degrade_reason ? `：${summary.degrade_reason}` : ""}
        </p>
      ) : null}

      <div className="summary-answer__body">
        {segments.map((segment, index) =>
          segment.kind === "citation" ? (
            <button
              key={index}
              type="button"
              className="citation-ref"
              onClick={() => jump(segment.refNo)}
              disabled={!citationsByRef.has(segment.refNo)}
              aria-label={`引用 [${segment.refNo}]`}
            >
              [{segment.refNo}]
            </button>
          ) : (
            <span key={index}>{segment.text}</span>
          ),
        )}
      </div>

      {summary.citations.length > 0 ? (
        <ul className="citation-list">
          {summary.citations.map((citation) => (
            <li key={citation.ref_no} className="citation-list__item">
              <button type="button" className="citation-list__link" onClick={() => jump(citation.ref_no)}>
                [{citation.ref_no}] {citation.rel_path}
              </button>
              <span className="citation-list__loc">
                {formatSourceLocation(
                  citation.source_location,
                  citation.rel_path.toLowerCase().endsWith(".docx") ? "docx" : undefined,
                )}
              </span>
              {citation.quote ? <span className="citation-list__quote">{citation.quote}</span> : null}
            </li>
          ))}
        </ul>
      ) : null}

      {loading || error ? (
        <p className="hit-card__warn">
          {error === "PATH_NOT_FOUND" ? t("search.openFailedPathChanged") : error ? `${t("search.openFailed")} [${error}]` : null}
        </p>
      ) : null}

      <div className="summary-answer__meta">
        {summary.model ? <span>{summary.model}</span> : null}
        <span>{formatDuration(Number(summary.elapsed_ms))}</span>
        {summary.usage ? <span>{summary.usage.total_tokens} tokens</span> : null}
      </div>

      {state ? (
        <TextPreviewModal
          relPath={state.relPath}
          preview={state.preview}
          location={state.location}
          onClose={close}
        />
      ) : null}
    </div>
  );
}
