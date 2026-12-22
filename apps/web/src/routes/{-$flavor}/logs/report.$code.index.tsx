import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "@liteforge/ui/lib/client";
import { flavorToSlug, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import { LogsView } from "@liteforge/ui/components/logs-view";
import { buildLogsPathFromState } from "../../../lib/logs-nav-helper";
import { useWebShell } from "../../../contexts/shell-context";

export const Route = createFileRoute("/{-$flavor}/logs/report/$code/")({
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
      : `Raid Report ${loaderData?.code ?? ""} — LiteForge Logs`;
    const desc = ov
      ? `${ov.zoneName} raid log on ${ov.realm}: ${ov.bossKills} boss kills, ${ov.wipes} wipes, ${ov.participants.length} raiders.`
      : "Combat log raid analysis, timelines, deaths, buffs, and Raid Coach on LiteForge Logs.";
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
  const navigate = useNavigate();
  const { activeFlavor, webSession, openGuildsModal, showToast } = useWebShell();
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
