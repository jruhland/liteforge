import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { resolveApiBase } from "../../../shared/client";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "../../../shared/flavors";
import {
  WebGuildRankingsView,
  type GuildKillRankingRow,
} from "../../../shared/WebGuildHubView";
import { buildOgMeta } from "../../og";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/{-$flavor}/guilds")({
  loader: async ({ params }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const apiBase = resolveApiBase();
    const rankings: GuildKillRankingRow[] = await fetch(
      `${apiBase}/api/v1/guilds/rankings?flavor=${encodeURIComponent(fl)}`,
    )
      .then((r) => (r.ok ? r.json() : { rankings: [] }))
      .then((d) => (Array.isArray(d?.rankings) ? d.rankings : []))
      .catch(() => []);
    return { flavor: fl, rankings };
  },
  head: ({ loaderData }) => {
    const flLabel = getFlavorInfo(loaderData?.flavor || "forever").label;
    return buildOgMeta({
      title: `Guild Kill Rankings (${flLabel}) — LiteForge`,
      description: `Live ${flLabel} guild progression leaderboard ranked by unique boss kills, total kills, and fastest clear times.`,
      siteName: "LiteForge Guilds",
      badge: `${flLabel} RANKINGS`,
      subtitle: "Guild Boss Kill Progression Leaderboard",
      lines: [
        "Ranked by unique boss kills & clear speed",
        "Direct links to guild logs & progression matrix",
      ],
    });
  },
  component: GuildsRouteComponent,
});

function GuildsRouteComponent() {
  const { flavor, rankings } = Route.useLoaderData();
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <WebGuildRankingsView
      flavor={effectiveFlavor}
      rankings={rankings}
      onSelectGuild={(slug) => {
        void navigate({
          to: "/{-$flavor}/guild/$slug",
          params: { flavor: flSlug, slug },
        });
      }}
    />
  );
}
