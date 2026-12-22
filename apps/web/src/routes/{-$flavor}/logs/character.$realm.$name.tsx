import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { flavorToSlug, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import { LogsView } from "@liteforge/ui/components/logs-view";
import { buildLogsPathFromState } from "../../../lib/logs-nav-helper";
import { useWebShell } from "../../../contexts/shell-context";

export const Route = createFileRoute("/{-$flavor}/logs/character/$realm/$name")({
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
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <LogsView
      defaultFlavor={effectiveFlavor}
      loggedInUserId={webSession?.user.id ?? null}
      routeState={{
        mode: "character",
        charRealm: decodeURIComponent(params.realm),
        charName: decodeURIComponent(params.name),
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
