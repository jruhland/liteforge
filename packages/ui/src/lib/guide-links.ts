// Metadata-driven Codex ↔ Guides linking system.
// Derives links directly from BIS_BUILD_GUIDES, LEVELING_BUILD_GUIDES, and INSTANCE_GUIDES
// so any Codex item, spell, quest, NPC, object, or zone surfaces relevant BiS & leveling guides.
import { flavorToSlug } from "./flavors";
import { BIS_BUILD_GUIDES, LEVELING_BUILD_GUIDES } from "./guide-builds";
import type { CodexEntityKind } from "./types";
import { INSTANCE_GUIDES } from "../components/web-guides-view";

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
  reason: string;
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

  // Index every BiS gear slot item directly back to its BiS Build Guide!
  for (const bis of BIS_BUILD_GUIDES) {
    const addBisSlots = (
      slots: typeof bis.preRaidBis,
      phase: "preraid" | "p1",
      phaseLabel: string,
    ) => {
      for (const row of slots) {
        addRef(
          { kind: "item", id: row.itemId },
          {
            id: `bis:${bis.classId}:${bis.id}`,
            title: `${bis.className} · ${bis.specName} BiS`,
            subtitle: `${phaseLabel} BiS (${row.slotLabel})`,
            category: "class",
            pathSuffix: `?class=${encodeURIComponent(bis.classId)}&spec=${encodeURIComponent(bis.id)}${phase === "preraid" ? "&phase=preraid" : ""}`,
            reason: `${phaseLabel} Best-in-Slot ${row.slotLabel} for ${bis.className} ${bis.specName}`,
          },
        );
        if (row.alt) {
          addRef(
            { kind: "item", id: row.alt.itemId },
            {
              id: `bis:${bis.classId}:${bis.id}`,
              title: `${bis.className} · ${bis.specName} BiS`,
              subtitle: `${phaseLabel} Alt (${row.slotLabel})`,
              category: "class",
              pathSuffix: `?class=${encodeURIComponent(bis.classId)}&spec=${encodeURIComponent(bis.id)}${phase === "preraid" ? "&phase=preraid" : ""}`,
              reason: `${phaseLabel} Alternative ${row.slotLabel} for ${bis.className} ${bis.specName}`,
            },
          );
        }
      }
    };
    addBisSlots(bis.phase1Bis, "p1", "Phase 1");
    addBisSlots(bis.preRaidBis, "preraid", "Pre-Raid");
  }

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
      reason: "Linked directly from encounter guide",
    };
    if (inst.codexAreaId && inst.codexAreaId > 0) {
      addRef({ kind: "area", id: inst.codexAreaId }, meta);
    }
    for (const ref of extractCodexBacklinksFromText(text)) {
      addRef(ref, meta);
    }
  }

  for (const lvl of LEVELING_BUILD_GUIDES) {
    const text = [
      lvl.summary,
      ...lvl.trainAlways,
      ...lvl.skipToSaveGold,
    ].join("\n");
    const meta: IndexedGuideBacklink = {
      id: `lvl:${lvl.classId}:${lvl.id}`,
      title: `${lvl.className} · ${lvl.specName}`,
      subtitle: lvl.role,
      category: "class",
      pathSuffix: `?tab=leveling&class=${encodeURIComponent(lvl.classId)}&spec=${encodeURIComponent(lvl.id)}`,
      reason: "Linked directly from leveling guide",
    };
    for (const ref of extractCodexBacklinksFromText(text)) {
      addRef(ref, meta);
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

  // 0. Exact back-links (BiS items + explicit guide text references)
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
          reason: h.reason,
        });
      }
    }
  }

  // 1. Instance & Raid Encounter Guides
  for (const inst of INSTANCE_GUIDES) {
    const instNameLow = norm(inst.name);
    const instZoneLow = norm(inst.zone);

    const matchedBoss = inst.bosses.find((b) => {
      const bLow = norm(b.name);
      return (
        (entityName &&
          (bLow === entityName ||
            bLow.includes(entityName) ||
            entityName.includes(bLow))) ||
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

    const zoneMatch =
      (entityName &&
        (entityName.includes(instNameLow) || instNameLow.includes(entityName))) ||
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

  // 2. Class BiS & Leveling Build Guides
  for (const bis of BIS_BUILD_GUIDES) {
    const clsLow = norm(bis.className);
    if (classHint && classHint.includes(clsLow)) {
      push({
        id: `bis:${bis.classId}:${bis.id}`,
        title: `${bis.className} · ${bis.specName} BiS`,
        subtitle: bis.role,
        category: "class",
        href: `${baseHref}?class=${encodeURIComponent(bis.classId)}&spec=${encodeURIComponent(bis.id)}`,
        reason: `BiS guide for ${bis.className}`,
      });
    }
  }

  for (const lvl of LEVELING_BUILD_GUIDES) {
    const clsLow = norm(lvl.className);
    if (classHint && classHint.includes(clsLow)) {
      push({
        id: `lvl:${lvl.classId}:${lvl.id}`,
        title: `${lvl.className} · ${lvl.specName}`,
        subtitle: lvl.role,
        category: "class",
        href: `${baseHref}?tab=leveling&class=${encodeURIComponent(lvl.classId)}&spec=${encodeURIComponent(lvl.id)}`,
        reason: `1–60 Leveling build for ${lvl.className}`,
      });
      continue;
    }

    if (input.kind === "spell" && entityName.length >= 4) {
      const inTrain = lvl.trainAlways.some((s) => norm(s).includes(entityName));
      const inSkip = lvl.skipToSaveGold.some((s) => norm(s).includes(entityName));
      if (inTrain || inSkip) {
        push({
          id: `lvl:${lvl.classId}:${lvl.id}`,
          title: `${lvl.className} · ${lvl.specName}`,
          subtitle: inTrain
            ? "Core ability — Train"
            : "Situational — Skip to save gold",
          category: "class",
          href: `${baseHref}?tab=leveling&class=${encodeURIComponent(lvl.classId)}&spec=${encodeURIComponent(lvl.id)}`,
          reason: inTrain ? "Listed in Train Always" : "Listed in Skip to Save Gold",
        });
      }
    }
  }

  return out.slice(0, 6);
}
