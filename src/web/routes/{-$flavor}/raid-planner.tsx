import { createFileRoute } from "@tanstack/react-router";
import { getFlavorInfo, resolveRouteFlavor } from "../../../shared/flavors";
import { WebRaidPlannerView } from "../../../shared/WebRaidPlannerView";
import { buildOgMeta } from "../../og";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/{-$flavor}/raid-planner")({
  head: ({ params }) => {
    const flLabel = getFlavorInfo(resolveRouteFlavor(params.flavor) ?? "forever").label;
    return buildOgMeta({
      title: `Raid Planner (${flLabel}) — LiteForge`,
      description: `Standalone ${flLabel} raid composition, dual-spec, 5-player group builder, and boss assignment planner.`,
      siteName: "LiteForge Raid Planner",
      badge: `${flLabel} TOOL`,
      subtitle: "Raid Composition & Dual-Spec Planner",
      lines: [
        "Build balanced 5-player groups & track utility coverage",
        "Boss overlays with dual-spec swap hints & Discord export",
      ],
    });
  },
  component: RaidPlannerRouteComponent,
});

function RaidPlannerRouteComponent() {
  const params = Route.useParams();
  const { activeFlavor } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
    : activeFlavor;

  return (
    <div className="lf-atlas-shell">
      <div className="lf-atlas-head">
        <div>
          <span className="lf-guides-kicker">
            {getFlavorInfo(effectiveFlavor).label} · Standalone Planning Tool
          </span>
          <h1>Raid &amp; Dual-Spec Planner</h1>
          <p className="meta">
            Build rosters by class, primary spec, and dual spec — overlay boss
            requirements, auto-balance 5-player groups, and copy raid sheets to
            Discord.
          </p>
        </div>
      </div>
      <WebRaidPlannerView flavor={effectiveFlavor} />
    </div>
  );
}
