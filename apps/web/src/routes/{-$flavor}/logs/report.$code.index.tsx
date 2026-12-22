import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "@liteforge/ui/lib/client";
import { flavorToSlug, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import { sanitizeSearchText } from "@liteforge/ui/lib/safe-url";
import {
  LogsView,
  type FightAnalysisTab,
} from "@liteforge/ui/components/logs-view";
import { buildLogsPathFromState } from "../../../lib/logs-nav-helper";
import { useWebShell } from "../../../contexts/shell-context";

const VALID_TABS = new Set<string>([
  "summary",
  "damage",
  "healing",
  "taken",
  "deaths",
  "replay",
  "compare",
  "buffs",
  "casts",
  "events",
  "coach",
]);

export const Route = createFileRoute("/{-$flavor}/logs/report/$code/")({
  validateSearch: (
    search: Record<string, unknown>,
  ): { player?: string; tab?: FightAnalysisTab } => {
    const rawPlayer =
      typeof search.player === "string"
        ? sanitizeSearchText(search.player, 64)
        : undefined;
    const rawTab =
      typeof search.tab === "string" && VALID_TABS.has(search.tab)
        ? (search.tab as FightAnalysisTab)
        : undefined;
    const out: { player?: string; tab?: FightAnalysisTab } = {};
    if (rawPlayer) out.player = rawPlayer;
    if (rawTab) out.tab = rawTab;
    return out;
  },
  loader: async ({ params }) => {
    const code = params.code.trim().toUpperCase();
    const overview = await sharedClient
      .getLogReportOverview(code)
      .catch(() => null);
    return { code, overview };
  },
  head: ({ loaderData }) => {
    const ov = loaderData?.overview;
    const title = ov
      ? `${ov.title} — ${ov.zoneName} (${ov.bossKills} Boss Kills) — LiteForge Logs`
      : "Combat Log Report — LiteForge Logs";
    const desc = ov
      ? `${ov.zoneName} raid log on ${ov.realm}: ${ov.bossKills} boss kills, ${ov.wipes} wipes, ${ov.participants.length} raiders.`
      : "Combat log raid analysis, timelines, gear, casts, deaths, buffs, and Raid Coach on LiteForge Logs.";
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: LogsReportRoute,
});

function LogsReportRoute() {
  const { code, overview } = Route.useLoaderData();
  const params = Route.useParams();
  const search = Route.useSearch();
  const navigate = useNavigate();
  const { activeFlavor, webSession, openGuildsModal, showToast } =
    useWebShell();
  const effectiveFlavor =
    overview?.flavor ||
    (params.flavor
      ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
      : activeFlavor);
  const flSlug = flavorToSlug(effectiveFlavor);

  const defaultFightId =
    overview?.fights.find((f) => f.isBoss && f.kill)?.fightId ??
    overview?.fights.find((f) => f.isBoss)?.fightId ??
    overview?.fights[0]?.fightId ??
    null;

  return (
    <LogsView
      defaultFlavor={effectiveFlavor}
      initialOverview={overview}
      loggedInUserId={webSession?.user.id ?? null}
      onOpenGuildsModal={openGuildsModal}
      routeState={{
        mode: "reports",
        reportCode: code,
        fightId: defaultFightId,
        player: search.player ?? null,
        tab: search.tab ?? null,
      }}
      onRouteChange={(next) => {
        void navigate({ to: buildLogsPathFromState(next, effectiveFlavor) });
      }}
      onJumpToMarket={(q) => {
        void navigate({
          to: "/{-$flavor}/codex",
          params: { flavor: flSlug },
          search: { q, kind: "item" },
        });
      }}
      showToast={showToast}
    />
  );
}
