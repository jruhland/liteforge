import { createFileRoute, redirect } from "@tanstack/react-router";
import { flavorToSlug, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";

export const Route = createFileRoute("/{-$flavor}/db/")({
  beforeLoad: ({ params }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    throw redirect({
      to: "/{-$flavor}/codex",
      params: { flavor: flavorToSlug(fl) },
    });
  },
});
