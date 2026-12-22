/**
 * Shared cookie-backed user preferences (`lf_market_days` and `lf_region`)
 * readable on both SSR (via HTTP Cookie header) and client (`document.cookie`).
 */

export type MarketDays = 7 | 14 | 30;
export const MARKET_DAYS_OPTIONS: readonly MarketDays[] = [7, 14, 30] as const;
export const DEFAULT_MARKET_DAYS: MarketDays = 7;
export const MARKET_DAYS_COOKIE = "lf_market_days";

export type GameRegion = "us" | "eu";
export const GAME_REGIONS: readonly GameRegion[] = ["us", "eu"] as const;
export const DEFAULT_GAME_REGION: GameRegion = "us";
export const GAME_REGION_COOKIE = "lf_region";

const ONE_YEAR_SECS = 60 * 60 * 24 * 365;

/**
 * Parses `7`, `14`, `30` (or `"7d"`, `"14d"`, `"30d"`) strictly into a valid `MarketDays`.
 */
export function parseMarketDays(raw: unknown): MarketDays | undefined {
  if (typeof raw === "number") {
    return raw === 7 || raw === 14 || raw === 30 ? raw : undefined;
  }
  if (typeof raw === "string") {
    const clean = raw.trim().toLowerCase().replace(/d$/, "");
    if (clean === "7") return 7;
    if (clean === "14") return 14;
    if (clean === "30") return 30;
  }
  return undefined;
}

/**
 * Parses `"us"` or `"eu"` (case-insensitive) strictly into a valid `GameRegion`.
 */
export function parseGameRegion(raw: unknown): GameRegion | undefined {
  if (typeof raw !== "string") return undefined;
  const clean = raw.trim().toLowerCase();
  if (clean === "us" || clean === "eu") return clean;
  return undefined;
}

export function readClientCookie(name: string): string | undefined {
  if (typeof document === "undefined") return undefined;
  const pairs = document.cookie ? document.cookie.split(";") : [];
  const prefix = `${name}=`;
  for (const part of pairs) {
    const trimmed = part.trim();
    if (trimmed.startsWith(prefix)) {
      try {
        return decodeURIComponent(trimmed.slice(prefix.length));
      } catch {
        return trimmed.slice(prefix.length);
      }
    }
  }
  return undefined;
}

export function writeClientCookie(name: string, value: string): void {
  if (typeof document === "undefined") return;
  const isHttps =
    typeof window !== "undefined" && window.location?.protocol === "https:";
  const secure = isHttps ? "; Secure" : "";
  document.cookie = `${name}=${encodeURIComponent(value)}; Path=/; Max-Age=${ONE_YEAR_SECS}; SameSite=Lax${secure}`;
}

export function getClientMarketDays(): MarketDays {
  return parseMarketDays(readClientCookie(MARKET_DAYS_COOKIE)) ?? DEFAULT_MARKET_DAYS;
}

export function setClientMarketDays(days: MarketDays): void {
  writeClientCookie(MARKET_DAYS_COOKIE, String(days));
}

export function getClientRegion(): GameRegion {
  return parseGameRegion(readClientCookie(GAME_REGION_COOKIE)) ?? DEFAULT_GAME_REGION;
}

export function setClientRegion(region: GameRegion): void {
  writeClientCookie(GAME_REGION_COOKIE, region);
}
