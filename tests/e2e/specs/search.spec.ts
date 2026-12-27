import { expect, test, type Page } from "@playwright/test";

import { gotoPageWithKb, installDefaultMock } from "./helpers";

/**
 * 检索工作区三模式 + 引用跳转（FR-05 极简 / FR-06 总结 / FR-07 测试 / FR-12 多标签）。
 * 检索命令由 `features/search/use-search` 分发：极简→search_minimal、总结→search_summary、
 * 测试→search_test；引用点击走 `fs_read_text` 内置文本预览。
 */
test.beforeEach(async ({ page }) => {
  await installDefaultMock(page);
});

async function openTabAndQuery(page: Page, query: string): Promise<void> {
  await gotoPageWithKb(page, "检索");
  await page.getByRole("button", { name: /新建标签/ }).click();
  await page.getByLabel("查询串").fill(query);
}

test("类型筛选默认文本（W6：图片塔延迟加载）", async ({ page }) => {
  await openTabAndQuery(page, "折射率");
  await expect(page.getByLabel(/类型筛选/)).toHaveValue("text");
  await page.getByLabel(/类型筛选/).selectOption("all");
  await expect(page.getByLabel(/类型筛选/)).toHaveValue("all");
});

test("极简模式：渲染命中列表（含文本与图片）", async ({ page }) => {
  await openTabAndQuery(page, "折射率");
  // W6：默认类型筛选是“文本”；要看图片命中需切到“全部”。
  await page.getByLabel(/类型筛选/).selectOption("all");
  await page.getByRole("button", { name: "检索" }).click();

  await expect(page.getByText("notes/optics.md").first()).toBeVisible();
  await expect(page.getByText("pics/diagram.png").first()).toBeVisible();
  await expect(page.getByText("#1")).toBeVisible();
});

test("总结模式：渲染带引用回答，引用点击打开文本预览", async ({ page }) => {
  await openTabAndQuery(page, "折射率");
  await page.getByRole("radio", { name: "总结" }).click();
  await page.getByRole("button", { name: "检索" }).click();

  await expect(page.getByRole("button", { name: "引用 [1]" })).toBeVisible();
  await page.getByRole("button", { name: "引用 [1]" }).click();
  await expect(page.getByRole("dialog", { name: "文件预览 notes/optics.md" })).toBeVisible();
});

test("测试模式：渲染可复制提示词包", async ({ page }) => {
  await openTabAndQuery(page, "折射率");
  await page.getByRole("radio", { name: "测试" }).click();
  await page.getByRole("button", { name: "检索" }).click();

  await expect(page.getByRole("button", { name: "复制提示词" })).toBeVisible();
  await expect(page.locator(".prompt-package__text")).toContainText("折射率");
});

test("多标签各自保留独立查询串", async ({ page }) => {
  await gotoPageWithKb(page, "检索");
  await page.getByRole("button", { name: /新建标签/ }).click();
  await page.getByLabel("查询串").fill("第一个查询");
  await page.getByRole("button", { name: /新建标签/ }).click();
  await page.getByLabel("查询串").fill("第二个查询");

  await page.getByRole("tab").nth(0).click();
  await expect(page.getByLabel("查询串")).toHaveValue("第一个查询");
});
