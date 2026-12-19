import { createFileRoute, notFound, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "../../../shared/client";
import {
  CodexView,
  type CodexSsrInitialData,
} from "../../../shared/CodexView";
import {
  flavorToSlug,
  getFlavorInfo,
  slugToFlavor,
} from "../../../shared/flavors";
import { useWebShell } from "../../shellContext";

export const Route = createFileRoute("/$flavor/")({
  validateSearch: (
    search: Record<string, unknown>,
  ): { q?: string } => ({
    ...(typeof search.q === "string" && search.q.trim()
      ? { q: search.q.trim() }
      : {}),
  }),
  loaderDeps: ({ search }) => ({
    q: search.q ?? "",
  }),
  loader: async ({
    params,
    deps,
  }): Promise<{
    flavor: string;
    q: string;
    codex: CodexSsrInitialData;
  }> => {
    const matchedFlavor = slugToFlavor(params.flavor);
    if (!matchedFlavor) {
      throw notFound();
    }
    const [stats, zones, searchRes] = await Promise.all([
      sharedClient.getCodexStats(matchedFlavor).catch(() => null),
      sharedClient.listCodexZones(matchedFlavor).catch(() => []),
      sharedClient
        .searchCodex({
          q: deps.q,
          kind: "all",
          flavor: matchedFlavor,
          limit: 60,
        })
        .catch(() => ({ query: deps.q, total: 0, results: [] })),
    ]);
    return {
      flavor: matchedFlavor,
      q: deps.q,
      codex: {
        flavor: matchedFlavor,
        stats,
        zones,
        results: searchRes.results,
      },
    };
  },
  head: ({ loaderData }) => {
    const fl = getFlavorInfo(loaderData?.flavor || "forever");
    const st = loaderData?.codex.stats;
    const title = loaderData?.q
      ? `"${loaderData.q}" — ${fl.label} Codex DB — LiteForge`
      : `${fl.label} Codex Database — Items, Quests, NPCs, Spells & Objects — LiteForge`;
    const desc = st
      ? `Explore ${st.itemCount.toLocaleString()} items, ${st.questCount.toLocaleString()} quests, ${st.npcCount.toLocaleString()} NPCs, ${st.spellCount.toLocaleString()} spells & ${st.dropSamples.toLocaleString()} crowdsourced loot samples for ${fl.label}.`
      : `Open crowdsourced ${fl.label} database with items, tooltips, quests, NPC spawn maps, drop rates, and verified community comments.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: FlavorCodexIndexRoute,
});

function FlavorCodexIndexRoute() {
  const { flavor, q, codex } = Route.useLoaderData();
  const navigate = useNavigate();
  const { webSession, showToast } = useWebShell();

  return (
    <CodexView
      defaultFlavor={flavor}
      initialQuery={q}
      initialData={codex}
      authUser={webSession?.user ?? null}
      selectedEntity={null}
      onSelectEntity={(ent) => {
        if (!ent) {
          void navigate({
            to: "/$flavor",
            params: { flavor: flavorToSlug(flavor) },
          });
        } else {
          void navigate({
            to: "/$flavor/$kind/$id",
            params: {
              flavor: flavorToSlug(flavor),
              kind: ent.kind,
              id: String(ent.id),
            },
          });
        }
      }}
      onJumpToMarket={(itemName) => {
        void navigate({
          to: "/market",
          search: { q: itemName },
        });
      }}
      showToast={showToast}
    />
  );
}
