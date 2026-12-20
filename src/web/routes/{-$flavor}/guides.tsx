import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "../../../shared/client";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "../../../shared/flavors";
import { WebGuidesView } from "../../../shared/WebGuidesView";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/{-$flavor}/guides")({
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
    const title = `Leveling & Class Guides (${flLabel}) — LiteForge`;
    const desc =
      "Opinionated 1–60 WoW class leveling specs, train-vs-skip gold-saving skill lists, early Mount Hyjal route milestones, and community leveling guides.";
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:type", content: "website" },
        { property: "og:site_name", content: "LiteForge Guides" },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
        { name: "twitter:card", content: "summary" },
        { name: "twitter:title", content: title },
        { name: "twitter:description", content: desc },
      ],
    };
  },
  component: GuidesRouteComponent,
});

function GuidesRouteComponent() {
  const { packs, flavor } = Route.useLoaderData();
  const params = Route.useParams();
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
          search: { class: classId } as never,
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
