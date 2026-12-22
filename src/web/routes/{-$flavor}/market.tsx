import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "../../../shared/flavors";
import {
  getClientMarketDays,
  getClientRegion,
  parseGameRegion,
  parseMarketDays,
  setClientMarketDays,
  setClientRegion,
  type GameRegion,
  type MarketDays,
} from "../../../shared/preferences";
import { sanitizeSearchText } from "../../../shared/safeUrl";
import { WebMarketView } from "../../../shared/WebMarketView";
import { loadMarketSsrData } from "../../marketLoader";
import { resolveServerMarketPrefs, useWebShell } from "../../shellContext";

interface MarketSearchParams {
  q?: string;
  realm?: string;
  item?: number;
  days?: MarketDays;
  region?: GameRegion;
}

export const Route = createFileRoute("/{-$flavor}/market")({
  validateSearch: (search: Record<string, unknown>): MarketSearchParams => {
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
  loaderDeps: ({ search }) => ({
    realm: search.realm,
    q: search.q,
    item: search.item,
    days: search.days,
    region: search.region,
  }),
  loader: async ({ params, deps }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    let effectiveDays: MarketDays;
    let effectiveRegion: GameRegion;

    if (typeof window === "undefined") {
      const resolved = await resolveServerMarketPrefs();
      effectiveDays = deps.days ?? resolved.days;
      effectiveRegion = deps.region ?? resolved.region;
    } else {
      effectiveDays = deps.days ?? getClientMarketDays();
      effectiveRegion = deps.region ?? getClientRegion();
      if (deps.days) setClientMarketDays(deps.days);
      if (deps.region) setClientRegion(deps.region);
    }

    return loadMarketSsrData(
      fl,
      deps.realm,
      deps.q,
      deps.item,
      effectiveDays,
      effectiveRegion,
    );
  },
  head: ({ params }) => {
    const flLabel = getFlavorInfo(resolveRouteFlavor(params.flavor)).label;
    const title = `${flLabel} Auction House Market & Price History — LiteForge`;
    const desc = `Daily OHLC candlestick charts, supply depth, and ${flLabel} Auction House buyout trends (7d / 14d / 30d) on LiteForge.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: MarketRouteComponent,
});

function MarketRouteComponent() {
  const loaderData = Route.useLoaderData();
  const search = Route.useSearch();
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor, activeRegion, setActiveRegion, showToast } =
    useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  // Shared URL query params take precedence and update persisted cookies + shell region
  useEffect(() => {
    if (search.days) {
      setClientMarketDays(search.days);
    }
  }, [search.days]);

  useEffect(() => {
    if (search.region && search.region !== activeRegion) {
      setActiveRegion(search.region);
    }
  }, [search.region]);

  const effectiveDays: MarketDays =
    search.days ?? loaderData.days ?? getClientMarketDays();
  const effectiveRegion: GameRegion =
    search.region ?? activeRegion ?? loaderData.region ?? "us";

  return (
    <WebMarketView
      activeFlavor={effectiveFlavor}
      activeRegion={effectiveRegion}
      days={effectiveDays}
      initialQuery={search.q}
      initialRealm={search.realm}
      initialItemId={search.item}
      initialData={loaderData}
      onChangeDays={(nextDays) => {
        setClientMarketDays(nextDays);
        void navigate({
          to: "/{-$flavor}/market",
          params: { flavor: flSlug },
          search: {
            ...search,
            days: nextDays,
          },
          replace: true,
        });
      }}
      onChangeRegion={(nextRegion) => {
        setActiveRegion(nextRegion);
        void navigate({
          to: "/{-$flavor}/market",
          params: { flavor: flSlug },
          search: {
            ...search,
            region: nextRegion,
            realm: undefined,
          },
          replace: true,
        });
      }}
      onOpenCodexEntity={(kind, id, fl) => {
        void navigate({
          to: "/{-$flavor}/codex/$kind/$id",
          params: {
            flavor: flavorToSlug(fl || effectiveFlavor),
            kind,
            id: String(id),
          },
        });
      }}
      onOpenCodexItem={(itemId, fl) => {
        void navigate({
          to: "/{-$flavor}/codex/$kind/$id",
          params: {
            flavor: flavorToSlug(fl || effectiveFlavor),
            kind: "item",
            id: String(itemId),
          },
        });
      }}
      showToast={showToast}
    />
  );
}
