import { createFileRoute } from "@tanstack/react-router";
import { sharedClient } from "@liteforge/ui/lib/client";
import { getFlavorInfo, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import { getClientRegion } from "@liteforge/ui/lib/preferences";
import {
  WebNewsHomeView,
  type WebNewsHomeInitialData,
} from "@liteforge/ui/components/web-news-home-view";
import { getServerUserPrefs, useWebShell } from "../../contexts/shell-context";

export const Route = createFileRoute("/{-$flavor}/")({
  loader: async ({ params }): Promise<WebNewsHomeInitialData> => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const region =
      typeof window === "undefined"
        ? (await getServerUserPrefs()).region
        : getClientRegion();
    const [newsRes, codexRes, worldRankings, packsRes] = await Promise.all([
      sharedClient
        .listNews({ flavor: fl, region, limit: 28 })
        .catch(() => ({ flavor: fl, region, total: 0, posts: [] })),
      sharedClient
        .searchCodex({ q: "", kind: "all", flavor: fl, limit: 8 })
        .catch(() => ({ flavor: fl, query: "", kind: "all", results: [] })),
      sharedClient.listGuildRankings(fl).catch(() => []),
      sharedClient
        .listCommunityPacks({ flavor: fl, scope: "public", sort: "popular" })
        .catch(() => ({ packs: [], total: 0 })),
    ]);
    return {
      flavor: fl,
      region,
      posts: newsRes.posts,
      codexHighlights: codexRes.results,
      worldRankings: worldRankings.slice(0, 8),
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
  const { activeFlavor, activeRegion, webSession, bnetSignInUrl, showToast } =
    useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
    : activeFlavor;

  return (
    <WebNewsHomeView
      activeFlavor={effectiveFlavor}
      activeRegion={activeRegion}
      authUser={webSession?.user ?? null}
      loginUrl={bnetSignInUrl}
      showToast={showToast}
      initialData={loaderData}
    />
  );
}
