import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import { sanitizeSearchText } from "@liteforge/ui/lib/safe-url";
import { PublicRaidFinderView } from "@liteforge/ui/components/public-raid-finder-view";
import { buildOgMeta } from "../../lib/og";
import { useWebShell } from "../../contexts/shell-context";

interface RaidsSearchParams {
  instance?: string;
  loot?: string;
  role?: "tank" | "healer" | "dps";
}

export const Route = createFileRoute("/{-$flavor}/raids")({
  validateSearch: (search: Record<string, unknown>): RaidsSearchParams => {
    const instance = sanitizeSearchText(search.instance, 80);
    const loot = sanitizeSearchText(search.loot, 32);
    return {
      ...(instance ? { instance } : {}),
      ...(loot ? { loot } : {}),
      ...(search.role === "tank" || search.role === "healer" || search.role === "dps"
        ? { role: search.role }
        : {}),
    };
  },
  loader: async ({ params }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    return { flavor: fl };
  },
  head: ({ loaderData }) => {
    const flLabel = getFlavorInfo(loaderData?.flavor || "forever").label;
    return buildOgMeta({
      title: `Public PUG Raid Finder (${flLabel}) — LiteForge`,
      description: `Browse open ${flLabel} raids accepting PUG fills, filter by Codex instance, loot rule, and open role, and RSVP in one click with Armory characters and Soft Reserves.`,
      siteName: "LiteForge Raids",
      badge: `${flLabel} PUG FINDER`,
      subtitle: "Open Guild & PUG Raid Directory",
      lines: [
        "Filter by Codex raid instance, loot rule & open role",
        "1-click RSVP with Armory character & Soft Reserve autocomplete",
      ],
    });
  },
  component: RaidsRouteComponent,
});

function RaidsRouteComponent() {
  const { flavor } = Route.useLoaderData();
  const params = Route.useParams();
  const search = Route.useSearch();
  const navigate = useNavigate();
  const { activeFlavor } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <PublicRaidFinderView
      flavor={effectiveFlavor}
      initialInstance={search.instance}
      initialLoot={search.loot}
      initialRole={search.role}
      onFiltersChange={(next) => {
        void navigate({
          to: "/{-$flavor}/raids",
          params: { flavor: flSlug },
          search: next,
          replace: true,
        });
      }}
      onOpenGuild={(slug) => {
        void navigate({
          to: "/{-$flavor}/guild/$slug",
          params: { flavor: flSlug, slug },
        });
      }}
    />
  );
}
