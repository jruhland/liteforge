import { createFileRoute, useNavigate } from "@tanstack/react-router";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "@liteforge/ui/lib/flavors";
import { LogsView } from "@liteforge/ui/components/logs-view";
import { buildLogsPathFromState } from "../../../lib/logs-nav-helper";
import { useWebShell } from "../../../contexts/shell-context";

export const Route = createFileRoute("/{-$flavor}/logs/rankings")({
  head: ({ params }) => {
    const flLabel = getFlavorInfo(resolveRouteFlavor(params.flavor)).label;
    return {
      meta: [
        { title: `${flLabel} Boss DPS & HPS Parse Rankings — LiteForge Logs` },
        {
          name: "description",
          content:
            "Top boss encounter DPS & HPS leaderboards and class parse percentiles on LiteForge Combat Logs.",
        },
      ],
    };
  },
  component: LogsRankingsRoute,
});

function LogsRankingsRoute() {
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor, webSession, showToast } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <LogsView
      defaultFlavor={effectiveFlavor}
      loggedInUserId={webSession?.user.id ?? null}
      routeState={{ mode: "rankings" }}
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
