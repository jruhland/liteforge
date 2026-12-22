/// <reference types="vite/client" />
import { invoke } from "@tauri-apps/api/core";

interface OtaUiPayload {
  version: string;
  js: string;
  css: string;
}

async function boot() {
  const root = document.getElementById("app")!;

  // In production Tauri builds, check if a verified newer Hot-UI OTA bundle is cached locally.
  if (!import.meta.env.DEV) {
    try {
      const ota = await invoke<OtaUiPayload | null>("get_active_ota_ui");
      if (ota?.js) {
        if (ota.css) {
          document
            .querySelectorAll('link[rel="stylesheet"]')
            .forEach((el) => el.remove());
          const style = document.createElement("style");
          style.dataset.lfOta = ota.version;
          style.textContent = ota.css;
          document.head.appendChild(style);
        }
        const blobUrl = URL.createObjectURL(
          new Blob([ota.js], { type: "text/javascript" }),
        );
        try {
          await import(/* @vite-ignore */ blobUrl);
          if (typeof window.__LITEFORGE_MOUNT__ === "function") {
            window.__LITEFORGE_MOUNT__(root);
            return;
          }
        } finally {
          URL.revokeObjectURL(blobUrl);
        }
      }
    } catch (err) {
      // Automatic crash-safe rollback: clear broken OTA UI and fall back to bundled UI
      console.error("OTA UI mount failed, rolling back to bundled UI:", err);
      await invoke("clear_ota_ui").catch(() => {});
    }
  }

  const { mountLiteForge } = await import("./app-entry");
  mountLiteForge(root);
}

void boot();
