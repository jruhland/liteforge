import { createFileRoute, redirect } from "@tanstack/react-router";
import { flavorToSlug, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import {
  parseGameRegion,
  parseMarketDays,
  type GameRegion,
  type MarketDays,
} from "@liteforge/ui/lib/preferences";
import { sanitizeSearchText } from "@liteforge/ui/lib/safe-url";

interface MarketRedirectSearch {
  q?: string;
  realm?: string;
  item?: number;
  days?: MarketDays;
  region?: GameRegion;
}

/**
 * Auction House pricing and saved watchlists now live directly inside Codex
 * (`/{flavor}/codex` with `?list=<id>`, `/{flavor}/codex/item/<id>`, and `/{flavor}/lists`).
 * Preserve `/{flavor}/market` as a clean redirect so old bookmarks and links never 404.
 */
export const Route = createFileRoute("/{-$flavor}/market")({
  validateSearch: (search: Record<string, unknown>): MarketRedirectSearch => {
    const rawItem = Number(search.item);
    const q = sanitizeSearchText(search.q, 120);
    const realm = sanitizeSearchText(search.realm, 64);
    const days = parseMarketDays(search.days);
    const region = parseGameRegion(search.region);
    return {
      ...(q ? { q } : {}),
      ...(realm ? { realm } : {}),
      ...(!Number.isNaN(rawItem) && rawItem > 0
        ? { item: Math.floor(rawItem) }
        : {}),
      ...(days ? { days } : {}),
      ...(region ? { region } : {}),
    };
  },
  beforeLoad: ({ params, search }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const slug = flavorToSlug(fl);
    if (search.item) {
      throw redirect({
        to: "/{-$flavor}/codex/$kind/$id",
        params: {
          flavor: slug,
          kind: "items",
          id: String(search.item),
        },
        search: {
          ...(search.days ? { days: search.days } : {}),
        },
      });
    }
    throw redirect({
      to: "/{-$flavor}/codex",
      params: { flavor: slug },
      search: {
        ...(search.q ? { q: search.q } : {}),
        ...(search.days ? { days: search.days } : {}),
        ...(search.region ? { region: search.region } : {}),
        ...(search.realm ? { realm: search.realm } : {}),
      },
    });
  },
  component: () => null,
});
