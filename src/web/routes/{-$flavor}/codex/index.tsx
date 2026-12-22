import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { CodexView } from "../../../../shared/CodexView";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "../../../../shared/flavors";
import { loadCodexIndexData } from "../../../codexLoader";
import { useWebShell } from "../../../shellContext";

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
}

export const Route = createFileRoute("/{-$flavor}/codex/")({
  validateSearch: (search: Record<string, unknown>): CodexSearchParams => {
    const num = (v: unknown) => {
      const n = Number(v);
      return Number.isFinite(n) && n > 0 ? Math.floor(n) : undefined;
    };
    return {
      ...(typeof search.q === "string" && search.q.trim()
        ? { q: search.q.trim() }
        : {}),
      ...(typeof search.kind === "string" &&
      ["item", "quest", "npc", "spell", "object", "area", "all"].includes(
        search.kind.trim().toLowerCase(),
      )
        ? { kind: search.kind.trim().toLowerCase() }
        : {}),
      ...(typeof search.quality === "string" && search.quality.trim()
        ? { quality: search.quality.trim() }
        : {}),
      ...(typeof search.slot === "string" && search.slot.trim()
        ? { slot: search.slot.trim().toUpperCase() }
        : {}),
      ...(num(search.minLvl) ? { minLvl: num(search.minLvl) } : {}),
      ...(num(search.maxLvl) ? { maxLvl: num(search.maxLvl) } : {}),
      ...(typeof search.zone === "string" && search.zone.trim()
        ? { zone: search.zone.trim() }
        : {}),
      ...(typeof search.sort === "string" &&
      ["name", "ilvl", "lvl"].includes(search.sort.trim().toLowerCase())
        ? { sort: search.sort.trim().toLowerCase() }
        : {}),
      ...(search.unverified === true ||
      search.unverified === "1" ||
      search.unverified === "true" ||
      search.unverified === 1
        ? { unverified: true }
        : {}),
    };
  },
  loaderDeps: ({ search }) => ({
    q: search.q ?? "",
    kind: search.kind ?? "all",
    unverified: Boolean(search.unverified),
  }),
  loader: ({ params, deps }) =>
    loadCodexIndexData(params.flavor, deps.q, deps.kind, deps.unverified),
  head: ({ loaderData }) => {
    const fl = getFlavorInfo(loaderData?.flavor || "forever");
    const q = loaderData?.q;
    const title = q
      ? `"${q}" — ${fl.label} Codex Search — LiteForge`
      : `${fl.label} Codex Database — Items, Quests, NPCs, Spells & Objects — LiteForge`;
    const desc = `Open crowdsourced ${fl.label} database (${fl.patchTag}): verified drop rates, quest chains, spell tooltips, spawn coordinates, and community tips.`;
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
  const { activeFlavor, webSession, focusGlobalSearch, showToast } =
    useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <CodexView
      defaultFlavor={effectiveFlavor}
      initialQuery={q}
      initialKind={
        kind as "all" | "item" | "quest" | "npc" | "object" | "spell" | "area"
      }
      initialIncludeUnverified={includeUnverified}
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
            unverified: next ? true : undefined,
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
              kind: ent.kind,
              id: String(ent.id),
            },
          });
        }
      }}
      onJumpToMarket={(itemName, itemId) => {
        void navigate({
          to: "/{-$flavor}/market",
          params: { flavor: flSlug },
          search: {
            q: itemName,
            ...(itemId ? { item: itemId } : {}),
          },
        });
      }}
      showToast={showToast}
    />
  );
}
