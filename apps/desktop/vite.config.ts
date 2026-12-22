import { resolve } from "node:path";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { redact } from "@tanstack/redact/vite";

const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  publicDir: resolve(import.meta.dirname, "../web/public"),
  plugins: [react(), redact({ features: { hydration: false } })],
  clearScreen: false,
  build: {
    outDir: resolve(import.meta.dirname, "../../dist/desktop"),
    emptyOutDir: true,
  },
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
