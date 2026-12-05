import { EmptyState } from "../../components/EmptyState";
import { PageHeader } from "../../components/PageHeader";
import { t } from "../../locales/zh-CN";

/**
 * 知识库管理页（owner：A）。
 *
 * D 只提供壳、路由与共享组件；创建/打开/切换/删除/导入导出/融合由 A 在 Phase-1 接入，
 * 通过 `lib/tauri-api` 的生成 client 调 `kb_*` 命令。
 */
export function KbManagePage() {
  return (
    <section className="page">
      <PageHeader title={t("kbManage.title")} />
      <EmptyState title={t("common.placeholder")} hint="启动 → 打开/创建知识库界面在 Phase-1 由 A 实现。" />
    </section>
  );
}
