import fs from "node:fs";
import path from "node:path";

import { expect, test } from "@playwright/test";

import { installDefaultMock } from "./helpers";

/**
 * W5-D2 前端关键交互性能采集（owner：D）。
 *
 * 采集页面加载、知识库列表首帧、检索渲染的墙钟耗时，写入 `tests/e2e/artifacts/perf-report.json`
 * （供验收汇总）。断言用宽松上界，仅防止明显回归，不构成硬性性能闸门（P-04/P-06 真值归 B/A 侧
 * integration/bench）。纯前端（vite preview + mock），不含真实后端/模型耗时。
 */
test.beforeEach(async ({ page }) => {
  await installDefaultMock(page);
});

test("采集关键交互性能指标", async ({ page }) => {
  const metrics: Record<string, number> = {};

  const loadStart = Date.now();
  await page.goto("/");
  await expect(page.locator(".kb-list").getByText("示例知识库")).toBeVisible();
  metrics.kb_list_first_render_ms = Date.now() - loadStart;

  const nav = await page.evaluate(() => {
    const entry = performance.getEntriesByType("navigation")[0] as PerformanceNavigationTiming;
    return {
      dom_content_loaded_ms: Math.round(entry.domContentLoadedEventEnd),
      load_event_ms: Math.round(entry.loadEventEnd),
    };
  });
  metrics.dom_content_loaded_ms = nav.dom_content_loaded_ms;
  metrics.load_event_ms = nav.load_event_ms;

  // 打开知识库（检索按钮依赖 kbId，未打开时被禁用）。
  await page.getByRole("button", { name: "打开/切换" }).first().click();
  await expect(page.getByText("已打开：示例知识库")).toBeVisible();

  await page.getByRole("link", { name: "检索" }).click();
  await page.getByRole("button", { name: /新建标签/ }).click();
  await page.getByLabel("查询串").fill("折射率");

  const searchStart = Date.now();
  await page.getByRole("button", { name: "检索" }).click();
  await expect(page.getByText("notes/optics.md").first()).toBeVisible();
  metrics.search_render_ms = Date.now() - searchStart;

  const tabStart = Date.now();
  await page.getByRole("button", { name: /新建标签/ }).click();
  await expect(page.getByRole("tab")).toHaveCount(2);
  metrics.tab_switch_ms = Date.now() - tabStart;

  // 宽松上界：纯前端 mock 下所有交互应在秒级完成，防止明显回归。
  expect(metrics.kb_list_first_render_ms).toBeLessThan(10_000);
  expect(metrics.search_render_ms).toBeLessThan(10_000);
  expect(metrics.tab_switch_ms).toBeLessThan(10_000);

  const report = { generated_at: new Date().toISOString(), metrics };
  const outDir = path.resolve(__dirname, "..", "artifacts");
  fs.mkdirSync(outDir, { recursive: true });
  fs.writeFileSync(path.join(outDir, "perf-report.json"), JSON.stringify(report, null, 2));
});
