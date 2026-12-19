import { createFileRoute, redirect } from "@tanstack/react-router";
import { flavorToSlug, resolveRouteFlavor } from "../../../../shared/flavors";

export const Route = createFileRoute("/{-$flavor}/db/$kind/$id")({
  beforeLoad: ({ params }) => {
    const fl = resolveRouteFlavor(params.flavor) ?? "forever";
    throw redirect({
      to: "/{-$flavor}/codex/$kind/$id",
      params: {
        flavor: flavorToSlug(fl),
        kind: params.kind,
        id: params.id,
      },
    });
  },
});
