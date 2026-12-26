import { useState } from "react";

import { TextPreviewModal } from "./TextPreviewModal";
import { UnsupportedPreviewModal } from "./UnsupportedPreviewModal";
import { toAppError } from "../lib/errors";
import { useAppStore } from "../lib/store/app-store";
import { commands } from "../lib/tauri-api";
import type { SearchHit, TextPreview } from "../lib/tauri-api";
import { formatSourceLocation } from "../lib/format/format";
import { isTextPreviewable } from "../lib/format/file-kind";
import { highlightSegments } from "../lib/format/highlight";
import { t } from "../locales/zh-CN";

/** 单条检索命中卡片：点击先在内置查看器打开并定位到命中行；可再用系统应用打开。 */
export function SearchHitCard({ hit }: { hit: SearchHit }) {
  const kbId = useAppStore((state) => state.kbId);
  const [openError, setOpenError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [preview, setPreview] = useState<TextPreview | null>(null);
  const [gated, setGated] = useState(false);

  async function handleOpen() {
    if (!kbId) {
      setOpenError("KB_NOT_FOUND");
      return;
    }
    setOpenError(null);
    setLoading(true);
    try {
      if (isTextPreviewable(hit.file_type)) {
        const result = await commands.fs_read_text({
          kb_id: kbId,
          rel_path: hit.rel_path,
          max_bytes: 512 * 1024,
        });
        setPreview(result);
      } else {
        setGated(true);
      }
    } catch (error) {
      setOpenError(toAppError(error).code);
    } finally {
      setLoading(false);
    }
  }

  async function forcePreview() {
    if (!kbId) {
      throw new Error("KB_NOT_FOUND");
    }
    const result = await commands.fs_read_text({
      kb_id: kbId,
      rel_path: hit.rel_path,
      max_bytes: 512 * 1024,
    });
    setPreview(result);
    setGated(false);
  }

  const segments = highlightSegments(hit.preview, hit.highlight_ranges);

  return (
    <article className="hit-card">
      <button type="button" className="hit-card__open" onClick={() => void handleOpen()} disabled={loading}>
        <span className="hit-card__path">{hit.rel_path}</span>
        <span className="hit-card__loc">{formatSourceLocation(hit.source_location, hit.file_type)}</span>
      </button>
      {!isTextPreviewable(hit.file_type) ? (
        <p className="hit-card__hint">{t("search.openExternalHint")}</p>
      ) : null}
      {openError ? (
        <p className="hit-card__warn">
          {openError === "PATH_NOT_FOUND"
            ? t("search.openFailedPathChanged")
            : `${t("search.openFailed")} [${openError}]`}
        </p>
      ) : null}
      {hit.preview ? (
        <p className="hit-card__preview">
          {segments.map((segment, index) =>
            segment.highlighted ? (
              <mark key={index} className="hit-card__mark">
                {segment.text}
              </mark>
            ) : (
              <span key={index}>{segment.text}</span>
            ),
          )}
          {hit.preview_truncated ? "…" : ""}
        </p>
      ) : null}
      <div className="hit-card__meta">
        <span>#{hit.rank + 1}</span>
        <span>score {hit.score.toFixed(3)}</span>
        <span>{hit.file_type}</span>
        <span>{hit.chunk_type}</span>
      </div>
      {preview ? (
        <TextPreviewModal
          relPath={hit.rel_path}
          preview={preview}
          location={hit.source_location}
          onClose={() => setPreview(null)}
        />
      ) : null}
      {gated ? (
        <UnsupportedPreviewModal
          relPath={hit.rel_path}
          kind={hit.file_type}
          location={hit.source_location}
          onForce={forcePreview}
          onClose={() => setGated(false)}
        />
      ) : null}
    </article>
  );
}
