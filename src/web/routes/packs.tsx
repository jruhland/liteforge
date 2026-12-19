import { createFileRoute } from "@tanstack/react-router";
import { sharedClient } from "../../shared/client";
import { getFlavorInfo, normalizeGameFlavor } from "../../shared/flavors";
import { WebPacksView } from "../../shared/WebPacksView";
import { useWebShell } from "../shellContext";

export const Route = createFileRoute("/packs")({
  validateSearch: (
    search: Record<string, unknown>,
  ): { flavor?: string } => ({
    ...(typeof search.flavor === "string" && search.flavor.trim()
      ? { flavor: normalizeGameFlavor(search.flavor) }
      : {}),
  }),
  loaderDeps: ({ search }) => ({
    flavor: search.flavor ?? "forever",
  }),
  loader: async ({ deps }) => {
    const res = await sharedClient
      .listCommunityPacks({
        flavor: deps.flavor,
        sort: "popular",
      })
      .catch(() => ({ packs: [], total: 0 }));
    return {
      packs: res.packs,
      flavor: deps.flavor,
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
  const { packs } = Route.useLoaderData();
  const { activeFlavor, webSession, openGuildsModal, showToast } = useWebShell();

  return (
    <WebPacksView
      activeFlavor={activeFlavor}
      authUser={webSession?.user ?? null}
      initialPacks={packs}
      onOpenGuildsModal={openGuildsModal}
      showToast={showToast}
    />
  );
}
