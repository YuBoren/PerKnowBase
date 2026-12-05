import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri 生产构建从 src-tauri 用相对路径加载 ../../ui/dist（见 tauri.conf.json）。
// 开发态由 Tauri 的 beforeDevCommand 起 Vite，默认 1420 端口。
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    // Tauri 的 WebView2/WKWebView/WebKitGTK 都支持 ES2022；不降到更低以免多打 polyfill。
    target: "es2022",
    sourcemap: false,
  },
  test: {
    environment: "node",
    include: ["src/**/*.test.ts", "src/**/*.test.tsx"],
  },
});
