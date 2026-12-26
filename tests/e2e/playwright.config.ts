import { defineConfig, devices } from "@playwright/test";

/**
 * E2E 骨架（PD-04，owner：D）。
 *
 * Phase-0 只验证前端壳：用 `vite preview` 起 `apps/ui/dist`，不依赖 Tauri 运行时
 * （IPC 由 Phase-1 的集成测试覆盖，见 tests/integration）。
 * 浏览器需本地安装一次：`pnpm --dir apps/ui exec playwright install chromium`。
 */
export default defineConfig({
  testDir: "./specs",
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  reporter: [["list"], ["html", { outputFolder: "artifacts/report", open: "never" }]],
  use: {
    baseURL: "http://127.0.0.1:4173",
    trace: "on-first-retry",
    screenshot: "only-on-failure",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
  webServer: {
    command: "node node_modules/vite/bin/vite.js preview --port 4173 --strictPort --host 127.0.0.1",
    cwd: "../../apps/ui",
    url: "http://127.0.0.1:4173",
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});
