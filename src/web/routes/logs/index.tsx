import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "../../../shared/client";
import { normalizeGameFlavor } from "../../../shared/flavors";
import { LogsView } from "../../../shared/LogsView";
import { buildLogsPathFromState } from "../../logsNavHelper";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/logs/")({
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
  loader: async ({ deps }) => {
    const reports = await sharedClient
      .listLogReports({ flavor: deps.flavor, limit: 40 })
      .catch(() => []);
    return { reports, flavor: deps.flavor };
  },
  head: () => {
    const title = "Combat Logs, Raid Analytics & Parse Coach — LiteForge Logs";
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
  const { reports } = Route.useLoaderData();
  const navigate = useNavigate();
  const { activeFlavor, webSession, openGuildsModal, showToast } = useWebShell();

  return (
    <LogsView
      defaultFlavor={activeFlavor}
      initialReports={reports}
      loggedInUserId={webSession?.user.id ?? null}
      onOpenGuildsModal={openGuildsModal}
      routeState={{ mode: "reports" }}
      onRouteChange={(next) => {
        void navigate({ to: buildLogsPathFromState(next) });
      }}
      onJumpToMarket={(q) => {
        void navigate({ to: "/market", search: { q } });
      }}
      showToast={showToast}
    />
  );
}
