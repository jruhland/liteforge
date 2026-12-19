import { createFileRoute, redirect } from "@tanstack/react-router";

export const Route = createFileRoute("/db/$kind/$id")({
  beforeLoad: ({ params }) => {
    throw redirect({
      to: "/$flavor/$kind/$id",
      params: {
        flavor: "forever",
        kind: params.kind,
        id: params.id,
      },
    });
  },
});
