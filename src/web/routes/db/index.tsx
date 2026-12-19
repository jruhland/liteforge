import { createFileRoute, redirect } from "@tanstack/react-router";

export const Route = createFileRoute("/db/")({
  beforeLoad: () => {
    throw redirect({
      to: "/$flavor",
      params: { flavor: "forever" },
    });
  },
});
