import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1422,
    strictPort: true,
    // 开发时的 Web 面：/api 转到 studio-sidecar 的命令面（4808）。
    // 不起 sidecar 也不碍事：探测失败，解释页照旧。
    proxy: {
      "/api": { target: "http://127.0.0.1:4808", changeOrigin: true },
    },
  },
  test: {
    // The colour-token test asserts on the stylesheet Tailwind actually ships,
    // so CSS has to go through the compiler instead of being stubbed out.
    css: true,
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: "esnext",
    outDir: "dist",
    rollupOptions: {
      external: ["@tauri-apps/api"],
    },
  },
});