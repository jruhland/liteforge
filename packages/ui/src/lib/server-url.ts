export const DEFAULT_SERVER_BASE = "https://lite-forge.app";

const BUILTIN_AND_RETIRED_LITEFORGE_HOSTS = new Set([
  "liteforge-market.fly.dev",
  "liteforge.fly.dev",
  "liteforge.gg",
  "www.liteforge.gg",
  "www.lite-forge.app",
  "lite-forge.app",
]);

/**
 * Canonicalizes a persisted or user-supplied server URL override.
 * Returns `null` ("follow the built-in `DEFAULT_SERVER_BASE`") whenever the input is
 * blank, matches `DEFAULT_SERVER_BASE`, or points to any retired LiteForge host so
 * default URLs are never frozen into user config. Genuine custom overrides (e.g.
 * `http://127.0.0.1:8080` or a self-hosted domain) are preserved without trailing slashes.
 */
export function canonicalizeCustomServerBase(
  baseUrl?: string | null,
): string | null {
  const trimmed = (baseUrl ?? "").trim().replace(/\/+$/, "");
  if (!trimmed) return null;
  try {
    const candidate = trimmed.includes("://") ? trimmed : `https://${trimmed}`;
    const parsed = new URL(candidate);
    if (BUILTIN_AND_RETIRED_LITEFORGE_HOSTS.has(parsed.hostname.toLowerCase())) {
      return null;
    }
  } catch {
    // preserve non-URL custom values as trimmed
  }
  return trimmed;
}

/**
 * Resolves the effective LiteForge server base URL from an optional custom override.
 */
export function resolveServerBase(customBase?: string | null): string {
  return canonicalizeCustomServerBase(customBase) ?? DEFAULT_SERVER_BASE;
}
