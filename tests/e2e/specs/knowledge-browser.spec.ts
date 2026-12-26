import { expect, test } from "@playwright/test";

import { gotoPageWithKb, installDefaultMock } from "./helpers";

/**
 * 知识依据浏览页（FR-02 多格式/图片 / FR-04 图片与非文本保护）。
 * 文本点击走内置文本预览；图片/PDF 等非文本先进入“保护/操作”弹层，可“强制显示”。
 */
test.beforeEach(async ({ page }) => {
  await installDefaultMock(page);
});

test("目录树渲染多格式与目录节点", async ({ page }) => {
  await gotoPageWithKb(page, "浏览");
  await expect(page.getByRole("button", { name: "optics.md" })).toBeVisible();
  await expect(page.getByRole("button", { name: "diagram.png" })).toBeVisible();
  await expect(page.getByRole("button", { name: "report.pdf" })).toBeVisible();
  await expect(page.getByRole("button", { name: "notes" })).toBeVisible();
});

test("文本文件点击打开内置预览", async ({ page }) => {
  await gotoPageWithKb(page, "浏览");
  await page.getByRole("button", { name: "optics.md" }).click();
  await expect(page.getByRole("dialog", { name: "文件预览 notes/optics.md" })).toBeVisible();
});

test("图片点击进入保护弹层，可强制显示", async ({ page }) => {
  await gotoPageWithKb(page, "浏览");
  await page.getByRole("button", { name: "diagram.png" }).click();

  await expect(page.getByRole("dialog", { name: "文件操作 pics/diagram.png" })).toBeVisible();
  await expect(page.getByRole("button", { name: "用系统应用打开" })).toBeVisible();

  await page.getByRole("button", { name: "强制显示" }).click();
  await expect(page.getByRole("dialog", { name: "文件预览 pics/diagram.png" })).toBeVisible();
});
