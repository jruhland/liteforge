export interface GameFlavorInfo {
  /** Internal wire ID used by server APIs & SQLite (`forever`, `classic_era`, `classic_anniversary`, `classic`, `retail`). */
  id: string;
  /** Clean URL slug (`/forever`, `/classic`, `/tbc`, `/mop`, `/retail`). */
  slug: string;
  /** Unified display name matching LiteForge Desktop's `WowFlavor::display_name()`. */
  label: string;
  /** Compact label for pills, search placeholders, and compact navigation. */
  shortLabel: string;
  /** Short badge text. */
  patchTag: string;
}

export const GAME_FLAVORS: readonly GameFlavorInfo[] = [
  {
    id: "forever",
    slug: "forever",
    label: "WoW Forever",
    shortLabel: "WoW Forever",
    patchTag: "1.60",
  },
  {
    id: "classic_era",
    slug: "classic",
    label: "Classic Era",
    shortLabel: "Classic Era",
    patchTag: "1.15",
  },
  {
    id: "classic_anniversary",
    slug: "tbc",
    label: "Classic: Burning Crusade",
    shortLabel: "Burning Crusade",
    patchTag: "2.5",
  },
  {
    id: "classic",
    slug: "mop",
    label: "Classic: Mists of Pandaria",
    shortLabel: "Mists of Pandaria",
    patchTag: "5.5",
  },
  {
    id: "retail",
    slug: "retail",
    label: "Retail",
    shortLabel: "Retail",
    patchTag: "12.0",
  },
] as const;

export function normalizeGameFlavor(raw?: string | null): string {
  const s = (raw ?? "").trim().toLowerCase();
  switch (s) {
    case "forever":
      return "forever";
    case "classic":
      // Note: wire ID "classic" in Desktop/API is MoP Classic (`_classic_`),
      // whereas URL slug "classic" is Classic Era (handled by `slugToFlavor`).
      return "classic";
    case "classic_era":
    case "classic-era":
    case "vanilla":
      return "classic_era";
    case "classic_anniversary":
    case "classic-anniversary":
    case "anniversary":
    case "tbc":
    case "bcc":
      return "classic_anniversary";
    case "mop":
    case "mop-classic":
    case "mists":
    case "classic_ptr":
      return "classic";
    case "retail":
    case "retail_ptr":
    case "retail_beta":
    case "mainline":
      return "retail";
    default:
      return "forever";
  }
}

/** Converts a URL path segment (`/forever`, `/classic`, `/tbc`, `/mop`, `/retail`) to the canonical wire flavor ID. */
export function slugToFlavor(segment?: string | null): string | null {
  const s = (segment ?? "").trim().toLowerCase();
  switch (s) {
    case "forever":
      return "forever";
    case "classic":
    case "classic-era":
    case "classic_era":
      return "classic_era";
    case "tbc":
    case "anniversary":
    case "classic-anniversary":
    case "classic_anniversary":
      return "classic_anniversary";
    case "mop":
    case "mop-classic":
    case "mists":
      return "classic";
    case "retail":
      return "retail";
    default:
      return null;
  }
}

/**
 * Resolves an optional `{-$flavor}` route param:
 * - `undefined` or `""` -> `"forever"` (default release when omitted)
 * - Valid release slug (`forever`, `classic`, `tbc`, `mop`, `retail`) -> canonical wire ID
 * - Anything else -> `null` (caller should throw `notFound()`)
 */
export function resolveRouteFlavor(flavorParam?: string | null): string | null {
  if (flavorParam === undefined || flavorParam === null || flavorParam === "") {
    return "forever";
  }
  return slugToFlavor(flavorParam);
}

/** Converts an internal wire flavor ID (`forever`, `classic_era`, `classic_anniversary`, `classic`, `retail`) to its clean URL slug. */
export function flavorToSlug(flavor?: string | null): string {
  const norm = normalizeGameFlavor(flavor);
  return GAME_FLAVORS.find((f) => f.id === norm)?.slug ?? "forever";
}

export function getFlavorInfo(flavor?: string | null): GameFlavorInfo {
  const norm = normalizeGameFlavor(flavor);
  return GAME_FLAVORS.find((f) => f.id === norm) ?? GAME_FLAVORS[0];
}

export type CodexSingularKind =
  | "item"
  | "spell"
  | "quest"
  | "npc"
  | "object"
  | "area";

export type CodexPluralKind =
  | "items"
  | "spells"
  | "quests"
  | "npcs"
  | "objects"
  | "areas";

/** Converts a singular or plural Codex kind into its canonical plural URL segment (`items`, `spells`, `quests`, `npcs`, `objects`, `areas`). */
export function codexKindToUrlSegment(kind: string): CodexPluralKind {
  switch ((kind || "").trim().toLowerCase()) {
    case "spell":
    case "spells":
      return "spells";
    case "quest":
    case "quests":
      return "quests";
    case "npc":
    case "npcs":
      return "npcs";
    case "object":
    case "objects":
      return "objects";
    case "area":
    case "areas":
    case "zone":
    case "zones":
      return "areas";
    default:
      return "items";
  }
}

/** Normalizes either a plural or legacy singular URL kind segment back to the internal singular entity kind. */
export function normalizeCodexKindParam(
  raw?: string | null,
): CodexSingularKind | null {
  switch ((raw || "").trim().toLowerCase()) {
    case "item":
    case "items":
      return "item";
    case "spell":
    case "spells":
      return "spell";
    case "quest":
    case "quests":
      return "quest";
    case "npc":
    case "npcs":
      return "npc";
    case "object":
    case "objects":
      return "object";
    case "area":
    case "areas":
    case "zone":
    case "zones":
      return "area";
    default:
      return null;
  }
}

export function buildCodexPath(
  flavor: string,
  entity?: { kind: string; id: number } | null,
): string {
  const slug = flavorToSlug(flavor);
  if (entity && entity.id > 0) {
    return `/${slug}/codex/${codexKindToUrlSegment(entity.kind)}/${entity.id}`;
  }
  return `/${slug}/codex`;
}
