import { useEffect, useMemo, useState } from "react";
import { DownloadIcon, FolderPlusIcon, PackageIcon } from "./icons";
import {
  CLASS_TALENT_PRESETS,
  CLASS_TALENT_TREES,
  FOREVER_LEGACY_MAX_POINTS,
  FOREVER_LEGACY_PRESETS,
  FOREVER_LEGACY_TREES,
  maxTalentPointsForLevel,
  normalizeLegacyTrees,
} from "../lib/armory-talents";
import {
  WowTabbedTalentFrame,
  type PlannerDraftSeed,
} from "./armory-view";
import { resolveApiBase, sharedClient } from "../lib/client";
import { createCodexList } from "../lib/codex-lists";
import { CommunityGuidesPanel } from "./community-guides-panel";
import { buildCodexPath, flavorToSlug, getFlavorInfo } from "../lib/flavors";
import {
  BIS_BUILD_GUIDES,
  buildEquipmentSeedFromBis,
  buildTalentsFromSegments,
  GUIDE_CLASSES,
  LEVELING_BUILD_GUIDES,
} from "../lib/guide-builds";
import type { WebCommunityPackSummary } from "../lib/types";
import { FactionBadge } from "./ui";
import { WebRaidPlannerView } from "./web-raid-planner-view";
import { WowIcon, WowItemTrigger } from "./wow-tooltip";

export interface GuidesBackendConfig {
  flavor: string;
  version: number;
  headline: string;
  tagline: string;
  inGameCallout: string;
  milestonesTitle: string;
  routeMilestones: Array<{ range: string; zones: string; note: string }>;
}

export interface EncounterBoss {
  name: string;
  tank: string;
  healer: string;
  dps: string;
}

export interface InstanceGuide {
  id: string;
  name: string;
  type: "dungeon" | "raid";
  levelRange: string;
  zone: string;
  players: string;
  summary: string;
  codexAreaId?: number;
  bosses: EncounterBoss[];
}

export const INSTANCE_GUIDES: InstanceGuide[] = [
  {
    id: "deadmines",
    name: "The Deadmines",
    type: "dungeon",
    levelRange: "17–26",
    zone: "Westfall",
    players: "5-player",
    summary:
      "Iconic early Alliance dungeon (accessible to Horde via Stranglethorn run). Strong early weapon and leather upgrades.",
    bosses: [
      {
        name: "Rhahk'Zor",
        tank: "Hold against the wall to limit knockback.",
        healer: "Steady tank healing through heavy swings.",
        dps: "Burn guards first, then single-target.",
      },
      {
        name: "Mr. Smite",
        tank: "Expect two brief stuns when he swaps weapons.",
        healer: "Pre-shield or HoT before the 66% / 33% stuns.",
        dps: "Watch threat right after Smite returns from chest.",
      },
      {
        name: "Edwin VanCleef",
        tank: "Pick up stealthed guards at 50% HP immediately.",
        healer: "Save a cooldown for the 4-mob phase.",
        dps: "CC or cleave the guards, then finish VanCleef.",
      },
    ],
  },
  {
    id: "sm",
    name: "Scarlet Monastery",
    type: "dungeon",
    levelRange: "28–44",
    zone: "Tirisfal Glades",
    players: "5-player",
    summary:
      "Four compact wings (GY, Library, Armory, Cathedral) — best dungeon XP/hr and classic weapon quest rewards in the 30s.",
    bosses: [
      {
        name: "Arcanist Doan",
        tank: "Interrupt Arcane Explosion if able; pull back from center.",
        healer: "Step outside Detonation bubble.",
        dps: "Run behind pillars or out of room during AoE bubble.",
      },
      {
        name: "Herod",
        tank: "Face away from group; move out of Whirlwind.",
        healer: "Top off melee after Whirlwind ticks.",
        dps: "Wait out Whirlwind; kill weak adds cleanly.",
      },
      {
        name: "High Inquisitor Whitemane",
        tank: "Control Mograine, then swap onto Whitemane after Sleep.",
        healer: "Dispel/top group after Mass Resurrection.",
        dps: "Interrupt Whitemane's Heal and burn her fast.",
      },
    ],
  },
  {
    id: "zf",
    name: "Zul'Farrak",
    type: "dungeon",
    levelRange: "42–50",
    zone: "Tanaris",
    players: "5-player",
    summary:
      "Fast outdoor dungeon packed with high-XP quests and the iconic pyramid event. Great 44–49 dungeon bracket.",
    bosses: [
      {
        name: "Antu'sul",
        tank: "Keep away from hatchling eggs.",
        healer: "Watch spike damage during enrage.",
        dps: "Kill healing ward totems immediately.",
      },
      {
        name: "Witch Doctor Zum'rah",
        tank: "Grab freshly raised zombies cleanly.",
        healer: "Keep HoTs rolling during add waves.",
        dps: "Interrupt Healing Wave; kill wards & zombies.",
      },
      {
        name: "Chief Ukorz Sandscalp",
        tank: "Hold both bosses slightly separated.",
        healer: "Prepare for Cleave + Execute spike.",
        dps: "Focus Ruuzlu first, then finish Ukorz.",
      },
    ],
  },
  {
    id: "brd",
    name: "Blackrock Depths",
    type: "dungeon",
    levelRange: "52–60",
    zone: "Blackrock Mountain",
    players: "5-player",
    summary:
      "Massive pre-raid hub with key attunements, fire resist pieces, and BiS trinkets.",
    bosses: [
      {
        name: "General Angerforge",
        tank: "Position by ramp to catch reinforcements.",
        healer: "Burst heal at 40% HP add call.",
        dps: "AoE/cleave guards quickly before finishing boss.",
      },
      {
        name: "Emperor Dagran Thaurissan",
        tank: "Watch Avatar of Flame immunity window.",
        healer: "Keep tank topped; dispellable magic if needed.",
        dps: "Keep Princess alive for loot/quest credit; stop DPS during immunity.",
      },
    ],
  },
  {
    id: "strat",
    name: "Stratholme",
    type: "dungeon",
    levelRange: "58–60",
    zone: "Eastern Plaguelands",
    players: "5-player",
    summary:
      "Two wings (Live & Undead) dropping pre-raid BiS, Righteous Orbs, and the Baron mount.",
    bosses: [
      {
        name: "Balnazzar",
        tank: "Expect Sleep/Mind Control swaps; hold aggro fast.",
        healer: "Position safely to avoid silence interrupts.",
        dps: "CC mind-controlled allies rather than killing them.",
      },
      {
        name: "Baron Rivendare",
        tank: "Keep near center so skeletons funnel cleanly.",
        healer: "Watch Unholy Aura ticking damage.",
        dps: "Immediately clear skeleton waves to stop boss heal.",
      },
    ],
  },
  {
    id: "onyxia",
    name: "Onyxia's Lair",
    type: "raid",
    levelRange: "60",
    zone: "Dustwallow Marsh",
    players: "40-player",
    summary:
      "Single-boss dragon lair rewarding Tier 2 helms and strong weapons. Clean positioning trivializes the fight.",
    bosses: [
      {
        name: "Onyxia",
        tank: "Phase 1: face to North wall, never stand behind tail. Phase 3: manage Fear with Fear Ward / Stance Dance.",
        healer: "Keep MT topped through Flame Breath; spot heal whelp tanks.",
        dps: "Phase 1: strict threat throttle. Phase 2: dodge Deep Breath & burst whelps. Phase 3: resume throttle after landing.",
      },
    ],
  },
  {
    id: "zg",
    name: "Zul'Gurub",
    type: "raid",
    levelRange: "60",
    zone: "Stranglethorn Vale",
    players: "20-player",
    summary:
      "Fast 20-man catch-up raid with strong weapons, head/leg enchants, and flexible 3-day lockout.",
    bosses: [
      {
        name: "High Priestess Jeklik",
        tank: "Chain-interrupt Great Heal during bat phase.",
        healer: "Keep raid out of Fire Bombs.",
        dps: "Clear bats quickly; assign dedicated kick rotation.",
      },
      {
        name: "Hakkar the Soulflayer",
        tank: "Hold steady; swap cleanly on Mind Control.",
        healer: "Heavy raid healing during Blood Siphon.",
        dps: "Stand in Corrupted Blood poison just before Siphon to deny Hakkar's heal.",
      },
    ],
  },
  {
    id: "bwl",
    name: "Blackwing Lair",
    type: "raid",
    levelRange: "60",
    zone: "Blackrock Mountain",
    players: "40-player",
    summary:
      "Tier 2 flagship raid demanding tight threat management, Onyxia Scale Cloaks, and coordinated tank swaps.",
    bosses: [
      {
        name: "Razorgore the Untamed",
        tank: "Kite/hold dragonkin and mages smoothly around platform.",
        healer: "Avoid healing aggro near spawn doors.",
        dps: "Keep orb controller safe and peel fast.",
      },
      {
        name: "Vaelastrasz the Corrupt",
        tank: "High-TPS rotation; swap smoothly before Burning Adrenaline kills MT.",
        healer: "Pre-heal tanks & raid-wide Fire Nova ticks.",
        dps: "Wait 2–3s for tank threat, then go all-out; run out on Burning Adrenaline.",
      },
      {
        name: "Nefarian",
        tank: "Equip Onyxia Scale Cloak; kite/position during Warrior/Hunter class calls.",
        healer: "Keep MT up through Shadow Flame; adapt to Priest class call.",
        dps: "AoE bone constructs smoothly in Phase 3.",
      },
    ],
  },
  {
    id: "naxx",
    name: "Naxxramas",
    type: "raid",
    levelRange: "60",
    zone: "Eastern Plaguelands",
    players: "40-player",
    summary:
      "Pinnacle Classic 40-man raid across four wings culminating in Sapphiron and Kel'Thuzad.",
    bosses: [
      {
        name: "Patchwerk",
        tank: "Main tank + 2–3 Hateful Strike soakers kept topped above 75% HP.",
        healer: "Pre-cast big heals nonstop on Hateful tanks.",
        dps: "Pure DPS race — bring full consumables.",
      },
      {
        name: "Sapphiron",
        tank: "Keep Frost Resist cap; position cleanly around Ice Blocks.",
        healer: "Heavy constant raid-wide healing through Frost Aura.",
        dps: "Hide behind Ice Blocks for Frost Breath; decurse immediately.",
      },
      {
        name: "Kel'Thuzad",
        tank: "Separate adds in Phase 1; kick Frostbolt in Phase 2.",
        healer: "Spread out to avoid Frost Blast chains.",
        dps: "Hard interrupt rotation on Frostbolt; avoid Void Zones.",
      },
    ],
  },
];

