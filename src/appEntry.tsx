import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  Outlet,
  RouterProvider,
} from "@tanstack/react-router";
import ReactDOM, { type Root } from "react-dom/client";
import { App } from "./App";
import "./styles.css";

const desktopQueryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 30_000,
      refetchOnWindowFocus: false,
    },
  },
});

const desktopRootRoute = createRootRoute({
  component: () => <Outlet />,
});

const desktopIndexRoute = createRoute({
  getParentRoute: () => desktopRootRoute,
  path: "/",
  component: App,
});

const desktopFallbackRoute = createRoute({
  getParentRoute: () => desktopRootRoute,
  path: "$",
  component: App,
});

const desktopRouteTree = desktopRootRoute.addChildren([
  desktopIndexRoute,
  desktopFallbackRoute,
]);

const desktopRouter = createRouter({
  routeTree: desktopRouteTree,
  history: createMemoryHistory({ initialEntries: ["/"] }),
  defaultPreload: "intent",
  defaultPreloadStaleTime: 0,
});

let activeRoot: Root | null = null;

export function mountLiteForge(container: HTMLElement) {
  if (!activeRoot) {
    activeRoot = ReactDOM.createRoot(container);
  }
  activeRoot.render(
    <QueryClientProvider client={desktopQueryClient}>
      <RouterProvider router={desktopRouter} />
    </QueryClientProvider>,
  );
}

declare global {
  interface Window {
    __LITEFORGE_MOUNT__?: (root: HTMLElement) => void;
  }
}

if (typeof window !== "undefined") {
  window.__LITEFORGE_MOUNT__ = mountLiteForge;
}
