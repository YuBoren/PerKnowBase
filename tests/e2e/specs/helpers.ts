import { expect, type Page } from "@playwright/test";

import { buildFixtures } from "../mocks/fixtures";
import { emitEvent, getInvokeCalls, installTauriMock } from "../mocks/tauriMock";

export { emitEvent, getInvokeCalls };

/** 每个 spec 的 `beforeEach` 调用：注入 Tauri IPC mock。 */
export async function installDefaultMock(page: Page): Promise<void> {
  await installTauriMock(page, buildFixtures());
}

/**
 * 打开第一个（唯一）知识库，并停留在知识库管理页。
 * 之后跨页请用 NavLink 点击导航（`page.goto` 会整页重载、重置 zustand 的 kbId）。
 */
export async function openFirstKb(page: Page): Promise<void> {
  await page.goto("/");
  await expect(page.locator(".kb-list").getByText("示例知识库")).toBeVisible();
  await page.getByRole("button", { name: "打开/切换" }).first().click();
  await expect(page.getByText("已打开：示例知识库")).toBeVisible();
}

/** 打开知识库后经客户端导航切到指定页。 */
export async function gotoPageWithKb(page: Page, navName: string): Promise<void> {
  await openFirstKb(page);
  await page.getByRole("link", { name: navName }).click();
}
