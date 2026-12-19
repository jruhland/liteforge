import { createFileRoute, notFound, useNavigate } from "@tanstack/react-router";
import { sharedClient } from "../../../shared/client";
import {
  CodexView,
  type CodexSsrInitialData,
  type SelectedCodexEntity,
} from "../../../shared/CodexView";
import {
  flavorToSlug,
  getFlavorInfo,
  slugToFlavor,
} from "../../../shared/flavors";
import { useWebShell } from "../../shellContext";

const VALID_KINDS = new Set(["item", "spell", "quest", "npc", "object"]);

export const Route = createFileRoute("/$flavor/$kind/$id")({
  loader: async ({
    params,
  }): Promise<{
    flavor: string;
    entity: SelectedCodexEntity;
    codex: CodexSsrInitialData;
    seoTitle: string;
    seoDesc: string;
  }> => {
    const matchedFlavor = slugToFlavor(params.flavor);
    const kindLower = params.kind.toLowerCase();
    const numericId = Number(params.id);
    if (
      !matchedFlavor ||
      !VALID_KINDS.has(kindLower) ||
      !Number.isFinite(numericId) ||
      numericId <= 0
    ) {
      throw notFound();
    }
    const kind = kindLower as SelectedCodexEntity["kind"];
    const flInfo = getFlavorInfo(matchedFlavor);

    const [stats, zones, searchRes] = await Promise.all([
      sharedClient.getCodexStats(matchedFlavor).catch(() => null),
      sharedClient.listCodexZones(matchedFlavor).catch(() => []),
      sharedClient
        .searchCodex({ q: "", kind: "all", flavor: matchedFlavor, limit: 40 })
        .catch(() => ({ query: "", total: 0, results: [] })),
    ]);

    const codex: CodexSsrInitialData = {
      flavor: matchedFlavor,
      stats,
      zones,
      results: searchRes.results,
    };

    let seoTitle = `${kind.toUpperCase()} #${numericId} — ${flInfo.label} Codex — LiteForge`;
    let seoDesc = `${flInfo.label} ${kind} #${numericId} details, drop rates, coordinates, and community tips on LiteForge Codex.`;

    try {
      if (kind === "item") {
        const d = await sharedClient.getCodexItem(numericId, matchedFlavor);
        codex.itemDetail = d;
        seoTitle = `${d.name} — ${flInfo.label} Item — LiteForge Codex`;
        const sub = [
          d.itemLevel > 0 ? `Item Level ${d.itemLevel}` : "",
          d.subtypeLabel || d.typeLabel,
          d.equipLoc,
        ]
          .filter(Boolean)
          .join(" · ");
        seoDesc = `${d.name}${sub ? ` (${sub})` : ""}. Drop sources, quest rewards, AH prices, and community tips on LiteForge Codex.`;
      } else if (kind === "spell") {
        const d = await sharedClient.getCodexSpell(numericId, matchedFlavor);
        codex.spellDetail = d;
        const rankSuffix = d.rankText ? ` (${d.rankText})` : "";
        seoTitle = `${d.name}${rankSuffix} — ${flInfo.label} Spell — LiteForge Codex`;
        seoDesc =
          d.tooltipLines.join(" · ") ||
          `${d.name}${rankSuffix} spell tooltip, cast time, range, and mechanics on LiteForge Codex.`;
      } else if (kind === "quest") {
        const d = await sharedClient.getCodexQuest(numericId, matchedFlavor);
        codex.questDetail = d;
        seoTitle = `${d.name} — ${flInfo.label} Quest — LiteForge Codex`;
        seoDesc =
          d.objectives ||
          d.description ||
          `Level ${d.questLevel} quest in ${d.zoneName || flInfo.label} — objectives, quest chain, rewards & coordinates.`;
      } else if (kind === "npc") {
        const d = await sharedClient.getCodexNpc(numericId, matchedFlavor);
        codex.npcDetail = d;
        seoTitle = `${d.name} — ${flInfo.label} NPC — LiteForge Codex`;
        const loc = d.zoneName ? ` in ${d.zoneName}` : "";
        seoDesc = `${d.name}${d.subName ? ` <${d.subName}>` : ""}${loc} — spawn map coordinates, loot drop rates, and quests on LiteForge Codex.`;
      } else if (kind === "object") {
        const d = await sharedClient.getCodexObject(numericId, matchedFlavor);
        codex.objectDetail = d;
        seoTitle = `${d.name} — ${flInfo.label} Object — LiteForge Codex`;
        seoDesc = `${d.name}${d.zoneName ? ` in ${d.zoneName}` : ""} — node spawn coordinates, contents, and related quests on LiteForge Codex.`;
      }
    } catch (err) {
      codex.detailError = String(err);
    }

    return {
      flavor: matchedFlavor,
      entity: { kind, id: numericId },
      codex,
      seoTitle,
      seoDesc: seoDesc.slice(0, 240),
    };
  },
  head: ({ loaderData }) => {
    const title = loaderData?.seoTitle || "LiteForge Codex";
    const desc =
      loaderData?.seoDesc ||
      "Open crowdsourced World of Warcraft Codex database.";
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: FlavorCodexEntityRoute,
});

function FlavorCodexEntityRoute() {
  const { flavor, entity, codex } = Route.useLoaderData();
  const navigate = useNavigate();
  const { webSession, showToast } = useWebShell();

  return (
    <CodexView
      defaultFlavor={flavor}
      initialData={codex}
      authUser={webSession?.user ?? null}
      selectedEntity={entity}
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
