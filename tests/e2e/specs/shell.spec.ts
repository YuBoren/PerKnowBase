import { expect, test } from "@playwright/test";

/**
 * 壳冒烟：导航可切换、标签数不超过 5（docs/project-structure.md §4.2、DEC-20261026-08）。
 * 只断言 Phase-0 已存在的结构，Phase-1 起再补检索/跳转/导入导出场景。
 */
test("启动页与左侧导航可见", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByText("PerKnowBase")).toBeVisible();
  await expect(page.getByRole("link", { name: "知识库" })).toBeVisible();
  await expect(page.getByRole("link", { name: "检索" })).toBeVisible();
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