export type GuidesTabId =
  | "bis"
  | "leveling"
  | "encounters"
  | "raid-planner"
  | "community";

export interface WebGuidesViewProps {
  activeFlavor: string;
  initialPacks: WebCommunityPackSummary[];
  initialTab?: GuidesTabId;
  initialClass?: string;
  initialSpec?: string;
  initialPhase?: "preraid" | "p1";
  initialInstance?: string;
  initialInstanceFilter?: "all" | "dungeon" | "raid";
  onStateChange?: (next: {
    tab?: Exclude<GuidesTabId, "bis">;
    class?: string;
    spec?: string;
    phase?: "preraid" | "p1";
    instance?: string;
    filter?: "dungeon" | "raid";
  }) => void;
  onOpenCodex?: (q?: string, kind?: string) => void;
  onOpenCodexItem?: (itemId: number) => void;
  onOpenCodexList?: (listId: string) => void;
  onOpenPlanner?: (
    classId: string,
    opts?: {
      presetKey?: string;
      tab?: "equipment" | "talents" | "legacy";
      seed?: PlannerDraftSeed | null;
    },
  ) => void;
  onOpenPacks?: () => void;
  onOpenMarket?: () => void;
  onOpenLogs?: () => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

export function WebGuidesView({
  activeFlavor,
  initialPacks,
  initialTab,
  initialClass,
  initialSpec,
  initialPhase,
  initialInstance,
  initialInstanceFilter,
  onStateChange,
  onOpenCodex,
  onOpenCodexItem,
  onOpenCodexList,
  onOpenPlanner,
  onOpenPacks,
  onOpenLogs,
  showToast,
}: WebGuidesViewProps) {
  const flInfo = getFlavorInfo(activeFlavor);
  const flSlug = flavorToSlug(activeFlavor);
  const isForever = activeFlavor === "forever";

  const [guidesCfg, setGuidesCfg] = useState<GuidesBackendConfig | null>(null);
  const [guideTab, setGuideTab] = useState<GuidesTabId>(initialTab || "bis");
  const [bisPhase, setBisPhase] = useState<"preraid" | "p1">(
    initialPhase || "p1",
  );
  const [instanceFilter, setInstanceFilter] = useState<
    "all" | "dungeon" | "raid"
  >(initialInstanceFilter || "all");
  const [selectedInstanceId, setSelectedInstanceId] = useState(
    initialInstance || "onyxia",
  );
  const [selectedClassId, setSelectedClassId] = useState(
    initialClass || "warrior",
  );
  const [selectedSpecKey, setSelectedSpecKey] = useState(initialSpec || "");
  const [searchQuery, setSearchQuery] = useState("");

  useEffect(() => {
    if (initialTab) setGuideTab(initialTab);
  }, [initialTab]);
  useEffect(() => {
    if (initialClass) setSelectedClassId(initialClass);
  }, [initialClass]);
  useEffect(() => {
    if (initialSpec !== undefined) setSelectedSpecKey(initialSpec);
  }, [initialSpec]);
  useEffect(() => {
    if (initialPhase) setBisPhase(initialPhase);
  }, [initialPhase]);

  useEffect(() => {
    let cancelled = false;
    void fetch(
      `${resolveApiBase()}/api/v1/config/guides?flavor=${encodeURIComponent(activeFlavor)}`,
    )
      .then((r) => (r.ok ? r.json() : null))
      .then((d: GuidesBackendConfig | null) => {
        if (!cancelled) setGuidesCfg(d);
      })
      .catch(() => {
        if (!cancelled) setGuidesCfg(null);
      });
    return () => {
      cancelled = true;
    };
  }, [activeFlavor]);

  const pushState = (
    patch: Partial<{
      tab: GuidesTabId;
      class: string;
      spec: string;
      phase: "preraid" | "p1";
      instance: string;
      filter: "all" | "dungeon" | "raid";
    }>,
  ) => {
    const nextTab = patch.tab ?? guideTab;
    const nextClass = patch.class ?? selectedClassId;
    const nextSpec = patch.spec ?? selectedSpecKey;
    const nextPhase = patch.phase ?? bisPhase;
    const nextInst = patch.instance ?? selectedInstanceId;
    const nextFilter = patch.filter ?? instanceFilter;
    onStateChange?.({
      tab: nextTab !== "bis" ? nextTab : undefined,
      class: nextClass !== "warrior" ? nextClass : undefined,
      spec: nextSpec || undefined,
      phase: nextTab === "bis" && nextPhase !== "p1" ? nextPhase : undefined,
      instance: nextTab === "encounters" && nextInst !== "onyxia" ? nextInst : undefined,
      filter:
        nextTab === "encounters" && nextFilter !== "all"
          ? nextFilter
          : undefined,
    });
  };

  const activeClassMeta = useMemo(
    () =>
      GUIDE_CLASSES.find((c) => c.id === selectedClassId) ?? GUIDE_CLASSES[0],
    [selectedClassId],
  );

  // BiS guides for selected class
  const classBisGuides = useMemo(
    () => BIS_BUILD_GUIDES.filter((b) => b.classId === activeClassMeta.id),
    [activeClassMeta.id],
  );
  const activeBisGuide = useMemo(
    () =>
      classBisGuides.find((b) => b.id === selectedSpecKey) ??
      classBisGuides[0] ??
      BIS_BUILD_GUIDES[0],
    [classBisGuides, selectedSpecKey],
  );

  // Leveling guides for selected class
  const classLevelingGuides = useMemo(
    () => LEVELING_BUILD_GUIDES.filter((l) => l.classId === activeClassMeta.id),
    [activeClassMeta.id],
  );
  const activeLevelingGuide = useMemo(
    () =>
      classLevelingGuides.find((l) => l.id === selectedSpecKey) ??
      classLevelingGuides[0] ??
      LEVELING_BUILD_GUIDES[0],
    [classLevelingGuides, selectedSpecKey],
  );

  // Build validated talent trees + click order for the active BiS & Leveling specs
  const activeBisTalents = useMemo(
    () =>
      buildTalentsFromSegments(
        activeBisGuide.className,
        activeBisGuide.talentSegments,
        activeBisGuide.legacyPresetIndex,
      ),
    [activeBisGuide],
  );

  const activeLevelingTalents = useMemo(
    () =>
      buildTalentsFromSegments(
        activeLevelingGuide.className,
        activeLevelingGuide.talentSegments,
        activeLevelingGuide.legacyPresetIndex,
      ),
    [activeLevelingGuide],
  );

  const bisLegacyNorm = useMemo(
    () =>
      normalizeLegacyTrees(
        activeBisTalents.legacyTrees,
        activeBisTalents.legacyOrder,
      ),
    [activeBisTalents],
  );

  const levelingLegacyNorm = useMemo(
    () =>
      normalizeLegacyTrees(
        activeLevelingTalents.legacyTrees,
        activeLevelingTalents.legacyOrder,
      ),
    [activeLevelingTalents],
  );

  const bisGearRows =
    bisPhase === "preraid"
      ? activeBisGuide.preRaidBis
      : activeBisGuide.phase1Bis;

  // Instances
  const flavorInstances = useMemo(
    () =>
      activeFlavor === "forever"
        ? INSTANCE_GUIDES.filter(
            (inst) =>
              inst.id !== "zg" && inst.id !== "bwl" && inst.id !== "naxx",
          )
        : INSTANCE_GUIDES,
    [activeFlavor],
  );
  const filteredInstances = useMemo(
    () =>
      flavorInstances.filter(
        (inst) => instanceFilter === "all" || inst.type === instanceFilter,
      ),
    [flavorInstances, instanceFilter],
  );
  const activeInstance = useMemo(
    () =>
      filteredInstances.find((i) => i.id === selectedInstanceId) ??
      filteredInstances[0] ??
      flavorInstances[0],
    [filteredInstances, selectedInstanceId, flavorInstances],
  );

  // Installable Addon Leveling Guide Packs
  const officialCompanionPacks = useMemo(() => {
    if (activeFlavor === "forever") {
      return [
        {
          slug: "forever-1-60-official-alliance",
          name: "LiteForge Official 1–60 WoW Forever (Alliance)",
          faction: "Alliance",
          tagline:
            "Adaptive 1–60 Alliance route built for LiteForge Companion Guide: Riverglades at 40, Blasted Lands AH turn-ins at 45, Mount Hyjal at 57.",
          stepsLabel: "1–60 Adaptive Checkpoints",
          version: "Bundled",
        },
        {
          slug: "forever-1-60-official-horde",
          name: "LiteForge Official 1–60 WoW Forever (Horde)",
          faction: "Horde",
          tagline:
            "Adaptive 1–60 Horde route built for LiteForge Companion Guide: Barrens → STV → Riverglades at 40 → Blasted Lands → Mount Hyjal at 57.",
          stepsLabel: "1–60 Adaptive Checkpoints",
          version: "Bundled",
        },
      ];
    }
    return [
      {
        slug: `${activeFlavor}-1-60-official`,
        name: `LiteForge Official 1–60 ${flInfo.shortLabel} Route`,
        faction: "Both",
        tagline: `Adaptive quest-ID tracked 1–60 route for ${flInfo.shortLabel} inside LiteForge Companion Guide.`,
        stepsLabel: "1–60 Adaptive Checkpoints",
        version: "Bundled",
      },
    ];
  }, [activeFlavor, flInfo.shortLabel]);

  const communityLevelingPacks = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return initialPacks
      .filter((p) => p.kind === "leveling")
      .filter((p) => {
        if (!q) return true;
        return (
          p.name.toLowerCase().includes(q) ||
          (p.tagline || "").toLowerCase().includes(q) ||
          (p.description || "").toLowerCase().includes(q)
        );
      })
      .slice(0, 12);
  }, [initialPacks, searchQuery]);

  async function handleDownloadPackJson(p: WebCommunityPackSummary) {
    try {
      const detail = await sharedClient.getCommunityPackDetail(p.id);
      const blob = new Blob([JSON.stringify(detail.payload, null, 2)], {
        type: "application/json",
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${p.slug || p.id}.json`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 4000);
      showToast?.(`Downloaded ${p.name} pack JSON.`);
    } catch (err) {
      showToast?.(String(err), true);
    }
  }

  function handleSaveBisToCodexList() {
    const tradableIds = bisGearRows
      .filter((r) => r.tradable)
      .map((r) => r.itemId);
    const ids =
      tradableIds.length > 0
        ? tradableIds
        : bisGearRows.map((r) => r.itemId);
    const label = `${activeBisGuide.className} ${activeBisGuide.specName} (${bisPhase === "preraid" ? "Pre-Raid" : "P1"} BiS)`;
    const { list } = createCodexList(activeFlavor, label, ids);
    showToast?.(
      `Saved ${ids.length} items to "${list.name}" — opening live AH prices in Codex.`,
    );
    onOpenCodexList?.(list.id);
  }

  const maxPts = maxTalentPointsForLevel(60, activeFlavor);

  const bisPlannerHref = `/${flSlug}/armory/planner?class=${activeBisGuide.classId}&preset=${encodeURIComponent(activeBisGuide.presetKey)}`;
  const bisTalentsHref = `/${flSlug}/armory/planner?class=${activeBisGuide.classId}&tab=talents&preset=${encodeURIComponent(activeBisGuide.presetKey)}`;
  const levelingTalentsHref = `/${flSlug}/armory/planner?class=${activeLevelingGuide.classId}&tab=talents&preset=${encodeURIComponent(activeLevelingGuide.presetKey)}`;

  return (
    <div className="lf-guides-shell">
      <section className="lf-guides-hero">
        <div>
          <span className="lf-guides-kicker">
            {flInfo.label} · GUIDES &amp; BUILDS
          </span>
          <h1>{guidesCfg?.headline || "BiS Builds & 1–60 Leveling Guides"}</h1>
          <p className="meta">
            {guidesCfg?.tagline ||
              "Best-in-Slot gear lists with live Codex tooltips, interactive 1–60 talent trees & point-by-point order, and installable Companion guide packs."}
          </p>
        </div>
        <div className="lf-guides-hero-actions">
          <a
            href={guideTab === "leveling" ? levelingTalentsHref : bisPlannerHref}
            className="lf-mini-btn active"
            style={{ textDecoration: "none" }}
            onClick={(e) => {
              if (
                !onOpenPlanner ||
                e.metaKey ||
                e.ctrlKey ||
                e.shiftKey ||
                e.altKey ||
                e.button !== 0
              ) {
                return;
              }
              e.preventDefault();
              if (guideTab === "leveling") {
                onOpenPlanner(activeLevelingGuide.classId, {
                  presetKey: activeLevelingGuide.presetKey,
                  tab: "talents",
                  seed: {
                    flavor: activeFlavor,
                    title: `${activeLevelingGuide.className} — ${activeLevelingGuide.specName}`,
                    notes: activeLevelingGuide.summary,
                    className: activeLevelingGuide.className,
                    level: 60,
                    equipment: [],
                    talents: activeLevelingTalents,
                  },
                });
              } else {
                onOpenPlanner(activeBisGuide.classId, {
                  presetKey: activeBisGuide.presetKey,
                  tab: "equipment",
                  seed: {
                    flavor: activeFlavor,
                    title: `${activeBisGuide.className} — ${activeBisGuide.specName} (${bisPhase === "preraid" ? "Pre-Raid" : "P1"} BiS)`,
                    notes: activeBisGuide.summary,
                    className: activeBisGuide.className,
                    level: 60,
                    equipment: buildEquipmentSeedFromBis(bisGearRows),
                    talents: activeBisTalents,
                  },
                });
              }
            }}
          >
            ⚒ Open {activeClassMeta.name} Build in Planner →
          </a>
          {onOpenPacks && (
            <button type="button" className="lf-mini-btn" onClick={onOpenPacks}>
              All Addon &amp; Guide Packs
            </button>
          )}
        </div>
      </section>

      {/* Primary Section Tabs */}
      <div className="lf-guides-spec-tabs">
        <button
          type="button"
          className={`lf-mini-btn ${guideTab === "bis" ? "active" : ""}`}
          onClick={() => {
            setGuideTab("bis");
            pushState({ tab: "bis", spec: "" });
          }}
        >
          Best in Slot (BiS) Builds
        </button>
        <button
          type="button"
          className={`lf-mini-btn ${guideTab === "leveling" ? "active" : ""}`}
          onClick={() => {
            setGuideTab("leveling");
            pushState({ tab: "leveling", spec: "" });
          }}
        >
          1–60 Leveling Builds &amp; Packs
        </button>
        <button
          type="button"
          className={`lf-mini-btn ${guideTab === "community" ? "active" : ""}`}
          onClick={() => {
            setGuideTab("community");
            pushState({ tab: "community" });
          }}
        >
          Community Guides
        </button>
        <button
          type="button"
          className={`lf-mini-btn ${guideTab === "encounters" ? "active" : ""}`}
          onClick={() => {
            setGuideTab("encounters");
            pushState({ tab: "encounters" });
          }}
        >
          Dungeons &amp; Raids ({flavorInstances.length})
        </button>
        <a
          href={`/${flSlug}/raid-planner`}
          className="lf-mini-btn"
          style={{
            textDecoration: "none",
            display: "inline-flex",
            alignItems: "center",
          }}
        >
          Raid Planner →
        </a>
      </div>

      {/* Shared Class Selector Bar for BiS & Leveling tabs */}
      {(guideTab === "bis" || guideTab === "leveling") && (
        <div className="lf-guides-class-bar">
          {GUIDE_CLASSES.map((cls) => {
            const active = cls.id === activeClassMeta.id;
            return (
              <button
                key={cls.id}
                type="button"
                className={`lf-guides-class-pill ${active ? "active" : ""}`}
                style={
                  active
                    ? {
                        borderColor: cls.color,
                        color: cls.color,
                        background: `${cls.color}1a`,
                      }
                    : undefined
                }
                onClick={() => {
                  setSelectedClassId(cls.id);
                  setSelectedSpecKey("");
                  pushState({ class: cls.id, spec: "" });
                }}
              >
                <WowIcon icon={cls.icon} size={18} alt={cls.name} />
                <span>{cls.name}</span>
              </button>
            );
          })}
        </div>
      )}

      {guideTab === "community" ? (
        <CommunityGuidesPanel flavor={activeFlavor} />
      ) : guideTab === "raid-planner" ? (
        <WebRaidPlannerView flavor={activeFlavor} />
      ) : guideTab === "encounters" ? (
        <section className="lf-guides-section">
          <div className="lf-guides-row-head">
            <div className="lf-guides-spec-tabs">
              {(["all", "dungeon", "raid"] as const).map((t) => (
                <button
                  key={t}
                  type="button"
                  className={`lf-guides-class-pill ${instanceFilter === t ? "active" : ""}`}
                  onClick={() => {
                    setInstanceFilter(t);
                    pushState({ filter: t });
                  }}
                >
                  {t === "all"
                    ? "All Instances"
                    : t === "dungeon"
                      ? "Dungeons"
                      : "Raids"}
                </button>
              ))}
            </div>
            {onOpenLogs && (
              <button
                type="button"
                className="lf-text-link"
                onClick={onOpenLogs}
              >
                Browse Top Raid Logs →
              </button>
            )}
          </div>

          <div className="lf-guides-class-bar">
            {filteredInstances.map((inst) => (
              <button
                key={inst.id}
                type="button"
                className={`lf-guides-class-pill ${activeInstance.id === inst.id ? "active" : ""}`}
                onClick={() => {
                  setSelectedInstanceId(inst.id);
                  pushState({ instance: inst.id });
                }}
              >
                <span
                  className="lf-guides-lvl-badge"
                  style={{ padding: "1px 6px" }}
                >
                  {inst.levelRange}
                </span>
                {inst.name}
              </button>
            ))}
          </div>

          <div className="lf-section-card">
            <div className="lf-guides-spec-head">
              <div>
                <h2 style={{ margin: 0 }}>{activeInstance.name}</h2>
                <span className="meta">
                  {activeInstance.players} · {activeInstance.zone} · Lv{" "}
                  {activeInstance.levelRange}
                </span>
              </div>
              <div className="lf-guides-hero-actions">
                {onOpenCodex && (
                  <button
                    type="button"
                    className="lf-mini-btn"
                    onClick={() =>
                      onOpenCodex(
                        activeInstance.bosses[0]?.name || activeInstance.name,
                        "npc",
                      )
                    }
                  >
                    Lookup Bosses in Codex →
                  </button>
                )}
                {onOpenLogs && (
                  <button
                    type="button"
                    className="lf-mini-btn active"
                    onClick={onOpenLogs}
                  >
                    View Logs →
                  </button>
                )}
              </div>
            </div>
            <p className="lf-guides-summary">{activeInstance.summary}</p>
            <div className="lf-guides-boss-list">
              {activeInstance.bosses.map((boss) => (
                <div key={boss.name} className="lf-guides-boss-card">
                  <div className="lf-guides-row-head">
                    <strong>{boss.name}</strong>
                    {onOpenCodex && (
                      <button
                        type="button"
                        className="lf-text-link"
                        onClick={() => onOpenCodex(boss.name, "npc")}
                      >
                        Loot &amp; Codex →
                      </button>
                    )}
                  </div>
                  <div className="lf-guides-role-grid">
                    <div>
                      <span className="lf-guides-role-tag tank">Tank</span>
                      <span>{boss.tank}</span>
                    </div>
                    <div>
                      <span className="lf-guides-role-tag healer">Healer</span>
                      <span>{boss.healer}</span>
                    </div>
                    <div>
                      <span className="lf-guides-role-tag dps">DPS</span>
                      <span>{boss.dps}</span>
                    </div>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </section>
      ) : guideTab === "bis" ? (
        /* ====================================================================
           PILLAR 1: BEST-IN-SLOT (BiS) BUILDS & GEAR GUIDES
           ==================================================================== */
        <section
          className="lf-guides-section"
          style={{ display: "flex", flexDirection: "column", gap: 16 }}
        >
          {/* Spec + Phase Controls */}
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 10,
              flexWrap: "wrap",
            }}
          >
            <div className="lf-guides-spec-tabs" style={{ margin: 0 }}>
              {classBisGuides.map((sp) => (
                <button
                  key={sp.id}
                  type="button"
                  className={`lf-mini-btn ${sp.id === activeBisGuide.id ? "active" : ""}`}
                  onClick={() => {
                    setSelectedSpecKey(sp.id);
                    pushState({ spec: sp.id });
                  }}
                >
                  {sp.specName}
                </button>
              ))}
            </div>

            <div
              className="lf-kind-pills"
              role="group"
              aria-label="BiS Gear Phase"
            >
              <button
                type="button"
                className={bisPhase === "preraid" ? "active" : ""}
                onClick={() => {
                  setBisPhase("preraid");
                  pushState({ phase: "preraid" });
                }}
              >
                Pre-Raid BiS
              </button>
              <button
                type="button"
                className={bisPhase === "p1" ? "active" : ""}
                onClick={() => {
                  setBisPhase("p1");
                  pushState({ phase: "p1" });
                }}
              >
                Phase 1 Raid BiS
              </button>
            </div>
          </div>

          {/* BiS Overview Header & Quick Actions */}
          <div className="lf-section-card" style={{ margin: 0 }}>
            <div className="lf-guides-spec-head">
              <div>
                <h2 style={{ color: activeClassMeta.color, margin: 0 }}>
                  {activeBisGuide.className} — {activeBisGuide.specName} (
                  {bisPhase === "preraid" ? "Pre-Raid" : "Phase 1"} BiS)
                </h2>
                <span className="meta">
                  {activeBisGuide.role} · Talents:{" "}
                  <strong>{activeBisTalents.summary}</strong>
                </span>
              </div>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={handleSaveBisToCodexList}
                >
                  <FolderPlusIcon />
                  <span>Track BoE &amp; Craftables in My Lists</span>
                </button>
                <a
                  href={bisPlannerHref}
                  className="lf-mini-btn active"
                  style={{ textDecoration: "none" }}
                  onClick={(e) => {
                    if (
                      !onOpenPlanner ||
                      e.metaKey ||
                      e.ctrlKey ||
                      e.shiftKey ||
                      e.altKey ||
                      e.button !== 0
                    ) {
                      return;
                    }
                    e.preventDefault();
                    onOpenPlanner(activeBisGuide.classId, {
                      presetKey: activeBisGuide.presetKey,
                      tab: "equipment",
                      seed: {
                        flavor: activeFlavor,
                        title: `${activeBisGuide.className} — ${activeBisGuide.specName} (${bisPhase === "preraid" ? "Pre-Raid" : "P1"} BiS)`,
                        notes: activeBisGuide.summary,
                        className: activeBisGuide.className,
                        level: 60,
                        equipment: buildEquipmentSeedFromBis(bisGearRows),
                        talents: activeBisTalents,
                      },
                    });
                  }}
                >
                  ⚒ Load Full Set in Armory Planner →
                </a>
              </div>
            </div>
            <p className="lf-guides-summary">{activeBisGuide.summary}</p>
            <div className="lf-guides-stat-line">
              <span className="meta">Stat Priority:</span>{" "}
              <strong>{activeBisGuide.statPriority}</strong>
            </div>
          </div>

          {/* 16-Slot Codex-Linked Best-in-Slot Gear Table */}
          <div className="lf-section-card" style={{ margin: 0 }}>
            <div className="lf-guides-row-head" style={{ marginBottom: 10 }}>
              <h3 style={{ margin: 0 }}>
                {bisPhase === "preraid"
                  ? "Pre-Raid Best-in-Slot Gear"
                  : "Phase 1 Raid Best-in-Slot Gear"}{" "}
                ({bisGearRows.length} Slots)
              </h3>
              <span className="meta" style={{ fontSize: "0.82rem" }}>
                Hover any item for live Codex stats &amp; AH pricing
              </span>
            </div>

            <div style={{ overflowX: "auto" }}>
              <table className="lf-data-table">
                <thead>
                  <tr>
                    <th style={{ width: 96 }}>Slot</th>
                    <th>Best-in-Slot Item</th>
                    <th>Source</th>
                    <th>Recommended Enchant</th>
                    <th>Alternative</th>
                  </tr>
                </thead>
                <tbody>
                  {bisGearRows.map((row) => {
                    const itemHref = buildCodexPath(activeFlavor, {
                      kind: "item",
                      id: row.itemId,
                    });
                    const altHref = row.alt
                      ? buildCodexPath(activeFlavor, {
                          kind: "item",
                          id: row.alt.itemId,
                        })
                      : null;
                    return (
                      <tr key={`${row.slot}:${row.itemId}`}>
                        <td className="meta" style={{ fontWeight: 600 }}>
                          {row.slotLabel}
                        </td>
                        <td>
                          <WowItemTrigger
                            itemId={row.itemId}
                            flavor={activeFlavor}
                            showIcon
                            iconSize={26}
                            seed={{ name: row.name }}
                          >
                            <a
                              href={itemHref}
                              style={{
                                fontWeight: 700,
                                textDecoration: "none",
                                color: "inherit",
                              }}
                              onClick={(e) => {
                                if (
                                  !onOpenCodexItem ||
                                  e.metaKey ||
                                  e.ctrlKey ||
                                  e.shiftKey ||
                                  e.altKey ||
                                  e.button !== 0
                                ) {
                                  return;
                                }
                                e.preventDefault();
                                onOpenCodexItem(row.itemId);
                              }}
                            >
                              {row.name}
                            </a>
                          </WowItemTrigger>
                          {row.tradable && (
                            <span
                              className="lf-codex-chip"
                              style={{
                                marginLeft: 8,
                                fontSize: "0.7rem",
                                padding: "1px 6px",
                              }}
                            >
                              BoE / AH
                            </span>
                          )}
                        </td>
                        <td className="meta">{row.source}</td>
                        <td
                          style={{
                            color: row.enchant ? "#4ade80" : undefined,
                            fontSize: "0.84rem",
                          }}
                        >
                          {row.enchant || <span className="meta">—</span>}
                        </td>
                        <td>
                          {row.alt && altHref ? (
                            <WowItemTrigger
                              itemId={row.alt.itemId}
                              flavor={activeFlavor}
                              showIcon
                              iconSize={22}
                              seed={{ name: row.alt.name }}
                            >
                              <a
                                href={altHref}
                                style={{
                                  fontSize: "0.86rem",
                                  textDecoration: "none",
                                  color: "inherit",
                                }}
                                onClick={(e) => {
                                  if (
                                    !onOpenCodexItem ||
                                    e.metaKey ||
                                    e.ctrlKey ||
                                    e.shiftKey ||
                                    e.altKey ||
                                    e.button !== 0
                                  ) {
                                    return;
                                  }
                                  e.preventDefault();
                                  onOpenCodexItem(row.alt!.itemId);
                                }}
                              >
                                {row.alt.name}
                              </a>
                            </WowItemTrigger>
                          ) : (
                            <span className="meta">—</span>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </div>

          {/* Interactive Spec Talent Tree + Direct Talent Tree Link */}
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 10,
                flexWrap: "wrap",
              }}
            >
              <div>
                <h3 style={{ margin: 0 }}>
                  Raid Talent Build ({activeBisTalents.summary})
                </h3>
                <span className="meta" style={{ fontSize: "0.84rem" }}>
                  Inspect all 3 trees below or open the editable talent
                  calculator link
                </span>
              </div>
              <a
                href={bisTalentsHref}
                className="lf-mini-btn active"
                style={{ textDecoration: "none" }}
                onClick={(e) => {
                  if (
                    !onOpenPlanner ||
                    e.metaKey ||
                    e.ctrlKey ||
                    e.shiftKey ||
                    e.altKey ||
                    e.button !== 0
                  ) {
                    return;
                  }
                  e.preventDefault();
                  onOpenPlanner(activeBisGuide.classId, {
                    presetKey: activeBisGuide.presetKey,
                    tab: "talents",
                    seed: {
                      flavor: activeFlavor,
                      title: `${activeBisGuide.className} — ${activeBisGuide.specName} (BiS)`,
                      notes: activeBisGuide.summary,
                      className: activeBisGuide.className,
                      level: 60,
                      equipment: buildEquipmentSeedFromBis(bisGearRows),
                      talents: activeBisTalents,
                    },
                  });
                }}
              >
                Open Talent Tree Link in Planner →
              </a>
            </div>

            <WowTabbedTalentFrame
              system="class"
              frameTitle={`${activeBisGuide.className} — ${activeBisGuide.specName}`}
              frameSubtitle={`Client-verified ${flInfo.shortLabel} 51-point raid build · Click any talent node to inspect ranks`}
              accentColor={activeClassMeta.color}
              treeDefs={
                CLASS_TALENT_TREES[activeBisGuide.className] ||
                CLASS_TALENT_TREES.Warrior
              }
              allocations={activeBisTalents.trees}
              order={activeBisTalents.pointOrder || []}
              maxPoints={maxPts}
              firstPointLevel={10}
              presets={CLASS_TALENT_PRESETS[activeBisGuide.className] || []}
            />
          </div>

          {/* Forever Legacy Perks for Raiding */}
          {isForever && (
            <WowTabbedTalentFrame
              system="legacy"
              frameTitle="Recommended WoW Forever Legacy Perks (Raid)"
              frameSubtitle="16-point Legacy Perk allocation for raiding & group buffs"
              accentColor="#d4a853"
              treeDefs={FOREVER_LEGACY_TREES}
              allocations={bisLegacyNorm.legacyTrees}
              order={bisLegacyNorm.legacyOrder}
              maxPoints={FOREVER_LEGACY_MAX_POINTS}
              firstPointLevel={1}
              presets={FOREVER_LEGACY_PRESETS}
            />
          )}

          {/* Rotation & Consumables */}
          <div className="lf-guides-detail-grid">
            <div className="lf-section-card" style={{ margin: 0 }}>
              <h4>Core Raid Rotation &amp; Priorities</h4>
              <ol
                className="lf-guides-list"
                style={{ paddingLeft: 18, margin: 0 }}
              >
                {activeBisGuide.rotation.map((step) => (
                  <li key={step} style={{ marginBottom: 6 }}>
                    {step}
                  </li>
                ))}
              </ol>
            </div>

            <div className="lf-section-card" style={{ margin: 0 }}>
              <h4>Raid Consumables &amp; Enchants</h4>
              <ul className="lf-guides-list train">
                {activeBisGuide.consumables.map((c) => (
                  <li key={c}>{c}</li>
                ))}
              </ul>
            </div>
          </div>
        </section>
      ) : (
        /* ====================================================================
           PILLAR 2: 1–60 LEVELING BUILD GUIDES (TALENT TREE + ORDER + ADDON PACKS)
           ==================================================================== */
        <section
          className="lf-guides-section"
          style={{ display: "flex", flexDirection: "column", gap: 16 }}
        >
          {classLevelingGuides.length > 1 && (
            <div className="lf-guides-spec-tabs" style={{ margin: 0 }}>
              {classLevelingGuides.map((sp) => (
                <button
                  key={sp.id}
                  type="button"
                  className={`lf-mini-btn ${sp.id === activeLevelingGuide.id ? "active" : ""}`}
                  onClick={() => {
                    setSelectedSpecKey(sp.id);
                    pushState({ spec: sp.id });
                  }}
                >
                  {sp.specName}
                </button>
              ))}
            </div>
          )}

          {/* Talent Tree Link Hero Card */}
          <div className="lf-section-card" style={{ margin: 0 }}>
            <div className="lf-guides-spec-head">
              <div>
                <h2 style={{ color: activeClassMeta.color, margin: 0 }}>
                  {activeLevelingGuide.className} —{" "}
                  {activeLevelingGuide.specName}
                </h2>
                <span className="meta">
                  {activeLevelingGuide.role} · Talent Split:{" "}
                  <strong>{activeLevelingTalents.summary}</strong>
                </span>
              </div>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <a
                  href={levelingTalentsHref}
                  className="lf-mini-btn active"
                  style={{ textDecoration: "none" }}
                  onClick={(e) => {
                    if (
                      !onOpenPlanner ||
                      e.metaKey ||
                      e.ctrlKey ||
                      e.shiftKey ||
                      e.altKey ||
                      e.button !== 0
                    ) {
                      return;
                    }
                    e.preventDefault();
                    onOpenPlanner(activeLevelingGuide.classId, {
                      presetKey: activeLevelingGuide.presetKey,
                      tab: "talents",
                      seed: {
                        flavor: activeFlavor,
                        title: `${activeLevelingGuide.className} — ${activeLevelingGuide.specName}`,
                        notes: activeLevelingGuide.summary,
                        className: activeLevelingGuide.className,
                        level: 60,
                        equipment: [],
                        talents: activeLevelingTalents,
                      },
                    });
                  }}
                >
                  Open Interactive Talent Tree Link →
                </a>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => {
                    const url =
                      typeof window !== "undefined"
                        ? `${window.location.origin}${levelingTalentsHref}`
                        : `https://lite-forge.app${levelingTalentsHref}`;
                    if (typeof navigator !== "undefined" && navigator.clipboard) {
                      void navigator.clipboard.writeText(url);
                    }
                    showToast?.("Copied shareable Talent Tree link!");
                  }}
                >
                  Copy Talent Link
                </button>
              </div>
            </div>
            <p className="lf-guides-summary">{activeLevelingGuide.summary}</p>
            <div className="lf-guides-stat-line">
              <span className="meta">Leveling Stat Priority:</span>{" "}
              <strong>{activeLevelingGuide.statPriority}</strong>
            </div>
          </div>

          {/* Interactive 3-Tree Talent Window + Point-by-Point Level 10–60 Order Underneath */}
          <WowTabbedTalentFrame
            system="class"
            frameTitle={`${activeLevelingGuide.className} 1–60 Leveling Talents`}
            frameSubtitle="Scrub the Level 10–60 preview slider below to see your exact talent tree at any level, or switch between Grouped Milestones and Point-by-Point Order"
            accentColor={activeClassMeta.color}
            treeDefs={
              CLASS_TALENT_TREES[activeLevelingGuide.className] ||
              CLASS_TALENT_TREES.Warrior
            }
            allocations={activeLevelingTalents.trees}
            order={activeLevelingTalents.pointOrder || []}
            maxPoints={maxPts}
            firstPointLevel={10}
            presets={CLASS_TALENT_PRESETS[activeLevelingGuide.className] || []}
          />

          {/* WoW Forever 1–60 Legacy Perks Order */}
          {isForever && (
            <WowTabbedTalentFrame
              system="legacy"
              frameTitle="WoW Forever Legacy Perks (1–60 Leveling Order)"
              frameSubtitle="Recommended 16-point leveling Legacy Perks order for faster XP & travel"
              accentColor="#d4a853"
              treeDefs={FOREVER_LEGACY_TREES}
              allocations={levelingLegacyNorm.legacyTrees}
              order={levelingLegacyNorm.legacyOrder}
              maxPoints={FOREVER_LEGACY_MAX_POINTS}
              firstPointLevel={1}
              presets={FOREVER_LEGACY_PRESETS}
            />
          )}

          {/* Installable Addon Leveling Guide Packs (LiteForge Companion Guide) */}
          <section className="lf-section-card" style={{ margin: 0 }}>
            <div
              className="lf-guides-row-head"
              style={{ marginBottom: 12, flexWrap: "wrap", gap: 10 }}
            >
              <div>
                <h3
                  style={{
                    margin: 0,
                    display: "flex",
                    alignItems: "center",
                    gap: 8,
                  }}
                >
                  <PackageIcon />
                  <span>
                    Installable 1–60 Guide Packs (LiteForge Companion Addon)
                  </span>
                </h3>
                <span className="meta" style={{ fontSize: "0.84rem" }}>
                  Step-by-step questing routes run directly inside the in-game
                  LiteForge Companion Guide HUD — install a pack into LiteForge
                  Desktop with 1 click.
                </span>
              </div>
              <input
                type="search"
                className="lf-input"
                style={{ maxWidth: 250 }}
                placeholder="Filter guide packs…"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
              />
            </div>

            <div className="lf-guides-packs-grid">
              {officialCompanionPacks.map((op) => (
                <div
                  key={op.slug}
                  className="lf-guides-pack-card"
                  style={{
                    display: "flex",
                    flexDirection: "column",
                    justifyContent: "space-between",
                    gap: 10,
                    borderColor: "rgba(212, 168, 83, 0.35)",
                  }}
                >
                  <div>
                    <div
                      className="lf-guides-pack-head"
                      style={{ marginBottom: 4 }}
                    >
                      <span className="lf-codex-chip forever">
                        Official Pack
                      </span>
                      <FactionBadge faction={op.faction} />
                    </div>
                    <strong style={{ display: "block", marginBottom: 4 }}>
                      {op.name}
                    </strong>
                    <p
                      className="meta"
                      style={{ margin: 0, fontSize: "0.84rem" }}
                    >
                      {op.tagline}
                    </p>
                  </div>
                  <div
                    className="lf-guides-pack-foot"
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 8,
                      flexWrap: "wrap",
                    }}
                  >
                    <span className="meta">{op.stepsLabel}</span>
                    <a
                      href={`liteforge://guide?pack=${encodeURIComponent(op.slug)}&flavor=${encodeURIComponent(activeFlavor)}`}
                      className="lf-mini-btn active"
                      style={{ textDecoration: "none" }}
                    >
                      Install in Companion Addon
                    </a>
                  </div>
                </div>
              ))}

              {communityLevelingPacks.map((pk) => (
                <div
                  key={pk.id}
                  className="lf-guides-pack-card"
                  style={{
                    display: "flex",
                    flexDirection: "column",
                    justifyContent: "space-between",
                    gap: 10,
                  }}
                >
                  <div>
                    <div
                      className="lf-guides-pack-head"
                      style={{ marginBottom: 4 }}
                    >
                      <span className="lf-codex-chip">Community Pack</span>
                      <span className="meta">{pk.downloads} installs</span>
                    </div>
                    <strong style={{ display: "block", marginBottom: 4 }}>
                      {pk.name}
                    </strong>
                    {(pk.tagline || pk.description) && (
                      <p
                        className="meta"
                        style={{ margin: 0, fontSize: "0.84rem" }}
                      >
                        {pk.tagline || pk.description}
                      </p>
                    )}
                  </div>
                  <div
                    className="lf-guides-pack-foot"
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 8,
                      flexWrap: "wrap",
                    }}
                  >
                    <span className="meta">
                      {pk.itemCount} steps · v{pk.version}
                    </span>
                    <div style={{ display: "flex", gap: 6 }}>
                      <a
                        href={`liteforge://guide?pack=${encodeURIComponent(pk.slug || pk.id)}&flavor=${encodeURIComponent(activeFlavor)}`}
                        className="lf-mini-btn active"
                        style={{ textDecoration: "none" }}
                      >
                        Install in Addon
                      </a>
                      <button
                        type="button"
                        className="lf-mini-btn"
                        title="Download Pack JSON"
                        onClick={() => void handleDownloadPackJson(pk)}
                      >
                        <DownloadIcon />
                      </button>
                    </div>
                  </div>
                </div>
              ))}
            </div>
          </section>

          {/* Concise Rotation + Train Always vs Skip to Save Gold */}
          <div className="lf-guides-detail-grid">
            <div className="lf-section-card" style={{ margin: 0 }}>
              <h4>Core Leveling Rotation</h4>
              <ol
                className="lf-guides-list"
                style={{ paddingLeft: 18, margin: 0 }}
              >
                {activeLevelingGuide.rotation.map((step) => (
                  <li key={step} style={{ marginBottom: 5 }}>
                    {step}
                  </li>
                ))}
              </ol>
            </div>

            <div className="lf-section-card" style={{ margin: 0 }}>
              <h4>Train Always (High Value)</h4>
              <ul className="lf-guides-list train">
                {activeLevelingGuide.trainAlways.map((s) => (
                  <li key={s}>{s}</li>
                ))}
              </ul>
            </div>

            <div className="lf-section-card" style={{ margin: 0 }}>
              <h4>Skip While Leveling (Save Gold)</h4>
              <ul className="lf-guides-list skip">
                {activeLevelingGuide.skipToSaveGold.map((s) => (
                  <li key={s}>{s}</li>
                ))}
              </ul>
            </div>
          </div>
        </section>
      )}
    </div>
  );
}
