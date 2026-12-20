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

export interface CodexGuideMatchInput {
  flavor: string;
  kind: CodexEntityKind;
  name: string;
  zoneNames?: string[];
  npcNames?: string[];
  classHint?: string;
}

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
