import { expect, test } from "@playwright/test";

import { getInvokeCalls, installDefaultMock, openFirstKb } from "./helpers";

/**
 * 知识库管理页（FR-01 建库 / FR-09 导入导出 / FR-11 打开切换与删除）。
 * 建库为后台长任务：`kb_create` 返回句柄后页面短轮询 `kb_list` 直到新库出现。
 */
test.beforeEach(async ({ page }) => {
  await installDefaultMock(page);
});

test("从目录建库：提交后新库出现在列表", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("textbox", { name: "知识库名称" }).fill("我的新库");
  await page.getByRole("textbox", { name: "源目录绝对路径（会完整复制，不修改源文件）" }).fill("D:/src/notes");
  await page.getByRole("button", { name: "从目录建库" }).click();

  // W6：建库按钮在 op-done 前保持禁用（mock 不推 op-done → 仍显示“建库中…”且 disabled）。
  await expect(page.getByRole("button", { name: "建库中…" })).toBeDisabled();
  await expect(page.locator(".kb-list").getByText("我的新库")).toBeVisible();

  const creates = await getInvokeCalls(page, "kb_create");
  expect(creates.length).toBeGreaterThan(0);
  const payload = creates[0].args as { payload: { name: string; source_dir: string } };
  expect(payload.payload.name).toBe("我的新库");
  expect(payload.payload.source_dir).toBe("D:/src/notes");
});

test("打开/切换知识库：写入当前库并标“当前”", async ({ page }) => {
  await openFirstKb(page);
  await expect(page.getByText("当前")).toBeVisible();

  const switches = await getInvokeCalls(page, "kb_switch");
  expect(switches.length).toBeGreaterThan(0);
});

test("删除知识库：确认后列表清空", async ({ page }) => {
  await openFirstKb(page);
  page.on("dialog", (dialog) => void dialog.accept());
  await page.getByRole("button", { name: "删除" }).click();

  await expect(page.getByText("还没有知识库")).toBeVisible();
  expect((await getInvokeCalls(page, "kb_delete")).length).toBeGreaterThan(0);
});

test("导入/导出/融合入口可见（W6 验收补）", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("button", { name: "导入知识库（ZIP）" })).toBeVisible();
  await expect(page.getByRole("button", { name: "融合知识库" })).toBeVisible();
  await expect(page.getByLabel("融合源知识库")).toBeVisible();
  await expect(page.getByRole("button", { name: "导出" }).first()).toBeVisible();
});
