import { useEffect, useMemo, useRef, useState } from "react";
import { CharacterBossKillsCard } from "./CharacterBossKillsCard";
import { CharacterHubTabs } from "./CharacterHubTabs";
import {
  ARMORY_LEFT_SLOTS,
  ARMORY_RIGHT_SLOTS,
  ARMORY_WEAPON_SLOTS,
  buildEmptyLegacyTrees,
  buildEmptyTalentsForClass,
  canDecrementTalent,
  canIncrementTalent,
  CLASS_TALENT_PRESETS,
  CLASS_TALENT_TREES,
  classesForFlavor,
  computeAverageItemLevel,
  computePlannerStats,
  DEFAULT_STAT_WEIGHT_PROFILES,
  defaultMaxLevelForFlavor,
  deriveDefaultTalentOrder,
  diffArmoryStats,
  FOREVER_LEGACY_MAX_POINTS,
  FOREVER_LEGACY_PRESETS,
  FOREVER_LEGACY_TREES,
  formatTalentRankText,
  getArmorySlotMeta,
  loadSavedStatWeights,
  maxTalentPointsForLevel,
  normalizeLegacyTrees,
  normalizeTalentsForClass,
  parseItemTooltipStats,
  racesForFlavor,
  removeLastTalentOrderStep,
  resolveTalentOrderSteps,
  sanitizeTalentOrder,
  saveCustomStatWeights,
  scoreItemWithWeights,
  STAT_WEIGHT_LABELS,
  sumTreeRanks,
  talentNodeKey,
  type ArmorySlotMeta,
  type ClassTalentPreset,
  type StatWeightsMap,
  type TalentNodeDef,
  type TalentTreeDef,
} from "./armoryTalents";
import { formatPublicHandle, isTauriDesktop, sharedClient } from "./client";
import { flavorToSlug, GAME_FLAVORS, normalizeGameFlavor } from "./flavors";
import type {
  ArmoryBuildDetail,
  ArmoryBuildSummary,
  ArmoryCharacterDetail,
  ArmoryCharacterSummary,
  ArmoryEquippedItem,
  ArmoryProfession,
  ArmoryPvpSummary,
  ArmoryReputation,
  ArmoryStatsPayload,
  ArmoryTalentOrderStep,
  ArmoryTalentsPayload,
  ArmoryTalentTreeAllocation,
  CodexItemDetail,
  CodexSearchHit,
  CrafterDirectoryEntry,
  SharedAuthUser,
} from "./types";
import { equipLocLabel, qualityHex, wowClassColor } from "./ui";
import { primeCachedCodexItem, WowIcon, WowItemTrigger } from "./WowTooltip";

export type ArmoryViewMode = "hub" | "character" | "planner" | "build";

export interface PlannerDraftSeed {
  code?: string | null;
  flavor?: string;
  title?: string;
  notes?: string;
  className?: string;
  race?: string;
  faction?: string;
  level?: number;
  equipment?: ArmoryEquippedItem[];
  talents?: ArmoryTalentsPayload;
}

export interface ArmoryViewProps {
  flavor: string;
  mode?: ArmoryViewMode;
  initialCharacter?: ArmoryCharacterDetail | null;
  characterRealm?: string;
  characterName?: string;
  initialBuild?: ArmoryBuildDetail | null;
  buildCode?: string;
  initialPlannerSeed?: PlannerDraftSeed | null;
  initialPlannerClass?: string;
  initialSheetTab?: ArmorySheetTab;
  onPlannerClassChange?: (className: string) => void;
  onSheetTabChange?: (tab: ArmorySheetTab) => void;
  authUser?: SharedAuthUser | null;
  hasBnetProfileScope?: boolean;
  onRequestSignIn?: () => void;
  onRequestBnetProfileScope?: () => void;
  onFlavorChange?: (nextFlavor: string) => void;
  onNavigateCharacter?: (flavor: string, realmSlug: string, name: string) => void;
  onNavigateBuild?: (flavor: string, code: string) => void;
  onNavigatePlanner?: (flavor: string, seed?: PlannerDraftSeed | null) => void;
  onNavigateHub?: (flavor: string) => void;
  onNavigateCharacterLogs?: (flavor: string, realm: string, name: string) => void;
  onNavigateCodexItem?: (flavor: string, itemId: number) => void;
  onCharactersSynced?: (chars: ArmoryCharacterSummary[]) => void;
}

const QUICK_ENCHANTS_BY_SLOT: Record<number, string[]> = {
  1: ["+100 Health", "+8 Strength", "+8 Agility", "+18 Spell Power & +1% Hit"],
  3: ["+30 Attack Power", "+18 Spell Power", "+33 Healing", "+5 All Resistances"],
  5: ["+4 All Stats", "+100 Health", "+100 Mana"],
  7: ["+100 Health", "+8 Strength", "+18 Spell Power"],
  8: ["Minor Speed", "+7 Agility", "+7 Stamina"],
  9: ["+9 Stamina", "+9 Strength", "+7 Intellect", "+24 Healing"],
  10: ["+15 Agility", "+7 Strength", "+20 Fire Power", "+20 Frost Power", "+20 Shadow Power"],
  15: ["+3 Agility", "+5 All Resistances", "+70 Armor"],
  16: ["Crusader", "+30 Spell Power", "+55 Healing", "+15 Agility", "+25 Agility"],
  17: ["+7 Stamina", "+9 Spirit", "+15 Agility"],
  18: ["+7 Scope Damage", "+3% Hit Scope"],
};

function publicOrigin(): string {
  if (typeof window !== "undefined" && !isTauriDesktop() && window.location?.origin) {
    return window.location.origin;
  }
  return "https://liteforge-market.fly.dev";
}

export function buildPublicCharacterArmoryPath(
  flavor: string,
  realmSlug: string,
  name: string,
): string {
  const fSlug = flavorToSlug(flavor);
  const nameSlug =
    flavor === "forever"
      ? name.trim().toLowerCase().replace(/\s+/g, "-")
      : name.trim();
  return `/${fSlug}/armory/character/${encodeURIComponent(realmSlug)}/${encodeURIComponent(nameSlug)}`;
}

export function buildPublicArmoryBuildPath(flavor: string, code: string): string {
  const fSlug = flavorToSlug(flavor);
  return `/${fSlug}/armory/build/${encodeURIComponent(code)}`;
}

function formatRelativeTime(unixSec?: number): string {
  if (!unixSec || unixSec <= 0) return "Recently";
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSec);
  if (diff < 60) return "Just now";
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}

function primeEquipmentTooltipCache(flavor: string, equipment: ArmoryEquippedItem[]) {
  for (const eq of equipment) {
    if (eq.itemId > 0 && eq.tooltipLines && eq.tooltipLines.length > 0) {
      primeCachedCodexItem({
        flavor,
        id: eq.itemId,
        name: eq.name || `Item #${eq.itemId}`,
        quality: eq.quality ?? 1,
        itemLevel: eq.itemLevel ?? 0,
        reqLevel: eq.reqLevel ?? 0,
        itemClass: 0,
        itemSubclass: 0,
        typeLabel: eq.typeLabel || "",
        subtypeLabel: eq.subtypeLabel || "",
        equipLoc: eq.equipLoc || "",
        icon: eq.icon || "",
        sellCopper: 0,
        tooltipLines: eq.tooltipLines,
        isCustomForever: flavor === "forever" && eq.itemId >= 50000,
        crowdsourced: true,
        sampleCount: 1,
        market: null,
        startsQuest: null,
        rewardFromQuests: [],
        droppedBy: [],
        containedIn: [],
        soldBy: [],
        comments: [],
      });
    }
  }
}

// ============================================================================
// Paperdoll Slot Card Component (Used by Character View, Build View & Planner)
// ============================================================================

function PaperdollSlotCard({
  meta,
  item,
  flavor,
  side,
  editable,
  onSelectSlot,
  onOpenCodexItem,
}: {
  meta: ArmorySlotMeta;
  item?: ArmoryEquippedItem;
  flavor: string;
  side: "left" | "right" | "weapon";
  editable?: boolean;
  onSelectSlot?: (slot: number) => void;
  onOpenCodexItem?: (itemId: number) => void;
}) {
  const hasItem = Boolean(item && item.itemId > 0);
  const qHex = hasItem ? qualityHex(item!.quality) : "rgba(148, 163, 184, 0.55)";

  const innerContent = (
    <div
      className={`lf-armory-slot-card ${side} ${hasItem ? "equipped" : "empty"} ${editable ? "editable" : ""}`}
      style={
        hasItem
          ? {
              borderColor: `${qHex}55`,
            }
          : undefined
      }
      onClick={() => {
        if (editable && onSelectSlot) {
          onSelectSlot(meta.slot);
        } else if (hasItem && onOpenCodexItem) {
          onOpenCodexItem(item!.itemId);
        }
      }}
      role={editable || (hasItem && onOpenCodexItem) ? "button" : undefined}
      tabIndex={editable || (hasItem && onOpenCodexItem) ? 0 : undefined}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          if (editable && onSelectSlot) onSelectSlot(meta.slot);
          else if (hasItem && onOpenCodexItem) onOpenCodexItem(item!.itemId);
        }
      }}
    >
      <WowIcon
        icon={hasItem ? item!.icon || meta.emptyIcon : meta.emptyIcon}
        quality={hasItem ? item!.quality : 0}
        size={38}
        alt={hasItem ? item!.name : meta.label}
        className={hasItem ? "" : "lf-armory-slot-empty-icon"}
      />
      <div className="lf-armory-slot-text">
        <div className="lf-armory-slot-top">
          <span className="lf-armory-slot-label">{meta.shortLabel}</span>
          {hasItem && item!.itemLevel > 0 ? (
            <span className="lf-armory-slot-ilvl">iLvl {item!.itemLevel}</span>
          ) : null}
        </div>
        {hasItem ? (
          <>
            <div className="lf-armory-slot-name" style={{ color: qHex }}>
              {item!.name || `Item #${item!.itemId}`}
            </div>
            {item!.enchantText ? (
              <div className="lf-armory-slot-enchant">✦ {item!.enchantText}</div>
            ) : editable ? (
              <div className="lf-armory-slot-hint">Click to swap or enchant</div>
            ) : null}
          </>
        ) : (
          <div className="lf-armory-slot-placeholder">
            {editable ? `+ Select ${meta.shortLabel}` : "Empty"}
          </div>
        )}
      </div>
    </div>
  );

  if (hasItem && item) {
    return (
      <WowItemTrigger
        itemId={item.itemId}
        flavor={flavor}
        seed={{
          name: item.name,
          quality: item.quality,
          icon: item.icon,
          itemLevel: item.itemLevel,
          reqLevel: item.reqLevel,
          typeLabel: item.typeLabel,
          subtypeLabel: item.subtypeLabel,
          equipLoc: item.equipLoc,
        }}
        className="lf-armory-slot-trigger"
      >
        {innerContent}
      </WowItemTrigger>
    );
  }

  return innerContent;
}

// ============================================================================
// Center Character Stats & Professions Sheet
// ============================================================================

