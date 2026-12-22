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

const VALID_PLAYER_TABS = new Set<string>([
  "summary",
  "damage",
  "healing",
  "casts",
  "taken",
  "buffs",
  "deaths",
  "events",
]);

export const Route = createFileRoute(
  "/{-$flavor}/logs/report/$code/$fight/player/$player",
)({
  validateSearch: (
    search: Record<string, unknown>,
  ): { tab?: FightAnalysisTab } => {
    const rawTab =
      typeof search.tab === "string" && VALID_PLAYER_TABS.has(search.tab)
        ? (search.tab as FightAnalysisTab)
        : undefined;
    return rawTab ? { tab: rawTab } : {};
  },
  loader: async ({ params }) => {
    const code = params.code.trim().toUpperCase();
    const fightId = Number(params.fight) || 1;
    const playerName = sanitizeSearchText(
      decodeURIComponent(params.player),
      64,
    );
    const [overview, fightDetail] = await Promise.all([
      sharedClient.getLogReportOverview(code).catch(() => null),
      sharedClient.getLogFightDetail(code, fightId).catch(() => null),
    ]);
    return { code, fightId, playerName, overview, fightDetail };
  },
  head: ({ loaderData }) => {
    const ov = loaderData?.overview;
    const detail = loaderData?.fightDetail;
    const pName = loaderData?.playerName || "Player";
    const fight =
      detail?.summary ??
      ov?.fights.find((f) => f.fightId === loaderData?.fightId);
    const playerObj = detail?.players.find(
      (p) => p.name.trim().toLowerCase() === pName.trim().toLowerCase(),
    );
    const pctStr =
      playerObj?.parsePct != null
        ? ` (${Math.round(playerObj.parsePct)}% Parse)`
        : "";
    const zoneLabel = fight?.zoneName || ov?.zoneName || "";
    const title = fight
      ? `${playerObj?.name || pName}${pctStr} — ${fight.name} (${fight.kill ? "Kill" : "Wipe"}) — LiteForge Logs`
      : `${pName} Parse — LiteForge Logs`;
    const desc =
      playerObj && fight
        ? `${playerObj.name} (${playerObj.specName} ${playerObj.className}) on ${fight.name} in ${zoneLabel}: ${playerObj.dps.toFixed(1)} DPS, ${playerObj.casts} casts, equipped gear & Codex spell breakdowns.`
        : `Individual combat log parse, equipped gear, casts, and Codex-linked ability breakdown for ${pName}.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: LogsPlayerParseRoute,
});

function LogsPlayerParseRoute() {
  const { code, fightId, playerName, overview, fightDetail } =
    Route.useLoaderData();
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

  return (
    <LogsView
      defaultFlavor={effectiveFlavor}
      initialOverview={overview}
      initialFightDetail={fightDetail}
      loggedInUserId={webSession?.user.id ?? null}
      onOpenGuildsModal={openGuildsModal}
      routeState={{
        mode: "reports",
        reportCode: code,
        fightId,
        player: playerName,
        tab: search.tab ?? "summary",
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
