import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { LogsView } from "../../../shared/LogsView";
import { buildLogsPathFromState } from "../../logsNavHelper";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/logs/rankings")({
  head: () => ({
    meta: [
      { title: "Boss DPS & HPS Parse Rankings — LiteForge Logs" },
      {
        name: "description",
        content:
          "Top boss encounter DPS & HPS leaderboards and class parse percentiles on LiteForge Combat Logs.",
      },
    ],
  }),
  component: LogsRankingsRoute,
});

function LogsRankingsRoute() {
  const navigate = useNavigate();
  const { activeFlavor, webSession, showToast } = useWebShell();

  return (
    <LogsView
      defaultFlavor={activeFlavor}
      loggedInUserId={webSession?.user.id ?? null}
      routeState={{ mode: "rankings" }}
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
