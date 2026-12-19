import { commands } from "../../lib/tauri-api";
import type { SyncStatus } from "../../lib/tauri-api";

/**
 * 等待某库的同步任务收敛：无运行中任务且无待处理事件连续两次成立。
 * 仅用于 UI 反馈；超时返回最后一次快照（后台任务可继续）。
 */
export async function waitForSyncIdle(kbId: string, timeoutMs = 30_000): Promise<SyncStatus> {
  const deadline = Date.now() + timeoutMs;
  let stable = 0;
  let last = await commands.sync_status({ kb_id: kbId });
  while (Date.now() < deadline) {
    last = await commands.sync_status({ kb_id: kbId });
    if (!last.running_task_id && last.pending_events === 0) {
      stable += 1;
      if (stable >= 2) {
        return last;
      }
    } else {
      stable = 0;
    }
    await new Promise<void>((resolve) => window.setTimeout(resolve, 300));
  }
  return last;
}
