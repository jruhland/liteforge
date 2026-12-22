import { useQuery } from "@tanstack/react-query";
import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { resolveApiBase } from "@liteforge/ui/lib/client";
import { sanitizeSearchText } from "@liteforge/ui/lib/safe-url";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import {
  WebGuildRankingsView,
  type GuildKillRankingRow,
} from "@liteforge/ui/components/web-guild-hub-view";
import { buildOgMeta } from "../../lib/og";
import { useWebShell } from "../../contexts/shell-context";

interface GuildsSearchParams {
  tab?: "lfg";
  q?: string;
  faction?: "alliance" | "horde";
  realm?: string;
  role?: "tank" | "healer" | "dps";
}

async function fetchGuildRankings(flavor: string): Promise<GuildKillRankingRow[]> {
  const apiBase = resolveApiBase();
  const res = await fetch(
    `${apiBase}/api/v1/guilds/rankings?flavor=${encodeURIComponent(flavor)}`,
  ).catch(() => null);
  if (!res || !res.ok) return [];
  const d = (await res.json().catch(() => ({}))) as { rankings?: GuildKillRankingRow[] };
  return Array.isArray(d?.rankings) ? d.rankings : [];
}

export const Route = createFileRoute("/{-$flavor}/guilds")({
  validateSearch: (search: Record<string, unknown>): GuildsSearchParams => {
    const q = sanitizeSearchText(search.q, 100);
    const realm = sanitizeSearchText(search.realm, 64);
    return {
      ...(search.tab === "lfg" ? { tab: "lfg" } : {}),
      ...(q ? { q } : {}),
      ...(search.faction === "alliance" || search.faction === "horde"
        ? { faction: search.faction }
        : {}),
      ...(realm ? { realm } : {}),
      ...(search.role === "tank" || search.role === "healer" || search.role === "dps"
        ? { role: search.role }
        : {}),
    };
  },
  head: ({ params }) => {
    const flLabel = getFlavorInfo(resolveRouteFlavor(params.flavor) ?? "forever").label;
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
  const params = Route.useParams();
  const search = Route.useSearch();
  const navigate = useNavigate();
  const { activeFlavor } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  const { data: rankings = [], isLoading } = useQuery({
    queryKey: ["guilds", "rankings", effectiveFlavor],
    queryFn: () => fetchGuildRankings(effectiveFlavor),
    staleTime: 60_000,
  });

  if (isLoading && rankings.length === 0) {
    return (
      <div className="lf-atlas-shell" aria-busy="true">
        <div className="lf-section-card" style={{ padding: 24 }}>
          <div className="meta">Loading {getFlavorInfo(effectiveFlavor).label} guild rankings…</div>
        </div>
      </div>
    );
  }

  return (
    <WebGuildRankingsView
      flavor={effectiveFlavor}
      rankings={rankings}
      initialTab={search.tab}
      initialQuery={search.q}
      initialFaction={search.faction}
      initialRealm={search.realm}
      initialLfgRole={search.role}
      onFiltersChange={(next) => {
        void navigate({
          to: "/{-$flavor}/guilds",
          params: { flavor: flSlug },
          search: next,
          replace: true,
        });
      }}
      onSelectGuild={(slug) => {
        void navigate({
          to: "/{-$flavor}/guild/$slug",
          params: { flavor: flSlug, slug },
        });
      }}
    />
  );
}
