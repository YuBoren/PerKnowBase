import { expect, test } from "@playwright/test";

import { getInvokeCalls, installDefaultMock } from "./helpers";

/**
 * 设置面板（FR-15）：通用（主题）、高级（预览字符上限）、LLM 配置、设置导出。
 * 应用级设置经 `settings_get_app`/`settings_update_app`；导出走 `settings_export`。
 */
test.beforeEach(async ({ page }) => {
  await installDefaultMock(page);
});

test("通用设置：切换主题并保存", async ({ page }) => {
  await page.goto("/#/settings");
  await page.getByLabel("主题").selectOption("dark");
  await page
    .locator(".settings-group")
    .filter({ has: page.getByRole("heading", { name: "通用" }) })
    .getByRole("button", { name: "保存" })
    .click();

  const calls = await getInvokeCalls(page, "settings_update_app");
  expect(calls.length).toBeGreaterThan(0);
  const payload = calls[calls.length - 1].args as { payload: { ui: { theme: string } } };
  expect(payload.payload.ui.theme).toBe("dark");
});

test("高级设置：修改预览字符上限并保存", async ({ page }) => {
  await page.goto("/#/settings");
  await page.getByLabel("预览字符上限").fill("500");
  await page
    .locator(".settings-group")
    .filter({ has: page.getByRole("heading", { name: "高级" }) })
    .getByRole("button", { name: "保存" })
    .click();

  const calls = await getInvokeCalls(page, "settings_update_app");
  expect(calls.length).toBeGreaterThan(0);
  const payload = calls[calls.length - 1].args as { payload: { display: { preview_chars: number } } };
  expect(payload.payload.display.preview_chars).toBe(500);
});

test("LLM 配置：启用并保存", async ({ page }) => {
  await page.goto("/#/settings");
  await page.getByRole("checkbox", { name: "启用总结模式" }).check();
  await page.getByLabel("接口地址").fill("https://api.example.com/v1");
  await page.getByLabel("模型名").fill("deepseek-chat");
  await page.getByRole("button", { name: "保存配置" }).click();

  const calls = await getInvokeCalls(page, "settings_update_app");
  const payload = calls[calls.length - 1].args as {
    payload: { llm: { enabled: boolean; cfg: { base_url: string; model: string } } };
  };
  expect(payload.payload.llm.enabled).toBe(true);
  expect(payload.payload.llm.cfg.base_url).toBe("https://api.example.com/v1");
  expect(payload.payload.llm.cfg.model).toBe("deepseek-chat");
});

test("设置导出：生成 JSON 文本", async ({ page }) => {
  await page.goto("/#/settings");
  await page.getByRole("button", { name: "导出 JSON" }).click();

  await expect(page.locator(".settings-transfer__export textarea")).toHaveValue(/storage_root/);
  expect((await getInvokeCalls(page, "settings_export")).length).toBeGreaterThan(0);
});
