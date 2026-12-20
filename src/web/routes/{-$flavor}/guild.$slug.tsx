import { createFileRoute, notFound, useNavigate } from "@tanstack/react-router";
import { resolveApiBase } from "../../../shared/client";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "../../../shared/flavors";
import {
  WebGuildHubView,
  type GuildHubPayload,
} from "../../../shared/WebGuildHubView";
import { buildOgMeta } from "../../og";

export const Route = createFileRoute("/{-$flavor}/guild/$slug")({
  loader: async ({ params }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const apiBase = resolveApiBase();
    const res = await fetch(
      `${apiBase}/api/v1/guilds/${encodeURIComponent(params.slug)}/hub?flavor=${encodeURIComponent(fl)}`,
    ).catch(() => null);
    if (!res || !res.ok) {
      throw notFound();
    }
    const data = (await res.json()) as GuildHubPayload;
    return { flavor: fl, data };
  },
  head: ({ loaderData }) => {
    if (!loaderData) {
      return buildOgMeta({
        title: "Guild Hub — LiteForge",
        description: "Guild boss kill progression, raid logs & shared packs.",
      });
    }
    const g = loaderData.data.guild;
    const flLabel = getFlavorInfo(g.flavor).label;
    return buildOgMeta({
      title: `${g.name} — ${flLabel} Guild Hub — LiteForge`,
      description: `${g.name} (${g.realm}): ${g.uniqueBossesKilled} unique bosses killed, ${g.totalBossKills} total kills, ${g.memberCount} members.`,
      siteName: "LiteForge Guilds",
      badge: `${flLabel} GUILD`,
      subtitle: `${g.realm} - ${g.faction}`,
      lines: [
        `${g.uniqueBossesKilled} unique bosses killed`,
        `${g.totalBossKills} total boss kills`,
        `${g.memberCount} members`,
      ],
    });
  },
  component: GuildHubRouteComponent,
});

function GuildHubRouteComponent() {
  const { flavor, data } = Route.useLoaderData();
  const navigate = useNavigate();
  const flSlug = flavorToSlug(flavor);

  return (
    <WebGuildHubView
      data={data}
      onBackToRankings={() => {
        void navigate({
          to: "/{-$flavor}/guilds",
          params: { flavor: flSlug },
        });
      }}
      onOpenReport={(code, fightId) => {
        if (fightId) {
          void navigate({
            to: "/{-$flavor}/logs/report/$code/$fightId",
            params: { flavor: flSlug, code, fightId: String(fightId) },
          });
        } else {
          void navigate({
            to: "/{-$flavor}/logs/report/$code",
            params: { flavor: flSlug, code },
          });
        }
      }}
      onOpenPacks={() => {
        void navigate({
          to: "/{-$flavor}/packs",
          params: { flavor: flSlug },
        });
      }}
    />
  );
}
