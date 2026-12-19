import { defineConfig } from "vite";
import preact from "@preact/preset-vite";

// Builds the shared Preact + LiteForge CSS Web SPA served directly by the Rust Axum server.
export default defineConfig({
  plugins: [preact()],
  build: {
    outDir: "dist-web",
    emptyOutDir: true,
    rollupOptions: {
      input: "index.web.html",
    },
  },
});
