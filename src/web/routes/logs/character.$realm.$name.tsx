import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { LogsView } from "../../../shared/LogsView";
import { buildLogsPathFromState } from "../../logsNavHelper";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/logs/character/$realm/$name")({
  head: ({ params }) => {
    const name = decodeURIComponent(params.name);
    const realm = decodeURIComponent(params.realm);
    const title = `${name} (${realm}) — Raider Parse Profile — LiteForge Logs`;
    const desc = `Boss parse percentiles, best DPS/HPS kills, and raid history for ${name} on ${realm}.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: LogsCharacterRoute,
});

function LogsCharacterRoute() {
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor, webSession, showToast } = useWebShell();

  return (
    <LogsView
      defaultFlavor={activeFlavor}
      loggedInUserId={webSession?.user.id ?? null}
      routeState={{
        mode: "character",
        charRealm: decodeURIComponent(params.realm),
        charName: decodeURIComponent(params.name),
      }}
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
