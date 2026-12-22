import { createFileRoute, redirect } from "@tanstack/react-router";
import { flavorToSlug, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";

/**
 * Zones & Dungeons now live directly inside Codex (`kind=area`, `/codex/area/{id}`).
 * Preserve `/{flavor}/maps` as a clean redirect so old bookmarks and links never 404.
 */
export const Route = createFileRoute("/{-$flavor}/maps")({
  validateSearch: (search: Record<string, unknown>): { zone?: string } => ({
    ...(typeof search.zone === "string" && search.zone.trim()
      ? { zone: search.zone }
      : {}),
  }),
  beforeLoad: ({ params, search }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    const slug = flavorToSlug(fl);
    throw redirect({
      to: "/{-$flavor}/codex",
      params: { flavor: slug },
      search: {
        kind: "area",
        ...(search.zone ? { q: search.zone } : {}),
      },
    });
  },
  component: () => null,
});
