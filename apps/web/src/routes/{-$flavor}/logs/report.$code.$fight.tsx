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

export const Route = createFileRoute("/{-$flavor}/logs/report/$code/$fight")({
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
    const fightId = Number(params.fight) || 1;
    const overview = await sharedClient
      .getLogReportOverview(code)
      .catch(() => null);
    return { code, fightId, overview };
  },
  head: ({ loaderData }) => {
    const ov = loaderData?.overview;
    const fight = ov?.fights.find((f) => f.fightId === loaderData?.fightId);
    const zoneLabel = fight?.zoneName || ov?.zoneName || "";
    const title =
      ov && fight
        ? `${fight.name} (${fight.kill ? "Kill" : "Wipe"}) — ${zoneLabel || ov.title} — LiteForge Logs`
        : "Combat Log Report — LiteForge Logs";
    const desc =
      ov && fight
        ? `${fight.name} encounter breakdown in ${zoneLabel} (${ov.realm}) — gear, casts, damage, healing, deaths & Raid Coach.`
        : "Combat log encounter breakdown on LiteForge Logs.";
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: LogsReportFightRoute,
});

function LogsReportFightRoute() {
  const { code, fightId, overview } = Route.useLoaderData();
  const params = Route.useParams();
  const search = Route.useSearch();
  const navigate = useNavigate();
  const { activeFlavor, webSession, showToast } = useWebShell();
  const effectiveFlavor =
    overview?.flavor ||
    (params.flavor
      ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
      : activeFlavor);
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <LogsView
      defaultFlavor={effectiveFlavor}
      initialOverview={overview}
      loggedInUserId={webSession?.user.id ?? null}
      routeState={{
        mode: "reports",
        reportCode: code,
        fightId,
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
