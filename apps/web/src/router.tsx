import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createRouter } from "@tanstack/react-router";
import { getGlobalStartContext } from "@tanstack/react-start";
import {
  LiteForgeErrorBoundary,
  LiteForgeNotFound,
  installStaleChunkListener,
} from "./components/router-error";
import { routeTree } from "./route-tree.gen";

function LiteForgePending() {
  return (
    <div className="lf-news-page" aria-busy="true" aria-live="polite">
      <div
        className="lf-section-card"
        style={{
          padding: "22px 26px",
          marginTop: "20px",
          color: "var(--web-ink-secondary)",
          display: "flex",
          alignItems: "center",
          gap: "12px",
        }}
      >
        <span style={{ fontSize: "0.92rem" }}>Loading…</span>
      </div>
    </div>
  );
}

export function getRouter() {
  installStaleChunkListener();

  const queryClient = new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 30_000,
        retry: 1,
      },
    },
  });

  const startCtx = getGlobalStartContext() as { cspNonce?: string } | undefined;
  const nonce = startCtx?.cspNonce;

  return createRouter({
    routeTree,
    context: { queryClient },
    defaultPreload: "intent",
    defaultPreloadDelay: 25,
    defaultPreloadStaleTime: 30_000,
    defaultPendingMs: 250,
    defaultPendingComponent: LiteForgePending,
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
