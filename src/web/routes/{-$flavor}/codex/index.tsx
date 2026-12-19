import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { CodexView } from "../../../../shared/CodexView";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "../../../../shared/flavors";
import { loadCodexIndexData } from "../../../codexLoader";
import { useWebShell } from "../../../shellContext";

export const Route = createFileRoute("/{-$flavor}/codex/")({
  validateSearch: (
    search: Record<string, unknown>,
  ): { q?: string; kind?: string } => ({
    ...(typeof search.q === "string" && search.q.trim()
      ? { q: search.q.trim() }
      : {}),
    ...(typeof search.kind === "string" &&
    ["item", "quest", "npc", "spell", "object", "all"].includes(
      search.kind.trim().toLowerCase(),
    )
      ? { kind: search.kind.trim().toLowerCase() }
      : {}),
  }),
  loaderDeps: ({ search }) => ({
    q: search.q ?? "",
    kind: search.kind ?? "all",
  }),
  loader: ({ params, deps }) =>
    loadCodexIndexData(params.flavor, deps.q, deps.kind),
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
  const { flavor, q, kind, codex } = Route.useLoaderData();
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor, webSession, showToast } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <CodexView
      defaultFlavor={effectiveFlavor}
      initialQuery={q}
      initialKind={
        kind as "all" | "item" | "quest" | "npc" | "object" | "spell"
      }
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
