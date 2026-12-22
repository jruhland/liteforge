import { Link, useRouter, type ErrorComponentProps } from "@tanstack/react-router";
import { useEffect, useState } from "react";

const CHUNK_RELOAD_KEY = "lf_chunk_reload_at";
const CHUNK_RELOAD_COOLDOWN_MS = 15_000;

/**
 * Detects dynamic-import / CSS preload failures caused by deploying a new release
 * while a user still has an older browser tab open (chunk hash mismatch).
 */
export function isStaleChunkError(error: unknown): boolean {
  if (!error) return false;
  const msg =
    error instanceof Error
      ? `${error.name} ${error.message}`
      : typeof error === "string"
        ? error
        : "";
  return (
    msg.includes("Failed to fetch dynamically imported module") ||
    msg.includes("Importing a module script failed") ||
    msg.includes("error loading dynamically imported module") ||
    msg.includes("Loading chunk") ||
    msg.includes("Loading CSS chunk") ||
    msg.includes("Unable to preload CSS") ||
    msg.includes("ChunkLoadError")
  );
}

/**
 * Triggers a single loop-safe page reload to pick up the newly deployed bundle.
 * Returns `true` if a reload was initiated, `false` if skipped (SSR or cooldown).
 */
export function tryRecoverFromStaleChunk(): boolean {
  if (typeof window === "undefined") return false;
  try {
    const raw = window.sessionStorage.getItem(CHUNK_RELOAD_KEY);
    const last = raw ? Number(raw) : 0;
    const now = Date.now();
    if (Number.isFinite(last) && last > 0 && now - last < CHUNK_RELOAD_COOLDOWN_MS) {
      return false;
    }
    window.sessionStorage.setItem(CHUNK_RELOAD_KEY, String(now));
    window.location.reload();
    return true;
  } catch {
    return false;
  }
}

let preloadListenerInstalled = false;

/**
 * Installs a global `vite:preloadError` listener once per browser tab so stale
 * lazy-route chunks recover automatically on hot deploys before crashing UI.
 */
export function installStaleChunkListener(): void {
  if (typeof window === "undefined" || preloadListenerInstalled) return;
  preloadListenerInstalled = true;
  window.addEventListener("vite:preloadError", (event) => {
    event.preventDefault();
    tryRecoverFromStaleChunk();
  });
}

export function LiteForgeErrorBoundary({ error, reset }: ErrorComponentProps) {
  const router = useRouter();
  const staleChunk = isStaleChunkError(error);
  const [reloading, setReloading] = useState(false);

  useEffect(() => {
    if (staleChunk) {
      if (tryRecoverFromStaleChunk()) {
        setReloading(true);
      }
    }
  }, [staleChunk]);

  const message =
    error instanceof Error
      ? error.message
      : typeof error === "string"
        ? error
        : "An unexpected error occurred while rendering this view.";

  return (
    <div className="lf-news-page">
      <div
        className="lf-section-card"
        style={{
          padding: "28px",
          marginTop: "24px",
          borderColor: "rgba(212, 169, 85, 0.35)",
        }}
      >
        <h2 style={{ marginTop: 0 }}>
          {staleChunk ? "A New Version of LiteForge Is Live" : "Something Went Wrong"}
        </h2>
        <p style={{ color: "var(--web-ink-secondary)", lineHeight: 1.5 }}>
          {staleChunk
            ? reloading
              ? "Updating to the latest release and reloading this page…"
              : "This tab is running an older bundle from before the latest deploy. Reload to continue seamlessly."
            : message}
        </p>
        <div style={{ display: "flex", flexWrap: "wrap", gap: "10px", marginTop: "16px" }}>
          {!staleChunk && (
            <button
              type="button"
              className="lf-blue-read-btn"
              onClick={() => {
                reset();
                void router.invalidate();
              }}
            >
              Try Again
            </button>
          )}
          <button
            type="button"
            className="lf-blue-read-btn"
            onClick={() => {
              if (typeof window !== "undefined") window.location.reload();
            }}
          >
            Reload Page
          </button>
          <Link
            to="/{-$flavor}"
            params={{ flavor: "forever" }}
            className="lf-blue-read-btn"
            style={{
              display: "inline-flex",
              textDecoration: "none",
              opacity: 0.85,
            }}
          >
            Return to Blue Tracker
          </Link>
        </div>
      </div>
    </div>
  );
}

export function LiteForgeNotFound() {
  return (
    <div className="lf-news-page">
      <div
        className="lf-section-card"
        style={{
          padding: "28px",
          marginTop: "24px",
          borderColor: "rgba(212, 169, 85, 0.35)",
        }}
      >
        <h2 style={{ marginTop: 0 }}>404 — Entry Not Found</h2>
        <p style={{ color: "var(--web-ink-secondary)", lineHeight: 1.5 }}>
          The requested LiteForge page or Codex entry does not exist or may have moved.
        </p>
        <div style={{ display: "flex", flexWrap: "wrap", gap: "10px", marginTop: "16px" }}>
          <Link
            to="/{-$flavor}"
            params={{ flavor: "forever" }}
            className="lf-blue-read-btn"
            style={{ display: "inline-flex", textDecoration: "none" }}
          >
            Return to Blue Tracker
          </Link>
          <Link
            to="/{-$flavor}/codex"
            params={{ flavor: "forever" }}
            className="lf-blue-read-btn"
            style={{ display: "inline-flex", textDecoration: "none", opacity: 0.85 }}
          >
            Browse Codex
          </Link>
        </div>
      </div>
    </div>
  );
}
