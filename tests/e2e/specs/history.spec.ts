import { expect, test } from "@playwright/test";

import { getInvokeCalls, gotoPageWithKb, installDefaultMock } from "./helpers";

/**
 * 检索历史（FR-13）：列表/复现/删除/清空。复现在历史页内加载 `history_get` 的完整快照，
 * 不重新检索、不占检索标签。
 */
test.beforeEach(async ({ page }) => {
  await installDefaultMock(page);
});

test("历史列表渲染查询与模式", async ({ page }) => {
  await gotoPageWithKb(page, "历史");
  await expect(page.getByText("折射率").first()).toBeVisible();
  await expect(page.getByText("光学").first()).toBeVisible();
  await expect(page.getByRole("button", { name: "复现" }).first()).toBeVisible();
});

test("复现总结记录：展开完整回答快照", async ({ page }) => {
  await gotoPageWithKb(page, "历史");
  await page.getByRole("button", { name: "复现" }).first().click();

  await expect(page.getByRole("button", { name: "引用 [1]" })).toBeVisible();
  expect((await getInvokeCalls(page, "history_get")).length).toBeGreaterThan(0);
});

test("删除单条历史", async ({ page }) => {
  await gotoPageWithKb(page, "历史");
  await page.getByRole("button", { name: "删除" }).first().click();

  expect((await getInvokeCalls(page, "history_delete")).length).toBeGreaterThan(0);
});

test("清空全部历史（两步确认）", async ({ page }) => {
  await gotoPageWithKb(page, "历史");
  await page.getByRole("button", { name: "清空" }).click();
  await page.getByRole("button", { name: "确认清空？" }).click();

  expect((await getInvokeCalls(page, "history_clear")).length).toBeGreaterThan(0);
});
