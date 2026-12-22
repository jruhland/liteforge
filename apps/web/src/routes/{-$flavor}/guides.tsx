import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "@liteforge/ui/lib/client";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import { sanitizeSearchText } from "@liteforge/ui/lib/safe-url";
import { WebGuidesView, type GuidesTabId } from "@liteforge/ui/components/web-guides-view";
import { buildOgMeta } from "../../lib/og";
import { useWebShell } from "../../contexts/shell-context";

interface GuidesSearchParams {
  tab?: Exclude<GuidesTabId, "bis">;
  class?: string;
  spec?: string;
  phase?: "preraid" | "p1";
  instance?: string;
  filter?: "dungeon" | "raid";
}

export const Route = createFileRoute("/{-$flavor}/guides")({
  validateSearch: (search: Record<string, unknown>): GuidesSearchParams => {
    const cls = sanitizeSearchText(search.class, 32).toLowerCase();
    const spec = sanitizeSearchText(search.spec, 32).toLowerCase();
    const instance = sanitizeSearchText(search.instance, 80).toLowerCase();
    const rawPhase = sanitizeSearchText(search.phase, 16).toLowerCase();
    return {
      ...(search.tab === "leveling" ||
      search.tab === "encounters" ||
      search.tab === "raid-planner" ||
      search.tab === "community"
        ? { tab: search.tab }
        : {}),
      ...(cls ? { class: cls } : {}),
      ...(spec ? { spec } : {}),
      ...(rawPhase === "preraid" || rawPhase === "p1"
        ? { phase: rawPhase as "preraid" | "p1" }
        : {}),
      ...(instance ? { instance } : {}),
      ...(search.filter === "dungeon" || search.filter === "raid"
        ? { filter: search.filter }
        : {}),
    };
  },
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
      title: `BiS Builds & 1–60 Leveling Guides (${flLabel}) — LiteForge`,
      description:
        "Best-in-Slot gear lists with live Codex tooltips, interactive 1–60 talent trees with point-by-point leveling order, and installable LiteForge Companion guide packs.",
      siteName: "LiteForge Guides",
      badge: `${flLabel} GUIDES`,
      subtitle: "BiS Gear Lists & 1–60 Talent Trees",
      lines: [
        "Pre-Raid & Phase 1 BiS gear tables with enchants",
        "Client-verified 1–60 leveling talent trees & order",
        "1-click installable LiteForge Companion guide packs",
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
  const { activeFlavor, setPlannerSeed, showToast } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <WebGuidesView
      activeFlavor={effectiveFlavor}
      initialPacks={packs}
      initialTab={search.tab || "bis"}
      initialClass={search.class}
      initialSpec={search.spec}
      initialPhase={search.phase}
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
      onOpenCodexItem={(itemId) => {
        void navigate({
          to: "/{-$flavor}/codex/$kind/$id",
          params: {
            flavor: flSlug,
            kind: "item",
            id: String(itemId),
          },
        });
      }}
      onOpenCodexList={(listId) => {
        void navigate({
          to: "/{-$flavor}/codex",
          params: { flavor: flSlug },
          search: { list: listId },
        });
      }}
      onOpenLogs={() => {
        void navigate({
          to: "/{-$flavor}/logs",
          params: { flavor: flSlug },
        });
      }}
      onOpenPlanner={(classId, opts) => {
        setPlannerSeed(opts?.seed ?? null);
        void navigate({
          to: "/{-$flavor}/armory/planner",
          params: { flavor: flSlug },
          search: {
            class: classId,
            ...(opts?.tab && opts.tab !== "equipment" ? { tab: opts.tab } : {}),
            ...(opts?.presetKey ? { preset: opts.presetKey } : {}),
          },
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
          to: "/{-$flavor}/codex",
          params: { flavor: flSlug },
        });
      }}
      showToast={showToast}
    />
  );
}
