import { createFileRoute, redirect, useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { CodexView } from "@liteforge/ui/components/codex-view";
import {
  codexKindToUrlSegment,
  flavorToSlug,
  normalizeCodexKindParam,
  resolveRouteFlavor,
} from "@liteforge/ui/lib/flavors";
import {
  getClientMarketDays,
  parseMarketDays,
  setClientMarketDays,
  type MarketDays,
} from "@liteforge/ui/lib/preferences";
import { buildCodexOgMeta, loadCodexEntityData } from "../../../lib/codex-loader";
import { useWebShell } from "../../../contexts/shell-context";

interface CodexEntitySearch {
  days?: MarketDays;
}

export const Route = createFileRoute("/{-$flavor}/codex/$kind/$id")({
  validateSearch: (search: Record<string, unknown>): CodexEntitySearch => {
    const days = parseMarketDays(search.days);
    return { ...(days ? { days } : {}) };
  },
  beforeLoad: ({ params, search }) => {
    const normKind = normalizeCodexKindParam(params.kind);
    if (!normKind) return;
    const plural = codexKindToUrlSegment(normKind);
    if (params.kind !== plural) {
      const fl = resolveRouteFlavor(params.flavor) ?? "forever";
      throw redirect({
        to: "/{-$flavor}/codex/$kind/$id",
        params: {
          flavor: flavorToSlug(fl),
          kind: plural,
          id: params.id,
        },
        search,
        replace: true,
      });
    }
  },
  loader: ({ params }) =>
    loadCodexEntityData(params.flavor, params.kind, params.id),
  head: ({ loaderData }) => buildCodexOgMeta(loaderData),
  component: CodexEntityRouteComponent,
});

function CodexEntityRouteComponent() {
  const { flavor, entity, codex } = Route.useLoaderData();
  const search = Route.useSearch();
  const navigate = useNavigate();
  const { activeRegion, webSession, focusGlobalSearch, showToast } =
    useWebShell();
  const flSlug = flavorToSlug(flavor);

  useEffect(() => {
    if (search.days) setClientMarketDays(search.days);
  }, [search.days]);

  const effectiveDays: MarketDays = search.days ?? getClientMarketDays();

  return (
    <CodexView
      defaultFlavor={flavor}
      initialData={codex}
      activeRegion={activeRegion}
      marketDays={effectiveDays}
      onChangeMarketDays={(nextDays) => {
        setClientMarketDays(nextDays);
        void navigate({
          to: "/{-$flavor}/codex/$kind/$id",
          params: {
            flavor: flSlug,
            kind: codexKindToUrlSegment(entity.kind),
            id: String(entity.id),
          },
          search: { days: nextDays },
          replace: true,
        });
      }}
      useGlobalSearchBar
      onFocusGlobalSearch={focusGlobalSearch}
      authUser={webSession?.user ?? null}
      selectedEntity={entity}
      onSelectEntity={(ent) => {
        if (!ent) {
          void navigate({
            to: "/{-$flavor}/codex",
            params: { flavor: flSlug },
          });
        } else {
          void navigate({
            to: "/{-$flavor}/codex/$kind/$id",
            params: {
              flavor: flSlug,
              kind: codexKindToUrlSegment(ent.kind),
              id: String(ent.id),
            },
          });
        }
      }}
      showToast={showToast}
    />
  );
}
