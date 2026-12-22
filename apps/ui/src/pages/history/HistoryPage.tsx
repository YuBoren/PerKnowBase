import { useState } from "react";
import type { FormEvent } from "react";
import { useNavigate } from "react-router-dom";

import { EmptyState } from "../../components/EmptyState";
import { HistoryRecordCard } from "../../components/HistoryRecordCard";
import { PageHeader } from "../../components/PageHeader";
import { EMPTY_FILTER_FORM } from "../../features/history/history-filter";
import type { HistoryFilterForm } from "../../features/history/history-filter";
import { useHistory } from "../../features/history/use-history";
import { useTabStore } from "../../features/tabs/tab-store";
import { errorText } from "../../lib/errors";
import { useAppStore } from "../../lib/store/app-store";
import type { HistoryRecord, SearchMode } from "../../lib/tauri-api";
import { t } from "../../locales/zh-CN";

const MODE_OPTIONS: ReadonlyArray<{ value: "all" | SearchMode; label: string }> = [
  { value: "all", label: t("history.filterAll") },
  { value: "minimal", label: t("search.modeMinimal") },
  { value: "summary", label: t("search.modeSummary") },
  { value: "test", label: t("search.modeTest") },
];

/**
 * 检索历史页（owner：D）。列表/筛选/复现由 `history_list`/`history_delete`/`history_clear` 驱动；
 * 复现经 `openReproduceTab` 跳检索页自动执行；命中 `alive=false` 置灰禁跳。
 */
export function HistoryPage() {
  const kbId = useAppStore((state) => state.kbId);
  const openReproduceTab = useTabStore((state) => state.openReproduceTab);
  const navigate = useNavigate();
  const { records, total, hasMore, loading, error, applyFilter, loadMore, remove, clearAll } =
    useHistory(kbId);

  const [form, setForm] = useState<HistoryFilterForm>(EMPTY_FILTER_FORM);
  const [confirmClear, setConfirmClear] = useState(false);

  function set<K extends keyof HistoryFilterForm>(key: K, value: HistoryFilterForm[K]) {
    setForm((current) => ({ ...current, [key]: value }));
  }

  function handleApply(event: FormEvent) {
    event.preventDefault();
    void applyFilter(form);
  }

  function handleReset() {
    setForm(EMPTY_FILTER_FORM);
    void applyFilter(EMPTY_FILTER_FORM);
  }

  function handleReproduce(record: HistoryRecord) {
    const id = openReproduceTab(`复现 ${record.query.slice(0, 20)}`, record.query, record.mode);
    if (id) {
      navigate("/search");
    }
  }

  function handleDelete(record: HistoryRecord) {
    void remove([record.history_id]);
  }

  function handleClearAll() {
    if (!confirmClear) {
      setConfirmClear(true);
      return;
    }
    setConfirmClear(false);
    void clearAll();
  }

  if (!kbId) {
    return (
      <section className="page">
        <PageHeader title={t("history.title")} />
        <EmptyState title={t("history.noKb")} />
      </section>
    );
  }

  return (
    <section className="page">
      <PageHeader
        title={t("history.title")}
        actions={
          <button
            type="button"
            className="kb-action kb-action--danger"
            onClick={handleClearAll}
            disabled={total === 0}
          >
            {confirmClear ? t("history.confirmClear") : t("history.clearAll")}
          </button>
        }
      />

      <form className="history-filter" onSubmit={handleApply}>
        <input
          className="history-filter__query"
          value={form.query}
          onChange={(event) => set("query", event.target.value)}
          placeholder={t("history.filterQuery")}
          aria-label={t("history.filterQuery")}
        />
        <select
          className="history-filter__mode"
          value={form.mode}
          onChange={(event) => set("mode", event.target.value as HistoryFilterForm["mode"])}
          aria-label={t("history.filterMode")}
        >
          {MODE_OPTIONS.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
        <input
          type="datetime-local"
          className="history-filter__date"
          value={form.from}
          onChange={(event) => set("from", event.target.value)}
          aria-label={t("history.from")}
        />
        <span className="history-filter__sep">—</span>
        <input
          type="datetime-local"
          className="history-filter__date"
          value={form.to}
          onChange={(event) => set("to", event.target.value)}
          aria-label={t("history.to")}
        />
        <button type="submit" className="kb-action" disabled={loading}>
          {t("history.applyFilter")}
        </button>
        <button type="button" className="kb-action" onClick={handleReset}>
          {t("history.reset")}
        </button>
      </form>

      {error ? (
        <p className="kb-alert" role="alert">
          {errorText(error)} [{error.code}]
        </p>
      ) : null}

      {records.length === 0 && !loading ? (
        <EmptyState title={t("history.empty")} />
      ) : (
        <div className="history-list">
          {records.map((record) => (
            <HistoryRecordCard
              key={record.history_id}
              record={record}
              onReproduce={handleReproduce}
              onDelete={handleDelete}
            />
          ))}
        </div>
      )}

      <div className="history-footer">
        {loading ? <p className="muted">{t("history.loading")}</p> : null}
        {hasMore ? (
          <button type="button" className="kb-action" onClick={() => void loadMore()} disabled={loading}>
            {t("history.loadMore")}
          </button>
        ) : null}
        {!loading && records.length > 0 ? (
          <p className="muted">
            {t("history.total")} {total}
          </p>
        ) : null}
      </div>
    </section>
  );
}