function ArmoryStatsSheet({
  className,
  race,
  level,
  avgItemLevel,
  stats,
  professions,
  renderUrl,
  avatarUrl,
  isCalculated,
}: {
  className: string;
  race: string;
  level: number;
  avgItemLevel: number;
  stats: ArmoryStatsPayload;
  professions?: ArmoryProfession[];
  renderUrl?: string;
  avatarUrl?: string;
  isCalculated?: boolean;
}) {
  const clsColor = wowClassColor(className);
  const powerColor =
    stats.powerType === "Rage"
      ? "#ef4444"
      : stats.powerType === "Energy"
        ? "#facc15"
        : stats.powerType === "Runic Power"
          ? "#38bdf8"
          : "#3b82f6";

  return (
    <div className="lf-armory-center-panel">
      <div
        className="lf-armory-portrait-stage"
        style={{
          background: `radial-gradient(circle at 50% 30%, ${clsColor}24 0%, rgba(11, 15, 25, 0.92) 74%)`,
          borderColor: `${clsColor}38`,
        }}
      >
        {renderUrl ? (
          <img
            src={renderUrl}
            alt={className}
            className="lf-armory-render-img"
            loading="lazy"
          />
        ) : (
          <div className="lf-armory-crest-avatar">
            {avatarUrl ? (
              <img src={avatarUrl} alt={className} className="lf-armory-avatar-lg" />
            ) : (
              <WowIcon
                icon={`classicon_${className.toLowerCase().replace(/\s+/g, "")}`}
                size={56}
                alt={className}
              />
            )}
            <div className="lf-armory-crest-meta">
              <span style={{ color: clsColor, fontWeight: 700 }}>
                Level {level} {race} {className}
              </span>
              <span>
                Average Item Level: <strong>{avgItemLevel || "—"}</strong>
              </span>
            </div>
          </div>
        )}

        <div className="lf-armory-vitals-bars">
          <div className="lf-armory-vital-bar hp">
            <span>Health</span>
            <strong>{stats.health > 0 ? stats.health.toLocaleString() : "—"}</strong>
          </div>
          <div
            className="lf-armory-vital-bar power"
            style={{ borderColor: `${powerColor}55`, background: `${powerColor}1c` }}
          >
            <span>{stats.powerType || "Mana"}</span>
            <strong>{stats.power > 0 ? stats.power.toLocaleString() : "—"}</strong>
          </div>
        </div>
      </div>

      <div className="lf-armory-stats-box">
        <div className="lf-armory-stats-header">
          <span>Character Attributes</span>
          {isCalculated ? (
            <span className="lf-armory-calc-pill">Live Gear Estimate</span>
          ) : null}
        </div>
        <div className="lf-armory-stats-grid">
          <div className="lf-armory-stat-row">
            <span>Strength</span>
            <strong>{stats.strength || 0}</strong>
          </div>
          <div className="lf-armory-stat-row">
            <span>Agility</span>
            <strong>{stats.agility || 0}</strong>
          </div>
          <div className="lf-armory-stat-row">
            <span>Stamina</span>
            <strong>{stats.stamina || 0}</strong>
          </div>
          <div className="lf-armory-stat-row">
            <span>Intellect</span>
            <strong>{stats.intellect || 0}</strong>
          </div>
          <div className="lf-armory-stat-row">
            <span>Spirit</span>
            <strong>{stats.spirit || 0}</strong>
          </div>
          <div className="lf-armory-stat-row">
            <span>Armor</span>
            <strong>{(stats.armor || 0).toLocaleString()}</strong>
          </div>
          <div className="lf-armory-stat-row">
            <span>Attack Power</span>
            <strong>{(stats.attackPower || 0).toLocaleString()}</strong>
          </div>
          <div className="lf-armory-stat-row">
            <span>Spell Power</span>
            <strong>{stats.spellPower || 0}</strong>
          </div>
          {stats.healingPower > 0 && stats.healingPower !== stats.spellPower ? (
            <div className="lf-armory-stat-row">
              <span>+Healing</span>
              <strong>{stats.healingPower}</strong>
            </div>
          ) : null}
          <div className="lf-armory-stat-row">
            <span>Melee Crit</span>
            <strong>{(stats.critPct || 0).toFixed(2)}%</strong>
          </div>
          <div className="lf-armory-stat-row">
            <span>Spell Crit</span>
            <strong>{(stats.spellCritPct || 0).toFixed(2)}%</strong>
          </div>
          {stats.hitPct > 0 ? (
            <div className="lf-armory-stat-row">
              <span>+Hit Bonus</span>
              <strong>+{stats.hitPct.toFixed(1)}%</strong>
            </div>
          ) : null}
          {stats.mp5 > 0 ? (
            <div className="lf-armory-stat-row">
              <span>Mana / 5s</span>
              <strong>{stats.mp5}</strong>
            </div>
          ) : null}
          {stats.defense > 0 ? (
            <div className="lf-armory-stat-row">
              <span>Defense</span>
              <strong>{stats.defense}</strong>
            </div>
          ) : null}
          {stats.dodgePct > 0 ? (
            <div className="lf-armory-stat-row">
              <span>Dodge</span>
              <strong>{stats.dodgePct.toFixed(2)}%</strong>
            </div>
          ) : null}
        </div>
      </div>

      {professions && professions.length > 0 ? (
        <div className="lf-armory-profs-box">
          <div className="lf-armory-stats-header">
            <span>Professions</span>
          </div>
          <div className="lf-armory-profs-list">
            {professions.map((p) => {
              const pct =
                p.maxRank > 0
                  ? Math.min(100, Math.round((p.rank / p.maxRank) * 100))
                  : 100;
              return (
                <div key={p.name} className="lf-armory-prof-item">
                  <div className="lf-armory-prof-top">
                    <span>{p.name}</span>
                    <strong>
                      {p.rank}
                      {p.maxRank > 0 ? ` / ${p.maxRank}` : ""}
                    </strong>
                  </div>
                  <div className="lf-armory-prof-track">
                    <div
                      className="lf-armory-prof-fill"
                      style={{ width: `${pct}%` }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      ) : null}
    </div>
  );
}

// ============================================================================
// Authentic WoW Tabbed Talent & Legacy Frame (With Arrows, Mobile Tap-Inspect & Leveling Order)
// ============================================================================

export type ArmorySheetTab = "equipment" | "talents" | "legacy" | "upgrades";

function WowSheetTabBar({
  activeTab,
  onSelectTab,
  equippedCount,
  avgItemLevel,
  talentSpecName,
  talentSummary,
  talentSpent,
  talentMax,
  showLegacy,
  legacySummary,
  legacySpent,
  showUpgrades,
  accentColor,
}: {
  activeTab: ArmorySheetTab;
  onSelectTab: (tab: ArmorySheetTab) => void;
  equippedCount: number;
  avgItemLevel: number;
  talentSpecName?: string;
  talentSummary?: string;
  talentSpent: number;
  talentMax: number;
  showLegacy: boolean;
  legacySummary?: string;
  legacySpent: number;
  showUpgrades?: boolean;
  accentColor: string;
}) {
  return (
    <div
      className="lf-wow-sheet-tabs"
      role="tablist"
      aria-label="Character & Talent Windows"
    >
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === "equipment"}
        className={`lf-wow-sheet-tab ${activeTab === "equipment" ? "active" : ""}`}
        style={
          activeTab === "equipment"
            ? { borderColor: accentColor, boxShadow: `inset 0 2px 0 ${accentColor}` }
            : undefined
        }
        onClick={() => onSelectTab("equipment")}
      >
        <WowIcon icon="inv_chest_plate04" size={20} alt="Equipment" />
        <span className="lf-wow-sheet-tab-label">Character &amp; Gear</span>
        <span className="lf-wow-sheet-tab-badge">
          {avgItemLevel > 0 ? `iLvl ${avgItemLevel}` : `${equippedCount}/19`}
        </span>
      </button>

      <button
        type="button"
        role="tab"
        aria-selected={activeTab === "talents"}
        className={`lf-wow-sheet-tab ${activeTab === "talents" ? "active" : ""}`}
        style={
          activeTab === "talents"
            ? { borderColor: accentColor, boxShadow: `inset 0 2px 0 ${accentColor}` }
            : undefined
        }
        onClick={() => onSelectTab("talents")}
      >
        <WowIcon icon="spell_nature_wispsplode" isSpell size={20} alt="Talents" />
        <span className="lf-wow-sheet-tab-label">
          {talentSpecName ? `${talentSpecName} Talents` : "Class Talents"}
        </span>
        <span className="lf-wow-sheet-tab-badge gold">
          {talentSpent > 0 && talentSummary
            ? talentSummary
            : `${talentSpent} / ${talentMax}`}
        </span>
      </button>

      {showLegacy ? (
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "legacy"}
          className={`lf-wow-sheet-tab legacy ${activeTab === "legacy" ? "active" : ""}`}
          onClick={() => onSelectTab("legacy")}
        >
          <WowIcon icon="inv_misc_book_09" size={20} alt="Legacy" />
          <span className="lf-wow-sheet-tab-label">Legacy Perks</span>
          <span className="lf-wow-sheet-tab-badge legacy">
            {legacySpent > 0 && legacySummary
              ? `${legacySummary} (${legacySpent}/${FOREVER_LEGACY_MAX_POINTS})`
              : `${legacySpent} / ${FOREVER_LEGACY_MAX_POINTS} Cap`}
          </span>
        </button>
      ) : null}

      {showUpgrades ? (
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "upgrades"}
          className={`lf-wow-sheet-tab ${activeTab === "upgrades" ? "active" : ""}`}
          style={
            activeTab === "upgrades"
              ? { borderColor: "#4ade80", boxShadow: "inset 0 2px 0 #4ade80" }
              : undefined
          }
          onClick={() => onSelectTab("upgrades")}
        >
          <WowIcon icon="inv_misc_coin_02" size={20} alt="Upgrade Checklist" />
          <span className="lf-wow-sheet-tab-label">Upgrade Checklist</span>
          <span className="lf-wow-sheet-tab-badge">BiS Diff</span>
        </button>
      ) : null}
    </div>
  );
}

function WowTabbedTalentFrame({
  system,
  frameTitle,
  frameSubtitle,
  accentColor,
  treeDefs,
  allocations,
  order,
  maxPoints,
  firstPointLevel,
  presets,
  editable,
  onChange,
}: {
  system: "class" | "legacy";
  frameTitle: string;
  frameSubtitle: string;
  accentColor: string;
  treeDefs: TalentTreeDef[];
  allocations: ArmoryTalentTreeAllocation[];
  order: ArmoryTalentOrderStep[];
  maxPoints: number;
  firstPointLevel: number;
  presets: ClassTalentPreset[];
  editable?: boolean;
  onChange?: (
    nextTrees: ArmoryTalentTreeAllocation[],
    nextOrder: ArmoryTalentOrderStep[],
  ) => void;
}) {
  const bestDefaultTree = useMemo(() => {
    let bestIdx = 0;
    let bestPts = -1;
    allocations.forEach((t, idx) => {
      if ((t.points || 0) > bestPts) {
        bestPts = t.points || 0;
        bestIdx = idx;
      }
    });
    return bestPts > 0 ? bestIdx : 0;
  }, [frameTitle, system]);

  const [activeTreeIdx, setActiveTreeIdx] = useState<number>(bestDefaultTree);
  const [inspectedKey, setInspectedKey] = useState<string | null>(null);
  const [orderDisplayMode, setOrderDisplayMode] = useState<"grouped" | "steps">(
    "grouped",
  );
  const [previewCount, setPreviewCount] = useState<number | null>(null);
  const [comparePresetIdx, setComparePresetIdx] = useState<number | null>(null);
  const [copiedOrderToast, setCopiedOrderToast] = useState(false);
  const lastPointerTypeRef = useRef<string>("mouse");

  useEffect(() => {
    setActiveTreeIdx(bestDefaultTree);
    setInspectedKey(null);
    setPreviewCount(null);
    setComparePresetIdx(null);
  }, [frameTitle, system]);

  const comparePreset =
    comparePresetIdx !== null && presets[comparePresetIdx]
      ? presets[comparePresetIdx]
      : null;

  const compareStats = useMemo(() => {
    if (!comparePreset) return null;
    let matched = 0;
    let extra = 0;
    let missing = 0;
    for (let ti = 0; ti < treeDefs.length; ti++) {
      const curRanks = allocations[ti]?.ranks || {};
      const cmpRanks = comparePreset.trees[ti] || {};
      const keys = new Set([
        ...Object.keys(curRanks),
        ...Object.keys(cmpRanks),
      ]);
      for (const k of keys) {
        const cv = curRanks[k] || 0;
        const rv = cmpRanks[k] || 0;
        if (cv === rv && cv > 0) matched += cv;
        else if (cv > rv) {
          if (rv > 0) matched += rv;
          extra += cv - rv;
        } else if (rv > cv) {
          if (cv > 0) matched += cv;
          missing += rv - cv;
        }
      }
    }
    return { matched, extra, missing };
  }, [comparePreset, allocations, treeDefs]);

  const safeTreeIdx =
    activeTreeIdx >= 0 && activeTreeIdx < treeDefs.length ? activeTreeIdx : 0;
  const activeTreeDef = treeDefs[safeTreeIdx] || treeDefs[0];

  const cleanOrder = useMemo(
    () => sanitizeTalentOrder(treeDefs, allocations, order),
    [treeDefs, allocations, order],
  );

  // If the user is scrubbing the Leveling Preview slider, compute temporary ranks up to `previewCount`
  const effectiveAllocations = useMemo(() => {
    if (
      previewCount === null ||
      previewCount >= cleanOrder.length ||
      cleanOrder.length === 0
    ) {
      return allocations;
    }
    const sliced = cleanOrder.slice(0, Math.max(0, previewCount));
    const perTreeRanks: Record<string, number>[] = treeDefs.map(() => ({}));
    for (const st of sliced) {
      if (perTreeRanks[st.treeIdx]) {
        perTreeRanks[st.treeIdx][st.key] =
          (perTreeRanks[st.treeIdx][st.key] || 0) + 1;
      }
    }
    return treeDefs.map((def, idx) => ({
      name: def.name,
      icon: allocations[idx]?.icon || def.icon,
      points: sumTreeRanks(perTreeRanks[idx]),
      ranks: perTreeRanks[idx],
    }));
  }, [allocations, cleanOrder, previewCount, treeDefs]);

  const totalSpentFull = allocations.reduce(
    (acc, t) => acc + (t.points || 0),
    0,
  );
  const totalSpentDisplayed = effectiveAllocations.reduce(
    (acc, t) => acc + (t.points || 0),
    0,
  );
  const remainingFull = Math.max(0, maxPoints - totalSpentFull);
  const isPreviewing =
    previewCount !== null &&
    cleanOrder.length > 0 &&
    previewCount < cleanOrder.length;

  const activeAlloc = effectiveAllocations[safeTreeIdx] || {
    name: activeTreeDef.name,
    points: 0,
    ranks: {},
  };
  const activeFullAlloc = allocations[safeTreeIdx] || {
    name: activeTreeDef.name,
    points: 0,
    ranks: {},
  };
  const activeRanks = activeAlloc.ranks || {};
  const activeFullRanks = activeFullAlloc.ranks || {};

  const { nodeMap, tierCount } = useMemo(() => {
    const m = new Map<string, TalentNodeDef>();
    let maxT = 0;
    for (const nd of activeTreeDef.nodes) {
      m.set(talentNodeKey(nd.tier, nd.col), nd);
      if (nd.tier > maxT) maxT = nd.tier;
    }
    return {
      nodeMap: m,
      tierCount: Math.max(maxT + 1, system === "legacy" ? 4 : 7),
    };
  }, [activeTreeDef, system]);

  const inspectedNode = inspectedKey ? nodeMap.get(inspectedKey) || null : null;
  const inspectedRank = inspectedKey ? activeRanks[inspectedKey] || 0 : 0;

  const resolvedOrder = useMemo(
    () => resolveTalentOrderSteps(treeDefs, cleanOrder, firstPointLevel),
    [treeDefs, cleanOrder, firstPointLevel],
  );

  function isTouchOrCoarseDevice(): boolean {
    if (lastPointerTypeRef.current === "touch") return true;
    if (typeof window !== "undefined") {
      if (
        window.matchMedia?.("(hover: none), (pointer: coarse)")?.matches
      ) {
        return true;
      }
    }
    return false;
  }

  function mutateTalentNode(treeIdx: number, node: TalentNodeDef, delta: 1 | -1) {
    if (!editable || !onChange) return;
    if (isPreviewing) {
      setPreviewCount(null);
    }
    const treeDef = treeDefs[treeIdx];
    const curTree = allocations[treeIdx];
    if (!treeDef || !curTree) return;
    const curRanks = { ...(curTree.ranks || {}) };
    const key = talentNodeKey(node.tier, node.col);

    let nextOrder = [...cleanOrder];
    if (delta === 1) {
      if (!canIncrementTalent(treeDef, curRanks, node, remainingFull)) return;
      curRanks[key] = (curRanks[key] || 0) + 1;
      nextOrder.push({ treeIdx, key });
    } else {
      if (!canDecrementTalent(treeDef, curRanks, node)) return;
      const nextVal = (curRanks[key] || 0) - 1;
      if (nextVal <= 0) delete curRanks[key];
      else curRanks[key] = nextVal;
      nextOrder = removeLastTalentOrderStep(nextOrder, treeIdx, key);
    }

    const nextTrees = allocations.map((t, idx) =>
      idx === treeIdx
        ? { ...t, ranks: curRanks, points: sumTreeRanks(curRanks) }
        : t,
    );
    onChange(nextTrees, nextOrder);
    setInspectedKey(key);
  }

  function handleUndoLastPoint() {
    if (!editable || !onChange || cleanOrder.length === 0) return;
    setPreviewCount(null);
    const last = cleanOrder[cleanOrder.length - 1];
    const treeDef = treeDefs[last.treeIdx];
    const node = treeDef?.nodes.find(
      (nd) => talentNodeKey(nd.tier, nd.col) === last.key,
    );
    if (!treeDef || !node) return;
    const curRanks = { ...(allocations[last.treeIdx]?.ranks || {}) };
    if (!canDecrementTalent(treeDef, curRanks, node)) return;
    const nextVal = (curRanks[last.key] || 0) - 1;
    if (nextVal <= 0) delete curRanks[last.key];
    else curRanks[last.key] = nextVal;

    const nextTrees = allocations.map((t, idx) =>
      idx === last.treeIdx
        ? { ...t, ranks: curRanks, points: sumTreeRanks(curRanks) }
        : t,
    );
    onChange(nextTrees, cleanOrder.slice(0, -1));
    setActiveTreeIdx(last.treeIdx);
    setInspectedKey(last.key);
  }

  function handleResetSingleTree(treeIdx: number) {
    if (!editable || !onChange) return;
    setPreviewCount(null);
    const nextTrees = allocations.map((t, idx) =>
      idx === treeIdx ? { ...t, points: 0, ranks: {} } : t,
    );
    const nextOrder = cleanOrder.filter((st) => st.treeIdx !== treeIdx);
    onChange(nextTrees, nextOrder);
  }

  function handleResetAll() {
    if (!editable || !onChange) return;
    setPreviewCount(null);
    const empty = treeDefs.map((def) => ({
      name: def.name,
      icon: def.icon,
      points: 0,
      ranks: {},
    }));
    onChange(empty, []);
  }

  function handleApplyPreset(preset: ClassTalentPreset) {
    if (!editable || !onChange) return;
    setPreviewCount(null);
    let budget = maxPoints;
    const nextTrees = treeDefs.map((def, idx) => {
      const src = preset.trees[idx] || {};
      const r: Record<string, number> = {};
      const sortedNodes = [...def.nodes].sort(
        (a, b) => a.tier - b.tier || a.col - b.col,
      );
      for (const nd of sortedNodes) {
        const k = talentNodeKey(nd.tier, nd.col);
        const want = src[k] || 0;
        if (want > 0 && budget > 0) {
          const take = Math.min(nd.maxRank, want, budget);
          if (take > 0) {
            r[k] = take;
            budget -= take;
          }
        }
      }
      return {
        name: def.name,
        icon: def.icon,
        points: sumTreeRanks(r),
        ranks: r,
      };
    });
    const nextOrder = deriveDefaultTalentOrder(treeDefs, nextTrees);
    onChange(nextTrees, nextOrder);

    let bestIdx = 0;
    let bestPts = -1;
    nextTrees.forEach((t, i) => {
      if (t.points > bestPts) {
        bestPts = t.points;
        bestIdx = i;
      }
    });
    setActiveTreeIdx(bestIdx);
    setInspectedKey(null);
  }

  function handleAutoFillOrder() {
    if (!editable || !onChange || totalSpentFull <= 0) return;
    const synthesized = deriveDefaultTalentOrder(treeDefs, allocations);
    onChange(allocations, synthesized);
  }

  function handleCopyOrderText() {
    if (resolvedOrder.groups.length === 0) return;
    const lines = resolvedOrder.groups.map((g) => {
      const lvlLabel =
        system === "legacy"
          ? g.startStep === g.endStep
            ? `Pt ${g.startStep}`
            : `Pts ${g.startStep}–${g.endStep}`
          : g.startLevel === g.endLevel
            ? `Lv ${g.startLevel}`
            : `Lv ${g.startLevel}–${g.endLevel}`;
      const rankLabel =
        g.startRank === g.endRank
          ? `${g.endRank}/${g.maxRank}`
          : `${g.startRank}→${g.endRank}/${g.maxRank}`;
      return `${lvlLabel}: ${g.node.name} (${rankLabel}) [${g.treeName}]`;
    });
    const header = `${frameTitle} (${allocations.map((t) => t.points).join(" / ")})`;
    const text = `${header}\n${lines.join("\n")}`;
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(text);
    }
    setCopiedOrderToast(true);
    setTimeout(() => setCopiedOrderToast(false), 2200);
  }

  return (
    <section
      className={`lf-wow-talent-window ${system === "legacy" ? "is-legacy" : ""}`}
      style={{ borderColor: `${accentColor}4d` }}
    >
      {/* WoW Talent Window Title Bar */}
      <div className="lf-wow-window-header">
        <div className="lf-wow-window-title-group">
          <WowIcon
            icon={activeTreeDef.icon}
            isSpell={system === "class"}
            size={30}
            alt={frameTitle}
          />
          <div>
            <div className="lf-wow-window-title-row">
              <h3>{frameTitle}</h3>
              <span className="lf-wow-dist-pill">
                {effectiveAllocations.map((t) => t.points).join(" / ")}
              </span>
              {system === "legacy" ? (
                <span className="lf-wow-cap-badge">16-Point Character Cap</span>
              ) : null}
            </div>
            <p className="lf-wow-window-sub">{frameSubtitle}</p>
          </div>
        </div>

        <div className="lf-wow-window-controls">
          <div className="lf-wow-points-plaque">
            <span>
              {system === "legacy" ? "Legacy Points:" : "Talent Points:"}
            </span>
            <strong className={remainingFull === 0 ? "capped" : ""}>
              {totalSpentDisplayed} / {maxPoints}
            </strong>
            {editable && !isPreviewing ? (
              <em>({remainingFull} left)</em>
            ) : null}
          </div>

          {presets.length > 0 ? (
            <div className="lf-wow-preset-row">
              <select
                className="lf-wow-preset-select"
                value={comparePresetIdx !== null ? String(comparePresetIdx) : ""}
                aria-label={`Compare ${frameTitle} against preset`}
                onChange={(e) => {
                  const raw = e.target.value;
                  if (raw === "") {
                    setComparePresetIdx(null);
                  } else {
                    const idx = Number(raw);
                    setComparePresetIdx(Number.isNaN(idx) ? null : idx);
                  }
                }}
              >
                <option value="">⇄ Compare Build…</option>
                {presets.map((p, idx) => (
                  <option key={p.label} value={idx}>
                    vs. {p.label}
                  </option>
                ))}
              </select>
              {editable && onChange ? (
                <select
                  className="lf-wow-preset-select"
                  value=""
                  aria-label={`Load ${frameTitle} preset`}
                  onChange={(e) => {
                    const idx = Number(e.target.value);
                    if (!Number.isNaN(idx) && presets[idx]) {
                      handleApplyPreset(presets[idx]);
                    }
                  }}
                >
                  <option value="">✦ Load Preset…</option>
                  {presets.map((p, idx) => (
                    <option key={p.label} value={idx}>
                      {p.label}
                    </option>
                  ))}
                </select>
              ) : null}
              {editable && onChange && cleanOrder.length > 0 ? (
                <button
                  type="button"
                  className="lf-wow-btn"
                  onClick={handleUndoLastPoint}
                  title="Undo last spent point"
                >
                  ↶ Undo
                </button>
              ) : null}
              {editable && onChange && totalSpentFull > 0 ? (
                <button
                  type="button"
                  className="lf-wow-btn danger"
                  onClick={handleResetAll}
                >
                  Reset All
                </button>
              ) : null}
            </div>
          ) : editable && onChange && (cleanOrder.length > 0 || totalSpentFull > 0) ? (
            <div className="lf-wow-preset-row">
              {cleanOrder.length > 0 ? (
                <button
                  type="button"
                  className="lf-wow-btn"
                  onClick={handleUndoLastPoint}
                  title="Undo last spent point"
                >
                  ↶ Undo
                </button>
              ) : null}
              {totalSpentFull > 0 ? (
                <button
                  type="button"
                  className="lf-wow-btn danger"
                  onClick={handleResetAll}
                >
                  Reset All
                </button>
              ) : null}
            </div>
          ) : null}
        </div>
      </div>

      {/* Tabbed 3-Spec Selector Bar (Classic WoW Talent Tabs — Never Scrolling!) */}
      <div
        className="lf-wow-spec-tabs"
        role="tablist"
        aria-label={`${frameTitle} Specializations`}
      >
        {treeDefs.map((tDef, idx) => {
          const pts = effectiveAllocations[idx]?.points || 0;
          const isActive = idx === safeTreeIdx;
          return (
            <button
              key={tDef.name}
              type="button"
              role="tab"
              aria-selected={isActive}
              className={`lf-wow-spec-tab ${isActive ? "active" : ""} ${pts > 0 ? "has-pts" : ""}`}
              style={
                isActive
                  ? {
                      borderColor: accentColor,
                      boxShadow: `inset 0 2px 0 ${accentColor}`,
                    }
                  : undefined
              }
              onClick={() => {
                setActiveTreeIdx(idx);
                setInspectedKey(null);
              }}
            >
              <WowIcon
                icon={tDef.icon}
                isSpell={system === "class"}
                size={22}
                alt={tDef.name}
              />
              <div className="lf-wow-spec-tab-text">
                <strong>{tDef.name}</strong>
                <span>{tDef.role}</span>
              </div>
              <span className={`lf-wow-spec-pts-badge ${pts > 0 ? "spent" : ""}`}>
                {pts}
              </span>
            </button>
          );
        })}
      </div>

      {/* 2-Pane WoW Talent Workspace: Left = Active Tree Canvas, Right = WoW Tooltip & Leveling Order */}
      <div className="lf-wow-talent-workspace">
        {/* Left Pane: Recessed Stone/Parchment WoW Tree Grid with SVG Prerequisite Arrows */}
        <div className="lf-wow-tree-frame">
          <div className="lf-wow-tree-banner">
            <div className="lf-wow-tree-banner-left">
              <WowIcon
                icon={activeTreeDef.icon}
                isSpell={system === "class"}
                size={24}
                alt={activeTreeDef.name}
              />
              <div>
                <strong>{activeTreeDef.name}</strong>
                <span>
                  Points spent in {activeTreeDef.name}:{" "}
                  <b>{activeAlloc.points}</b>
                </span>
              </div>
            </div>
            {editable && activeFullAlloc.points > 0 ? (
              <button
                type="button"
                className="lf-wow-btn xs"
                onClick={() => handleResetSingleTree(safeTreeIdx)}
                title={`Reset ${activeTreeDef.name} points`}
              >
                ✕ Reset {activeTreeDef.name}
              </button>
            ) : null}
          </div>

          {comparePreset && compareStats ? (
            <div className="lf-wow-compare-strip" role="status">
              <span>
                Comparing vs. <strong>{comparePreset.label}</strong>:
                {" "}
                <em className="match">{compareStats.matched} matched</em>
                {" · "}
                <em className="extra">+{compareStats.extra} higher</em>
                {" · "}
                <em className="missing">−{compareStats.missing} missing</em>
              </span>
              <button
                type="button"
                className="lf-wow-btn xs"
                onClick={() => setComparePresetIdx(null)}
              >
                ✕ Clear
              </button>
            </div>
          ) : null}

          {!editable && activeAlloc.points > 0 && sumTreeRanks(activeRanks) === 0 ? (
            <div className="lf-wow-tree-empty-note" role="status">
              Only tree point totals (<strong>{activeAlloc.points}</strong> pts) were returned for this import. Click <strong>Sync Now</strong> or log in with LiteForge Companion to capture individual talent ranks.
            </div>
          ) : !editable && system === "legacy" && totalSpentFull === 0 ? (
            <div className="lf-wow-tree-empty-note" role="status">
              Legacy perk allocations aren&apos;t exposed by Battle.net&apos;s API yet. You can inspect all 3 trees below or click <strong>Plan Gear &amp; Talents</strong> above to configure and share a 16-point Legacy build.
            </div>
          ) : null}

          {(() => {
            const isLegacy = system === "legacy";
            const slotCount = 4;
            const renderTalentCell = (tier: number, col: number, cellKey: string | number) => {
              const key = talentNodeKey(tier, col);
              const node = nodeMap.get(key);
              if (!node) {
                if (isLegacy) {
                  return (
                    <div
                      key={cellKey}
                      className="lf-wow-talent-slot empty-placeholder"
                      aria-hidden="true"
                    >
                      <span className="lf-wow-empty-socket" />
                    </div>
                  );
                }
                return (
                  <div
                    key={cellKey}
                    className="lf-wow-talent-slot empty"
                  />
                );
              }
              if (node.unknown) {
                const isInspectedUnknown = inspectedKey === key;
                return (
                  <div
                    key={cellKey}
                    className={`lf-wow-talent-slot unknown ${isInspectedUnknown ? "inspected" : ""}`}
                  >
                    <button
                      type="button"
                      className="lf-wow-talent-btn"
                      aria-label="Unknown reserved Legacy node"
                      onPointerEnter={(e) => {
                        if (e.pointerType === "mouse") {
                          setInspectedKey(key);
                        }
                      }}
                      onClick={() => setInspectedKey(key)}
                    >
                      <span className="lf-wow-unknown-glyph" aria-hidden="true">?</span>
                    </button>
                  </div>
                );
              }
              const rank = activeRanks[key] || 0;
              const fullRank = activeFullRanks[key] || 0;
              const isMax = rank >= node.maxRank;
              const canAdd = editable
                ? canIncrementTalent(
                    activeTreeDef,
                    activeFullRanks,
                    node,
                    remainingFull,
                  )
                : false;
              const canSub = editable
                ? canDecrementTalent(activeTreeDef, activeFullRanks, node)
                : false;
              const isInspected = inspectedKey === key;
              const stateClass = isMax
                ? "maxed"
                : rank > 0
                  ? "active"
                  : canAdd ||
                      (!editable &&
                        activeAlloc.points >= node.tier * 5 &&
                        (!node.req ||
                          (activeRanks[node.req] || 0) >=
                            (nodeMap.get(node.req)?.maxRank || 1)))
                    ? "available"
                    : "locked";

              // Find the first point number spent on this talent in the recorded order
              const firstOrderIdx = cleanOrder.findIndex(
                (st) => st.treeIdx === safeTreeIdx && st.key === key,
              );

              const compareRank = comparePreset
                ? comparePreset.trees[safeTreeIdx]?.[key] || 0
                : 0;
              const compareDelta = comparePreset ? rank - compareRank : 0;

              return (
                <div
                  key={cellKey}
                  className={`lf-wow-talent-slot ${stateClass} ${isInspected ? "inspected" : ""} ${compareDelta > 0 ? "cmp-extra" : compareDelta < 0 ? "cmp-missing" : ""}`}
                >
                  <button
                    type="button"
                    className="lf-wow-talent-btn"
                    aria-label={`${node.name} (${rank}/${node.maxRank})`}
                    onPointerDown={(e) => {
                      lastPointerTypeRef.current =
                        e.pointerType || "mouse";
                    }}
                    onPointerEnter={(e) => {
                      if (e.pointerType === "mouse") {
                        setInspectedKey(key);
                      }
                    }}
                    onClick={() => {
                      const touch = isTouchOrCoarseDevice();
                      if (!editable) {
                        setInspectedKey(key);
                        return;
                      }
                      if (touch) {
                        // On mobile/touch: first tap ONLY shows the talent tooltip without spending a point!
                        if (inspectedKey !== key) {
                          setInspectedKey(key);
                          return;
                        }
                        mutateTalentNode(safeTreeIdx, node, 1);
                        return;
                      }
                      setInspectedKey(key);
                      mutateTalentNode(safeTreeIdx, node, 1);
                    }}
                    onContextMenu={(e) => {
                      if (editable) {
                        e.preventDefault();
                        setInspectedKey(key);
                        mutateTalentNode(safeTreeIdx, node, -1);
                      }
                    }}
                  >
                    <WowIcon
                      icon={node.icon}
                      isSpell={system === "class"}
                      size={40}
                      alt={node.name}
                    />
                    <span className="lf-wow-talent-rank">
                      {rank}/{node.maxRank}
                    </span>
                          {firstOrderIdx >= 0 ? (
                      <span
                        className="lf-wow-talent-order-pip"
                        title={
                          isLegacy
                            ? `First unlocked at Legacy Point #${firstOrderIdx + 1}`
                            : `First learned at Level ${firstPointLevel + firstOrderIdx}`
                        }
                      >
                        {isLegacy
                          ? `#${firstOrderIdx + 1}`
                          : `L${firstPointLevel + firstOrderIdx}`}
                      </span>
                    ) : null}
                    {compareDelta !== 0 ? (
                      <span
                        className={`lf-wow-talent-diff-pip ${compareDelta > 0 ? "extra" : "missing"}`}
                        title={`vs. ${comparePreset?.label}: ${rank} vs ${compareRank}`}
                      >
                        {compareDelta > 0 ? `+${compareDelta}` : compareDelta}
                      </span>
                    ) : null}
                  </button>

                  {editable && canSub && (!isTouchOrCoarseDevice() || isInspected || fullRank > 0) ? (
                    <button
                      type="button"
                      className="lf-wow-talent-minus"
                      aria-label={`Remove point from ${node.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        setInspectedKey(key);
                        mutateTalentNode(safeTreeIdx, node, -1);
                      }}
                    >
                      −
                    </button>
                  ) : null}
                </div>
              );
            };

            return (
              <div
                className={`lf-wow-tree-canvas ${isLegacy ? "horizontal" : ""}`}
                style={{
                  background: `radial-gradient(ellipse at ${isLegacy ? "28% 50%" : "50% 18%"}, ${accentColor}1f 0%, rgba(11, 13, 20, 0.96) 72%)`,
                }}
              >
                {isLegacy ? (
                  <div
                    className="lf-wow-legacy-tier-headers"
                    style={{
                      gridTemplateColumns: `repeat(${tierCount}, minmax(0, 1fr))`,
                    }}
                  >
                    {Array.from({ length: tierCount }, (_, tier) => {
                      const reqPts = tier * 5;
                      const unlocked = activeAlloc.points >= reqPts;
                      return (
                        <div
                          key={tier}
                          className={`lf-wow-legacy-tier-hdr ${unlocked ? "unlocked" : ""}`}
                        >
                          <span>Tier {tier + 1}</span>
                          <small>{reqPts === 0 ? "Open" : `${reqPts} pts`}</small>
                        </div>
                      );
                    })}
                  </div>
                ) : null}

                <div className="lf-wow-tree-grid-wrap">
                  {/* SVG Prerequisite Connector Arrows */}
                  <svg
                    className="lf-wow-tree-arrows"
                    viewBox={
                      isLegacy
                        ? `0 0 ${tierCount * 100} ${slotCount * 76}`
                        : `0 0 400 ${tierCount * 76}`
                    }
                    preserveAspectRatio="none"
                    aria-hidden="true"
                  >
                    {activeTreeDef.nodes.map((nd) => {
                      if (!nd.req) return null;
                      const [rTierStr, rColStr] = nd.req.split(":");
                      const rTier = Number(rTierStr);
                      const rCol = Number(rColStr);
                      if (Number.isNaN(rTier) || Number.isNaN(rCol)) return null;

                      const reqNode = nodeMap.get(nd.req);
                      const reqMaxed = reqNode
                        ? (activeRanks[nd.req] || 0) >= reqNode.maxRank
                        : false;
                      const tierUnlocked = activeAlloc.points >= nd.tier * 5;
                      const childKey = talentNodeKey(nd.tier, nd.col);
                      const childRank = activeRanks[childKey] || 0;

                      const stroke =
                        nd.unknown || reqNode?.unknown
                          ? "#4b5563"
                          : childRank > 0
                            ? "#f5c542"
                            : reqMaxed && tierUnlocked
                              ? "#4ade80"
                              : "#4b5563";

                      const iconOffset = 23;

                      if (isLegacy) {
                        // Transposed horizontal layout: X = tier, Y = col
                        const x1 = rTier * 100 + 50;
                        const y1 = rCol * 76 + 38;
                        const x2 = nd.tier * 100 + 50;
                        const y2 = nd.col * 76 + 38;

                        if (rCol === nd.col) {
                          const dir = nd.tier > rTier ? 1 : -1;
                          const startX = x1 + dir * iconOffset;
                          const endX = x2 - dir * (iconOffset + 4);
                          return (
                            <g key={`${nd.req}->${childKey}`}>
                              <line
                                x1={startX}
                                y1={y1}
                                x2={endX}
                                y2={y2}
                                stroke={stroke}
                                strokeWidth="4"
                                strokeLinecap="round"
                              />
                              <polygon
                                points={`${x2 - dir * (iconOffset - 2)},${y2} ${endX - dir * 2},${y2 - 6} ${endX - dir * 2},${y2 + 6}`}
                                fill={stroke}
                              />
                            </g>
                          );
                        }

                        if (rTier === nd.tier) {
                          const dir = nd.col > rCol ? 1 : -1;
                          const startY = y1 + dir * iconOffset;
                          const endY = y2 - dir * (iconOffset + 4);
                          return (
                            <g key={`${nd.req}->${childKey}`}>
                              <line
                                x1={x1}
                                y1={startY}
                                x2={x2}
                                y2={endY}
                                stroke={stroke}
                                strokeWidth="4"
                                strokeLinecap="round"
                              />
                              <polygon
                                points={`${x2},${y2 - dir * (iconOffset - 2)} ${x2 - 6},${endY - dir * 2} ${x2 + 6},${endY - dir * 2}`}
                                fill={stroke}
                              />
                            </g>
                          );
                        }

                        const dirY = nd.col > rCol ? 1 : -1;
                        const dirX = nd.tier > rTier ? 1 : -1;
                        const startY = y1 + dirY * iconOffset;
                        const endX = x2 - dirX * (iconOffset + 4);
                        return (
                          <g key={`${nd.req}->${childKey}`}>
                            <polyline
                              points={`${x1},${startY} ${x1},${y2} ${endX},${y2}`}
                              fill="none"
                              stroke={stroke}
                              strokeWidth="4"
                              strokeLinejoin="round"
                              strokeLinecap="round"
                            />
                            <polygon
                              points={`${x2 - dirX * (iconOffset - 2)},${y2} ${endX - dirX * 2},${y2 - 6} ${endX - dirX * 2},${y2 + 6}`}
                              fill={stroke}
                            />
                          </g>
                        );
                      }

                      // Classic vertical class talent layout: X = col, Y = tier
                      const x1 = rCol * 100 + 50;
                      const y1 = rTier * 76 + 38;
                      const x2 = nd.col * 100 + 50;
                      const y2 = nd.tier * 76 + 38;

                      if (rCol === nd.col) {
                        const startY = y1 + iconOffset;
                        const endY = y2 - iconOffset - 4;
                        return (
                          <g key={`${nd.req}->${childKey}`}>
                            <line
                              x1={x1}
                              y1={startY}
                              x2={x2}
                              y2={endY}
                              stroke={stroke}
                              strokeWidth="4"
                              strokeLinecap="round"
                            />
                            <polygon
                              points={`${x2},${y2 - iconOffset + 2} ${x2 - 6},${endY - 2} ${x2 + 6},${endY - 2}`}
                              fill={stroke}
                            />
                          </g>
                        );
                      }

                      if (rTier === nd.tier) {
                        const dir = nd.col > rCol ? 1 : -1;
                        const startX = x1 + dir * iconOffset;
                        const endX = x2 - dir * (iconOffset + 4);
                        return (
                          <g key={`${nd.req}->${childKey}`}>
                            <line
                              x1={startX}
                              y1={y1}
                              x2={endX}
                              y2={y2}
                              stroke={stroke}
                              strokeWidth="4"
                              strokeLinecap="round"
                            />
                            <polygon
                              points={`${x2 - dir * (iconOffset - 2)},${y2} ${endX - dir * 2},${y2 - 6} ${endX - dir * 2},${y2 + 6}`}
                              fill={stroke}
                            />
                          </g>
                        );
                      }

                      // L-bend branch arrow (horizontal from parent, then down into child)
                      const dir = nd.col > rCol ? 1 : -1;
                      const startX = x1 + dir * iconOffset;
                      const endY = y2 - iconOffset - 4;
                      return (
                        <g key={`${nd.req}->${childKey}`}>
                          <polyline
                            points={`${startX},${y1} ${x2},${y1} ${x2},${endY}`}
                            fill="none"
                            stroke={stroke}
                            strokeWidth="4"
                            strokeLinejoin="round"
                            strokeLinecap="round"
                          />
                          <polygon
                            points={`${x2},${y2 - iconOffset + 2} ${x2 - 6},${endY - 2} ${x2 + 6},${endY - 2}`}
                            fill={stroke}
                          />
                        </g>
                      );
                    })}
                  </svg>

                  {isLegacy ? (
                    <div className="lf-wow-tree-rows horizontal">
                      {[0, 1, 2, 3].map((col) => (
                        <div
                          key={col}
                          className="lf-wow-tree-row horizontal"
                          style={{
                            gridTemplateColumns: `repeat(${tierCount}, minmax(0, 1fr))`,
                          }}
                        >
                          {Array.from({ length: tierCount }, (_, tier) =>
                            renderTalentCell(tier, col, `${tier}:${col}`),
                          )}
                        </div>
                      ))}
                    </div>
                  ) : (
                    <div className="lf-wow-tree-rows">
                      {Array.from({ length: tierCount }, (_, tier) => (
                        <div key={tier} className="lf-wow-tree-row">
                          {[0, 1, 2, 3].map((col) =>
                            renderTalentCell(tier, col, col),
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            );
          })()}
        </div>

        {/* Right Pane: Authentic WoW GameTooltip + Leveling / Unlock Click Order */}
        <div className="lf-wow-side-column">
          {/* Authentic WoW GameTooltip Card */}
          <div className="lf-wow-gametooltip">
            {inspectedNode ? (
              (() => {
                const reqPts = inspectedNode.tier * 5;
                const meetsTier = activeAlloc.points >= reqPts;
                const reqParent = inspectedNode.req
                  ? nodeMap.get(inspectedNode.req) || null
                  : null;
                const parentRank = inspectedNode.req
                  ? activeRanks[inspectedNode.req] || 0
                  : 0;
                const meetsParent =
                  !reqParent || parentRank >= reqParent.maxRank;
                const fullNodeRank = inspectedKey
                  ? activeFullRanks[inspectedKey] || 0
                  : 0;
                const canAddNow =
                  Boolean(editable) &&
                  canIncrementTalent(
                    activeTreeDef,
                    activeFullRanks,
                    inspectedNode,
                    remainingFull,
                  );
                const canSubNow =
                  Boolean(editable) &&
                  canDecrementTalent(
                    activeTreeDef,
                    activeFullRanks,
                    inspectedNode,
                  );

                const curRankText =
                  inspectedRank > 0
                    ? formatTalentRankText(
                        inspectedNode.desc,
                        inspectedRank,
                        inspectedNode.maxRank,
                      )
                    : formatTalentRankText(
                        inspectedNode.desc,
                        1,
                        inspectedNode.maxRank,
                      );
                const nextRankText =
                  inspectedRank > 0 && inspectedRank < inspectedNode.maxRank
                    ? formatTalentRankText(
                        inspectedNode.desc,
                        inspectedRank + 1,
                        inspectedNode.maxRank,
                      )
                    : null;

                return (
                  <>
                    <div className="lf-wow-tt-head">
                      <div className="lf-wow-tt-title">
                        <WowIcon
                          icon={inspectedNode.icon}
                          isSpell={system === "class"}
                          size={32}
                          alt={inspectedNode.name}
                        />
                        <div>
                          <strong>{inspectedNode.name}</strong>
                          <span>{activeTreeDef.name}</span>
                        </div>
                      </div>
                      <span
                        className={`lf-wow-tt-rank ${inspectedRank >= inspectedNode.maxRank ? "maxed" : inspectedRank > 0 ? "active" : ""}`}
                      >
                        Rank {inspectedRank}/{inspectedNode.maxRank}
                      </span>
                    </div>

                    {reqPts > 0 ? (
                      <div
                        className={`lf-wow-tt-req ${meetsTier ? "met" : "unmet"}`}
                      >
                        Requires {reqPts} points in {activeTreeDef.name}
                      </div>
                    ) : null}
                    {reqParent ? (
                      <div
                        className={`lf-wow-tt-req ${meetsParent ? "met" : "unmet"}`}
                      >
                        Requires {reqParent.maxRank}{" "}
                        {reqParent.maxRank === 1 ? "point" : "points"} in{" "}
                        {reqParent.name}
                      </div>
                    ) : null}

                    <div className="lf-wow-tt-desc">{curRankText}</div>

                    {nextRankText && nextRankText !== curRankText ? (
                      <div className="lf-wow-tt-next">
                        <span>Next rank:</span>
                        <p>{nextRankText}</p>
                      </div>
                    ) : null}

                    {editable && onChange ? (
                      <div className="lf-wow-tt-actions">
                        <button
                          type="button"
                          className="lf-wow-tt-learn-btn"
                          disabled={!canAddNow}
                          onClick={() =>
                            mutateTalentNode(safeTreeIdx, inspectedNode, 1)
                          }
                        >
                          {fullNodeRank >= inspectedNode.maxRank
                            ? "✓ Max Rank Learned"
                            : remainingFull <= 0
                              ? `Cap Reached (${maxPoints})`
                              : `+ Learn Rank ${fullNodeRank + 1}`}
                        </button>
                        {canSubNow ? (
                          <button
                            type="button"
                            className="lf-wow-btn"
                            onClick={() =>
                              mutateTalentNode(safeTreeIdx, inspectedNode, -1)
                            }
                          >
                            − Unlearn
                          </button>
                        ) : null}
                      </div>
                    ) : (
                      <div className="lf-wow-tt-hint">
                        Tap any talent icon to inspect its rank bonus and
                        prerequisites.
                      </div>
                    )}
                  </>
                );
              })()
            ) : (
              <div className="lf-wow-tt-empty">
                <strong>Talent Tooltip</strong>
                <p>
                  {editable
                    ? "Hover (or tap once on mobile) any talent icon to inspect its description. Tap a second time (or click on desktop) to spend a point."
                    : "Hover or tap any talent icon in the tree to view its rank effects."}
                </p>
              </div>
            )}
          </div>

          {/* Leveling / Point Click-Order Roadmap Card */}
          <div className="lf-wow-order-card">
            <div className="lf-wow-order-head">
              <div>
                <strong>
                  {system === "legacy"
                    ? "Legacy Point Unlock Order"
                    : "Leveling Talent Order"}
                </strong>
                <span>
                  {cleanOrder.length > 0
                    ? system === "legacy"
                      ? `${cleanOrder.length} / ${maxPoints} points recorded in click sequence`
                      : `Lv ${firstPointLevel} → Lv ${firstPointLevel + cleanOrder.length - 1} (${cleanOrder.length} pts recorded)`
                    : editable
                      ? "Points are recorded automatically in the exact order you click them"
                      : "No custom leveling click order recorded for this snapshot"}
                </span>
              </div>

              {cleanOrder.length > 0 ? (
                <div className="lf-wow-order-controls">
                  <div className="lf-wow-order-mode-toggle">
                    <button
                      type="button"
                      className={orderDisplayMode === "grouped" ? "active" : ""}
                      onClick={() => setOrderDisplayMode("grouped")}
                    >
                      Milestones
                    </button>
                    <button
                      type="button"
                      className={orderDisplayMode === "steps" ? "active" : ""}
                      onClick={() => setOrderDisplayMode("steps")}
                    >
                      Every Point
                    </button>
                  </div>
                  <button
                    type="button"
                    className="lf-wow-btn xs"
                    onClick={handleCopyOrderText}
                    title="Copy leveling talent order to clipboard"
                  >
                    {copiedOrderToast ? "✓ Copied!" : "Copy Order"}
                  </button>
                </div>
              ) : editable && totalSpentFull > 0 ? (
                <button
                  type="button"
                  className="lf-wow-btn xs"
                  onClick={handleAutoFillOrder}
                >
                  ✦ Generate Order from Tree
                </button>
              ) : null}
            </div>

            {/* Interactive Level Preview Scrubber */}
            {cleanOrder.length > 1 ? (
              <div className="lf-wow-preview-bar">
                <span className="lf-wow-preview-label">
                  {isPreviewing
                    ? system === "legacy"
                      ? `Previewing: ${previewCount} / ${cleanOrder.length} pts`
                      : `Previewing Level ${firstPointLevel + (previewCount ?? 1) - 1}`
                    : system === "legacy"
                      ? `Scrub Unlock Progress (1–${cleanOrder.length})`
                      : `Preview Build by Level (Lv ${firstPointLevel}–${firstPointLevel + cleanOrder.length - 1})`}
                </span>
                <input
                  type="range"
                  min={1}
                  max={cleanOrder.length}
                  value={previewCount ?? cleanOrder.length}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    setPreviewCount(v >= cleanOrder.length ? null : v);
                  }}
                />
                {isPreviewing ? (
                  <button
                    type="button"
                    className="lf-wow-btn xs"
                    onClick={() => setPreviewCount(null)}
                  >
                    Full
                  </button>
                ) : null}
              </div>
            ) : null}

            {cleanOrder.length === 0 ? (
              <div className="lf-wow-order-empty">
                {editable
                  ? system === "legacy"
                    ? "Click perks in the order you plan to unlock your 16 Legacy Points — your unlock path saves with your shared build link."
                    : "Click talents in the order you want to learn them from Level 10 onward — your exact leveling sequence will be saved & shared with your public build link."
                  : "Open or fork this build in the Gear & Talent Planner to record a shareable Level 10–60 talent leveling order."}
              </div>
            ) : orderDisplayMode === "grouped" ? (
              <div className="lf-wow-order-list">
                {resolvedOrder.groups.map((g) => {
                  const activeInPreview =
                    previewCount === null || g.startStep <= previewCount;
                  const badge =
                    system === "legacy"
                      ? g.startStep === g.endStep
                        ? `#${g.startStep}`
                        : `#${g.startStep}–${g.endStep}`
                      : g.startLevel === g.endLevel
                        ? `Lv ${g.startLevel}`
                        : `Lv ${g.startLevel}–${g.endLevel}`;
                  return (
                    <button
                      key={`${g.startStep}:${g.treeIdx}:${g.key}`}
                      type="button"
                      className={`lf-wow-order-item ${activeInPreview ? "" : "dimmed"}`}
                      onClick={() => {
                        setActiveTreeIdx(g.treeIdx);
                        setInspectedKey(g.key);
                      }}
                    >
                      <span className="lf-wow-order-lvl">{badge}</span>
                      <WowIcon
                        icon={g.node.icon}
                        isSpell={system === "class"}
                        size={22}
                        alt={g.node.name}
                      />
                      <div className="lf-wow-order-text">
                        <strong>{g.node.name}</strong>
                        <span>{g.treeName}</span>
                      </div>
                      <span
                        className={`lf-wow-order-rank ${g.endRank >= g.maxRank ? "maxed" : ""}`}
                      >
                        {g.startRank === g.endRank
                          ? `${g.endRank}/${g.maxRank}`
                          : `${g.startRank}→${g.endRank}/${g.maxRank}`}
                      </span>
                    </button>
                  );
                })}
              </div>
            ) : (
              <div className="lf-wow-order-list compact">
                {resolvedOrder.steps.map((st) => {
                  const activeInPreview =
                    previewCount === null || st.stepNumber <= previewCount;
                  const badge =
                    system === "legacy"
                      ? `#${st.stepNumber}`
                      : `Lv ${st.characterLevel}`;
                  return (
                    <button
                      key={`${st.stepNumber}:${st.treeIdx}:${st.key}`}
                      type="button"
                      className={`lf-wow-order-item ${activeInPreview ? "" : "dimmed"}`}
                      onClick={() => {
                        setActiveTreeIdx(st.treeIdx);
                        setInspectedKey(st.key);
                      }}
                    >
                      <span className="lf-wow-order-lvl">{badge}</span>
                      <WowIcon
                        icon={st.node.icon}
                        isSpell={system === "class"}
                        size={20}
                        alt={st.node.name}
                      />
                      <div className="lf-wow-order-text">
                        <strong>{st.node.name}</strong>
                        <span>{st.treeName}</span>
                      </div>
                      <span
                        className={`lf-wow-order-rank ${st.rankAfter >= st.maxRank ? "maxed" : ""}`}
                      >
                        {st.rankAfter}/{st.maxRank}
                      </span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      </div>
    </section>
  );
}

// ============================================================================
// Upgrade Checklist (Character Armory vs. Saved/Public Target Build + Codex Drop Sources)
// ============================================================================

function UpgradeChecklistSection({
  charDetail,
  onNavigateCodexItem,
  onNavigateBuild,
}: {
  charDetail: ArmoryCharacterDetail;
  onNavigateCodexItem?: (flavor: string, itemId: number) => void;
  onNavigateBuild?: (flavor: string, code: string) => void;
}) {
  const [availableBuilds, setAvailableBuilds] = useState<ArmoryBuildSummary[]>([]);
  const [selectedCode, setSelectedCode] = useState("");
  const [pasteInput, setPasteInput] = useState("");
  const [targetBuild, setTargetBuild] = useState<ArmoryBuildDetail | null>(null);
  const [loadingList, setLoadingList] = useState(false);
  const [loadingBuild, setLoadingBuild] = useState(false);
  const [loadErr, setLoadErr] = useState<string | null>(null);
  const [itemSources, setItemSources] = useState<Record<number, CodexItemDetail | null>>({});

  useEffect(() => {
    let cancelled = false;
    setLoadingList(true);
    sharedClient
      .listArmoryBuilds({
        flavor: charDetail.flavor,
        className: charDetail.className || "",
        limit: 40,
      })
      .then((res) => {
        if (cancelled) return;
        const list = res.builds || [];
        setAvailableBuilds(list);
        if (list.length > 0 && !selectedCode) {
          setSelectedCode(list[0].code);
        }
        setLoadingList(false);
      })
      .catch(() => {
        if (!cancelled) setLoadingList(false);
      });
    return () => {
      cancelled = true;
    };
  }, [charDetail.flavor, charDetail.className]);

  useEffect(() => {
    if (!selectedCode) {
      setTargetBuild(null);
      return;
    }
    let cancelled = false;
    setLoadingBuild(true);
    setLoadErr(null);
    sharedClient
      .getArmoryBuild(selectedCode)
      .then((b) => {
        if (!cancelled) {
          setTargetBuild(b);
          primeEquipmentTooltipCache(b.flavor, b.equipment);
          setLoadingBuild(false);
        }
      })
      .catch((e) => {
        if (!cancelled) {
          setLoadErr(e instanceof Error ? e.message : String(e));
          setTargetBuild(null);
          setLoadingBuild(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [selectedCode]);

  const charEqMap = useMemo(() => {
    const m = new Map<number, ArmoryEquippedItem>();
    for (const eq of charDetail.equipment) m.set(eq.slot, eq);
    return m;
  }, [charDetail.equipment]);

  const diffRows = useMemo(() => {
    if (!targetBuild) return [];
    const targetMap = new Map<number, ArmoryEquippedItem>();
    for (const eq of targetBuild.equipment) targetMap.set(eq.slot, eq);
    const allSlots = [
      ...ARMORY_LEFT_SLOTS,
      ...ARMORY_RIGHT_SLOTS,
      ...ARMORY_WEAPON_SLOTS,
    ];
    return allSlots
      .map((meta) => {
        const current = charEqMap.get(meta.slot);
        const target = targetMap.get(meta.slot);
        if (!target) return null;
        const itemMatched = Boolean(current && current.itemId === target.itemId);
        const targetEnchant = (target.enchantText || "").trim();
        const currentEnchant = (current?.enchantText || "").trim();
        const missingEnchant = Boolean(
          targetEnchant &&
            currentEnchant.toLowerCase() !== targetEnchant.toLowerCase(),
        );
        const status: "matched" | "enchant" | "upgrade" = !itemMatched
          ? "upgrade"
          : missingEnchant
            ? "enchant"
            : "matched";
        return { meta, current, target, status, missingEnchant };
      })
      .filter(Boolean) as {
      meta: ArmorySlotMeta;
      current?: ArmoryEquippedItem;
      target: ArmoryEquippedItem;
      status: "matched" | "enchant" | "upgrade";
      missingEnchant: boolean;
    }[];
  }, [targetBuild, charEqMap]);

  // Lazily fetch Codex drop sources for missing upgrade pieces
  useEffect(() => {
    const missingIds = diffRows
      .filter((r) => r.status === "upgrade" && r.target.itemId > 0)
      .map((r) => r.target.itemId)
      .filter((id) => itemSources[id] === undefined);
    if (missingIds.length === 0) return;
    let cancelled = false;
    for (const id of missingIds.slice(0, 16)) {
      sharedClient
        .getCodexItem(id, charDetail.flavor)
        .then((detail) => {
          if (!cancelled) {
            primeCachedCodexItem(detail);
            setItemSources((prev) => ({ ...prev, [id]: detail }));
          }
        })
        .catch(() => {
          if (!cancelled) {
            setItemSources((prev) => ({ ...prev, [id]: null }));
          }
        });
    }
    return () => {
      cancelled = true;
    };
  }, [diffRows, charDetail.flavor]);

  const statDeltas = useMemo(() => {
    if (!targetBuild) return [];
    const curStats =
      charDetail.stats.health > 0 || charDetail.stats.stamina > 0
        ? charDetail.stats
        : computePlannerStats({
            className: charDetail.className,
            level: charDetail.level,
            equipment: charDetail.equipment,
            talents: charDetail.talents,
          });
    const tgtStats =
      targetBuild.stats.health > 0 || targetBuild.stats.stamina > 0
        ? targetBuild.stats
        : computePlannerStats({
            className: targetBuild.className,
            level: targetBuild.level,
            equipment: targetBuild.equipment,
            talents: targetBuild.talents,
          });
    return diffArmoryStats(curStats, tgtStats);
  }, [charDetail, targetBuild]);

  const matchedCount = diffRows.filter((r) => r.status === "matched").length;
  const upgradeCount = diffRows.filter((r) => r.status === "upgrade").length;
  const enchantCount = diffRows.filter((r) => r.status === "enchant").length;

  function applyPastedCode() {
    const raw = pasteInput.trim();
    if (!raw) return;
    const match = raw.match(/\/build\/([A-Za-z0-9_-]+)/);
    const code = match ? match[1] : raw;
    setSelectedCode(code);
    setPasteInput("");
  }

  return (
    <section className="lf-armory-block" style={{ marginTop: 10 }}>
      <div className="lf-armory-block-head" style={{ flexWrap: "wrap", gap: 12 }}>
        <div>
          <h2>Upgrade Checklist vs. Target Build</h2>
          <span>
            Compare <strong>{charDetail.name}</strong> against any Gear Planner /
            BiS build to see missing slots, enchants, stat deltas &amp; Codex drop
            sources.
          </span>
        </div>

        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
          <select
            className="lf-input"
            style={{ minWidth: 230 }}
            value={selectedCode}
            onChange={(e) => setSelectedCode(e.target.value)}
            disabled={loadingList}
          >
            <option value="">
              {loadingList
                ? "Loading builds..."
                : availableBuilds.length === 0
                  ? `No ${charDetail.className} builds yet`
                  : "Select a target BiS / Planner build..."}
            </option>
            {availableBuilds.map((b) => (
              <option key={b.code} value={b.code}>
                {b.title} ({b.specName || b.className} · iLvl {b.avgItemLevel})
              </option>
            ))}
          </select>

          <div style={{ display: "flex", gap: 6 }}>
            <input
              type="text"
              className="lf-input"
              style={{ width: 170 }}
              placeholder="Paste build code / URL"
              value={pasteInput}
              onChange={(e) => setPasteInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") applyPastedCode();
              }}
            />
            <button
              type="button"
              className="lf-btn-ghost lf-btn-xs"
              onClick={applyPastedCode}
            >
              Load
            </button>
          </div>
        </div>
      </div>

      {loadErr ? <div className="lf-armory-alert error">{loadErr}</div> : null}

      {loadingBuild ? (
        <div className="lf-armory-empty-box">Comparing gear against target build...</div>
      ) : !targetBuild ? (
        <div className="lf-armory-empty-box">
          Select a saved or community Gear &amp; Talent Planner build above (or paste
          a shareable build code) to generate an upgrade checklist with Codex drop
          sources.
        </div>
      ) : (
        <>
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              gap: 12,
              flexWrap: "wrap",
              padding: "10px 14px",
              borderRadius: 9,
              background: "rgba(255,255,255,0.03)",
              border: "1px solid var(--border)",
              marginBottom: 12,
            }}
          >
            <div style={{ display: "flex", gap: 10, flexWrap: "wrap", alignItems: "center" }}>
              <span className="pill ok">✓ {matchedCount} Matched</span>
              {upgradeCount > 0 && (
                <span className="pill gold">⬆ {upgradeCount} Gear Upgrades</span>
              )}
              {enchantCount > 0 && (
                <span className="pill">✦ {enchantCount} Missing Enchants</span>
              )}
            </div>
            {onNavigateBuild ? (
              <button
                type="button"
                className="lf-btn-ghost lf-btn-xs"
                onClick={() => onNavigateBuild(targetBuild.flavor, targetBuild.code)}
              >
                Open Target Build →
              </button>
            ) : null}
          </div>

          {statDeltas.length > 0 && (
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginBottom: 14 }}>
              {statDeltas.slice(0, 12).map((sd) => (
                <span
                  key={sd.label}
                  className="lf-codex-chip"
                  style={{
                    color: sd.delta > 0 ? "#4ade80" : "#f87171",
                    borderColor:
                      sd.delta > 0
                        ? "rgba(74,222,128,0.35)"
                        : "rgba(248,113,113,0.35)",
                  }}
                >
                  {sd.delta > 0 ? "+" : ""}
                  {sd.delta}
                  {sd.suffix} {sd.label}
                </span>
              ))}
            </div>
          )}

          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            {diffRows.map((row) => {
              const codex = itemSources[row.target.itemId];
              const drop = codex?.droppedBy?.[0];
              const quest = codex?.rewardFromQuests?.[0];
              const vendor = codex?.soldBy?.[0];
              const sourceLabel = drop
                ? `Drops: ${drop.npcName}${drop.zoneName ? ` (${drop.zoneName})` : ""}${drop.dropPct != null && drop.dropPct > 0 ? ` · ${drop.dropPct.toFixed(1)}%` : ""}`
                : quest
                  ? `Quest: ${quest.name}${quest.zoneName ? ` (${quest.zoneName})` : ""}`
                  : vendor
                    ? `Vendor: ${vendor.npcName}${vendor.zoneName ? ` (${vendor.zoneName})` : ""}`
                    : null;

              return (
                <div
                  key={row.meta.slot}
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    gap: 12,
                    flexWrap: "wrap",
                    padding: "10px 12px",
                    borderRadius: 9,
                    background: "rgba(255,255,255,0.025)",
                    border:
                      row.status === "upgrade"
                        ? "1px solid rgba(212,168,83,0.38)"
                        : row.status === "enchant"
                          ? "1px solid rgba(56,189,248,0.32)"
                          : "1px solid rgba(74,222,128,0.22)",
                  }}
                >
                  <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0, flex: "1 1 280px" }}>
                    <WowIcon
                      icon={row.target.icon || row.meta.emptyIcon}
                      quality={row.target.quality}
                      size={34}
                      alt={row.target.name}
                    />
                    <div style={{ minWidth: 0 }}>
                      <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                        <span className="meta" style={{ fontWeight: 700 }}>
                          {row.meta.shortLabel}
                        </span>
                        <button
                          type="button"
                          className="lf-inline-link-btn"
                          style={{
                            color: qualityHex(row.target.quality),
                            textDecoration: "none",
                          }}
                          onClick={() =>
                            onNavigateCodexItem?.(charDetail.flavor, row.target.itemId)
                          }
                        >
                          {row.target.name || `Item #${row.target.itemId}`}
                        </button>
                        {row.target.itemLevel > 0 && (
                          <span className="lf-armory-ilvl-chip">
                            iLvl {row.target.itemLevel}
                          </span>
                        )}
                      </div>
                      <div className="meta" style={{ marginTop: 2 }}>
                        {row.status === "matched"
                          ? "Equipped & matched"
                          : row.status === "enchant"
                            ? `Item matched — needs enchant: ${row.target.enchantText}`
                            : `Current: ${row.current?.name || "Empty"}${row.target.enchantText ? ` · Target enchant: ${row.target.enchantText}` : ""}`}
                      </div>
                      {row.status === "upgrade" && sourceLabel && (
                        <div style={{ fontSize: 11.5, color: "#7dd3fc", marginTop: 2 }}>
                          {sourceLabel}
                        </div>
                      )}
                    </div>
                  </div>
                  <span
                    className={`pill ${row.status === "matched" ? "ok" : row.status === "upgrade" ? "gold" : ""}`}
                  >
                    {row.status === "matched"
                      ? "✓ BiS"
                      : row.status === "enchant"
                        ? "✦ Enchant"
                        : "⬆ Upgrade"}
                  </span>
                </div>
              );
            })}
          </div>
        </>
      )}
    </section>
  );
}

// ============================================================================
// Codex Slot Item Picker Modal (For Standalone Paperdoll Gear Planner)
// ============================================================================

function SlotItemPickerModal({
  slot,
  flavor,
  className,
  currentItem,
  onEquip,
  onUpdateEnchant,
  onClearSlot,
  onClose,
}: {
  slot: number;
  flavor: string;
  className?: string;
  currentItem?: ArmoryEquippedItem;
  onEquip: (item: ArmoryEquippedItem) => void;
  onUpdateEnchant: (slot: number, enchantText: string) => void;
  onClearSlot: (slot: number) => void;
  onClose: () => void;
}) {
  const slotMeta = getArmorySlotMeta(slot);
  const [query, setQuery] = useState("");
  const [allSlotsFallback, setAllSlotsFallback] = useState(false);
  const [results, setResults] = useState<CodexSearchHit[]>([]);
  const [loading, setLoading] = useState(false);
  const [enchantDraft, setEnchantDraft] = useState(
    currentItem?.enchantText || "",
  );

  // Editable Stat-Weight Scoring (Pawn-style)
  const matchingProfiles = useMemo(() => {
    const filtered = className
      ? DEFAULT_STAT_WEIGHT_PROFILES.filter(
          (p) => p.className.toLowerCase() === className.toLowerCase(),
        )
      : [];
    return filtered.length > 0 ? filtered : DEFAULT_STAT_WEIGHT_PROFILES;
  }, [className]);

  const [weightProfileId, setWeightProfileId] = useState<string>(
    () => matchingProfiles[0]?.id || DEFAULT_STAT_WEIGHT_PROFILES[0].id,
  );
  const [sortByScore, setSortByScore] = useState(true);
  const [showWeightEditor, setShowWeightEditor] = useState(false);
  const [weightsDraft, setWeightsDraft] = useState<StatWeightsMap>(() => {
    const pid = matchingProfiles[0]?.id || DEFAULT_STAT_WEIGHT_PROFILES[0].id;
    const saved = loadSavedStatWeights(pid);
    if (saved) return saved;
    return (
      DEFAULT_STAT_WEIGHT_PROFILES.find((p) => p.id === pid)?.weights ||
      DEFAULT_STAT_WEIGHT_PROFILES[0].weights
    );
  });

  useEffect(() => {
    const saved = loadSavedStatWeights(weightProfileId);
    if (saved) {
      setWeightsDraft(saved);
    } else {
      const def = DEFAULT_STAT_WEIGHT_PROFILES.find(
        (p) => p.id === weightProfileId,
      );
      if (def) setWeightsDraft({ ...def.weights });
    }
  }, [weightProfileId]);

  const currentScore = useMemo(() => {
    if (!currentItem || currentItem.itemId <= 0) return 0;
    const st = parseItemTooltipStats(
      currentItem.tooltipLines || [],
      currentItem.enchantText || "",
    );
    return scoreItemWithWeights(st, weightsDraft);
  }, [currentItem, weightsDraft]);

  const scoredResults = useMemo(() => {
    const rows = results.map((hit) => {
      const st = parseItemTooltipStats(hit.tooltipLines || []);
      const score = scoreItemWithWeights(st, weightsDraft);
      const delta = Math.round((score - currentScore) * 10) / 10;
      return { hit, score, delta };
    });
    if (sortByScore) {
      rows.sort((a, b) => b.score - a.score || (b.hit.level || 0) - (a.hit.level || 0));
    }
    return rows;
  }, [results, weightsDraft, currentScore, sortByScore]);

  useEffect(() => {
    setEnchantDraft(currentItem?.enchantText || "");
  }, [slot, currentItem?.enchantText]);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    const timer = setTimeout(() => {
      sharedClient
        .searchCodex({
          q: query,
          kind: "item",
          flavor,
          slot: allSlotsFallback ? undefined : slot,
          limit: 40,
        })
        .then((res) => {
          if (!cancelled) {
            setResults(res.results || []);
            setLoading(false);
          }
        })
        .catch(() => {
          if (!cancelled) {
            setResults([]);
            setLoading(false);
          }
        });
    }, query.trim() ? 160 : 0);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [query, flavor, slot, allSlotsFallback]);

  const quickEnchants = QUICK_ENCHANTS_BY_SLOT[slot] || [];

  async function handlePickHit(hit: CodexSearchHit) {
    let tooltipLines = hit.tooltipLines || [];
    let equipLoc = hit.equipLoc || "";
    if (tooltipLines.length === 0) {
      try {
        const full = await sharedClient.getCodexItem(hit.id, flavor);
        tooltipLines = full.tooltipLines || [];
        equipLoc = full.equipLoc || equipLoc;
        primeCachedCodexItem(full);
      } catch {
        // keep search hit metadata if detail fetch unavailable
      }
    }
    const equipped: ArmoryEquippedItem = {
      slot,
      itemId: hit.id,
      name: hit.name,
      quality: hit.quality ?? 1,
      itemLevel: hit.level ?? 0,
      reqLevel: hit.reqLevel ?? 0,
      icon: hit.icon || "",
      equipLoc,
      typeLabel: hit.subtitle || "",
      subtypeLabel: "",
      enchantId: 0,
      enchantText: enchantDraft.trim(),
      tooltipLines,
    };
    primeEquipmentTooltipCache(flavor, [equipped]);
    onEquip(equipped);
    onClose();
  }

  return (
    <div
      className="lf-modal-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="lf-modal-card lf-armory-picker-modal">
        <div className="lf-armory-picker-head">
          <div className="lf-armory-picker-title">
            <WowIcon icon={currentItem?.icon || slotMeta.emptyIcon} size={32} />
            <div>
              <h3>Select {slotMeta.label}</h3>
              <span>
                Search Codex items by name or stat (e.g.{" "}
                <em>spell hit, stamina, crit</em>)
              </span>
            </div>
          </div>
          <button type="button" className="lf-btn-ghost lf-btn-xs" onClick={onClose}>
            ✕ Close
          </button>
        </div>

        {currentItem && currentItem.itemId > 0 ? (
          <div className="lf-armory-picker-current">
            <div className="lf-armory-picker-current-top">
              <div>
                <span className="lf-armory-picker-badge">Currently Equipped</span>
                <strong style={{ color: qualityHex(currentItem.quality) }}>
                  {currentItem.name}
                </strong>
              </div>
              <button
                type="button"
                className="lf-btn-ghost lf-btn-xs"
                onClick={() => {
                  onClearSlot(slot);
                  onClose();
                }}
              >
                Unequip Slot
              </button>
            </div>

            <div className="lf-armory-enchant-editor">
              <input
                type="text"
                value={enchantDraft}
                onChange={(e) => setEnchantDraft(e.target.value)}
                placeholder={`Optional ${slotMeta.shortLabel} Enchant or Gem (e.g. +30 Spell Power)`}
                className="lf-input"
              />
              <button
                type="button"
                className="lf-btn-primary lf-btn-xs"
                onClick={() => {
                  onUpdateEnchant(slot, enchantDraft.trim());
                  onClose();
                }}
              >
                Save Enchant
              </button>
            </div>
            {quickEnchants.length > 0 ? (
              <div className="lf-armory-quick-enchants">
                {quickEnchants.map((qe) => (
                  <button
                    key={qe}
                    type="button"
                    className={`lf-chip ${enchantDraft === qe ? "active" : ""}`}
                    onClick={() => {
                      setEnchantDraft(qe);
                      onUpdateEnchant(slot, qe);
                    }}
                  >
                    ✦ {qe}
                  </button>
                ))}
              </div>
            ) : null}
          </div>
        ) : (
          <div className="lf-armory-enchant-pre">
            <input
              type="text"
              value={enchantDraft}
              onChange={(e) => setEnchantDraft(e.target.value)}
              placeholder={`Optional ${slotMeta.shortLabel} Enchant to apply on equip (e.g. Crusader, +4 All Stats)`}
              className="lf-input"
            />
            {quickEnchants.length > 0 ? (
              <div className="lf-armory-quick-enchants">
                {quickEnchants.map((qe) => (
                  <button
                    key={qe}
                    type="button"
                    className={`lf-chip ${enchantDraft === qe ? "active" : ""}`}
                    onClick={() => setEnchantDraft(qe)}
                  >
                    ✦ {qe}
                  </button>
                ))}
              </div>
            ) : null}
          </div>
        )}

        <div className="lf-armory-picker-searchbar">
          <input
            type="search"
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={`Search ${slotMeta.label} items in Codex...`}
            className="lf-input"
          />
          <label className="lf-armory-picker-toggle">
            <input
              type="checkbox"
              checked={allSlotsFallback}
              onChange={(e) => setAllSlotsFallback(e.target.checked)}
            />
            <span>All item slots</span>
          </label>
        </div>

        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 8,
            flexWrap: "wrap",
            padding: "6px 10px",
            borderRadius: 8,
            background: "rgba(255,255,255,0.025)",
            border: "1px solid var(--border)",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
            <span className="meta" style={{ fontWeight: 700 }}>
              Stat Weights:
            </span>
            <select
              className="lf-input"
              style={{ height: 28, fontSize: 12, padding: "0 8px" }}
              value={weightProfileId}
              onChange={(e) => setWeightProfileId(e.target.value)}
            >
              {matchingProfiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.className} — {p.label}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="lf-btn-ghost lf-btn-xs"
              onClick={() => setShowWeightEditor((v) => !v)}
            >
              {showWeightEditor ? "Hide Weights" : "Edit Weights"}
            </button>
          </div>
          <label className="lf-armory-picker-toggle">
            <input
              type="checkbox"
              checked={sortByScore}
              onChange={(e) => setSortByScore(e.target.checked)}
            />
            <span>Sort by Upgrade Score</span>
          </label>
        </div>

        {showWeightEditor && (
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fill, minmax(110px, 1fr))",
              gap: 6,
              padding: "8px 10px",
              borderRadius: 8,
              background: "rgba(0,0,0,0.28)",
              border: "1px solid var(--border)",
            }}
          >
            {STAT_WEIGHT_LABELS.map(({ key, short }) => (
              <label
                key={key}
                style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 4, fontSize: 11 }}
              >
                <span className="meta">{short}</span>
                <input
                  type="number"
                  step="0.1"
                  className="lf-input"
                  style={{ width: 54, height: 24, fontSize: 11, padding: "0 4px" }}
                  value={weightsDraft[key]}
                  onChange={(e) => {
                    const next = {
                      ...weightsDraft,
                      [key]: parseFloat(e.target.value) || 0,
                    };
                    setWeightsDraft(next);
                    saveCustomStatWeights(weightProfileId, next);
                  }}
                />
              </label>
            ))}
          </div>
        )}

        <div className="lf-armory-picker-results">
          {loading ? (
            <div className="lf-armory-empty-box">Searching Codex items...</div>
          ) : scoredResults.length === 0 ? (
            <div className="lf-armory-empty-box">
              No matching {allSlotsFallback ? "" : `${slotMeta.label} `}items found
              in this flavor&apos;s Codex yet.
              {!allSlotsFallback ? (
                <div style={{ marginTop: 8 }}>
                  <button
                    type="button"
                    className="lf-btn-ghost lf-btn-xs"
                    onClick={() => setAllSlotsFallback(true)}
                  >
                    Search across all item types
                  </button>
                </div>
              ) : null}
            </div>
          ) : (
            scoredResults.map(({ hit, score, delta }) => (
              <div key={`${hit.flavor}:${hit.id}`} className="lf-armory-picker-row">
                <WowItemTrigger
                  itemId={hit.id}
                  flavor={flavor}
                  seed={{
                    name: hit.name,
                    quality: hit.quality,
                    icon: hit.icon,
                    itemLevel: hit.level,
                    reqLevel: hit.reqLevel,
                    equipLoc: hit.equipLoc,
                  }}
                  className="lf-armory-picker-item"
                >
                  <div
                    className="lf-armory-picker-item-inner"
                    onClick={() => void handlePickHit(hit)}
                  >
                    <WowIcon
                      icon={hit.icon}
                      quality={hit.quality}
                      size={34}
                      alt={hit.name}
                    />
                    <div className="lf-armory-picker-item-meta">
                      <strong style={{ color: qualityHex(hit.quality) }}>
                        {hit.name}
                      </strong>
                      <span>
                        {hit.level > 0 ? `iLvl ${hit.level} · ` : ""}
                        {hit.reqLevel > 0 ? `Req Lv ${hit.reqLevel} · ` : ""}
                        {equipLocLabel(hit.equipLoc) || hit.subtitle}
                      </span>
                      {hit.matchedLine ? (
                        <em className="lf-armory-picker-matched">
                          {hit.matchedLine}
                        </em>
                      ) : null}
                    </div>
                  </div>
                </WowItemTrigger>
                {(score > 0 || currentScore > 0) && (
                  <span
                    className="lf-codex-chip"
                    style={{
                      fontWeight: 700,
                      color:
                        delta > 0.1
                          ? "#4ade80"
                          : delta < -0.1
                            ? "#f87171"
                            : "var(--muted)",
                    }}
                    title={`Score ${score} vs current slot ${currentScore}`}
                  >
                    {currentScore > 0
                      ? `${delta > 0 ? "+" : ""}${delta}`
                      : `Score ${score}`}
                  </span>
                )}
                <button
                  type="button"
                  className="lf-btn-primary lf-btn-xs"
                  onClick={() => void handlePickHit(hit)}
                >
                  Equip
                </button>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

// ============================================================================
// Main Unified Armory & Standalone Gear / Talent Planner View
// ============================================================================

export function ArmoryView({
  flavor: rawFlavor,
  mode = "hub",
  initialCharacter = null,
  characterRealm,
  characterName,
  initialBuild = null,
  buildCode,
  initialPlannerSeed = null,
  initialPlannerClass,
  initialSheetTab,
  onPlannerClassChange,
  onSheetTabChange,
  authUser = null,
  hasBnetProfileScope,
  onRequestSignIn,
  onRequestBnetProfileScope,
  onFlavorChange,
  onNavigateCharacter,
  onNavigateBuild,
  onNavigatePlanner,
  onNavigateHub,
  onNavigateCharacterLogs,
  onNavigateCodexItem,
  onCharactersSynced,
}: ArmoryViewProps) {
  const flavor = normalizeGameFlavor(rawFlavor);
  const flavorInfo =
    GAME_FLAVORS.find((f) => f.id === flavor) || GAME_FLAVORS[0];

  const [copiedMsg, setCopiedMsg] = useState<string | null>(null);

  // Hub state
  const [myChars, setMyChars] = useState<ArmoryCharacterSummary[]>([]);
  const [myCharsScope, setMyCharsScope] = useState<string>("all");
  const [publicChars, setPublicChars] = useState<ArmoryCharacterSummary[]>([]);
  const [communityBuilds, setCommunityBuilds] = useState<ArmoryBuildSummary[]>([]);
  const [myBuilds, setMyBuilds] = useState<ArmoryBuildSummary[]>([]);
  const [charQuery, setCharQuery] = useState("");
  const [classFilter, setClassFilter] = useState("");
  const [hubLoading, setHubLoading] = useState(false);
  const [syncingBnet, setSyncingBnet] = useState(false);
  const [syncNotice, setSyncNotice] = useState<string | null>(null);

  // Character detail state
  const [charDetail, setCharDetail] = useState<ArmoryCharacterDetail | null>(
    initialCharacter,
  );
  const [charLoading, setCharLoading] = useState(false);
  const [charErr, setCharErr] = useState<string | null>(null);

  // Shared build detail state
  const [buildDetail, setBuildDetail] = useState<ArmoryBuildDetail | null>(
    initialBuild,
  );
  const [buildLoading, setBuildLoading] = useState(false);
  const [buildErr, setBuildErr] = useState<string | null>(null);

  // Standalone Gear & Talent Planner state
  const availClasses = useMemo(() => classesForFlavor(flavor), [flavor]);
  const availRaces = useMemo(() => racesForFlavor(flavor), [flavor]);

  const resolveClassName = (raw?: string | null): string | null => {
    if (!raw) return null;
    const low = raw.trim().toLowerCase();
    const match = availClasses.find((c) => c.name.toLowerCase() === low);
    return match ? match.name : null;
  };
  const resolvedInitialClass =
    resolveClassName(initialPlannerClass) ||
    resolveClassName(initialPlannerSeed?.className) ||
    "Warrior";

  const [planCode, setPlanCode] = useState<string | null>(
    initialPlannerSeed?.code ?? null,
  );
  const [planTitle, setPlanTitle] = useState(
    initialPlannerSeed?.title || "Custom Gear & Talent Build",
  );
  const [planNotes, setPlanNotes] = useState(initialPlannerSeed?.notes || "");
  const [planClass, setPlanClass] = useState(resolvedInitialClass);
  const [planRace, setPlanRace] = useState(
    initialPlannerSeed?.race || availRaces[0]?.name || "Human",
  );
  const [planLevel, setPlanLevel] = useState(
    initialPlannerSeed?.level || defaultMaxLevelForFlavor(flavor),
  );
  const [planEquipment, setPlanEquipment] = useState<ArmoryEquippedItem[]>(
    initialPlannerSeed?.equipment || [],
  );
  const [planTalents, setPlanTalents] = useState<ArmoryTalentsPayload>(() =>
    initialPlannerSeed?.talents
      ? normalizeTalentsForClass(resolvedInitialClass, initialPlannerSeed.talents)
      : buildEmptyTalentsForClass(resolvedInitialClass),
  );
  const [activePickerSlot, setActivePickerSlot] = useState<number | null>(null);
  const [sheetTab, setSheetTabState] = useState<ArmorySheetTab>(
    initialSheetTab || "equipment",
  );
  const setSheetTab = (next: ArmorySheetTab) => {
    setSheetTabState(next);
    onSheetTabChange?.(next);
  };
  const [savingBuild, setSavingBuild] = useState(false);
  const [savedShareUrl, setSavedShareUrl] = useState<string | null>(null);
  const [saveErr, setSaveErr] = useState<string | null>(null);

  useEffect(() => {
    if (mode === "character") {
      setSheetTab("equipment");
    } else if (mode === "build" && buildDetail) {
      const tSpent = (buildDetail.talents?.trees || []).reduce(
        (s, t) => s + (t.points || 0),
        0,
      );
      const lSpent = (buildDetail.talents?.legacyTrees || []).reduce(
        (s, t) => s + (t.points || 0),
        0,
      );
      if (buildDetail.equipment.length === 0 && (tSpent > 0 || lSpent > 0)) {
        setSheetTab(tSpent > 0 ? "talents" : "legacy");
      } else {
        setSheetTab("equipment");
      }
    }
  }, [mode, characterRealm, characterName, buildDetail?.code]);

  useEffect(() => {
    if (mode === "planner" && flavor !== "forever" && sheetTab === "legacy") {
      setSheetTab("talents");
    }
  }, [mode, flavor, sheetTab]);

  // Sync planner class when URL ?class= param changes
  useEffect(() => {
    if (mode !== "planner") return;
    const next = resolveClassName(initialPlannerClass);
    if (next && next !== planClass) {
      setPlanClass(next);
      setPlanTalents((prev) => ({
        ...buildEmptyTalentsForClass(next),
        legacyTrees: prev.legacyTrees ?? buildEmptyLegacyTrees(),
        legacySummary: prev.legacySummary ?? "0 / 0 / 0",
        legacyOrder: prev.legacyOrder ?? [],
      }));
    }
  }, [mode, initialPlannerClass, availClasses]);

  // Sync sheet tab when URL ?tab= param changes
  useEffect(() => {
    if (mode !== "planner" || !initialSheetTab) return;
    if (initialSheetTab !== sheetTab) {
      setSheetTabState(initialSheetTab);
    }
  }, [mode, initialSheetTab]);

  // Re-seed planner whenever `initialPlannerSeed` changes (e.g. "Clone to Planner" clicked)
  useEffect(() => {
    if (!initialPlannerSeed) return;
    const cls = initialPlannerSeed.className || "Warrior";
    setPlanCode(initialPlannerSeed.code ?? null);
    setPlanTitle(
      initialPlannerSeed.title || `${cls} Gear & Talent Build`,
    );
    setPlanNotes(initialPlannerSeed.notes || "");
    setPlanClass(cls);
    setPlanRace(
      initialPlannerSeed.race ||
        racesForFlavor(initialPlannerSeed.flavor || flavor)[0]?.name ||
        "Human",
    );
    setPlanLevel(
      initialPlannerSeed.level ||
        defaultMaxLevelForFlavor(initialPlannerSeed.flavor || flavor),
    );
    setPlanEquipment(initialPlannerSeed.equipment || []);
    setPlanTalents(
      initialPlannerSeed.talents
        ? normalizeTalentsForClass(cls, initialPlannerSeed.talents)
        : buildEmptyTalentsForClass(cls),
    );
    setSavedShareUrl(null);
    setSaveErr(null);
  }, [initialPlannerSeed]);

  // Load Hub data
  useEffect(() => {
    if (mode !== "hub") return;
    let cancelled = false;
    setHubLoading(true);

    const timer = setTimeout(() => {
      const pPublic = sharedClient
        .listArmoryCharacters({
          flavor,
          q: charQuery,
          className: classFilter,
          limit: 36,
        })
        .catch(() => ({ characters: [] }));
      const pBuilds = sharedClient
        .listArmoryBuilds({
          flavor,
          className: classFilter,
          scope: "all",
          q: charQuery,
          limit: 18,
        })
        .catch(() => ({ builds: [] }));
      const pMineChars = authUser
        ? sharedClient
            .getMyArmoryCharacters()
            .catch(() => ({ characters: [], hasBnetProfileScope: false }))
        : Promise.resolve({ characters: [], hasBnetProfileScope: false });
      const pMineBuilds = authUser
        ? sharedClient
            .listArmoryBuilds({ scope: "mine", limit: 12 })
            .catch(() => ({ builds: [] }))
        : Promise.resolve({ builds: [] });

      void Promise.all([pPublic, pBuilds, pMineChars, pMineBuilds]).then(
        ([pubRes, bRes, myCharRes, myBRes]) => {
          if (cancelled) return;
          setPublicChars(pubRes.characters || []);
          setCommunityBuilds(bRes.builds || []);
          setMyChars(myCharRes.characters || []);
          setMyBuilds(myBRes.builds || []);
          setHubLoading(false);
        },
      );
    }, charQuery.trim() ? 150 : 0);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [mode, flavor, charQuery, classFilter, authUser?.id]);

  // Sync SSR / client fetch for Character Profile mode
  useEffect(() => {
    if (mode !== "character") return;
    if (
      initialCharacter &&
      characterName &&
      initialCharacter.name.toLowerCase() === characterName.toLowerCase()
    ) {
      setCharDetail(initialCharacter);
      setCharErr(null);
      primeEquipmentTooltipCache(
        initialCharacter.flavor,
        initialCharacter.equipment,
      );
      return;
    }
    if (!characterRealm || !characterName) return;
    let cancelled = false;
    setCharLoading(true);
    setCharErr(null);
    sharedClient
      .getArmoryCharacter(characterRealm, characterName, flavor)
      .then((res) => {
        if (cancelled) return;
        setCharDetail(res);
        primeEquipmentTooltipCache(res.flavor, res.equipment);
        setCharLoading(false);
      })
      .catch((e) => {
        if (cancelled) return;
        setCharErr(e instanceof Error ? e.message : String(e));
        setCharLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [mode, characterRealm, characterName, flavor, initialCharacter]);

  // Sync SSR / client fetch for Public Shared Build mode
  useEffect(() => {
    if (mode !== "build") return;
    if (initialBuild && (!buildCode || initialBuild.code === buildCode)) {
      setBuildDetail(initialBuild);
      setBuildErr(null);
      primeEquipmentTooltipCache(initialBuild.flavor, initialBuild.equipment);
      return;
    }
    if (!buildCode) return;
    let cancelled = false;
    setBuildLoading(true);
    setBuildErr(null);
    sharedClient
      .getArmoryBuild(buildCode)
      .then((res) => {
        if (cancelled) return;
        setBuildDetail(res);
        primeEquipmentTooltipCache(res.flavor, res.equipment);
        setBuildLoading(false);
      })
      .catch((e) => {
        if (cancelled) return;
        setBuildErr(e instanceof Error ? e.message : String(e));
        setBuildLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [mode, buildCode, initialBuild]);

  const plannerEquipmentMap = useMemo(() => {
    const m = new Map<number, ArmoryEquippedItem>();
    for (const e of planEquipment) m.set(e.slot, e);
    return m;
  }, [planEquipment]);

  const plannerStats = useMemo(
    () =>
      computePlannerStats({
        className: planClass,
        level: planLevel,
        equipment: planEquipment,
        talents: planTalents,
      }),
    [planClass, planLevel, planEquipment, planTalents],
  );

  const plannerAvgIlvl = useMemo(
    () => computeAverageItemLevel(planEquipment),
    [planEquipment],
  );

  function copyPublicUrl(relPath: string, label = "Public Armory link copied!") {
    const fullUrl = `${publicOrigin()}${relPath}`;
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(fullUrl);
    }
    setCopiedMsg(label);
    setTimeout(() => setCopiedMsg(null), 2800);
  }

  async function handleSyncBattleNet() {
    if (!authUser) {
      onRequestSignIn?.();
      return;
    }
    if (hasBnetProfileScope === false && onRequestBnetProfileScope) {
      onRequestBnetProfileScope();
      return;
    }
    setSyncingBnet(true);
    setSyncNotice(null);
    try {
      const res = await sharedClient.syncBnetCharacters();
      if (res.requiresReauth) {
        (onRequestBnetProfileScope ?? onRequestSignIn)?.();
        return;
      }
      if (res.characters) {
        setMyChars(res.characters);
        onCharactersSynced?.(res.characters);
      }
      const foreverCount = (res.characters || []).filter(
        (c) => c.flavor === "forever",
      ).length;
      setSyncNotice(
        res.syncedCount > 0
          ? `Synced ${res.syncedCount} character${res.syncedCount === 1 ? "" : "s"} from Battle.net${foreverCount > 0 ? ` (${foreverCount} WoW Forever)` : ""}!`
          : "Battle.net sync complete (0 characters returned across WoW Forever, Classic & Retail).",
      );
    } catch (e) {
      setSyncNotice(e instanceof Error ? e.message : String(e));
    } finally {
      setSyncingBnet(false);
    }
  }

  async function handlePublishPlannerBuild() {
    if (!planTitle.trim()) {
      setSaveErr("Enter a title for your build before saving.");
      return;
    }
    setSavingBuild(true);
    setSaveErr(null);
    try {
      const raceObj = availRaces.find((r) => r.name === planRace);
      const saved = await sharedClient.saveArmoryBuild({
        code: planCode,
        flavor,
        title: planTitle.trim(),
        notes: planNotes.trim(),
        className: planClass,
        race: planRace,
        faction: raceObj?.faction || "",
        level: planLevel,
        equipment: planEquipment,
        talents: planTalents,
        stats: plannerStats,
      });
      setPlanCode(saved.code);
      const rel = buildPublicArmoryBuildPath(saved.flavor, saved.code);
      const fullUrl = `${publicOrigin()}${rel}`;
      setSavedShareUrl(fullUrl);
      copyPublicUrl(rel, "Build saved & public share link copied!");
    } catch (e) {
      setSaveErr(e instanceof Error ? e.message : String(e));
    } finally {
      setSavingBuild(false);
    }
  }

  // ==========================================================================
  // Render Mode 1: Public Character Armory Profile
  // ==========================================================================
  if (mode === "character") {
    if (charLoading && !charDetail) {
      return (
        <div className="lf-armory-wrap">
          <div className="lf-armory-empty-box">Loading Character Armory...</div>
        </div>
      );
    }
    if (charErr || !charDetail) {
      return (
        <div className="lf-armory-wrap">
          <div className="lf-armory-empty-box">
            <h3>Character Armory Not Found</h3>
            <p>
              {charErr ||
                "This character has not been synced to the LiteForge Armory yet."}
            </p>
            <div className="lf-armory-hero-actions" style={{ justifyContent: "center", marginTop: 14 }}>
              <button
                type="button"
                className="lf-btn-ghost"
                onClick={() => onNavigateHub?.(flavor)}
              >
                ← Back to Armory Directory
              </button>
              <button
                type="button"
                className="lf-btn-primary"
                onClick={() => onNavigatePlanner?.(flavor, null)}
              >
                ⚒ Open Standalone Gear & Talent Planner
              </button>
            </div>
          </div>
        </div>
      );
    }

    const clsColor = wowClassColor(charDetail.className);
    const eqMap = new Map<number, ArmoryEquippedItem>();
    for (const eq of charDetail.equipment) eqMap.set(eq.slot, eq);

    const displayStats =
      charDetail.stats.health > 0 ||
      charDetail.stats.stamina > 0 ||
      charDetail.stats.armor > 0
        ? charDetail.stats
        : computePlannerStats({
            className: charDetail.className,
            level: charDetail.level,
            equipment: charDetail.equipment,
            talents: charDetail.talents,
          });
    const isEstimatedStats =
      charDetail.stats.health <= 0 && charDetail.stats.stamina <= 0;
    const sharePath = buildPublicCharacterArmoryPath(
      charDetail.flavor,
      charDetail.realmSlug,
      charDetail.name,
    );

    return (
      <div className="lf-armory-wrap">
        <div className="lf-armory-Subnav-row">
          <button
            type="button"
            className="lf-btn-ghost lf-btn-xs"
            onClick={() => onNavigateHub?.(charDetail.flavor)}
          >
            ← Armory Directory
          </button>
          {copiedMsg ? (
            <span className="lf-armory-copied-toast">✓ {copiedMsg}</span>
          ) : null}
        </div>

        <header
          className="lf-armory-char-banner"
          style={{ borderColor: `${clsColor}44` }}
        >
          <div className="lf-armory-char-identity">
            {charDetail.avatarUrl ? (
              <img
                src={charDetail.avatarUrl}
                alt={charDetail.name}
                className="lf-armory-banner-avatar"
                style={{ borderColor: clsColor }}
              />
            ) : (
              <WowIcon
                icon={`classicon_${charDetail.className.toLowerCase().replace(/\s+/g, "")}`}
                size={52}
                alt={charDetail.className}
              />
            )}
            <div>
              <div className="lf-armory-char-title-row">
                <h1 style={{ color: clsColor }}>{charDetail.name}</h1>
                {charDetail.title ? (
                  <span className="lf-armory-char-honorific">
                    {charDetail.title}
                  </span>
                ) : null}
                {charDetail.avgItemLevel > 0 ? (
                  <span className="lf-armory-ilvl-badge">
                    iLvl {charDetail.avgItemLevel}
                  </span>
                ) : null}
              </div>
              {charDetail.guildName ? (
                <div className="lf-armory-char-guild">
                  &lt;{charDetail.guildName}&gt;
                </div>
              ) : null}
              <div className="lf-armory-char-sub">
                <span>
                  Level {charDetail.level} {charDetail.race}{" "}
                  <strong style={{ color: clsColor }}>
                    {charDetail.className}
                  </strong>
                </span>
                {charDetail.specName || charDetail.talentSummary ? (
                  <span>
                    · {charDetail.specName}{" "}
                    {charDetail.talentSummary
                      ? `(${charDetail.talentSummary})`
                      : ""}
                  </span>
                ) : null}
                <span>
                  · {charDetail.realm} (
                  {GAME_FLAVORS.find((f) => f.id === charDetail.flavor)
                    ?.shortLabel || charDetail.flavor}
                  )
                </span>
                <span>
                  · Synced {formatRelativeTime(charDetail.syncedAt)} via{" "}
                  {charDetail.source === "bnet"
                    ? "Battle.net"
                    : "LiteForge Companion"}
                </span>
              </div>
            </div>
          </div>

          <div className="lf-armory-char-actions">
            <button
              type="button"
              className="lf-btn-primary"
              onClick={() => copyPublicUrl(sharePath)}
            >
              🔗 Copy Public Armory Link
            </button>
            <button
              type="button"
              className="lf-btn-ghost"
              onClick={() =>
                onNavigatePlanner?.(charDetail.flavor, {
                  flavor: charDetail.flavor,
                  title: `${charDetail.name} (${charDetail.realm}) — Upgrade Plan`,
                  notes: `Cloned from ${charDetail.name} on ${charDetail.realm}.`,
                  className: charDetail.className || "Warrior",
                  race: charDetail.race || "Human",
                  faction: charDetail.faction || "",
                  level: charDetail.level || 60,
                  equipment: charDetail.equipment,
                  talents: charDetail.talents,
                })
              }
            >
              ⚒ Clone to Gear & Talent Planner
            </button>
            {onNavigateCharacterLogs ? (
              <button
                type="button"
                className="lf-btn-ghost"
                onClick={() =>
                  onNavigateCharacterLogs(
                    charDetail.flavor,
                    charDetail.realmSlug || charDetail.realm,
                    charDetail.name,
                  )
                }
              >
                ⚔ Raid Logs
              </button>
            ) : null}
          </div>
        </header>

        {(() => {
          const charClass = charDetail.className || "Warrior";
          const normTalents = normalizeTalentsForClass(
            charClass,
            charDetail.talents,
          );
          const classDefs =
            CLASS_TALENT_TREES[charClass] || CLASS_TALENT_TREES.Warrior;
          const tSpent = normTalents.trees.reduce(
            (s, t) => s + (t.points || 0),
            0,
          );
          const tMax = maxTalentPointsForLevel(
            charDetail.level || 60,
            charDetail.flavor,
          );
          const legNorm = normalizeLegacyTrees(
            normTalents.legacyTrees,
            normTalents.legacyOrder,
          );
          const showLegacy =
            charDetail.flavor === "forever" || legNorm.legacySpent > 0;
          const curTab: ArmorySheetTab =
            sheetTab === "legacy" && !showLegacy ? "talents" : sheetTab;

          return (
            <>
              <WowSheetTabBar
                activeTab={curTab}
                onSelectTab={setSheetTab}
                equippedCount={charDetail.equipment.length}
                avgItemLevel={charDetail.avgItemLevel}
                talentSpecName={normTalents.specName}
                talentSummary={normTalents.summary}
                talentSpent={tSpent}
                talentMax={tMax}
                showLegacy={showLegacy}
                legacySummary={legNorm.legacySummary}
                legacySpent={legNorm.legacySpent}
                showUpgrades
                accentColor={clsColor}
              />

              {curTab === "upgrades" ? (
                <UpgradeChecklistSection
                  charDetail={charDetail}
                  onNavigateCodexItem={onNavigateCodexItem}
                  onNavigateBuild={onNavigateBuild}
                />
              ) : curTab === "equipment" ? (
                <>
                  <div className="lf-armory-paperdoll-grid">
                    <div className="lf-armory-slot-col">
                      {ARMORY_LEFT_SLOTS.map((m) => (
                        <PaperdollSlotCard
                          key={m.slot}
                          meta={m}
                          item={eqMap.get(m.slot)}
                          flavor={charDetail.flavor}
                          side="left"
                          onOpenCodexItem={(id) =>
                            onNavigateCodexItem?.(charDetail.flavor, id)
                          }
                        />
                      ))}
                    </div>

                    <ArmoryStatsSheet
                      className={charClass}
                      race={charDetail.race}
                      level={charDetail.level}
                      avgItemLevel={charDetail.avgItemLevel}
                      stats={displayStats}
                      professions={charDetail.professions}
                      renderUrl={charDetail.renderUrl}
                      avatarUrl={charDetail.avatarUrl}
                      isCalculated={isEstimatedStats}
                    />

                    <div className="lf-armory-slot-col">
                      {ARMORY_RIGHT_SLOTS.map((m) => (
                        <PaperdollSlotCard
                          key={m.slot}
                          meta={m}
                          item={eqMap.get(m.slot)}
                          flavor={charDetail.flavor}
                          side="right"
                          onOpenCodexItem={(id) =>
                            onNavigateCodexItem?.(charDetail.flavor, id)
                          }
                        />
                      ))}
                    </div>
                  </div>

                  <div className="lf-armory-weapons-row">
                    {ARMORY_WEAPON_SLOTS.map((m) => (
                      <PaperdollSlotCard
                        key={m.slot}
                        meta={m}
                        item={eqMap.get(m.slot)}
                        flavor={charDetail.flavor}
                        side="weapon"
                        onOpenCodexItem={(id) =>
                          onNavigateCodexItem?.(charDetail.flavor, id)
                        }
                      />
                    ))}
                  </div>

                  <ArmoryReputationsAndPvpPanel
                    pvp={charDetail.pvp}
                    reputations={charDetail.reputations}
                  />

                  <CharacterHubTabs
                    flavor={charDetail.flavor}
                    realmSlug={charDetail.realmSlug}
                    characterName={charDetail.name}
                    className={charDetail.className}
                    onOpenCodexItem={(id) =>
                      onNavigateCodexItem?.(charDetail.flavor, id)
                    }
                  />

                  <CharacterBossKillsCard
                    realm={charDetail.realmSlug || charDetail.realm}
                    name={charDetail.name}
                    flavor={charDetail.flavor}
                  />
                </>
              ) : curTab === "legacy" && showLegacy ? (
                <WowTabbedTalentFrame
                  system="legacy"
                  frameTitle="WoW Forever Legacy Perks"
                  frameSubtitle="Account-wide Legacy progression perks · Capped at 16 points per character"
                  accentColor="#d4a853"
                  treeDefs={FOREVER_LEGACY_TREES}
                  allocations={legNorm.legacyTrees}
                  order={legNorm.legacyOrder}
                  maxPoints={FOREVER_LEGACY_MAX_POINTS}
                  firstPointLevel={1}
                  presets={FOREVER_LEGACY_PRESETS}
                  editable={false}
                />
              ) : (
                <WowTabbedTalentFrame
                  system="class"
                  frameTitle={`${charClass} Talents`}
                  frameSubtitle={
                    tSpent > 0
                      ? `${tSpent} talent points allocated at Level ${charDetail.level || 60}`
                      : `${charClass} specialization trees`
                  }
                  accentColor={clsColor}
                  treeDefs={classDefs}
                  allocations={normTalents.trees}
                  order={normTalents.pointOrder || []}
                  maxPoints={tMax}
                  firstPointLevel={10}
                  presets={CLASS_TALENT_PRESETS[charClass] || []}
                  editable={false}
                />
              )}
            </>
          );
        })()}
      </div>
    );
  }

  // ==========================================================================
  // Render Mode 2: Public Shared Build View (`/{-$flavor}/armory/build/$code`)
  // ==========================================================================
  if (mode === "build") {
    if (buildLoading && !buildDetail) {
      return (
        <div className="lf-armory-wrap">
          <div className="lf-armory-empty-box">Loading Shared Armory Build...</div>
        </div>
      );
    }
    if (buildErr || !buildDetail) {
      return (
        <div className="lf-armory-wrap">
          <div className="lf-armory-empty-box">
            <h3>Shared Build Not Found</h3>
            <p>{buildErr || "This Armory planner link does not exist."}</p>
            <div className="lf-armory-hero-actions" style={{ justifyContent: "center", marginTop: 14 }}>
              <button
                type="button"
                className="lf-btn-primary"
                onClick={() => onNavigatePlanner?.(flavor, null)}
              >
                ⚒ Create a Gear & Talent Build
              </button>
            </div>
          </div>
        </div>
      );
    }

    const clsColor = wowClassColor(buildDetail.className);
    const eqMap = new Map<number, ArmoryEquippedItem>();
    for (const eq of buildDetail.equipment) eqMap.set(eq.slot, eq);
    const displayStats =
      buildDetail.stats.health > 0
        ? buildDetail.stats
        : computePlannerStats({
            className: buildDetail.className,
            level: buildDetail.level,
            equipment: buildDetail.equipment,
            talents: buildDetail.talents,
          });
    const sharePath = buildPublicArmoryBuildPath(
      buildDetail.flavor,
      buildDetail.code,
    );

    return (
      <div className="lf-armory-wrap">
        <div className="lf-armory-Subnav-row">
          <button
            type="button"
            className="lf-btn-ghost lf-btn-xs"
            onClick={() => onNavigateHub?.(buildDetail.flavor)}
          >
            ← Armory & Builds
          </button>
          {copiedMsg ? (
            <span className="lf-armory-copied-toast">✓ {copiedMsg}</span>
          ) : null}
        </div>

        <header
          className="lf-armory-char-banner"
          style={{ borderColor: `${clsColor}44` }}
        >
          <div className="lf-armory-char-identity">
            <WowIcon
              icon={`classicon_${buildDetail.className.toLowerCase().replace(/\s+/g, "")}`}
              size={52}
              alt={buildDetail.className}
            />
            <div>
              <div className="lf-armory-char-title-row">
                <h1 style={{ color: clsColor }}>{buildDetail.title}</h1>
                {buildDetail.avgItemLevel > 0 ? (
                  <span className="lf-armory-ilvl-badge">
                    Avg iLvl {buildDetail.avgItemLevel}
                  </span>
                ) : null}
              </div>
              <div className="lf-armory-char-sub">
                <span>
                  Level {buildDetail.level} {buildDetail.race}{" "}
                  <strong style={{ color: clsColor }}>
                    {buildDetail.className}
                  </strong>
                </span>
                {buildDetail.specName || buildDetail.talentSummary ? (
                  <span>
                    · {buildDetail.specName}{" "}
                    {buildDetail.talentSummary
                      ? `(${buildDetail.talentSummary})`
                      : ""}
                  </span>
                ) : null}
                {buildDetail.talents?.legacySummary &&
                (buildDetail.talents?.legacyTrees || []).some(
                  (t) => (t.points || 0) > 0,
                ) ? (
                  <span>
                    · Legacy ({buildDetail.talents.legacySummary})
                  </span>
                ) : null}
                <span>
                  · Shared by{" "}
                  <strong>{formatPublicHandle(buildDetail.authorName)}</strong>
                </span>
                <span>· {buildDetail.views} views</span>
              </div>
              {buildDetail.notes ? (
                <p className="lf-armory-build-notes">{buildDetail.notes}</p>
              ) : null}
            </div>
          </div>

          <div className="lf-armory-char-actions">
            <button
              type="button"
              className="lf-btn-primary"
              onClick={() => copyPublicUrl(sharePath, "Public build link copied!")}
            >
              🔗 Copy Public Build Link
            </button>
            <button
              type="button"
              className="lf-btn-ghost"
              onClick={() =>
                onNavigatePlanner?.(buildDetail.flavor, {
                  code: buildDetail.isOwner ? buildDetail.code : null,
                  flavor: buildDetail.flavor,
                  title: buildDetail.isOwner
                    ? buildDetail.title
                    : `${buildDetail.title} (Fork)`,
                  notes: buildDetail.notes,
                  className: buildDetail.className,
                  race: buildDetail.race,
                  faction: buildDetail.faction,
                  level: buildDetail.level,
                  equipment: buildDetail.equipment,
                  talents: buildDetail.talents,
                })
              }
            >
              {buildDetail.isOwner
                ? "✎ Edit Build in Planner"
                : "⚒ Fork / Customize in Planner"}
            </button>
          </div>
        </header>

        {(() => {
          const bClass = buildDetail.className || "Warrior";
          const normTalents = normalizeTalentsForClass(
            bClass,
            buildDetail.talents,
          );
          const classDefs =
            CLASS_TALENT_TREES[bClass] || CLASS_TALENT_TREES.Warrior;
          const tSpent = normTalents.trees.reduce(
            (s, t) => s + (t.points || 0),
            0,
          );
          const tMax = maxTalentPointsForLevel(
            buildDetail.level || 60,
            buildDetail.flavor,
          );
          const legNorm = normalizeLegacyTrees(
            normTalents.legacyTrees,
            normTalents.legacyOrder,
          );
          const showLegacy =
            buildDetail.flavor === "forever" || legNorm.legacySpent > 0;
          const curTab: ArmorySheetTab =
            sheetTab === "legacy" && !showLegacy ? "talents" : sheetTab;

          return (
            <>
              <WowSheetTabBar
                activeTab={curTab}
                onSelectTab={setSheetTab}
                equippedCount={buildDetail.equipment.length}
                avgItemLevel={buildDetail.avgItemLevel}
                talentSpecName={normTalents.specName}
                talentSummary={normTalents.summary}
                talentSpent={tSpent}
                talentMax={tMax}
                showLegacy={showLegacy}
                legacySummary={legNorm.legacySummary}
                legacySpent={legNorm.legacySpent}
                accentColor={clsColor}
              />

              {curTab === "equipment" ? (
                <>
                  <div className="lf-armory-paperdoll-grid">
                    <div className="lf-armory-slot-col">
                      {ARMORY_LEFT_SLOTS.map((m) => (
                        <PaperdollSlotCard
                          key={m.slot}
                          meta={m}
                          item={eqMap.get(m.slot)}
                          flavor={buildDetail.flavor}
                          side="left"
                          onOpenCodexItem={(id) =>
                            onNavigateCodexItem?.(buildDetail.flavor, id)
                          }
                        />
                      ))}
                    </div>

                    <ArmoryStatsSheet
                      className={buildDetail.className}
                      race={buildDetail.race}
                      level={buildDetail.level}
                      avgItemLevel={buildDetail.avgItemLevel}
                      stats={displayStats}
                      isCalculated
                    />

                    <div className="lf-armory-slot-col">
                      {ARMORY_RIGHT_SLOTS.map((m) => (
                        <PaperdollSlotCard
                          key={m.slot}
                          meta={m}
                          item={eqMap.get(m.slot)}
                          flavor={buildDetail.flavor}
                          side="right"
                          onOpenCodexItem={(id) =>
                            onNavigateCodexItem?.(buildDetail.flavor, id)
                          }
                        />
                      ))}
                    </div>
                  </div>

                  <div className="lf-armory-weapons-row">
                    {ARMORY_WEAPON_SLOTS.map((m) => (
                      <PaperdollSlotCard
                        key={m.slot}
                        meta={m}
                        item={eqMap.get(m.slot)}
                        flavor={buildDetail.flavor}
                        side="weapon"
                        onOpenCodexItem={(id) =>
                          onNavigateCodexItem?.(buildDetail.flavor, id)
                        }
                      />
                    ))}
                  </div>
                </>
              ) : curTab === "legacy" && showLegacy ? (
                <WowTabbedTalentFrame
                  system="legacy"
                  frameTitle="WoW Forever Legacy Perks"
                  frameSubtitle="Shared 16-point character Legacy configuration (Professions · Adventure · Resourcefulness)"
                  accentColor="#d4a853"
                  treeDefs={FOREVER_LEGACY_TREES}
                  allocations={legNorm.legacyTrees}
                  order={legNorm.legacyOrder}
                  maxPoints={FOREVER_LEGACY_MAX_POINTS}
                  firstPointLevel={1}
                  presets={FOREVER_LEGACY_PRESETS}
                  editable={false}
                />
              ) : (
                <WowTabbedTalentFrame
                  system="class"
                  frameTitle={`${bClass} Talents`}
                  frameSubtitle={
                    (normTalents.pointOrder?.length || 0) > 0
                      ? `Includes Level 10–${9 + (normTalents.pointOrder?.length || 0)} leveling talent order`
                      : `${tSpent} / ${tMax} talent points allocated`
                  }
                  accentColor={clsColor}
                  treeDefs={classDefs}
                  allocations={normTalents.trees}
                  order={normTalents.pointOrder || []}
                  maxPoints={tMax}
                  firstPointLevel={10}
                  presets={CLASS_TALENT_PRESETS[bClass] || []}
                  editable={false}
                />
              )}
            </>
          );
        })()}
      </div>
    );
  }

  // ==========================================================================
  // Render Mode 3: Standalone Gear & Talent Planner (`/{-$flavor}/armory/planner`)
  // ==========================================================================
  if (mode === "planner") {
    const clsColor = wowClassColor(planClass);

    return (
      <div className="lf-armory-wrap">
        <div className="lf-armory-Subnav-row">
          <button
            type="button"
            className="lf-btn-ghost lf-btn-xs"
            onClick={() => onNavigateHub?.(flavor)}
          >
            ← Armory & Saved Builds
          </button>
          {copiedMsg ? (
            <span className="lf-armory-copied-toast">✓ {copiedMsg}</span>
          ) : null}
        </div>

        <section
          className="lf-armory-planner-config"
          style={{ borderColor: `${clsColor}44` }}
        >
          <div className="lf-armory-planner-head">
            <div>
              <span className="lf-armory-kicker">
                STANDALONE GEAR & TALENT PLANNER · {flavorInfo.shortLabel.toUpperCase()}
              </span>
              <h2>
                {flavor === "forever"
                  ? "Theorycraft Gear, Class Talents & 16-Point Legacy Perks"
                  : "Theorycraft Gear, Enchants & Tabbed Class Talents"}
              </h2>
              <p>
                {flavor === "forever"
                  ? "Switch seamlessly between your 19-slot Paperdoll, Tabbed Class Talents (with automatic Level 10–60 click-order recording), and WoW Forever's 16-point Legacy Perk Trees — then publish one shareable link."
                  : "Switch seamlessly between your 19-slot Paperdoll and Tabbed Class Talents with automatic leveling click-order recording — then publish a public link anyone can view or fork."}
              </p>
            </div>
            <div className="lf-armory-planner-publish">
              <button
                type="button"
                className="lf-btn-primary"
                disabled={savingBuild}
                onClick={() => void handlePublishPlannerBuild()}
              >
                {savingBuild
                  ? "Publishing..."
                  : planCode
                    ? "🔗 Update & Copy Public Link"
                    : "🔗 Publish & Copy Public Link"}
              </button>
              {planEquipment.length > 0 ? (
                <button
                  type="button"
                  className="lf-btn-ghost lf-btn-xs"
                  onClick={() => setPlanEquipment([])}
                >
                  Clear All Gear
                </button>
              ) : null}
            </div>
          </div>

          {saveErr ? (
            <div className="lf-armory-alert error">{saveErr}</div>
          ) : null}
          {savedShareUrl ? (
            <div className="lf-armory-share-banner">
              <div>
                <strong>Public Shareable Armory Link Ready:</strong>{" "}
                <a
                  href={savedShareUrl}
                  onClick={(e) => {
                    if (planCode && onNavigateBuild) {
                      e.preventDefault();
                      onNavigateBuild(flavor, planCode);
                    }
                  }}
                >
                  {savedShareUrl}
                </a>
              </div>
              <div className="lf-armory-share-banner-btns">
                <button
                  type="button"
                  className="lf-btn-ghost lf-btn-xs"
                  onClick={() => {
                    if (typeof navigator !== "undefined" && navigator.clipboard) {
                      void navigator.clipboard.writeText(savedShareUrl);
                    }
                    setCopiedMsg("Link copied!");
                    setTimeout(() => setCopiedMsg(null), 2200);
                  }}
                >
                  Copy URL
                </button>
                {planCode && onNavigateBuild ? (
                  <button
                    type="button"
                    className="lf-btn-primary lf-btn-xs"
                    onClick={() => onNavigateBuild(flavor, planCode)}
                  >
                    Open Public Page →
                  </button>
                ) : null}
              </div>
            </div>
          ) : null}

          <div className="lf-armory-planner-fields">
            <label className="lf-armory-field wide">
              <span>Build Title</span>
              <input
                type="text"
                value={planTitle}
                onChange={(e) => setPlanTitle(e.target.value)}
                placeholder="e.g. Phase 3 Pre-Raid BiS Fury Warrior"
                className="lf-input"
              />
            </label>

            <label className="lf-armory-field">
              <span>Game Release</span>
              <select
                value={flavor}
                onChange={(e) => {
                  const nextFl = e.target.value;
                  setPlanLevel(defaultMaxLevelForFlavor(nextFl));
                  onFlavorChange?.(nextFl);
                }}
                className="lf-input"
              >
                {GAME_FLAVORS.map((gf) => (
                  <option key={gf.id} value={gf.id}>
                    {gf.label}
                  </option>
                ))}
              </select>
            </label>

            <label className="lf-armory-field">
              <span>Race</span>
              <select
                value={planRace}
                onChange={(e) => setPlanRace(e.target.value)}
                className="lf-input"
              >
                {availRaces.map((r) => (
                  <option key={r.name} value={r.name}>
                    {r.name} ({r.faction})
                  </option>
                ))}
              </select>
            </label>

            <label className="lf-armory-field narrow">
              <span>Level</span>
              <input
                type="number"
                min={1}
                max={defaultMaxLevelForFlavor(flavor)}
                value={planLevel}
                onChange={(e) =>
                  setPlanLevel(
                    Math.max(
                      1,
                      Math.min(
                        defaultMaxLevelForFlavor(flavor),
                        Number(e.target.value) || 60,
                      ),
                    ),
                  )
                }
                className="lf-input"
              />
            </label>
          </div>

          <div className="lf-armory-class-pills">
            {availClasses.map((c) => {
              const active = c.name === planClass;
              const col = wowClassColor(c.name);
              return (
                <button
                  key={c.name}
                  type="button"
                  className={`lf-armory-class-pill ${active ? "active" : ""}`}
                  style={
                    active
                      ? {
                          borderColor: col,
                          color: col,
                          background: `${col}1c`,
                        }
                      : undefined
                  }
                  onClick={() => {
                    if (c.name !== planClass) {
                      setPlanClass(c.name);
                      onPlannerClassChange?.(c.name);
                      setPlanTalents((prev) => ({
                        ...buildEmptyTalentsForClass(c.name),
                        legacyTrees: prev.legacyTrees ?? buildEmptyLegacyTrees(),
                        legacySummary: prev.legacySummary ?? "0 / 0 / 0",
                        legacyOrder: prev.legacyOrder ?? [],
                      }));
                    }
                  }}
                >
                  <WowIcon icon={c.icon} size={20} alt={c.name} />
                  <span>{c.name}</span>
                </button>
              );
            })}
          </div>

          <label className="lf-armory-field full">
            <span>Build Notes (optional — visible on public share page)</span>
            <input
              type="text"
              value={planNotes}
              onChange={(e) => setPlanNotes(e.target.value)}
              placeholder="Stat priorities, hit cap notes, rotation tips, or raid swap pieces..."
              className="lf-input"
            />
          </label>
        </section>

        {(() => {
          const normPlan = normalizeTalentsForClass(planClass, planTalents);
          const classDefs =
            CLASS_TALENT_TREES[planClass] || CLASS_TALENT_TREES.Warrior;
          const tSpent = normPlan.trees.reduce(
            (s, t) => s + (t.points || 0),
            0,
          );
          const tMax = maxTalentPointsForLevel(planLevel, flavor);
          const legNorm = normalizeLegacyTrees(
            normPlan.legacyTrees,
            normPlan.legacyOrder,
          );
          const showLegacy = flavor === "forever";
          const curTab: ArmorySheetTab =
            sheetTab === "legacy" && !showLegacy ? "talents" : sheetTab;

          return (
            <>
              <WowSheetTabBar
                activeTab={curTab}
                onSelectTab={setSheetTab}
                equippedCount={planEquipment.length}
                avgItemLevel={plannerAvgIlvl}
                talentSpecName={normPlan.specName}
                talentSummary={normPlan.summary}
                talentSpent={tSpent}
                talentMax={tMax}
                showLegacy={showLegacy}
                legacySummary={legNorm.legacySummary}
                legacySpent={legNorm.legacySpent}
                accentColor={clsColor}
              />

              {curTab === "equipment" ? (
                <>
                  <div className="lf-armory-paperdoll-grid">
                    <div className="lf-armory-slot-col">
                      {ARMORY_LEFT_SLOTS.map((m) => (
                        <PaperdollSlotCard
                          key={m.slot}
                          meta={m}
                          item={plannerEquipmentMap.get(m.slot)}
                          flavor={flavor}
                          side="left"
                          editable
                          onSelectSlot={(s) => setActivePickerSlot(s)}
                        />
                      ))}
                    </div>

                    <ArmoryStatsSheet
                      className={planClass}
                      race={planRace}
                      level={planLevel}
                      avgItemLevel={plannerAvgIlvl}
                      stats={plannerStats}
                      isCalculated
                    />

                    <div className="lf-armory-slot-col">
                      {ARMORY_RIGHT_SLOTS.map((m) => (
                        <PaperdollSlotCard
                          key={m.slot}
                          meta={m}
                          item={plannerEquipmentMap.get(m.slot)}
                          flavor={flavor}
                          side="right"
                          editable
                          onSelectSlot={(s) => setActivePickerSlot(s)}
                        />
                      ))}
                    </div>
                  </div>

                  <div className="lf-armory-weapons-row">
                    {ARMORY_WEAPON_SLOTS.map((m) => (
                      <PaperdollSlotCard
                        key={m.slot}
                        meta={m}
                        item={plannerEquipmentMap.get(m.slot)}
                        flavor={flavor}
                        side="weapon"
                        editable
                        onSelectSlot={(s) => setActivePickerSlot(s)}
                      />
                    ))}
                  </div>
                </>
              ) : curTab === "legacy" && showLegacy ? (
                <WowTabbedTalentFrame
                  system="legacy"
                  frameTitle="WoW Forever Legacy Perks"
                  frameSubtitle="Spend up to 16 Legacy Points per character across Professions, Adventure, and Resourcefulness"
                  accentColor="#d4a853"
                  treeDefs={FOREVER_LEGACY_TREES}
                  allocations={legNorm.legacyTrees}
                  order={legNorm.legacyOrder}
                  maxPoints={FOREVER_LEGACY_MAX_POINTS}
                  firstPointLevel={1}
                  presets={FOREVER_LEGACY_PRESETS}
                  editable
                  onChange={(nextLegacyTrees, nextLegacyOrder) => {
                    const updatedLeg = normalizeLegacyTrees(
                      nextLegacyTrees,
                      nextLegacyOrder,
                    );
                    setPlanTalents((prev) =>
                      normalizeTalentsForClass(planClass, {
                        ...prev,
                        legacyTrees: updatedLeg.legacyTrees,
                        legacySummary: updatedLeg.legacySummary,
                        legacyOrder: updatedLeg.legacyOrder,
                      }),
                    );
                  }}
                />
              ) : (
                <WowTabbedTalentFrame
                  system="class"
                  frameTitle={`${planClass} Talents`}
                  frameSubtitle={`Left-click (or tap twice on mobile) to learn · Right-click (or −) to unlearn · Click sequence saved for Level 10–${planLevel} leveling`}
                  accentColor={clsColor}
                  treeDefs={classDefs}
                  allocations={normPlan.trees}
                  order={normPlan.pointOrder || []}
                  maxPoints={tMax}
                  firstPointLevel={10}
                  presets={CLASS_TALENT_PRESETS[planClass] || []}
                  editable
                  onChange={(nextTrees, nextOrder) => {
                    setPlanTalents((prev) =>
                      normalizeTalentsForClass(planClass, {
                        ...prev,
                        trees: nextTrees,
                        pointOrder: nextOrder,
                      }),
                    );
                  }}
                />
              )}
            </>
          );
        })()}

        {activePickerSlot !== null ? (
          <SlotItemPickerModal
            slot={activePickerSlot}
            flavor={flavor}
            className={planClass}
            currentItem={plannerEquipmentMap.get(activePickerSlot)}
            onEquip={(equipped) => {
              setPlanEquipment((prev) => {
                const filtered = prev.filter((e) => e.slot !== equipped.slot);
                return [...filtered, equipped].sort((a, b) => a.slot - b.slot);
              });
            }}
            onUpdateEnchant={(s, enchantText) => {
              setPlanEquipment((prev) =>
                prev.map((e) => (e.slot === s ? { ...e, enchantText } : e)),
              );
            }}
            onClearSlot={(s) => {
              setPlanEquipment((prev) => prev.filter((e) => e.slot !== s));
            }}
            onClose={() => setActivePickerSlot(null)}
          />
        ) : null}
      </div>
    );
  }

  // ==========================================================================
  // Render Mode 4: Armory Hub (`/{-$flavor}/armory`)
  // ==========================================================================
  return (
    <div className="lf-armory-wrap">
      <section className="lf-armory-hero">
        <div className="lf-armory-hero-copy">
          <span className="lf-armory-kicker">
            CHARACTER ARMORY & GEAR / TALENT PLANNER ·{" "}
            {flavorInfo.shortLabel.toUpperCase()}
          </span>
          <h1>Public Character Armory & Theorycraft Planner</h1>
          <p>
            Sync your characters from Battle.net or{" "}
            <strong>LiteForge Companion</strong> for shareable public Armory
            profiles, or theorycraft any gear &amp; 3-tree talent build in the
            standalone planner.
          </p>
        </div>

        <div className="lf-armory-hero-actions">
          <button
            type="button"
            className="lf-btn-primary"
            onClick={() => onNavigatePlanner?.(flavor, null)}
          >
            ⚒ Open Gear & Talent Planner
          </button>
          {authUser ? (
            <button
              type="button"
              className="lf-btn-ghost"
              disabled={syncingBnet}
              onClick={() => void handleSyncBattleNet()}
            >
              {syncingBnet ? "Syncing Battle.net..." : "↻ Sync Battle.net Characters"}
            </button>
          ) : onRequestSignIn ? (
            <button
              type="button"
              className="lf-btn-ghost"
              onClick={onRequestSignIn}
            >
              Sign in with Battle.net to Sync Characters
            </button>
          ) : null}
        </div>
      </section>

      {copiedMsg ? (
        <div className="lf-armory-alert ok">✓ {copiedMsg}</div>
      ) : null}

      {syncNotice ? (
        <div className="lf-armory-alert info">
          <span>{syncNotice}</span>
        </div>
      ) : null}

      {/* Signed-in User's Synced Characters */}
      {authUser ? (() => {
        const sortedAllMyChars = [...myChars].sort(
          (a, b) =>
            b.level - a.level ||
            b.avgItemLevel - a.avgItemLevel ||
            a.name.localeCompare(b.name),
        );
        const flavorCounts = new Map<string, number>();
        for (const c of sortedAllMyChars) {
          flavorCounts.set(c.flavor, (flavorCounts.get(c.flavor) ?? 0) + 1);
        }
        const flavorTabs = Array.from(flavorCounts.entries())
          .map(([fl, count]) => ({
            flavor: fl,
            label: GAME_FLAVORS.find((f) => f.id === fl)?.shortLabel ?? fl,
            count,
          }))
          .sort((a, b) => b.count - a.count || a.label.localeCompare(b.label));

        const effectiveScope =
          myCharsScope !== "all" && flavorCounts.has(myCharsScope)
            ? myCharsScope
            : "all";
        const visibleMyChars =
          effectiveScope === "all"
            ? sortedAllMyChars
            : sortedAllMyChars.filter((c) => c.flavor === effectiveScope);

        return (
          <section className="lf-armory-block">
            <div className="lf-armory-block-head">
              <div>
                <h2>My Synced Characters</h2>
                <span>
                  Accessible anytime from your Battle.net dropdown menu · Click any character to view or share their public Armory link
                </span>
              </div>
              {flavorTabs.length > 1 && (
                <div className="lf-kind-pills">
                  {flavorTabs.map((t) => (
                    <button
                      key={t.flavor}
                      type="button"
                      className={effectiveScope === t.flavor ? "active" : ""}
                      onClick={() => setMyCharsScope(t.flavor)}
                    >
                      {t.label} ({t.count})
                    </button>
                  ))}
                  <button
                    type="button"
                    className={effectiveScope === "all" ? "active" : ""}
                    onClick={() => setMyCharsScope("all")}
                  >
                    All ({sortedAllMyChars.length})
                  </button>
                </div>
              )}
            </div>

            {visibleMyChars.length === 0 ? (
              <div className="lf-armory-empty-box">
                <p>
                  No characters synced to{" "}
                  <strong>{formatPublicHandle(authUser.battletag)}</strong> yet.
                </p>
                <p style={{ fontSize: 13, opacity: 0.8, marginTop: 4 }}>
                  Click <strong>Sync Battle.net Characters</strong> above to
                  import your <strong>WoW Forever</strong>, Classic &amp; Retail
                  characters from Blizzard, or run{" "}
                  <code>LiteForgeCompanion</code> with LiteForge Desktop for
                  live in-game snapshots!
                </p>
              </div>
            ) : (
              <div className="lf-armory-cards-grid">
                {visibleMyChars.map((ch) => {
                  const col = wowClassColor(ch.className);
                  const relPath = buildPublicCharacterArmoryPath(
                    ch.flavor,
                    ch.realmSlug,
                    ch.name,
                  );
                  const navName =
                    ch.flavor === "forever"
                      ? ch.name.trim().toLowerCase().replace(/\s+/g, "-")
                      : ch.name;
                  return (
                    <div
                      key={`${ch.flavor}:${ch.realmSlug}:${ch.name}`}
                      className="lf-armory-char-card"
                      style={{ borderColor: `${col}44` }}
                      onClick={() =>
                        onNavigateCharacter?.(ch.flavor, ch.realmSlug, navName)
                      }
                    >
                      <div className="lf-armory-card-main">
                        {ch.avatarUrl ? (
                          <img
                            src={ch.avatarUrl}
                            alt={ch.name}
                            className="lf-armory-card-avatar"
                            style={{ borderColor: col }}
                          />
                        ) : (
                          <WowIcon
                            icon={`classicon_${ch.className.toLowerCase().replace(/\s+/g, "")}`}
                            size={38}
                            alt={ch.className}
                          />
                        )}
                        <div className="lf-armory-card-meta">
                          <div className="lf-armory-card-top">
                            <strong style={{ color: col }}>{ch.name}</strong>
                            {ch.avgItemLevel > 0 ? (
                              <span className="lf-armory-ilvl-chip">
                                iLvl {ch.avgItemLevel}
                              </span>
                            ) : null}
                          </div>
                          <span>
                            Lv {ch.level} {ch.race} {ch.className}
                            {ch.specName ? ` · ${ch.specName}` : ""}
                          </span>
                          <span className="lf-armory-card-sub">
                            {ch.realm} ·{" "}
                            {GAME_FLAVORS.find((f) => f.id === ch.flavor)
                              ?.shortLabel || ch.flavor}
                          </span>
                        </div>
                      </div>
                      <button
                        type="button"
                        className="lf-btn-ghost lf-btn-xs"
                        title="Copy Public Armory URL"
                        onClick={(e) => {
                          e.stopPropagation();
                          copyPublicUrl(relPath);
                        }}
                      >
                        🔗 Share
                      </button>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        );
      })() : null}

      {/* Standalone Gear & Talent Planner Builds */}
      <section className="lf-armory-block">
        <div className="lf-armory-block-head">
          <div>
            <h2>Standalone Gear &amp; Talent Builds</h2>
            <span>
              Public theorycrafted builds not tied to an in-game character
            </span>
          </div>
          <button
            type="button"
            className="lf-btn-primary lf-btn-xs"
            onClick={() => onNavigatePlanner?.(flavor, null)}
          >
            + Create New Build
          </button>
        </div>

        {myBuilds.length === 0 && communityBuilds.length === 0 ? (
          <div className="lf-armory-empty-box">
            No public Gear &amp; Talent builds saved for{" "}
            {flavorInfo.shortLabel} yet. Launch the{" "}
            <button
              type="button"
              className="lf-inline-link-btn"
              onClick={() => onNavigatePlanner?.(flavor, null)}
            >
              Standalone Gear &amp; Talent Planner
            </button>{" "}
            to publish the first shareable build!
          </div>
        ) : (
          <div className="lf-armory-cards-grid">
            {[
              ...myBuilds,
              ...communityBuilds.filter(
                (b) => !myBuilds.some((mb) => mb.code === b.code),
              ),
            ]
              .slice(0, 12)
              .map((b) => {
                const col = wowClassColor(b.className);
                const relPath = buildPublicArmoryBuildPath(b.flavor, b.code);
                return (
                  <div
                    key={b.code}
                    className="lf-armory-char-card"
                    style={{ borderColor: `${col}44` }}
                    onClick={() => onNavigateBuild?.(b.flavor, b.code)}
                  >
                    <div className="lf-armory-card-main">
                      <WowIcon
                        icon={`classicon_${b.className.toLowerCase().replace(/\s+/g, "")}`}
                        size={38}
                        alt={b.className}
                      />
                      <div className="lf-armory-card-meta">
                        <div className="lf-armory-card-top">
                          <strong style={{ color: col }}>{b.title}</strong>
                          {b.avgItemLevel > 0 ? (
                            <span className="lf-armory-ilvl-chip">
                              iLvl {b.avgItemLevel}
                            </span>
                          ) : null}
                        </div>
                        <span>
                          Lv {b.level} {b.className}
                          {b.specName ? ` · ${b.specName}` : ""}
                          {b.talentSummary ? ` (${b.talentSummary})` : ""}
                        </span>
                        <span className="lf-armory-card-sub">
                          {b.equippedCount} items · by{" "}
                          {formatPublicHandle(b.authorName)} · {b.views} views
                        </span>
                      </div>
                    </div>
                    <button
                      type="button"
                      className="lf-btn-ghost lf-btn-xs"
                      title="Copy Public Build URL"
                      onClick={(e) => {
                        e.stopPropagation();
                        copyPublicUrl(relPath, "Public build link copied!");
                      }}
                    >
                      🔗 Share
                    </button>
                  </div>
                );
              })}
          </div>
        )}
      </section>

      {/* Public Character Armory Directory */}
      <section className="lf-armory-block">
        <div className="lf-armory-block-head">
          <div>
            <h2>{flavorInfo.shortLabel} Character Directory</h2>
            <span>Browse public synced characters across realms &amp; guilds</span>
          </div>
          <input
            type="search"
            value={charQuery}
            onChange={(e) => setCharQuery(e.target.value)}
            placeholder="Search character, realm, or guild..."
            className="lf-input lf-armory-dir-search"
          />
        </div>

        <div className="lf-armory-class-pills" style={{ marginBottom: 14 }}>
          <button
            type="button"
            className={`lf-armory-class-pill ${classFilter === "" ? "active" : ""}`}
            onClick={() => setClassFilter("")}
          >
            All Classes
          </button>
          {availClasses.map((c) => {
            const active = classFilter === c.name;
            const col = wowClassColor(c.name);
            return (
              <button
                key={c.name}
                type="button"
                className={`lf-armory-class-pill ${active ? "active" : ""}`}
                style={
                  active
                    ? { borderColor: col, color: col, background: `${col}1c` }
                    : undefined
                }
                onClick={() => setClassFilter(active ? "" : c.name)}
              >
                <WowIcon icon={c.icon} size={18} alt={c.name} />
                <span>{c.name}</span>
              </button>
            );
          })}
        </div>

        {hubLoading ? (
          <div className="lf-armory-empty-box">Loading Armory directory...</div>
        ) : publicChars.length === 0 ? (
          <div className="lf-armory-empty-box">
            No public characters indexed for {flavorInfo.shortLabel} matching
            your filter yet.
          </div>
        ) : (
          <div className="lf-armory-cards-grid">
            {publicChars.map((ch) => {
              const col = wowClassColor(ch.className);
              const relPath = buildPublicCharacterArmoryPath(
                ch.flavor,
                ch.realmSlug,
                ch.name,
              );
              return (
                <div
                  key={`${ch.flavor}:${ch.realmSlug}:${ch.name}`}
                  className="lf-armory-char-card"
                  style={{ borderColor: `${col}44` }}
                  onClick={() =>
                    onNavigateCharacter?.(ch.flavor, ch.realmSlug, ch.name)
                  }
                >
                  <div className="lf-armory-card-main">
                    {ch.avatarUrl ? (
                      <img
                        src={ch.avatarUrl}
                        alt={ch.name}
                        className="lf-armory-card-avatar"
                        style={{ borderColor: col }}
                      />
                    ) : (
                      <WowIcon
                        icon={`classicon_${ch.className.toLowerCase().replace(/\s+/g, "")}`}
                        size={38}
                        alt={ch.className}
                      />
                    )}
                    <div className="lf-armory-card-meta">
                      <div className="lf-armory-card-top">
                        <strong style={{ color: col }}>{ch.name}</strong>
                        {ch.avgItemLevel > 0 ? (
                          <span className="lf-armory-ilvl-chip">
                            iLvl {ch.avgItemLevel}
                          </span>
                        ) : null}
                      </div>
                      <span>
                        Lv {ch.level} {ch.race} {ch.className}
                        {ch.specName ? ` · ${ch.specName}` : ""}
                      </span>
                      <span className="lf-armory-card-sub">
                        {ch.guildName ? `<${ch.guildName}> · ` : ""}
                        {ch.realm}
                      </span>
                    </div>
                  </div>
                  <button
                    type="button"
                    className="lf-btn-ghost lf-btn-xs"
                    title="Copy Public Armory URL"
                    onClick={(e) => {
                      e.stopPropagation();
                      copyPublicUrl(relPath);
                    }}
                  >
                    🔗
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <CrafterFinderSection
        flavor={flavor}
        flavorLabel={flavorInfo.shortLabel}
        onNavigateCharacter={onNavigateCharacter}
      />
    </div>
  );
}

const STANDING_LABELS: Record<number, { label: string; color: string }> = {
  1: { label: "Hated", color: "#dc2626" },
  2: { label: "Hostile", color: "#ea580c" },
  3: { label: "Unfriendly", color: "#f59e0b" },
  4: { label: "Neutral", color: "#eab308" },
  5: { label: "Friendly", color: "#22c55e" },
  6: { label: "Honored", color: "#10b981" },
  7: { label: "Revered", color: "#3b82f6" },
  8: { label: "Exalted", color: "#a855f7" },
};

function ArmoryReputationsAndPvpPanel({
  pvp,
  reputations,
}: {
  pvp?: ArmoryPvpSummary;
  reputations?: ArmoryReputation[];
}) {
  const [repQuery, setRepQuery] = useState("");
  const hasPvp =
    Boolean(pvp) &&
    ((pvp?.rank || 0) > 0 ||
      (pvp?.lifetimeKills || 0) > 0 ||
      (pvp?.lifetimeHighestRank || 0) > 0 ||
      Boolean(pvp?.rankName));
  const reps = reputations || [];
  const filteredReps = useMemo(() => {
    const q = repQuery.trim().toLowerCase();
    const list = q ? reps.filter((r) => r.name.toLowerCase().includes(q)) : reps;
    return [...list].sort(
      (a, b) => (b.standingId - a.standingId) || (b.barValue - a.barValue),
    );
  }, [reps, repQuery]);

  if (!hasPvp && reps.length === 0) {
    return (
      <div className="lf-armory-rep-pvp-wrap">
        <section className="lf-armory-rep-card">
          <div className="lf-armory-panel-head">
            <h3>Reputations &amp; PvP Standing</h3>
          </div>
          <p className="meta" style={{ margin: "6px 0 0", lineHeight: 1.5 }}>
            Not synced yet. Battle.net doesn&apos;t expose Forever reputations or PvP standing — enable{" "}
            <strong>LiteForgeCompanion_Armory</strong> in-game and keep LiteForge Desktop running to sync automatically.
          </p>
        </section>
      </div>
    );
  }

  return (
    <div className="lf-armory-rep-pvp-wrap">
      {hasPvp && pvp ? (
        <section className="lf-armory-pvp-card">
          <div className="lf-armory-panel-head">
            <h3>PvP Standing</h3>
            {pvp.rankName ? (
              <span className="lf-armory-pvp-rank">
                {pvp.rankName}
                {pvp.rank > 0 ? ` (Rank ${pvp.rank})` : ""}
              </span>
            ) : pvp.rank > 0 ? (
              <span className="lf-armory-pvp-rank">Rank {pvp.rank}</span>
            ) : null}
          </div>
          <div className="lf-armory-pvp-stats">
            <div>
              <span>Lifetime HKs</span>
              <strong>{pvp.lifetimeKills.toLocaleString()}</strong>
            </div>
            <div>
              <span>Highest Rank</span>
              <strong>{pvp.lifetimeHighestRank || "—"}</strong>
            </div>
            <div>
              <span>Yesterday</span>
              <strong>
                {pvp.yesterdayKills.toLocaleString()} HK
                {pvp.yesterdayHonor > 0
                  ? ` · ${pvp.yesterdayHonor.toLocaleString()} Honor`
                  : ""}
              </strong>
            </div>
          </div>
        </section>
      ) : null}

      {reps.length > 0 ? (
        <section className="lf-armory-rep-card">
          <div className="lf-armory-panel-head">
            <h3>Reputations ({reps.length})</h3>
            {reps.length > 6 ? (
              <input
                type="search"
                className="lf-input lf-armory-dir-search"
                value={repQuery}
                onChange={(e) => setRepQuery(e.target.value)}
                placeholder="Filter factions…"
                style={{ maxWidth: 200 }}
              />
            ) : null}
          </div>
          <div className="lf-armory-rep-list">
            {filteredReps.map((r) => {
              const st = STANDING_LABELS[r.standingId] || STANDING_LABELS[4];
              const max = Math.max(1, r.barMax - r.barMin);
              const cur = Math.max(0, Math.min(max, r.barValue - r.barMin));
              const pct = Math.round((cur / max) * 100);
              return (
                <div key={r.name} className="lf-armory-rep-row">
                  <div className="lf-armory-rep-meta">
                    <strong>{r.name}</strong>
                    <span style={{ color: st.color }}>
                      {st.label} · {cur.toLocaleString()} / {max.toLocaleString()}
                    </span>
                  </div>
                  <div className="lf-armory-rep-bar">
                    <div
                      className="lf-armory-rep-fill"
                      style={{ width: `${pct}%`, background: st.color }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      ) : null}
    </div>
  );
}

function CrafterFinderSection({
  flavor,
  flavorLabel,
  onNavigateCharacter,
}: {
  flavor: string;
  flavorLabel: string;
  onNavigateCharacter?: (flavor: string, realmSlug: string, name: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [profession, setProfession] = useState("");
  const [faction, setFaction] = useState("");
  const [rows, setRows] = useState<CrafterDirectoryEntry[]>([]);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    let cancelled = false;
    const t = window.setTimeout(() => {
      setLoading(true);
      sharedClient
        .listCrafters({
          flavor,
          q: query,
          profession,
          faction,
          limit: 40,
        })
        .then((res) => {
          if (!cancelled) setRows(res.crafters || []);
        })
        .catch(() => {
          if (!cancelled) setRows([]);
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 180);
    return () => {
      cancelled = true;
      window.clearTimeout(t);
    };
  }, [flavor, query, profession, faction]);

  return (
    <section className="lf-armory-block" style={{ marginTop: 24 }}>
      <div className="lf-armory-block-head">
        <div>
          <h2>{flavorLabel} Crafter Directory</h2>
          <span>
            Find players who synced known profession recipes with{" "}
            <code>LiteForgeCompanion_Armory</code>
          </span>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search recipe or crafter…"
            className="lf-input lf-armory-dir-search"
          />
          <select
            className="lf-input"
            value={profession}
            onChange={(e) => setProfession(e.target.value)}
            aria-label="Filter by profession"
          >
            <option value="">All Professions</option>
            <option value="Alchemy">Alchemy</option>
            <option value="Blacksmithing">Blacksmithing</option>
            <option value="Enchanting">Enchanting</option>
            <option value="Engineering">Engineering</option>
            <option value="Leatherworking">Leatherworking</option>
            <option value="Tailoring">Tailoring</option>
            <option value="Cooking">Cooking</option>
          </select>
          <select
            className="lf-input"
            value={faction}
            onChange={(e) => setFaction(e.target.value)}
            aria-label="Filter by faction"
          >
            <option value="">All Factions</option>
            <option value="Alliance">Alliance</option>
            <option value="Horde">Horde</option>
          </select>
        </div>
      </div>

      {loading ? (
        <div className="lf-armory-empty">Searching crafters…</div>
      ) : rows.length === 0 ? (
        <div className="lf-armory-empty">
          No matching crafters yet. Open your profession window in-game with{" "}
          <strong>LiteForgeCompanion_Armory</strong> enabled to list your recipes
          here automatically.
        </div>
      ) : (
        <div className="lf-crafter-grid">
          {rows.map((r) => (
            <button
              key={`${r.realmSlug}:${r.charName}:${r.profession}:${r.recipeName}`}
              type="button"
              className="lf-crafter-card"
              onClick={() =>
                onNavigateCharacter?.(flavor, r.realmSlug || r.realm, r.charName)
              }
            >
              <div className="lf-crafter-card-top">
                <strong>{r.recipeName}</strong>
                <span className="lf-crafter-skill">
                  {r.profession} {r.skillLevel > 0 ? r.skillLevel : ""}
                </span>
              </div>
              <div className="lf-crafter-card-sub">
                <span>{r.charName}</span>
                <span>
                  {r.faction ? `${r.faction} · ` : ""}
                  {r.realm}
                </span>
              </div>
            </button>
          ))}
        </div>
      )}
    </section>
  );
}
