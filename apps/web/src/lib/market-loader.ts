import { sharedClient } from "@liteforge/ui/lib/client";
import {
  DEFAULT_GAME_REGION,
  DEFAULT_MARKET_DAYS,
  type GameRegion,
  type MarketDays,
} from "@liteforge/ui/lib/preferences";
import type { WebMarketInitialData } from "@liteforge/ui/components/web-market-view";

export async function loadMarketSsrData(
  flavor = "forever",
  preferredRealm?: string,
  initialQuery?: string,
  initialItemId?: number,
  days: MarketDays = DEFAULT_MARKET_DAYS,
  region: GameRegion = DEFAULT_GAME_REGION,
): Promise<WebMarketInitialData> {
  const allRealms = await sharedClient.listRealms().catch(() => []);
  const flavorRealms = allRealms.filter((r) => r.flavor === flavor);
  const realms = flavorRealms.filter(
    (r) => (r.region || "us").toLowerCase() === region,
  );

  let selectedIdx = 0;
  if (preferredRealm && realms.length > 0) {
    const byRealm = realms.findIndex(
      (r) => r.realm.toLowerCase() === preferredRealm.toLowerCase(),
    );
    if (byRealm >= 0) selectedIdx = byRealm;
  }

  const target = realms[selectedIdx] ?? null;
  const marketResp = target
    ? await sharedClient
        .getRealmMarket({
          flavor: target.flavor,
          region: target.region,
          ruleset: target.ruleset,
          realm: target.realm,
          days,
          limit: initialQuery?.trim() ? 25 : 24,
          q: initialQuery,
        })
        .catch(() => null)
    : null;

  const sorted = [...(marketResp?.items ?? [])].sort(
    (a, b) =>
      Number(Boolean(b.name)) - Number(Boolean(a.name)) ||
      b.candles.length - a.candles.length ||
      b.c - a.c,
  );

  // During SSR (`typeof window === "undefined"`), serialize only the initial
  // visible window (+ any deep-linked `?item=` / `?q=` matches) so initial SSR
  // HTML stays ~80 KB (<90ms TTFB).
  if (typeof window === "undefined" && sorted.length > 24) {
    const qLow = (initialQuery || "").trim().toLowerCase();
    const numQ = qLow ? Number(qLow.replace(/^#/, "")) : NaN;
    const picked: typeof sorted = [];
    const seen = new Set<number>();

    if (initialItemId && initialItemId > 0) {
      const exact = sorted.find((it) => it.id === initialItemId);
      if (exact) {
        picked.push(exact);
        seen.add(exact.id);
      }
    }

    if (qLow) {
      for (const it of sorted) {
        if (seen.has(it.id)) continue;
        const matched =
          (!Number.isNaN(numQ) && numQ > 0 && it.id === numQ) ||
          (it.name || "").toLowerCase().includes(qLow) ||
          (it.typeLabel || "").toLowerCase().includes(qLow) ||
          (it.subtypeLabel || "").toLowerCase().includes(qLow);
        if (matched) {
          picked.push(it);
          seen.add(it.id);
          if (picked.length >= 24) break;
        }
      }
    }

    for (const it of sorted) {
      if (picked.length >= 24) break;
      if (!seen.has(it.id)) {
        picked.push(it);
        seen.add(it.id);
      }
    }

    return {
      realms: flavorRealms,
      selectedIdx,
      items: picked,
      totalItemCount: sorted.length,
      days,
      region,
    };
  }

  return {
    realms: flavorRealms,
    selectedIdx,
    items: sorted,
    totalItemCount: sorted.length,
    days,
    region,
  };
}
