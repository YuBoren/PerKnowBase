import { useSyncStatusStore } from "../../features/sync-status/sync-status-store";
import type { IndexState } from "../../lib/tauri-api";
import { t } from "../../locales/zh-CN";

/** W6：把索引状态从内部枚举值改成用户能看懂的文案。 */
const INDEX_STATE_LABEL: Record<IndexState, string> = {
  idle: "就绪",
  indexing: "索引中",
  stale: "索引需重建",
};

/**
 * 底部状态栏：索引状态 + 同步状态。
 *
 * - 索引：来自 `index://status` 事件（idle=无索引任务/就绪，indexing=正在建索引，stale=索引过期需重建）。
 * - 同步：来自 `sync://progress` 事件（是否有在途同步任务；空闲=当前没有同步在跑）。
 * 事件订阅只在 `features/sync-status` 内做（docs/project-structure.md §4.2 规则 4），
 * 这里只读 store。
 */
export function StatusBar() {
  const indexed = useSyncStatusStore((s) => s.indexed);
  const total = useSyncStatusStore((s) => s.total);
  const state = useSyncStatusStore((s) => s.state);
  const syncing = useSyncStatusStore((s) => s.syncing);

  return (
    <footer className="status-bar">
      <span>
        {t("status.index")}：{INDEX_STATE_LABEL[state] ?? state}
        {total > 0 ? ` (${indexed}/${total})` : ""}
      </span>
      <span>
        同步：{syncing ? t("status.syncing") : t("status.idle")}
      </span>
    </footer>
  );
}
