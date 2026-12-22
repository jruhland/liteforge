import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "@liteforge/ui/lib/client";
import { sanitizeSearchText } from "@liteforge/ui/lib/safe-url";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "@liteforge/ui/lib/flavors";
import { WebAddonCatalogView } from "@liteforge/ui/components/web-addon-catalog-view";
import { useWebShell } from "../../contexts/shell-context";

interface AddonsSearchParams {
  q?: string;
  category?: string;
  sort?: string;
  view?: "grid" | "list";
}

export const Route = createFileRoute("/{-$flavor}/addons")({
  validateSearch: (search: Record<string, unknown>): AddonsSearchParams => {
    const q = sanitizeSearchText(search.q, 120);
    const category = sanitizeSearchText(search.category, 48);
    const sort = sanitizeSearchText(search.sort, 24);
    return {
      ...(q ? { q } : {}),
      ...(category ? { category } : {}),
      ...(sort ? { sort } : {}),
      ...(search.view === "list" || search.view === "grid"
        ? { view: search.view }
        : {}),
    };
  },
  loaderDeps: ({ search }) => ({
    q: search.q ?? "",
    category: search.category ?? "all",
    sort: search.sort ?? "popular",
  }),
  loader: async ({ params, deps }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const res = await sharedClient
      .searchAddonCatalog({
        flavor: fl,
        q: deps.q,
        category: deps.category,
        sort: deps.sort,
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
      : `${flLabel} Addon Catalog — LiteForge`;
    const desc =
      "Search and install World of Warcraft addons with cached releases and 1-click LiteForge Desktop deep links.";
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
  const search = Route.useSearch();
  const navigate = useNavigate();
  const { activeFlavor, showToast } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <WebAddonCatalogView
      initialFlavor={effectiveFlavor}
      initialQuery={q}
      initialCategory={search.category}
      initialSort={search.sort}
      initialView={search.view}
      initialAddons={addons}
      onFiltersChange={(next) => {
        void navigate({
          to: "/{-$flavor}/addons",
          params: { flavor: flSlug },
          search: next,
          replace: true,
        });
      }}
      onOpenAppPage={() =>
        void navigate({
          to: "/{-$flavor}",
          params: { flavor: flSlug },
        })
      }
      showToast={showToast}
    />
  );
}
