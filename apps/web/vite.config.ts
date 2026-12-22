import { resolve } from "node:path";
import { defineConfig } from "vite";
import { tanstackStart } from "@tanstack/react-start/plugin/vite";
import viteReact from "@vitejs/plugin-react";
import { redact } from "@tanstack/redact/vite";

export default defineConfig({
  build: {
    outDir: resolve(import.meta.dirname, "../../dist/web"),
    emptyOutDir: true,
  },
  ssr: {
    noExternal: true,
  },
  environments: {
    ssr: {
      resolve: {
        noExternal: true,
      },
    },
  },
  server: {
    port: 3001,
    proxy: {
      "/api": "http://127.0.0.1:8080",
      "/auth": "http://127.0.0.1:8080",
      "/login": "http://127.0.0.1:8080",
      "/health": "http://127.0.0.1:8080",
    },
  },
  plugins: [
    tanstackStart({
      srcDirectory: "src",
      router: {
        generatedRouteTree: "./route-tree.gen.ts",
      },
    }),
    viteReact(),
    redact(),
  ],
});
