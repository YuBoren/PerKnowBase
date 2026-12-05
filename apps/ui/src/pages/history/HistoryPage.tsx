import { EmptyState } from "../../components/EmptyState";
import { PageHeader } from "../../components/PageHeader";
import { t } from "../../locales/zh-CN";

/**
 * 检索历史页（owner：D）。列表/筛选/复现由 `history_list`/`history_get` 驱动，
 * Phase-1 接入；快照 `alive=false` 时置灰并禁止跳转。
 */
export function HistoryPage() {
  return (
    <section className="page">
      <PageHeader title={t("history.title")} />
      <EmptyState title={t("common.placeholder")} hint="历史列表与筛选在 Phase-1 接入。" />
    </section>
  );
}
