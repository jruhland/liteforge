// Metadata-driven Codex ↔ Guides linking system.
// Derives links directly from CLASS_GUIDES and INSTANCE_GUIDES (single source of truth)
// so any Codex item, spell, quest, NPC, object, or faction can surface relevant guides.
import { flavorToSlug } from "./flavors";
import type { CodexEntityKind } from "./types";
import { CLASS_GUIDES, INSTANCE_GUIDES } from "./WebGuidesView";

export interface RelatedGuideLink {
  id: string;
  title: string;
  subtitle: string;
  category: "class" | "dungeon" | "raid";
  href: string;
  reason: string;
}

export interface CodexBacklinkRef {
  kind: Exclude<CodexEntityKind, "all">;
  id: number;
}

export interface CodexGuideMatchInput {
  flavor: string;
  kind: CodexEntityKind;
  id?: number;
  name: string;
  zoneNames?: string[];
  npcNames?: string[];
  classHint?: string;
}

const CODEX_LINK_RE =
  /(?:\/codex\/|\bcodex:)(items?|spells?|quests?|npcs?|objects?|areas?)[\/:](\d+)/gi;

/** Extracts explicit Codex entity backlinks from any guide text block. */
export function extractCodexBacklinksFromText(text: string): CodexBacklinkRef[] {
  if (!text) return [];
  const out: CodexBacklinkRef[] = [];
  const seen = new Set<string>();
  CODEX_LINK_RE.lastIndex = 0;
  let m: RegExpExecArray | null;
  while ((m = CODEX_LINK_RE.exec(text)) !== null) {
    const rawKind = m[1].toLowerCase().replace(/s$/, "");
    const kind = rawKind as Exclude<CodexEntityKind, "all">;
    const id = Number(m[2]);
    if (!Number.isFinite(id) || id <= 0) continue;
    const key = `${kind}:${id}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ kind, id });
  }
  return out;
}

interface IndexedGuideBacklink {
  id: string;
  title: string;
  subtitle: string;
  category: "class" | "dungeon" | "raid";
  pathSuffix: string;
}

const GUIDE_BACKLINK_INDEX: Map<string, IndexedGuideBacklink[]> = (() => {
  const idx = new Map<string, IndexedGuideBacklink[]>();
  const addRef = (ref: CodexBacklinkRef, meta: IndexedGuideBacklink) => {
    const key = `${ref.kind}:${ref.id}`;
    const list = idx.get(key) || [];
    if (!list.some((x) => x.id === meta.id)) {
      list.push(meta);
      idx.set(key, list);
    }
  };

  for (const inst of INSTANCE_GUIDES) {
    const text = [
      inst.summary,
      ...inst.bosses.flatMap((b) => [b.name, b.tank, b.healer, b.dps]),
    ].join("\n");
    const meta: IndexedGuideBacklink = {
      id: `inst:${inst.id}`,
      title: `${inst.name} Guide`,
      subtitle: `${inst.levelRange} · ${inst.zone}`,
      category: inst.type,
      pathSuffix: `?tab=encounters&instance=${encodeURIComponent(inst.id)}`,
    };
    if (inst.codexAreaId && inst.codexAreaId > 0) {
      addRef({ kind: "area", id: inst.codexAreaId }, meta);
    }
    for (const ref of extractCodexBacklinksFromText(text)) {
      addRef(ref, meta);
    }
  }

  for (const cg of CLASS_GUIDES) {
    for (const sp of cg.specs) {
      const text = [
        sp.summary,
        sp.talentTip,
        ...sp.trainAlways,
        ...sp.skipToSaveGold,
      ].join("\n");
      const meta: IndexedGuideBacklink = {
        id: `cls:${cg.id}:${sp.key}`,
        title: `${cg.name} · ${sp.specName}`,
        subtitle: sp.role,
        category: "class",
        pathSuffix: `?class=${encodeURIComponent(cg.id)}&spec=${encodeURIComponent(sp.key)}`,
      };
      for (const ref of extractCodexBacklinksFromText(text)) {
        addRef(ref, meta);
      }
    }
  }
  return idx;
})();

function norm(s: string | undefined | null): string {
  return (s || "").trim().toLowerCase();
}

export function resolveRelatedGuides(input: CodexGuideMatchInput): RelatedGuideLink[] {
  const slug = flavorToSlug(input.flavor);
  const baseHref = `/${slug}/guides`;
  const entityName = norm(input.name);
  const zones = new Set(
    (input.zoneNames || []).map((z) => norm(z)).filter(Boolean),
  );
  const npcs = new Set(
    (input.npcNames || []).map((n) => norm(n)).filter(Boolean),
  );
  const classHint = norm(input.classHint);

  const out: RelatedGuideLink[] = [];
  const seen = new Set<string>();

  const push = (link: RelatedGuideLink) => {
    if (seen.has(link.id)) return;
    seen.add(link.id);
    out.push(link);
  };

  // 0. Exact back-links extracted from guide text (highest priority)
  if (input.id && input.id > 0 && input.kind !== "all") {
    const hits = GUIDE_BACKLINK_INDEX.get(`${input.kind}:${input.id}`);
    if (hits) {
      for (const h of hits) {
        push({
          id: h.id,
          title: h.title,
          subtitle: h.subtitle,
          category: h.category,
          href: `${baseHref}${h.pathSuffix}`,
          reason: "Linked directly from guide text",
        });
      }
    }
  }

  // 1. Instance & Raid Encounter Guides (match by boss name, instance name, or zone)
  for (const inst of INSTANCE_GUIDES) {
    const instNameLow = norm(inst.name);
    const instZoneLow = norm(inst.zone);

    // Direct boss match (NPC page or Item drop source)
    const matchedBoss = inst.bosses.find((b) => {
      const bLow = norm(b.name);
      return (
        (entityName && (bLow === entityName || bLow.includes(entityName) || entityName.includes(bLow))) ||
        npcs.has(bLow)
      );
    });
    if (matchedBoss) {
      push({
        id: `inst:${inst.id}`,
        title: `${inst.name} Guide`,
        subtitle: `${inst.levelRange} · ${matchedBoss.name}`,
        category: inst.type,
        href: `${baseHref}?tab=encounters&instance=${encodeURIComponent(inst.id)}`,
        reason: `Boss encounter: ${matchedBoss.name}`,
      });
      continue;
    }

    // Instance name or zone match
    const zoneMatch =
      (entityName && (entityName.includes(instNameLow) || instNameLow.includes(entityName))) ||
      zones.has(instNameLow) ||
      zones.has(instZoneLow);
    if (zoneMatch && input.kind !== "spell") {
      push({
        id: `inst:${inst.id}`,
        title: `${inst.name} Guide`,
        subtitle: `${inst.levelRange} · ${inst.zone}`,
        category: inst.type,
        href: `${baseHref}?tab=encounters&instance=${encodeURIComponent(inst.id)}`,
        reason: `Zone/instance match: ${inst.zone}`,
      });
    }
  }

  // 2. Class & Spec Leveling Guides (match by spell/ability mention or class restriction)
  for (const cg of CLASS_GUIDES) {
    const clsLow = norm(cg.name);
    for (const sp of cg.specs) {
      if (classHint && classHint.includes(clsLow)) {
        push({
          id: `cls:${cg.id}:${sp.key}`,
          title: `${cg.name} · ${sp.specName}`,
          subtitle: sp.role,
          category: "class",
          href: `${baseHref}?class=${encodeURIComponent(cg.id)}&spec=${encodeURIComponent(sp.key)}`,
          reason: `Class guide for ${cg.name}`,
        });
        continue;
      }

      if (input.kind === "spell" && entityName.length >= 4) {
        const inTrain = sp.trainAlways.some((s) => norm(s).includes(entityName));
        const inSkip = sp.skipToSaveGold.some((s) => norm(s).includes(entityName));
        if (inTrain || inSkip) {
          push({
            id: `cls:${cg.id}:${sp.key}`,
            title: `${cg.name} · ${sp.specName}`,
            subtitle: inTrain ? "Core ability — Train" : "Situational — Skip to save gold",
            category: "class",
            href: `${baseHref}?class=${encodeURIComponent(cg.id)}&spec=${encodeURIComponent(sp.key)}`,
            reason: inTrain ? "Listed in Train Always" : "Listed in Skip to Save Gold",
          });
        }
      }
    }
  }

  return out.slice(0, 6);
}
