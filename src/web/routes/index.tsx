import { createFileRoute } from "@tanstack/react-router";
import { sharedClient } from "../../shared/client";
import { getFlavorInfo, normalizeGameFlavor } from "../../shared/flavors";
import {
  WebNewsHomeView,
  type WebNewsHomeInitialData,
} from "../../shared/WebNewsHomeView";
import { useWebShell } from "../shellContext";

export const Route = createFileRoute("/")({
  validateSearch: (
    search: Record<string, unknown>,
  ): { flavor?: string } => ({
    ...(typeof search.flavor === "string" && search.flavor.trim()
      ? { flavor: normalizeGameFlavor(search.flavor) }
      : {}),
  }),
  loaderDeps: ({ search }) => ({
    flavor: search.flavor ?? "forever",
  }),
  loader: async ({ deps }): Promise<WebNewsHomeInitialData> => {
    const fl = deps.flavor;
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
  const { activeFlavor } = useWebShell();

  return (
    <WebNewsHomeView
      activeFlavor={activeFlavor}
      initialData={loaderData}
    />
  );
}
