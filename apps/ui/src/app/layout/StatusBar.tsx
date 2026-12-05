import { useSyncStatusStore } from "../../features/sync-status/sync-status-store";
import { t } from "../../locales/zh-CN";

/**
 * 底部状态栏：同步/索引状态。
 *
 * 事件订阅只在 `features/sync-status` 内做（docs/project-structure.md §4.2 规则 4），
 * 这里只读 store；PD-03 生成 client 后由该 feature 订阅 `sync://progress` /
 * `index://status` 并写入本 store。
 */
export function StatusBar() {
  const indexed = useSyncStatusStore((s) => s.indexed);
  const total = useSyncStatusStore((s) => s.total);
  const state = useSyncStatusStore((s) => s.state);
  const syncing = useSyncStatusStore((s) => s.syncing);

  return (
    <footer className="status-bar">
      <span>
        {t("status.index")}: {state}
        {total > 0 ? ` (${indexed}/${total})` : ""}
      </span>
      <span>{syncing ? t("status.syncing") : t("status.idle")}</span>
    </footer>
  );
}
