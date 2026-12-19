import { useEffect, useMemo, useState } from "react";
import {
  ARMORY_LEFT_SLOTS,
  ARMORY_RIGHT_SLOTS,
  ARMORY_WEAPON_SLOTS,
  buildEmptyTalentsForClass,
  canDecrementTalent,
  canIncrementTalent,
  CLASS_TALENT_PRESETS,
  CLASS_TALENT_TREES,
  classesForFlavor,
  computeAverageItemLevel,
  computePlannerStats,
  defaultMaxLevelForFlavor,
  getArmorySlotMeta,
  maxTalentPointsForLevel,
  normalizeTalentsForClass,
  racesForFlavor,
  sumTreeRanks,
  talentNodeKey,
  type ArmorySlotMeta,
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
  ArmoryStatsPayload,
  ArmoryTalentsPayload,
  CodexSearchHit,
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
// 3-Tree Class Talent Calculator & Read-Only Viewer
// ============================================================================

function TalentTreesSection({
  className,
  flavor,
  level,
  talents,
  editable,
  onChangeTalents,
}: {
  className: string;
  flavor: string;
  level: number;
  talents: ArmoryTalentsPayload;
  editable?: boolean;
  onChangeTalents?: (next: ArmoryTalentsPayload) => void;
}) {
  const treeDefs = CLASS_TALENT_TREES[className] || CLASS_TALENT_TREES.Warrior;
  const normalized = useMemo(
    () => normalizeTalentsForClass(className, talents),
    [className, talents],
  );
  const maxPoints = maxTalentPointsForLevel(level, flavor);
  const totalSpent = normalized.trees.reduce((acc, t) => acc + (t.points || 0), 0);
  const remaining = Math.max(0, maxPoints - totalSpent);
  const [focusedTalent, setFocusedTalent] = useState<{
    treeName: string;
    node: TalentNodeDef;
    rank: number;
  } | null>(null);

  const presets = CLASS_TALENT_PRESETS[className] || [];

  function updateTreeNode(treeIdx: number, node: TalentNodeDef, delta: 1 | -1) {
    if (!editable || !onChangeTalents) return;
    const treeDef = treeDefs[treeIdx];
    const curTree = normalized.trees[treeIdx];
    if (!treeDef || !curTree) return;
    const curRanks = { ...(curTree.ranks || {}) };
    const key = talentNodeKey(node.tier, node.col);

    if (delta === 1) {
      if (!canIncrementTalent(treeDef, curRanks, node, remaining)) return;
      curRanks[key] = (curRanks[key] || 0) + 1;
    } else {
      if (!canDecrementTalent(treeDef, curRanks, node)) return;
      const nextVal = (curRanks[key] || 0) - 1;
      if (nextVal <= 0) delete curRanks[key];
      else curRanks[key] = nextVal;
    }

    const nextTrees = normalized.trees.map((t, idx) =>
      idx === treeIdx
        ? { ...t, ranks: curRanks, points: sumTreeRanks(curRanks) }
        : t,
    );
    const nextNorm = normalizeTalentsForClass(className, {
      ...normalized,
      trees: nextTrees,
    });
    onChangeTalents(nextNorm);
    setFocusedTalent({
      treeName: treeDef.name,
      node,
      rank: curRanks[key] || 0,
    });
  }

  function resetSingleTree(treeIdx: number) {
    if (!editable || !onChangeTalents) return;
    const nextTrees = normalized.trees.map((t, idx) =>
      idx === treeIdx ? { ...t, points: 0, ranks: {} } : t,
    );
    onChangeTalents(
      normalizeTalentsForClass(className, { ...normalized, trees: nextTrees }),
    );
  }

  function applyPreset(
    presetTrees: [Record<string, number>, Record<string, number>, Record<string, number>],
  ) {
    if (!editable || !onChangeTalents) return;
    const nextTrees = treeDefs.map((def, idx) => {
      const r = { ...(presetTrees[idx] || {}) };
      return {
        name: def.name,
        icon: def.icon,
        points: sumTreeRanks(r),
        ranks: r,
      };
    });
    onChangeTalents(
      normalizeTalentsForClass(className, {
        specName: "",
        summary: "",
        trees: nextTrees,
      }),
    );
  }

  return (
    <section className="lf-armory-talents-section">
      <div className="lf-armory-talents-topbar">
        <div>
          <h3 className="lf-armory-section-title">
            {className} Talents{" "}
            {normalized.summary ? (
              <span className="lf-armory-talent-summary-pill">
                {normalized.specName ? `${normalized.specName} · ` : ""}
                {normalized.summary}
              </span>
            ) : null}
          </h3>
          <p className="lf-armory-section-sub">
            {editable ? (
              <>
                Click a talent to spend points, right-click (or tap <strong>−</strong>) to
                unspend ·{" "}
                <strong>
                  {totalSpent} / {maxPoints}
                </strong>{" "}
                points spent ({remaining} remaining at Level {level})
              </>
            ) : (
              <>
                {totalSpent > 0
                  ? `${totalSpent} talent points allocated`
                  : "Specialization summary"}
              </>
            )}
          </p>
        </div>

        {editable && onChangeTalents ? (
          <div className="lf-armory-talent-actions">
            {presets.map((p) => (
              <button
                key={p.label}
                type="button"
                className="lf-btn-ghost lf-btn-xs"
                onClick={() => applyPreset(p.trees)}
              >
                ✦ {p.label}
              </button>
            ))}
            {totalSpent > 0 ? (
              <button
                type="button"
                className="lf-btn-ghost lf-btn-xs"
                onClick={() =>
                  onChangeTalents(buildEmptyTalentsForClass(className))
                }
              >
                Reset All Talents
              </button>
            ) : null}
          </div>
        ) : null}
      </div>

      {focusedTalent ? (
        <div className="lf-armory-talent-inspector">
          <WowIcon icon={focusedTalent.node.icon} isSpell size={32} />
          <div className="lf-armory-talent-inspector-body">
            <div className="lf-armory-talent-inspector-title">
              <strong>{focusedTalent.node.name}</strong>
              <span>
                {focusedTalent.treeName} · Rank {focusedTalent.rank} /{" "}
                {focusedTalent.node.maxRank}
                {focusedTalent.node.tier > 0
                  ? ` · Requires ${focusedTalent.node.tier * 5} pts in ${focusedTalent.treeName}`
                  : ""}
              </span>
            </div>
            <p>{focusedTalent.node.desc}</p>
          </div>
        </div>
      ) : null}

      <div className="lf-armory-trees-grid">
        {treeDefs.map((treeDef: TalentTreeDef, treeIdx: number) => {
          const alloc = normalized.trees[treeIdx] || {
            name: treeDef.name,
            points: 0,
            ranks: {},
          };
          const ranks = alloc.ranks || {};
          const nodeMap = new Map<string, TalentNodeDef>();
          let maxTier = 0;
          for (const nd of treeDef.nodes) {
            nodeMap.set(talentNodeKey(nd.tier, nd.col), nd);
            if (nd.tier > maxTier) maxTier = nd.tier;
          }
          const tierCount = Math.max(maxTier + 1, 5);

          return (
            <div key={treeDef.name} className="lf-armory-tree-card">
              <div className="lf-armory-tree-header">
                <div className="lf-armory-tree-title">
                  <WowIcon icon={treeDef.icon} isSpell size={26} />
                  <div>
                    <strong>{treeDef.name}</strong>
                    <span>{treeDef.role}</span>
                  </div>
                </div>
                <div className="lf-armory-tree-pts">
                  <strong>{alloc.points}</strong>
                  {editable && alloc.points > 0 ? (
                    <button
                      type="button"
                      className="lf-armory-tree-reset"
                      title={`Reset ${treeDef.name}`}
                      onClick={() => resetSingleTree(treeIdx)}
                    >
                      ✕
                    </button>
                  ) : null}
                </div>
              </div>

              <div className="lf-armory-tree-matrix">
                {Array.from({ length: tierCount }, (_, tier) => (
                  <div key={tier} className="lf-armory-tree-row">
                    {[0, 1, 2, 3].map((col) => {
                      const key = talentNodeKey(tier, col);
                      const node = nodeMap.get(key);
                      if (!node) {
                        return (
                          <div
                            key={col}
                            className="lf-armory-talent-cell empty"
                          />
                        );
                      }
                      const rank = ranks[key] || 0;
                      const isMax = rank >= node.maxRank;
                      const canAdd = editable
                        ? canIncrementTalent(treeDef, ranks, node, remaining)
                        : false;
                      const canSub = editable
                        ? canDecrementTalent(treeDef, ranks, node)
                        : false;
                      const stateClass = isMax
                        ? "maxed"
                        : rank > 0
                          ? "active"
                          : canAdd
                            ? "available"
                            : "locked";

                      return (
                        <div
                          key={col}
                          className={`lf-armory-talent-cell ${stateClass}`}
                        >
                          {node.req ? (
                            <span
                              className="lf-armory-talent-prereq-dot"
                              title="Requires prerequisite talent"
                            />
                          ) : null}
                          <button
                            type="button"
                            className="lf-armory-talent-btn"
                            title={`${node.name} (${rank}/${node.maxRank})\n${node.desc}`}
                            onMouseEnter={() =>
                              setFocusedTalent({
                                treeName: treeDef.name,
                                node,
                                rank,
                              })
                            }
                            onClick={() => {
                              if (editable) {
                                updateTreeNode(treeIdx, node, 1);
                              } else {
                                setFocusedTalent({
                                  treeName: treeDef.name,
                                  node,
                                  rank,
                                });
                              }
                            }}
                            onContextMenu={(e) => {
                              if (editable) {
                                e.preventDefault();
                                updateTreeNode(treeIdx, node, -1);
                              }
                            }}
                          >
                            <WowIcon
                              icon={node.icon}
                              isSpell
                              size={36}
                              alt={node.name}
                            />
                            <span className="lf-armory-talent-rank">
                              {rank}/{node.maxRank}
                            </span>
                          </button>
                          {editable && canSub ? (
                            <button
                              type="button"
                              className="lf-armory-talent-minus"
                              aria-label={`Remove point from ${node.name}`}
                              onClick={(e) => {
                                e.stopPropagation();
                                updateTreeNode(treeIdx, node, -1);
                              }}
                            >
                              −
                            </button>
                          ) : null}
                        </div>
                      );
                    })}
                  </div>
                ))}
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}

// ============================================================================
// Codex Slot Item Picker Modal (For Standalone Paperdoll Gear Planner)
// ============================================================================

function SlotItemPickerModal({
  slot,
  flavor,
  currentItem,
  onEquip,
  onUpdateEnchant,
  onClearSlot,
  onClose,
}: {
  slot: number;
  flavor: string;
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

        <div className="lf-armory-picker-results">
          {loading ? (
            <div className="lf-armory-empty-box">Searching Codex items...</div>
          ) : results.length === 0 ? (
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
            results.map((hit) => (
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
  const [myCharsScope, setMyCharsScope] = useState<"edition" | "all">("edition");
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

  const [planCode, setPlanCode] = useState<string | null>(
    initialPlannerSeed?.code ?? null,
  );
  const [planTitle, setPlanTitle] = useState(
    initialPlannerSeed?.title || "Custom Gear & Talent Build",
  );
  const [planNotes, setPlanNotes] = useState(initialPlannerSeed?.notes || "");
  const [planClass, setPlanClass] = useState(
    initialPlannerSeed?.className || "Warrior",
  );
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
      ? normalizeTalentsForClass(
          initialPlannerSeed.className || "Warrior",
          initialPlannerSeed.talents,
        )
      : buildEmptyTalentsForClass(initialPlannerSeed?.className || "Warrior"),
  );
  const [activePickerSlot, setActivePickerSlot] = useState<number | null>(null);
  const [savingBuild, setSavingBuild] = useState(false);
  const [savedShareUrl, setSavedShareUrl] = useState<string | null>(null);
  const [saveErr, setSaveErr] = useState<string | null>(null);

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
            className={charDetail.className || "Warrior"}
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

        <TalentTreesSection
          className={charDetail.className || "Warrior"}
          flavor={charDetail.flavor}
          level={charDetail.level || 60}
          talents={charDetail.talents}
          editable={false}
        />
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

        <TalentTreesSection
          className={buildDetail.className}
          flavor={buildDetail.flavor}
          level={buildDetail.level}
          talents={buildDetail.talents}
          editable={false}
        />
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
              <h2>Theorycraft Gear, Enchants & 3-Tree Talents</h2>
              <p>
                Build any loadout without needing an in-game character, click any
                paperdoll slot to search Codex items, and publish a public link
                anyone can view or fork.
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
                      setPlanTalents(buildEmptyTalentsForClass(c.name));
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

        <TalentTreesSection
          className={planClass}
          flavor={flavor}
          level={planLevel}
          talents={planTalents}
          editable
          onChangeTalents={setPlanTalents}
        />

        {activePickerSlot !== null ? (
          <SlotItemPickerModal
            slot={activePickerSlot}
            flavor={flavor}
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
            Number(b.flavor === flavor) - Number(a.flavor === flavor) ||
            Number(b.flavor === "forever") - Number(a.flavor === "forever") ||
            b.level - a.level ||
            b.avgItemLevel - a.avgItemLevel,
        );
        const editionMyChars = sortedAllMyChars.filter(
          (c) => c.flavor === flavor,
        );
        const effectiveScope =
          myCharsScope === "edition" && editionMyChars.length > 0
            ? "edition"
            : "all";
        const visibleMyChars =
          effectiveScope === "edition" ? editionMyChars : sortedAllMyChars;

        return (
          <section className="lf-armory-block">
            <div className="lf-armory-block-head">
              <div>
                <h2>My Synced Characters</h2>
                <span>
                  {editionMyChars.length === 0 && sortedAllMyChars.length > 0
                    ? `No ${flavorInfo.shortLabel} characters synced yet — click Sync Battle.net Characters above to import your ${flavorInfo.shortLabel} characters (showing all ${sortedAllMyChars.length} synced characters).`
                    : "Accessible anytime from your Battle.net dropdown menu · Click any character to view or share their public Armory link"}
                </span>
              </div>
              {sortedAllMyChars.length > 0 &&
                editionMyChars.length > 0 &&
                editionMyChars.length < sortedAllMyChars.length && (
                  <div className="lf-kind-pills">
                    <button
                      type="button"
                      className={effectiveScope === "edition" ? "active" : ""}
                      onClick={() => setMyCharsScope("edition")}
                    >
                      {flavorInfo.shortLabel} ({editionMyChars.length})
                    </button>
                    <button
                      type="button"
                      className={effectiveScope === "all" ? "active" : ""}
                      onClick={() => setMyCharsScope("all")}
                    >
                      All Editions ({sortedAllMyChars.length})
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
    </div>
  );
}
