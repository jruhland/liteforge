import { createFileRoute } from "@tanstack/react-router";
import { sharedClient } from "../../../shared/client";
import { getFlavorInfo, resolveRouteFlavor } from "../../../shared/flavors";
import {
  WebNewsHomeView,
  type WebNewsHomeInitialData,
} from "../../../shared/WebNewsHomeView";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/{-$flavor}/")({
  loader: async ({ params }): Promise<WebNewsHomeInitialData> => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const [newsRes, codexRes, recentReports, packsRes] = await Promise.all([
      sharedClient
        .listNews({ flavor: fl, limit: 28 })
        .catch(() => ({ flavor: fl, total: 0, posts: [] })),
      sharedClient
        .searchCodex({ q: "", kind: "all", flavor: fl, limit: 8 })
        .catch(() => ({ flavor: fl, query: "", kind: "all", results: [] })),
      sharedClient
        .listLogReports({ flavor: fl, scope: "public", limit: 5 })
        .catch(() => []),
      sharedClient
        .listCommunityPacks({ flavor: fl, scope: "public", sort: "popular" })
        .catch(() => ({ packs: [], total: 0 })),
    ]);
    return {
      flavor: fl,
      posts: newsRes.posts,
      codexHighlights: codexRes.results,
      recentReports,
      topPacks: packsRes.packs.slice(0, 5),
    };
  },
  head: ({ loaderData }) => {
    const fl = getFlavorInfo(loaderData?.flavor || "forever");
    const latestTitle = loaderData?.posts[0]?.title;
    const title = `LiteForge — ${fl.label} News, Blue Tracker & Codex Database`;
    const desc = latestTitle
      ? `Latest ${fl.label} Blue Post: "${latestTitle}" — plus the open WoW Codex database, Auction House prices, and raid logs.`
      : `World of Warcraft Blue Post news tracker, open Codex database, Auction House market prices, and raid logs.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: NewsLandingRouteComponent,
});

function NewsLandingRouteComponent() {
  const loaderData = Route.useLoaderData();
  const params = Route.useParams();
  const { activeFlavor, activeRegion } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
    : activeFlavor;

  return (
    <WebNewsHomeView
      activeFlavor={effectiveFlavor}
      activeRegion={activeRegion}
      initialData={loaderData}
    />
  );
}
