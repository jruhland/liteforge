/**
 * Canonical game scope shared across Web & Desktop UI.
 * Matches `server/src/game_scope.rs` and `src-tauri/src/game_scope.rs`:
 * - On WoW Forever (`flavor === "forever"`), partitions by `ruleset`.
 * - On Retail & Classic flavors, partitions by `realm` (`ruleset === "default"`).
 */
export interface GameScope {
  flavor: string;
  region: string;
  ruleset: string;
  realm: string;
}

const FACTION_SUFFIXES = [
  "-horde",
  "-alliance",
  "-neutral",
  " horde",
  " alliance",
  " neutral",
];

function stripFactionSuffix(raw: string): string {
  const t = raw.trim();
  const lower = t.toLowerCase();
  for (const suffix of FACTION_SUFFIXES) {
    if (lower.length > suffix.length && lower.endsWith(suffix)) {
      return t.slice(0, t.length - suffix.length).trim();
    }
  }
  return t;
}

export function normalizeFlavor(raw: string): string {
  switch (raw.trim().toLowerCase()) {
    case "forever":
    case "_forever_":
    case "__forever__":
    case "wow_forever":
    case "wow-forever":
      return "forever";
    case "classic_era":
    case "_classic_era_":
    case "era":
    case "classic-era":
      return "classic_era";
    case "classic_anniversary":
    case "_anniversary_":
    case "_classic_anniversary_":
    case "tbc":
    case "anniversary":
      return "classic_anniversary";
    case "classic":
    case "_classic_":
    case "mop":
      return "classic";
    default:
      return "retail";
  }
}

export function isForeverFlavor(flavor: string): boolean {
  return normalizeFlavor(flavor) === "forever";
}

export function normalizeRuleset(
  flavor: string,
  rawRuleset: string,
  realm: string,
): string {
  if (!isForeverFlavor(flavor)) return "default";
  const clean = rawRuleset.trim().toLowerCase().replace(/[\s_]+/g, "-");
  if (clean && clean !== "default") {
    if (clean === "hc" || clean === "hardcore") return "hardcore";
    if (clean === "normal" || clean === "pve") return "pve";
    if (clean === "rp" || clean === "roleplay") return "roleplay";
    if (clean === "rppvp" || clean === "rp-pvp" || clean === "roleplay-pvp") {
      return "roleplay-pvp";
    }
    return clean;
  }
  const base = stripFactionSuffix(realm).toLowerCase();
  if (!base || base === "default") return "pvp";
  if (base === "hc" || base === "hardcore") return "hardcore";
  if (base === "pve" || base === "normal") return "pve";
  if (base === "rp" || base === "roleplay") return "roleplay";
  if (
    base === "rppvp" ||
    base === "rp-pvp" ||
    base === "roleplay pvp" ||
    base === "roleplay-pvp" ||
    base === "rp_pvp"
  ) {
    return "roleplay-pvp";
  }
  return base.replace(/[\s_]+/g, "-");
}

export function rulesetLabel(raw: string): string {
  switch (raw.trim().toLowerCase()) {
    case "pve":
    case "normal":
      return "Normal";
    case "pvp":
      return "PvP";
    case "roleplay":
    case "rp":
      return "Roleplay";
    case "roleplay-pvp":
    case "rp-pvp":
    case "rppvp":
      return "RP-PvP";
    case "hardcore":
    case "hc":
      return "Hardcore";
    default:
      return raw.trim();
  }
}

export function makeGameScope(input: {
  flavor: string;
  region?: string;
  ruleset?: string;
  realm?: string;
}): GameScope {
  const flavor = normalizeFlavor(input.flavor);
  const region = (input.region ?? "us").trim().toLowerCase() || "us";
  const realm = (input.realm ?? "").trim();
  const ruleset = normalizeRuleset(flavor, input.ruleset ?? "", realm);
  return { flavor, region, ruleset, realm };
}

export function partitionKey(scope: GameScope): string {
  return scope.flavor === "forever"
    ? scope.ruleset
    : stripFactionSuffix(scope.realm).toLowerCase();
}

export function scopeMatchesPartition(a: GameScope, b: GameScope): boolean {
  return a.flavor === b.flavor && partitionKey(a) === partitionKey(b);
}

export function scopeDisplayLabel(scope: GameScope): string {
  return scope.flavor === "forever" ? rulesetLabel(scope.ruleset) : scope.realm;
}

/** Capability flags derived from flavor so views stop scattering `flavor === "forever"` checks. */
export interface FlavorCapabilities {
  usesRulesetPartition: boolean;
  supportsLegacyTrees: boolean;
  hasSurname: boolean;
  excludesMoltenCore: boolean;
}

export function flavorCapabilities(flavor: string): FlavorCapabilities {
  const forever = isForeverFlavor(flavor);
  return {
    usesRulesetPartition: forever,
    supportsLegacyTrees: forever,
    hasSurname: forever,
    excludesMoltenCore: forever,
  };
}
