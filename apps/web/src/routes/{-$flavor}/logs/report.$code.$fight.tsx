import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "@liteforge/ui/lib/client";
import { flavorToSlug, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import { LogsView } from "@liteforge/ui/components/logs-view";
import { buildLogsPathFromState } from "../../../lib/logs-nav-helper";
import { useWebShell } from "../../../contexts/shell-context";

export const Route = createFileRoute("/{-$flavor}/logs/report/$code/$fight")({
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
    const title =
      ov && fight
        ? `${fight.name} (${fight.kill ? "Kill" : "Wipe"}) — ${ov.title} — LiteForge Logs`
        : `Raid Report ${loaderData?.code ?? ""} — LiteForge Logs`;
    const desc =
      ov && fight
        ? `${fight.name} encounter breakdown in ${ov.zoneName} (${ov.realm}) — damage, healing, deaths, auras & Raid Coach.`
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
