import { notFound } from "@tanstack/react-router";
import { sharedClient } from "../shared/client";
import type {
  CodexSsrInitialData,
  SelectedCodexEntity,
} from "../shared/CodexView";
import type { CodexEntityKind } from "../shared/types";
import { getFlavorInfo, resolveRouteFlavor } from "../shared/flavors";

const VALID_KINDS = new Set(["item", "spell", "quest", "npc", "object"]);

export async function loadCodexIndexData(
  flavorParam: string | undefined,
  q: string,
  kind = "all",
): Promise<{
  flavor: string;
  q: string;
  kind: string;
  codex: CodexSsrInitialData;
}> {
  const matchedFlavor = resolveRouteFlavor(flavorParam);
  if (!matchedFlavor) {
    throw notFound();
  }
  const safeKind: CodexEntityKind = VALID_KINDS.has(kind.toLowerCase())
    ? (kind.toLowerCase() as CodexEntityKind)
    : "all";
  const [stats, zones, searchRes] = await Promise.all([
    sharedClient.getCodexStats(matchedFlavor).catch(() => null),
    sharedClient.listCodexZones(matchedFlavor).catch(() => []),
    sharedClient
      .searchCodex({
        q,
        kind: safeKind,
        flavor: matchedFlavor,
        limit: 60,
      })
      .catch(() => ({ query: q, total: 0, results: [] })),
  ]);
  return {
    flavor: matchedFlavor,
    q,
    kind: safeKind,
    codex: {
      flavor: matchedFlavor,
      stats,
      zones,
      results: searchRes.results,
    },
  };
}

const QUALITY_THEME_HEX: Record<number, string> = {
  0: "#9d9d9d",
  1: "#ffffff",
  2: "#1eff00",
  3: "#0070dd",
  4: "#a335ee",
  5: "#ff8000",
};

export function buildCodexOgMeta(loaderData?: {
  seoTitle?: string;
  seoDesc?: string;
  ogImage?: string;
  themeColor?: string;
}) {
  const title = loaderData?.seoTitle || "LiteForge Codex";
  const desc =
    loaderData?.seoDesc ||
    "Open crowdsourced World of Warcraft Codex database.";
  const meta: Array<Record<string, string>> = [
    { title },
    { name: "description", content: desc },
    { property: "og:type", content: "website" },
    { property: "og:site_name", content: "LiteForge Codex" },
    { property: "og:title", content: title },
    { property: "og:description", content: desc },
    { name: "twitter:card", content: "summary" },
    { name: "twitter:title", content: title },
    { name: "twitter:description", content: desc },
  ];
  if (loaderData?.ogImage) {
    meta.push({ property: "og:image", content: loaderData.ogImage });
    meta.push({ name: "twitter:image", content: loaderData.ogImage });
  }
  if (loaderData?.themeColor) {
    meta.push({ name: "theme-color", content: loaderData.themeColor });
  }
  return { meta };
}

export async function loadCodexEntityData(
  flavorParam: string | undefined,
  kindParam: string,
  idParam: string,
): Promise<{
  flavor: string;
  entity: SelectedCodexEntity;
  codex: CodexSsrInitialData;
  seoTitle: string;
  seoDesc: string;
  ogImage: string;
  themeColor: string;
}> {
  const matchedFlavor = resolveRouteFlavor(flavorParam);
  const kindLower = kindParam.toLowerCase();
  const numericId = Number(idParam);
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
  let ogImage = "";
  let themeColor = "#c59b45";

  try {
    if (kind === "item") {
      const d = await sharedClient.getCodexItem(numericId, matchedFlavor);
      codex.itemDetail = d;
      seoTitle = `${d.name} — ${flInfo.label} Item — LiteForge Codex`;
      if (d.icon) {
        ogImage = `https://liteforge.gg/api/media/icon/${encodeURIComponent(d.icon)}.png`;
      }
      themeColor = QUALITY_THEME_HEX[d.quality] || "#c59b45";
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
      if (d.icon) {
        ogImage = `https://liteforge.gg/api/media/icon/${encodeURIComponent(d.icon)}.png`;
      }
      themeColor = "#38bdf8";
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
    ogImage,
    themeColor,
  };
}
