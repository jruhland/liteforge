import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "../../../shared/client";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "../../../shared/flavors";
import { WebMapsAtlasView } from "../../../shared/WebMapsAtlasView";
import { buildOgMeta } from "../../og";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/{-$flavor}/maps")({
  validateSearch: (search: Record<string, unknown>): { zone?: string } => ({
    ...(typeof search.zone === "string" && search.zone.trim()
      ? { zone: search.zone }
      : {}),
  }),
  loaderDeps: ({ search }) => ({ zone: search.zone }),
  loader: async ({ params, deps }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const zones = await sharedClient.listCodexZones(fl).catch(() => []);
    const initialZone = deps.zone || zones[0]?.zoneName || "";
    const overview = initialZone
      ? await sharedClient.getCodexZoneOverview(initialZone, fl).catch(() => null)
      : null;
    return {
      flavor: fl,
      zones,
      initialZone,
      overview,
    };
  },
  head: ({ loaderData }) => {
    const flLabel = getFlavorInfo(loaderData?.flavor || "forever").label;
    const zLabel = loaderData?.initialZone ? `${loaderData.initialZone} — ` : "";
    return buildOgMeta({
      title: `${zLabel}Zone Maps & Rare Finder (${flLabel}) — LiteForge`,
      description:
        "Interactive WoW zone maps with live NPC, rare, boss, quest, object, and notable drop pins cross-linked to LiteForge Codex.",
      siteName: "LiteForge Atlas",
      badge: `${flLabel} ATLAS`,
      subtitle: loaderData?.initialZone || "Interactive Zone Maps & Rare Finder",
      lines: [
        "Filter zones by level band (1-60)",
        "Toggle Rares, Bosses, NPCs, Quests & Objects",
        "Click through straight to Codex drop rates",
      ],
    });
  },
  component: MapsRouteComponent,
});

function MapsRouteComponent() {
  const { flavor, zones, initialZone, overview } = Route.useLoaderData();
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <WebMapsAtlasView
      flavor={effectiveFlavor}
      initialZones={zones}
      initialZoneName={initialZone}
      initialOverview={overview}
      onSelectEntity={(ent) => {
        void navigate({
          to: "/{-$flavor}/codex/$kind/$id",
          params: {
            flavor: flSlug,
            kind: ent.kind,
            id: String(ent.id),
          },
        });
      }}
    />
  );
}
