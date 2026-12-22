import { createServerFn } from "@tanstack/react-start";
import {
  getCookie,
  getRequestHeader,
  getRequestUrl,
  setCookie,
} from "@tanstack/react-start/server";
import { createContext, useContext } from "react";
import type { PlannerDraftSeed } from "@liteforge/ui/components/armory-view";
import { resolveApiBase } from "@liteforge/ui/lib/client";
import {
  DEFAULT_GAME_REGION,
  DEFAULT_MARKET_DAYS,
  GAME_REGION_COOKIE,
  MARKET_DAYS_COOKIE,
  parseGameRegion,
  parseMarketDays,
  type GameRegion,
  type MarketDays,
} from "@liteforge/ui/lib/preferences";
import type {
  ArmoryCharacterSummary,
  SharedAuthSession,
  SharedAuthUser,
} from "@liteforge/ui/lib/types";

export const getServerSessionUser = createServerFn({ method: "GET" }).handler(
  async (): Promise<SharedAuthUser | null> => {
    const cookie = getRequestHeader("cookie");
    if (!cookie || !cookie.includes("lf_session=")) {
      return null;
    }
    try {
      const resp = await fetch(`${resolveApiBase()}/api/v1/auth/me`, {
        headers: {
          Accept: "application/json",
          Cookie: cookie,
        },
      });
      if (!resp.ok) return null;
      const user = (await resp.json()) as SharedAuthUser;
      return user?.id && user?.battletag ? user : null;
    } catch {
      return null;
    }
  },
);

export const getServerUserPrefs = createServerFn({ method: "GET" }).handler(
  async (): Promise<{ region: GameRegion; marketDays: MarketDays }> => {
    const region =
      parseGameRegion(getCookie(GAME_REGION_COOKIE)) ?? DEFAULT_GAME_REGION;
    const marketDays =
      parseMarketDays(getCookie(MARKET_DAYS_COOKIE)) ?? DEFAULT_MARKET_DAYS;
    return { region, marketDays };
  },
);

export const resolveServerMarketPrefs = createServerFn({ method: "GET" }).handler(
  async (): Promise<{ days: MarketDays; region: GameRegion }> => {
    const reqUrl = getRequestUrl();
    const queryDays = parseMarketDays(reqUrl.searchParams.get("days"));
    const queryRegion = parseGameRegion(reqUrl.searchParams.get("region"));
    const cookieDays = parseMarketDays(getCookie(MARKET_DAYS_COOKIE));
    const cookieRegion = parseGameRegion(getCookie(GAME_REGION_COOKIE));

    const days = queryDays ?? cookieDays ?? DEFAULT_MARKET_DAYS;
    const region = queryRegion ?? cookieRegion ?? DEFAULT_GAME_REGION;

    // Query param takes precedence for sharing AND updates the persisted cookie
    const isHttps =
      (getRequestHeader("x-forwarded-proto") || "").toLowerCase() === "https";
    if (queryDays && queryDays !== cookieDays) {
      setCookie(MARKET_DAYS_COOKIE, String(days), {
        path: "/",
        maxAge: 60 * 60 * 24 * 365,
        sameSite: "lax",
        secure: isHttps,
      });
    }
    if (queryRegion && queryRegion !== cookieRegion) {
      setCookie(GAME_REGION_COOKIE, region, {
        path: "/",
        maxAge: 60 * 60 * 24 * 365,
        sameSite: "lax",
        secure: isHttps,
      });
    }
    return { days, region };
  },
);

export interface WebShellContextValue {
  activeFlavor: string;
  setActiveFlavor: (flavor: string) => void;
  activeRegion: GameRegion;
  setActiveRegion: (region: GameRegion) => void;
  webSession: SharedAuthSession | null;
  setWebSession: (sess: SharedAuthSession | null) => void;
  bnetSignInUrl: string;
  requestSignIn: () => void;
  hasBnetProfileScope: boolean;
  requestBnetProfileScope: () => void;
  myArmoryChars: ArmoryCharacterSummary[];
  setMyArmoryChars: (chars: ArmoryCharacterSummary[]) => void;
  plannerSeed: PlannerDraftSeed | null;
  setPlannerSeed: (seed: PlannerDraftSeed | null) => void;
  focusGlobalSearch: (prefill?: string) => void;
  openGuildsModal: () => void;
  showToast: (msg: string, isErr?: boolean) => void;
}

export const WebShellContext = createContext<WebShellContextValue>({
  activeFlavor: "forever",
  setActiveFlavor: () => {},
  activeRegion: DEFAULT_GAME_REGION,
  setActiveRegion: () => {},
  webSession: null,
  setWebSession: () => {},
  bnetSignInUrl: "/api/v1/auth/bnet/authorize?return_to=%2F",
  requestSignIn: () => {},
  hasBnetProfileScope: true,
  requestBnetProfileScope: () => {},
  myArmoryChars: [],
  setMyArmoryChars: () => {},
  plannerSeed: null,
  setPlannerSeed: () => {},
  focusGlobalSearch: () => {},
  openGuildsModal: () => {},
  showToast: () => {},
});

export function useWebShell(): WebShellContextValue {
  return useContext(WebShellContext);
}
