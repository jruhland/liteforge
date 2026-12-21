import { createFileRoute, notFound, useNavigate } from "@tanstack/react-router";
import { ArmoryView, type ArmorySheetTab } from "../../../../shared/ArmoryView";
import { sharedClient } from "../../../../shared/client";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "../../../../shared/flavors";
import { useWebShell } from "../../../shellContext";

interface PlannerSearchParams {
  class?: string;
  tab?: ArmorySheetTab;
}

const VALID_TABS = new Set<ArmorySheetTab>(["equipment", "talents", "legacy", "upgrades"]);

export const Route = createFileRoute("/{-$flavor}/armory/planner")({
  validateSearch: (search: Record<string, unknown>): PlannerSearchParams => {
    const rawClass =
      typeof search.class === "string" && search.class.trim()
        ? search.class.trim().toLowerCase()
        : undefined;
    const rawTab =
      typeof search.tab === "string" &&
      VALID_TABS.has(search.tab as ArmorySheetTab)
        ? (search.tab as ArmorySheetTab)
        : undefined;
    return {
      ...(rawClass ? { class: rawClass } : {}),
      ...(rawTab ? { tab: rawTab } : {}),
    };
  },
  loader: ({ params }) => {
    const flavor = resolveRouteFlavor(params.flavor);
    if (!flavor) throw notFound();
    return { flavor };
  },
  head: ({ loaderData }) => {
    const fl = getFlavorInfo(loaderData?.flavor || "forever");
    const title = `${fl.label} Gear & 3-Tree Talent Planner — LiteForge Armory`;
    const desc = `Standalone ${fl.label} gear planner and 3-tree class talent calculator. Select equipment from the Codex, calculate live stats, and share public build links.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: ArmoryPlannerRouteComponent,
});

function ArmoryPlannerRouteComponent() {
  const { flavor } = Route.useLoaderData();
  const params = Route.useParams();
  const search = Route.useSearch();
  const navigate = useNavigate();
  const {
    activeFlavor,
    setActiveFlavor,
    webSession,
    plannerSeed,
    setPlannerSeed,
  } = useWebShell();

  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const loginUrl = sharedClient.getWebServerLoginUrl(
    `/${flavorToSlug(effectiveFlavor)}/armory/planner`,
  );

  return (
    <ArmoryView
      flavor={effectiveFlavor}
      mode="planner"
      initialPlannerSeed={plannerSeed}
      initialPlannerClass={search.class}
      initialSheetTab={search.tab}
      onPlannerClassChange={(nextClass) => {
        void navigate({
          to: "/{-$flavor}/armory/planner",
          params: { flavor: flavorToSlug(effectiveFlavor) },
          search: {
            ...search,
            class: nextClass.toLowerCase(),
          },
          replace: true,
        });
      }}
      onSheetTabChange={(nextTab) => {
        void navigate({
          to: "/{-$flavor}/armory/planner",
          params: { flavor: flavorToSlug(effectiveFlavor) },
          search: {
            ...search,
            tab: nextTab === "equipment" ? undefined : nextTab,
          },
          replace: true,
        });
      }}
      authUser={webSession?.user ?? null}
      onRequestSignIn={() => {
        if (typeof window !== "undefined") window.location.href = loginUrl;
      }}
      onFlavorChange={(nextFl) => {
        setActiveFlavor(nextFl);
        void navigate({
          to: "/{-$flavor}/armory/planner",
          params: { flavor: flavorToSlug(nextFl) },
          search,
        });
      }}
      onNavigateHub={(fl) => {
        setPlannerSeed(null);
        void navigate({
          to: "/{-$flavor}/armory",
          params: { flavor: flavorToSlug(fl) },
        });
      }}
      onNavigateBuild={(fl, code) => {
        void navigate({
          to: "/{-$flavor}/armory/build/$code",
          params: {
            flavor: flavorToSlug(fl),
            code,
          },
        });
      }}
      onNavigateCodexItem={(fl, itemId) => {
        void navigate({
          to: "/{-$flavor}/codex/$kind/$id",
          params: {
            flavor: flavorToSlug(fl),
            kind: "item",
            id: String(itemId),
          },
        });
      }}
    />
  );
}
