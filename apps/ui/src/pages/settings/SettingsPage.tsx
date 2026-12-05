import { EmptyState } from "../../components/EmptyState";
import { PageHeader } from "../../components/PageHeader";
import { t } from "../../locales/zh-CN";

/** 设置页（owner：A）。字段以 `app-settings.schema.json` 为准（max_tabs=5、preview_chars 80..2000）。 */
export function SettingsPage() {
  return (
    <section className="page">
      <PageHeader title={t("settings.title")} />
      <EmptyState title={t("common.placeholder")} hint="通用/高级/LLM/导入导出分组由 A 在 Phase-1 实现。" />
    </section>
  );
}
