import { createFileRoute, notFound, Outlet } from "@tanstack/react-router";
import { resolveRouteFlavor } from "@liteforge/ui/lib/flavors";

export const Route = createFileRoute("/{-$flavor}")({
  beforeLoad: ({ params }) => {
    const routeFlavor = resolveRouteFlavor(params.flavor);
    if (!routeFlavor) {
      throw notFound();
    }
    return { routeFlavor };
  },
  component: () => <Outlet />,
});
