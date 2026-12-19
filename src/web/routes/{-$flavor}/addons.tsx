import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "../../../shared/client";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "../../../shared/flavors";
import { WebAddonCatalogView } from "../../../shared/WebAddonCatalogView";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/{-$flavor}/addons")({
  validateSearch: (
    search: Record<string, unknown>,
  ): { q?: string } => ({
    ...(typeof search.q === "string" && search.q.trim()
      ? { q: search.q.trim() }
      : {}),
  }),
  loaderDeps: ({ search }) => ({
    q: search.q ?? "",
  }),
  loader: async ({ params, deps }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const res = await sharedClient
      .searchAddonCatalog({
        flavor: fl,
        q: deps.q,
        sort: "popular",
      })
      .catch(() => ({ addons: [], total: 0 }));
    return {
      addons: res.addons,
      flavor: fl,
      q: deps.q,
    };
  },
  head: ({ loaderData }) => {
    const flLabel = getFlavorInfo(loaderData?.flavor || "forever").label;
    const title = loaderData?.q
      ? `"${loaderData.q}" — ${flLabel} Addons — LiteForge`
      : `${flLabel} Addon Catalog — CurseForge, GitHub, WoWI & TukUI — LiteForge`;
    const desc =
      "Search and install World of Warcraft addons across CurseForge, GitHub, WoWInterface, and TukUI with 1-click LiteForge Desktop deep links.";
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: AddonsRouteComponent,
});

function AddonsRouteComponent() {
  const { addons, q, flavor } = Route.useLoaderData();
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor, showToast } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;

  return (
    <WebAddonCatalogView
      initialFlavor={effectiveFlavor}
      initialQuery={q}
      initialAddons={addons}
      onOpenAppPage={() =>
        void navigate({
          to: "/{-$flavor}",
          params: { flavor: flavorToSlug(effectiveFlavor) },
        })
      }
      showToast={showToast}
    />
  );
}
