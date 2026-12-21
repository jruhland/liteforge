import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "../../../shared/client";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "../../../shared/flavors";
import { WebGuidesView } from "../../../shared/WebGuidesView";
import { buildOgMeta } from "../../og";
import { useWebShell } from "../../shellContext";

interface GuidesSearchParams {
  tab?: "encounters" | "raid-planner" | "community";
  class?: string;
  spec?: string;
  instance?: string;
  filter?: "dungeon" | "raid";
}

export const Route = createFileRoute("/{-$flavor}/guides")({
  validateSearch: (search: Record<string, unknown>): GuidesSearchParams => ({
    ...(search.tab === "encounters" ||
    search.tab === "raid-planner" ||
    search.tab === "community"
      ? { tab: search.tab }
      : {}),
    ...(typeof search.class === "string" && search.class.trim()
      ? { class: search.class.trim().toLowerCase() }
      : {}),
    ...(typeof search.spec === "string" && search.spec.trim()
      ? { spec: search.spec.trim().toLowerCase() }
      : {}),
    ...(typeof search.instance === "string" && search.instance.trim()
      ? { instance: search.instance.trim().toLowerCase() }
      : {}),
    ...(search.filter === "dungeon" || search.filter === "raid"
      ? { filter: search.filter }
      : {}),
  }),
  loader: async ({ params }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const res = await sharedClient
      .listCommunityPacks({
        flavor: fl,
        kind: "leveling",
        sort: "popular",
      })
      .catch(() => ({ packs: [], total: 0 }));
    return {
      packs: res.packs,
      flavor: fl,
    };
  },
  head: ({ loaderData }) => {
    const flLabel = getFlavorInfo(loaderData?.flavor || "forever").label;
    return buildOgMeta({
      title: `Leveling & Class Guides (${flLabel}) — LiteForge`,
      description:
        "Opinionated 1–60 WoW class leveling specs, train-vs-skip gold-saving skill lists, dungeon & raid encounter guides, and community leveling routes.",
      siteName: "LiteForge Guides",
      badge: `${flLabel} GUIDES`,
      subtitle: "1-60 Leveling Specs & Boss Encounters",
      lines: [
        "All 9 classes with Train vs Skip gold tips",
        "Early Mount Hyjal (57-60) route milestones",
        "Dungeon & Raid Tank / Healer / DPS callouts",
      ],
    });
  },
  component: GuidesRouteComponent,
});

function GuidesRouteComponent() {
  const { packs, flavor } = Route.useLoaderData();
  const params = Route.useParams();
  const search = Route.useSearch();
  const navigate = useNavigate();
  const { activeFlavor } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <WebGuidesView
      activeFlavor={effectiveFlavor}
      initialPacks={packs}
      initialTab={search.tab}
      initialClass={search.class}
      initialSpec={search.spec}
      initialInstance={search.instance}
      initialInstanceFilter={search.filter}
      onStateChange={(next) => {
        void navigate({
          to: "/{-$flavor}/guides",
          params: { flavor: flSlug },
          search: next,
          replace: true,
        });
      }}
      onOpenCodex={(q, kind) => {
        void navigate({
          to: "/{-$flavor}/codex",
          params: { flavor: flSlug },
          search: {
            ...(q ? { q } : {}),
            ...(kind ? { kind } : {}),
          } as never,
        });
      }}
      onOpenLogs={() => {
        void navigate({
          to: "/{-$flavor}/logs",
          params: { flavor: flSlug },
        });
      }}
      onOpenPlanner={(classId) => {
        void navigate({
          to: "/{-$flavor}/armory/planner",
          params: { flavor: flSlug },
          search: { class: classId },
        });
      }}
      onOpenPacks={() => {
        void navigate({
          to: "/{-$flavor}/packs",
          params: { flavor: flSlug },
        });
      }}
      onOpenMarket={() => {
        void navigate({
          to: "/{-$flavor}/market",
          params: { flavor: flSlug },
        });
      }}
    />
  );
}
