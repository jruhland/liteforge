import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "../../../shared/flavors";
import { PublicRaidFinderView } from "../../../shared/PublicRaidFinderView";
import { buildOgMeta } from "../../og";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/{-$flavor}/raids")({
  loader: async ({ params }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    return { flavor: fl };
  },
  head: ({ loaderData }) => {
    const flLabel = getFlavorInfo(loaderData?.flavor || "forever").label;
    return buildOgMeta({
      title: `Public PUG Raid Finder (${flLabel}) — LiteForge`,
      description: `Browse open ${flLabel} raids accepting PUG fills, filter by Codex instance, loot rule, and open role, and RSVP in one click with Armory characters and Soft Reserves.`,
      siteName: "LiteForge Raids",
      badge: `${flLabel} PUG FINDER`,
      subtitle: "Open Guild & PUG Raid Directory",
      lines: [
        "Filter by Codex raid instance, loot rule & open role",
        "1-click RSVP with Armory character & Soft Reserve autocomplete",
      ],
    });
  },
  component: RaidsRouteComponent,
});

function RaidsRouteComponent() {
  const { flavor } = Route.useLoaderData();
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <PublicRaidFinderView
      flavor={effectiveFlavor}
      onOpenGuild={(slug) => {
        void navigate({
          to: "/{-$flavor}/guild/$slug",
          params: { flavor: flSlug, slug },
        });
      }}
    />
  );
}
