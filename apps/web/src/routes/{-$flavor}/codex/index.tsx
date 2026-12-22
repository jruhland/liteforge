import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { CodexView } from "@liteforge/ui/components/codex-view";
import {
  codexKindToUrlSegment,
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "@liteforge/ui/lib/flavors";
import {
  getClientMarketDays,
  parseGameRegion,
  parseMarketDays,
  setClientMarketDays,
  setClientRegion,
  type GameRegion,
  type MarketDays,
} from "@liteforge/ui/lib/preferences";
import { sanitizeSearchText } from "@liteforge/ui/lib/safe-url";
import { loadCodexIndexData } from "../../../lib/codex-loader";
import { useWebShell } from "../../../contexts/shell-context";

export interface CodexSearchParams {
  q?: string;
  kind?: string;
  quality?: string;
  slot?: string;
  minLvl?: number;
  maxLvl?: number;
  zone?: string;
  sort?: string;
  unverified?: boolean;
  view?: "cards" | "list";
  list?: string;
  days?: MarketDays;
  region?: GameRegion;
  realm?: string;
}

export const Route = createFileRoute("/{-$flavor}/codex/")({
  validateSearch: (search: Record<string, unknown>): CodexSearchParams => {
    const num = (v: unknown) => {
      const n = Number(v);
      return Number.isFinite(n) && n > 0 ? Math.floor(n) : undefined;
    };
    const q = sanitizeSearchText(search.q, 120);
    const kind = sanitizeSearchText(search.kind, 16).toLowerCase();
    const quality = sanitizeSearchText(search.quality, 24);
    const slot = sanitizeSearchText(search.slot, 32).toUpperCase();
    const zone = sanitizeSearchText(search.zone, 80);
    const sort = sanitizeSearchText(search.sort, 16).toLowerCase();
    const rawView = sanitizeSearchText(search.view, 12).toLowerCase();
    const list = sanitizeSearchText(search.list, 64);
    const days = parseMarketDays(search.days);
    const region = parseGameRegion(search.region);
    const realm = sanitizeSearchText(search.realm, 64);
    return {
      ...(q ? { q } : {}),
      ...(["item", "quest", "npc", "spell", "object", "area", "all"].includes(kind)
        ? { kind }
        : {}),
      ...(quality ? { quality } : {}),
      ...(slot ? { slot } : {}),
      ...(num(search.minLvl) ? { minLvl: num(search.minLvl) } : {}),
      ...(num(search.maxLvl) ? { maxLvl: num(search.maxLvl) } : {}),
      ...(zone ? { zone } : {}),
      ...(["name", "ilvl", "lvl"].includes(sort) ? { sort } : {}),
      ...(search.unverified === false ||
      search.unverified === "0" ||
      search.unverified === "false" ||
      search.unverified === 0
        ? { unverified: false }
        : {}),
      ...(rawView === "cards" || rawView === "list"
        ? { view: rawView as "cards" | "list" }
        : {}),
      ...(list ? { list } : {}),
      ...(days ? { days } : {}),
      ...(region ? { region } : {}),
      ...(realm ? { realm } : {}),
    };
  },
  loaderDeps: ({ search }) => ({
    q: search.q ?? "",
    kind: search.kind ?? "all",
    unverified: search.unverified ?? true,
  }),
  loader: ({ params, deps }) =>
    loadCodexIndexData(params.flavor, deps.q, deps.kind, deps.unverified),
  head: ({ loaderData }) => {
    const fl = getFlavorInfo(loaderData?.flavor || "forever");
    const q = loaderData?.q;
    const title = q
      ? `"${q}" — ${fl.label} Codex Search — LiteForge`
      : `${fl.label} Codex Database — Items, Quests, NPCs, Spells & Auction House — LiteForge`;
    const desc = `Open crowdsourced ${fl.label} database (${fl.patchTag}): verified drop rates, quest chains, spell tooltips, live Auction House prices, and saved item lists.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: CodexIndexRouteComponent,
});

function CodexIndexRouteComponent() {
  const { flavor, q, kind, includeUnverified, codex } = Route.useLoaderData();
  const search = Route.useSearch();
  const params = Route.useParams();
  const navigate = useNavigate();
  const {
    activeFlavor,
    activeRegion,
    setActiveRegion,
    webSession,
    focusGlobalSearch,
    showToast,
  } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  // Query params for shared links take precedence and persist to cookies
  useEffect(() => {
    if (search.days) setClientMarketDays(search.days);
  }, [search.days]);

  useEffect(() => {
    if (search.region && search.region !== activeRegion) {
      setClientRegion(search.region);
      setActiveRegion(search.region);
    }
  }, [search.region]);

  const effectiveDays: MarketDays = search.days ?? getClientMarketDays();
  const effectiveRegion: GameRegion = search.region ?? activeRegion;

  return (
    <CodexView
      defaultFlavor={effectiveFlavor}
      initialQuery={q}
      initialKind={
        kind as "all" | "item" | "quest" | "npc" | "object" | "spell" | "area"
      }
      initialIncludeUnverified={includeUnverified}
      viewMode={search.view ?? "list"}
      onViewModeChange={(nextView) => {
        void navigate({
          to: "/{-$flavor}/codex",
          params: { flavor: flSlug },
          search: {
            ...search,
            view: nextView === "cards" ? "cards" : undefined,
          },
          replace: true,
        });
      }}
      activeListId={search.list ?? null}
      onSelectList={(listId) => {
        void navigate({
          to: "/{-$flavor}/codex",
          params: { flavor: flSlug },
          search: {
            ...search,
            list: listId || undefined,
            q: listId ? undefined : search.q,
          },
          replace: true,
        });
      }}
      activeRegion={effectiveRegion}
      marketDays={effectiveDays}
      initialRealm={search.realm}
      onChangeMarketDays={(nextDays) => {
        setClientMarketDays(nextDays);
        void navigate({
          to: "/{-$flavor}/codex",
          params: { flavor: flSlug },
          search: {
            ...search,
            days: nextDays,
          },
          replace: true,
        });
      }}
      onChangeMarketRealm={(nextRealm) => {
        void navigate({
          to: "/{-$flavor}/codex",
          params: { flavor: flSlug },
          search: {
            ...search,
            realm: nextRealm || undefined,
          },
          replace: true,
        });
      }}
      useGlobalSearchBar
      onFocusGlobalSearch={focusGlobalSearch}
      onSearchQueryChange={(nextQ, nextKind) => {
        const trimmedQ = nextQ.trim();
        void navigate({
          to: "/{-$flavor}/codex",
          params: { flavor: flSlug },
          search: {
            ...search,
            q: trimmedQ || undefined,
            kind: nextKind && nextKind !== "all" ? nextKind : undefined,
            list: trimmedQ ? undefined : search.list,
          },
          replace: true,
        });
      }}
      onToggleIncludeUnverified={(next) => {
        void navigate({
          to: "/{-$flavor}/codex",
          params: { flavor: flSlug },
          search: {
            ...search,
            unverified: next ? undefined : false,
          },
          replace: true,
        });
      }}
      initialData={codex}
      authUser={webSession?.user ?? null}
      selectedEntity={null}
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
