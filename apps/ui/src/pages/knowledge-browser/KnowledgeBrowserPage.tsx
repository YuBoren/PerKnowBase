import { EmptyState } from "../../components/EmptyState";
import { PageHeader } from "../../components/PageHeader";
import { t } from "../../locales/zh-CN";

/** 知识依据浏览页（owner：C）。目录树、右键菜单、拖拽移动在 Phase-1 接入。 */
export function KnowledgeBrowserPage() {
  return (
    <section className="page">
      <PageHeader title={t("browser.title")} />
      <EmptyState title={t("common.placeholder")} hint="目录树与文件操作由 C 在 Phase-1 实现。" />
    </section>
  );
}
