import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { flavorToSlug, normalizeGameFlavor } from "../../shared/flavors";
import { WebMarketView } from "../../shared/WebMarketView";
import { loadMarketSsrData } from "../marketLoader";
import { useWebShell } from "../shellContext";

export const Route = createFileRoute("/market")({
  validateSearch: (
    search: Record<string, unknown>,
  ): { q?: string; realm?: string; flavor?: string } => ({
    ...(typeof search.q === "string" && search.q.trim()
      ? { q: search.q.trim() }
      : {}),
    ...(typeof search.realm === "string" && search.realm.trim()
      ? { realm: search.realm.trim() }
      : {}),
    ...(typeof search.flavor === "string" && search.flavor.trim()
      ? { flavor: normalizeGameFlavor(search.flavor) }
      : {}),
  }),
  loaderDeps: ({ search }) => ({
    realm: search.realm,
    flavor: search.flavor ?? "forever",
  }),
  loader: ({ deps }) => loadMarketSsrData(deps.flavor, deps.realm),
  head: () => {
    const title = "Auction House Market & Price History — LiteForge";
    const desc =
      "Daily OHLC candlestick charts, supply depth, and 30-day Auction House buyout trends across WoW Forever, Classic & Retail.";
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
  const navigate = useNavigate();
  const { activeFlavor, showToast } = useWebShell();

  return (
    <WebMarketView
      activeFlavor={activeFlavor}
      initialQuery={search.q}
      initialRealm={search.realm}
      initialData={loaderData}
      onOpenCodexItem={(itemId, fl) => {
        void navigate({
          to: "/$flavor/$kind/$id",
          params: {
            flavor: flavorToSlug(fl || activeFlavor),
            kind: "item",
            id: String(itemId),
          },
        });
      }}
      showToast={showToast}
    />
  );
}
