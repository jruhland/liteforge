import { resolve } from "node:path";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { redact } from "@tanstack/redact/vite";

// Builds a self-contained single-file JS + CSS bundle for Hot-UI Over-The-Air updates.
export default defineConfig({
  publicDir: resolve(import.meta.dirname, "../web/public"),
  plugins: [react(), redact({ features: { hydration: false } })],
  build: {
    outDir: resolve(import.meta.dirname, "../../dist/ota"),
    emptyOutDir: true,
    cssCodeSplit: false,
    rollupOptions: {
      input: resolve(import.meta.dirname, "src/app-entry.tsx"),
      output: {
        format: "es",
        entryFileNames: "ui-bundle.js",
        chunkFileNames: "ui-bundle.js",
        assetFileNames: (assetInfo) =>
          assetInfo.names?.some((n) => n.endsWith(".css")) ||
          assetInfo.name?.endsWith(".css")
            ? "ui-bundle.css"
            : "[name][extname]",
        inlineDynamicImports: true,
      },
    },
  },
});
