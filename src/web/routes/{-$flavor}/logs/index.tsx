import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "../../../../shared/client";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "../../../../shared/flavors";
import { LogsView } from "../../../../shared/LogsView";
import { buildLogsPathFromState } from "../../../logsNavHelper";
import { useWebShell } from "../../../shellContext";

export const Route = createFileRoute("/{-$flavor}/logs/")({
  loader: async ({ params }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const reports = await sharedClient
      .listLogReports({ flavor: fl, limit: 40 })
      .catch(() => []);
    return { reports, flavor: fl };
  },
  head: ({ loaderData }) => {
    const flLabel = getFlavorInfo(loaderData?.flavor || "forever").label;
    const title = `${flLabel} Combat Logs, Raid Analytics & Parse Coach — LiteForge Logs`;
    const desc =
      "Upload raw WoWCombatLog.txt raids, inspect boss damage/healing/deaths/auras/casts timelines, and compare DPS & HPS parse rankings.";
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: LogsIndexRoute,
});

function LogsIndexRoute() {
  const { reports, flavor } = Route.useLoaderData();
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor, webSession, openGuildsModal, showToast } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <LogsView
      defaultFlavor={effectiveFlavor}
      initialReports={reports}
      loggedInUserId={webSession?.user.id ?? null}
      onOpenGuildsModal={openGuildsModal}
      routeState={{ mode: "reports" }}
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
