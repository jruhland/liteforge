import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createRouter } from "@tanstack/react-router";
import { getGlobalStartContext } from "@tanstack/react-start";
import {
  LiteForgeErrorBoundary,
  LiteForgeNotFound,
  installStaleChunkListener,
} from "./routerError";
import { routeTree } from "./routeTree.gen";

export function getRouter() {
  installStaleChunkListener();

  const queryClient = new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 30_000,
      },
    },
  });

  const startCtx = getGlobalStartContext() as { cspNonce?: string } | undefined;
  const nonce = startCtx?.cspNonce;

  return createRouter({
    routeTree,
    context: { queryClient },
    defaultPreload: "intent",
    defaultPreloadDelay: 50,
    defaultPreloadStaleTime: 0,
    defaultPendingMs: 250,
    defaultErrorComponent: LiteForgeErrorBoundary,
    defaultNotFoundComponent: LiteForgeNotFound,
    scrollRestoration: true,
    ssr: nonce ? { nonce } : undefined,
    Wrap: ({ children }) => (
      <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
    ),
  });
}

declare module "@tanstack/react-router" {
  interface Register {
    router: ReturnType<typeof getRouter>;
  }
}
