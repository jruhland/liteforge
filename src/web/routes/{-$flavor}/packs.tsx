import { createFileRoute } from "@tanstack/react-router";
import { sharedClient } from "../../../shared/client";
import { getFlavorInfo, resolveRouteFlavor } from "../../../shared/flavors";
import { WebPacksView } from "../../../shared/WebPacksView";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/{-$flavor}/packs")({
  loader: async ({ params }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const res = await sharedClient
      .listCommunityPacks({
        flavor: fl,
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
    const title = `Community Leveling & Addon Packs (${flLabel}) — LiteForge`;
    const desc =
      "Browse Battle.net-published WoW leveling routes and curated addon stacks. Pull directly in LiteForge Desktop or download JSON.";
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: PacksRouteComponent,
});

function PacksRouteComponent() {
  const { packs, flavor } = Route.useLoaderData();
  const params = Route.useParams();
  const { activeFlavor, webSession, openGuildsModal, showToast } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;

  return (
    <WebPacksView
      activeFlavor={effectiveFlavor}
      authUser={webSession?.user ?? null}
      initialPacks={packs}
      onOpenGuildsModal={openGuildsModal}
      showToast={showToast}
    />
  );
}
