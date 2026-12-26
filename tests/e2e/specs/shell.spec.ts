import { expect, test } from "@playwright/test";

import { installDefaultMock } from "./helpers";

/**
 * 壳冒烟：导航、标签上限（docs/project-structure.md §4.2、DEC-20261026-08）。
 * 启动即过 `VersionGate`（`app_info`）与 `AppProviders`（`settings_get_app`），依赖 Tauri mock。
 */
test.beforeEach(async ({ page }) => {
  await installDefaultMock(page);
});

test("启动页与左侧导航可见", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".brand")).toHaveText("PerKnowBase");
  await expect(page.getByRole("link", { name: "知识库" })).toBeVisible();
  await expect(page.getByRole("link", { name: "浏览" })).toBeVisible();
  await expect(page.getByRole("link", { name: "检索" })).toBeVisible();
  await expect(page.getByRole("link", { name: "历史" })).toBeVisible();
  await expect(page.getByRole("link", { name: "设置" })).toBeVisible();
  // 默认重定向到知识库管理页。
  await expect(page.getByText("知识库管理")).toBeVisible();
});

test("检索工作区最多打开 5 个标签", async ({ page }) => {
  await page.goto("/#/search");
  const newTab = page.getByRole("button", { name: /新建标签/ });
  for (let i = 0; i < 5; i += 1) {
    await newTab.click();
  }
  await expect(page.getByRole("tab")).toHaveCount(5);
  await expect(newTab).toBeDisabled();
});

test("关闭标签后焦点回到上一个标签", async ({ page }) => {
  await page.goto("/#/search");
  const newTab = page.getByRole("button", { name: /新建标签/ });
  await newTab.click();
  await newTab.click();
  await page.getByRole("tab").nth(1).getByRole("button", { name: "关闭标签" }).click();
  await expect(page.getByRole("tab")).toHaveCount(1);
  await expect(page.getByRole("tab").first()).toHaveAttribute("aria-selected", "true");
});
