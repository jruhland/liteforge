import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "@liteforge/ui/lib/client";
import { sanitizeSearchText } from "@liteforge/ui/lib/safe-url";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import { WebPacksView } from "@liteforge/ui/components/web-packs-view";
import { useWebShell } from "../../contexts/shell-context";

interface PacksSearchParams {
  q?: string;
  kind?: string;
  scope?: "guild" | "mine";
}

export const Route = createFileRoute("/{-$flavor}/packs")({
  validateSearch: (search: Record<string, unknown>): PacksSearchParams => {
    const q = sanitizeSearchText(search.q, 120);
    const kind = sanitizeSearchText(search.kind, 32);
    return {
      ...(q ? { q } : {}),
      ...(kind ? { kind } : {}),
      ...(search.scope === "guild" || search.scope === "mine"
        ? { scope: search.scope }
        : {}),
    };
  },
  loaderDeps: ({ search }) => ({
    q: search.q ?? "",
    kind: search.kind ?? "all",
  }),
  loader: async ({ params, deps }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const res = await sharedClient
      .listCommunityPacks({
        flavor: fl,
        q: deps.q,
        kind: deps.kind,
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
  const search = Route.useSearch();
  const navigate = useNavigate();
  const { activeFlavor, webSession, openGuildsModal, showToast } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <WebPacksView
      activeFlavor={effectiveFlavor}
      authUser={webSession?.user ?? null}
      initialPacks={packs}
      initialQuery={search.q}
      initialKind={search.kind}
      initialScope={search.scope}
      onFiltersChange={(next) => {
        void navigate({
          to: "/{-$flavor}/packs",
          params: { flavor: flSlug },
          search: next,
          replace: true,
        });
      }}
      onOpenGuildsModal={openGuildsModal}
      showToast={showToast}
    />
  );
}
