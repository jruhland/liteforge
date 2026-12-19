import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "../../shared/client";
import { getFlavorInfo, normalizeGameFlavor } from "../../shared/flavors";
import { WebAddonCatalogView } from "../../shared/WebAddonCatalogView";
import { useWebShell } from "../shellContext";

export const Route = createFileRoute("/addons")({
  validateSearch: (
    search: Record<string, unknown>,
  ): { q?: string; flavor?: string } => ({
    ...(typeof search.q === "string" && search.q.trim()
      ? { q: search.q.trim() }
      : {}),
    ...(typeof search.flavor === "string" && search.flavor.trim()
      ? { flavor: normalizeGameFlavor(search.flavor) }
      : {}),
  }),
  loaderDeps: ({ search }) => ({
    q: search.q ?? "",
    flavor: search.flavor ?? "forever",
  }),
  loader: async ({ deps }) => {
    const res = await sharedClient
      .searchAddonCatalog({
        flavor: deps.flavor,
        q: deps.q,
        sort: "popular",
      })
      .catch(() => ({ addons: [], total: 0 }));
    return {
      addons: res.addons,
      flavor: deps.flavor,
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
  const { addons, q } = Route.useLoaderData();
  const navigate = useNavigate();
  const { activeFlavor, showToast } = useWebShell();

  return (
    <WebAddonCatalogView
      initialFlavor={activeFlavor}
      initialQuery={q}
      initialAddons={addons}
      onOpenAppPage={() => void navigate({ to: "/" })}
      showToast={showToast}
    />
  );
}
