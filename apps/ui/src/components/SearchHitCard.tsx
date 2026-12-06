import { useState } from "react";

import { useOpenAt } from "../features/search/use-open-at";
import { formatSourceLocation } from "../lib/format/format";
import type { SearchHit } from "../lib/tauri-api";
import { t } from "../locales/zh-CN";

/** 单条检索命中卡片：路径/定位可点击跳转，预览 + 排名 + 来源类型。 */
export function SearchHitCard({ hit }: { hit: SearchHit }) {
  const openAt = useOpenAt();
  const [openFailed, setOpenFailed] = useState(false);

  async function handleOpen() {
    setOpenFailed(false);
    const ok = await openAt(hit);
    setOpenFailed(!ok);
  }

  return (
    <article className="hit-card">
      <button type="button" className="hit-card__open" onClick={() => void handleOpen()}>
        <span className="hit-card__path">{hit.rel_path}</span>
        <span className="hit-card__loc">{formatSourceLocation(hit.source_location)}</span>
      </button>
      {openFailed ? <p className="hit-card__warn">{t("search.openFailed")}</p> : null}
      {hit.preview ? (
        <p className="hit-card__preview">
          {hit.preview}
          {hit.preview_truncated ? "…" : ""}
        </p>
      ) : null}
      <div className="hit-card__meta">
        <span>#{hit.rank + 1}</span>
        <span>score {hit.score.toFixed(3)}</span>
        <span>{hit.file_type}</span>
        <span>{hit.chunk_type}</span>
      </div>
    </article>
  );
}
