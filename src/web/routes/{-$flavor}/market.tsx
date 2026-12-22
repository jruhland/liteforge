import { createFileRoute, useNavigate } from "@tanstack/react-router";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "../../../shared/flavors";
import { sanitizeSearchText } from "../../../shared/safeUrl";
import { WebMarketView } from "../../../shared/WebMarketView";
import { loadMarketSsrData } from "../../marketLoader";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/{-$flavor}/market")({
  validateSearch: (
    search: Record<string, unknown>,
  ): { q?: string; realm?: string; item?: number } => {
    const rawItem = Number(search.item);
    const q = sanitizeSearchText(search.q, 120);
    const realm = sanitizeSearchText(search.realm, 64);
    return {
      ...(q ? { q } : {}),
      ...(realm ? { realm } : {}),
      ...(!Number.isNaN(rawItem) && rawItem > 0
        ? { item: Math.floor(rawItem) }
        : {}),
    };
  },
  loaderDeps: ({ search }) => ({
    realm: search.realm,
    q: search.q,
    item: search.item,
  }),
  loader: ({ params, deps }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    return loadMarketSsrData(fl, deps.realm, deps.q, deps.item);
  },
  head: ({ params }) => {
    const flLabel = getFlavorInfo(resolveRouteFlavor(params.flavor)).label;
    const title = `${flLabel} Auction House Market & Price History — LiteForge`;
    const desc = `Daily OHLC candlestick charts, supply depth, and 30-day ${flLabel} Auction House buyout trends on LiteForge.`;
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
  const { activeFlavor, showToast } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
    : activeFlavor;

  return (
    <WebMarketView
      activeFlavor={effectiveFlavor}
      initialQuery={search.q}
      initialRealm={search.realm}
      initialItemId={search.item}
      initialData={loaderData}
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
