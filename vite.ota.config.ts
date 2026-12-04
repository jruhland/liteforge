import { defineConfig } from "vite";
import preact from "@preact/preset-vite";

// Builds a self-contained single-file JS + CSS bundle for Hot-UI Over-The-Air updates.
export default defineConfig({
  plugins: [preact()],
  build: {
    outDir: "dist-ota",
    emptyOutDir: true,
    cssCodeSplit: false,
    rollupOptions: {
      input: "src/appEntry.tsx",
      output: {
        format: "es",
        entryFileNames: "ui-bundle.js",
        chunkFileNames: "ui-bundle.js",
        assetFileNames: (assetInfo) =>
          assetInfo.name?.endsWith(".css") ? "ui-bundle.css" : "[name][extname]",
        inlineDynamicImports: true,
      },
    },
  },
});
