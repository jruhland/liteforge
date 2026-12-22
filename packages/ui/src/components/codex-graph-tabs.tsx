import { useEffect, useMemo, useState, type MouseEvent } from "react";
import { CopperPrice } from "./market-helpers";
import { resolveApiBase } from "../lib/client";
import { buildCodexPath } from "../lib/flavors";
import type { CodexItemDetail, CodexRecipeReagent } from "../lib/types";
import { FactionBadge, qualityHex } from "./ui";
import { WowIcon, WowItemTrigger, WowSpellTrigger } from "./wow-tooltip";

export interface CodexGraphEdge {
  direction: "out" | "in";
  rel: string;
  entityType: string;
  entityId: number;
  name: string;
  icon: string;
  zoneName: string;
  quality?: number | null;
  count: number;
  samples: number;
  meta: Record<string, unknown>;
}

interface UnifiedRelRow {
  key: string;
  tabKey: string;
  tabLabel: string;
  tabOrder: number;
  entityType: string;
  entityId: number;
  name: string;
  subName?: string;
  icon?: string;
  quality?: number | null;
  zoneName?: string;
  coords?: string;
  levelText?: string;
  chip?: { label: string; cls: string };
  faction?: string;
  profession?: string;
  reagents?: CodexRecipeReagent[];
  dropPct?: number | null;
  sampleText?: string;
  priceCopper?: number;
  craftCostCopper?: number | null;
  profitCopper?: number | null;
  count?: number;
  isQuestOnly?: boolean;
  thresholdText?: string;
}

const VALID_KINDS = new Set(["item", "spell", "quest", "npc", "object", "area"]);

const TAB_META: Record<string, { label: string; order: number }> = {
  "in:drops": { label: "Dropped By", order: 10 },
  "out:drops": { label: "Drops", order: 10 },
  "in:contains": { label: "Contained In", order: 15 },
  "out:contains": { label: "Contains", order: 15 },
  "in:sells": { label: "Sold By", order: 20 },
  "out:sells": { label: "Sells", order: 20 },
  "in:rewards": { label: "Reward From", order: 25 },
  "out:rewards": { label: "Rewards", order: 25 },
  "in:reward_choice": { label: "Choice Reward", order: 26 },
  "out:reward_choice": { label: "Choice Rewards", order: 26 },
  "in:requires": { label: "Objective Of", order: 30 },
  "out:requires": { label: "Requires", order: 30 },
  "out:starts": { label: "Starts Quest", order: 35 },
  "in:starts": { label: "Started By", order: 35 },
  "out:ends": { label: "Ends Quest", order: 36 },
  "in:ends": { label: "Turned In To", order: 36 },
  "out:casts": { label: "Abilities", order: 38 },
  "in:casts": { label: "Cast By NPCs", order: 38 },
  "in:creates": { label: "Created By", order: 40 },
  "out:creates": { label: "Creates", order: 40 },
  "in:reagent": { label: "Reagent For", order: 45 },
  "out:reagent": { label: "Reagents", order: 45 },
  "out:teaches": { label: "Teaches", order: 50 },
  "in:teaches": { label: "Taught By", order: 50 },
  "out:on_use": { label: "On Use", order: 55 },
  "in:on_use": { label: "Used By Items", order: 55 },
  "out:on_equip": { label: "Equip Effect", order: 56 },
  "in:on_equip": { label: "Equipped On", order: 56 },
  "out:chance_on_hit": { label: "Chance on Hit", order: 57 },
  "in:chance_on_hit": { label: "Procced By", order: 57 },
  "out:part_of": { label: "Item Set", order: 60 },
  "in:part_of": { label: "Set Pieces", order: 60 },
  "out:grants": { label: "Set Bonuses", order: 62 },
  "in:grants": { label: "Granted By Set", order: 62 },
  "out:in_skill": { label: "Skill / Profession", order: 65 },
  "in:in_skill": { label: "Abilities & Recipes", order: 65 },
  "out:disenchants_into": { label: "Disenchants Into", order: 70 },
  "in:disenchants_into": { label: "Disenchanted From", order: 70 },
  "out:currency_for": { label: "Currency For", order: 75 },
  "in:currency_for": { label: "Bought With", order: 75 },
  "out:located_in": { label: "Located In", order: 80 },
  "in:located_in": { label: "Found Here", order: 80 },
  "out:child_of": { label: "Parent", order: 85 },
  "in:child_of": { label: "Sub-Entries", order: 85 },
  "out:in_map": { label: "Instance / Map", order: 90 },
  "in:in_map": { label: "Areas", order: 90 },
};

function resolveTabMeta(direction: "out" | "in", rel: string): { label: string; order: number } {
  const key = `${direction}:${rel}`;
  if (TAB_META[key]) return TAB_META[key];
  const pretty = rel.replace(/_/g, " ").replace(/\b\w/g, (c) => c.toUpperCase());
  return {
    label: direction === "in" ? `${pretty} (From)` : pretty,
    order: 95,
  };
}

export function CodexGraphTabs(props: {
  flavor: string;
  kind: "item" | "spell" | "quest" | "npc" | "object" | "area";
  id: number;
  /** Optional hydrated item detail whose relations merge & deduplicate into the same tab bar. */
  itemDetail?: CodexItemDetail | null;
  onSelectEntity: (ent: {
    kind: "item" | "spell" | "quest" | "npc" | "object" | "area";
    id: number;
  }) => void;
}) {
  const [edges, setEdges] = useState<CodexGraphEdge[]>([]);
  const [activeKey, setActiveKey] = useState<string>("");
  const [filterText, setFilterText] = useState<string>("");

  useEffect(() => {
    setFilterText("");
    if (!props.id || props.id <= 0) {
      setEdges([]);
      return;
    }
    let cancelled = false;
    void fetch(
      `${resolveApiBase()}/api/v1/db/edges/${encodeURIComponent(props.kind)}/${props.id}?flavor=${encodeURIComponent(props.flavor)}&limit=150`,
    )
      .then((r) => (r.ok ? r.json() : null))
      .then((d: { edges?: CodexGraphEdge[] } | null) => {
        if (!cancelled && Array.isArray(d?.edges)) {
          setEdges(d!.edges);
        }
      })
      .catch(() => {
        if (!cancelled) setEdges([]);
      });
    return () => {
      cancelled = true;
    };
  }, [props.flavor, props.kind, props.id]);

  const groups = useMemo(() => {
    const byTab = new Map<
      string,
      { key: string; label: string; order: number; rows: Map<string, UnifiedRelRow> }
    >();

    const pushRow = (row: UnifiedRelRow) => {
      let g = byTab.get(row.tabKey);
      if (!g) {
        g = {
          key: row.tabKey,
          label: row.tabLabel,
          order: row.tabOrder,
          rows: new Map(),
        };
        byTab.set(row.tabKey, g);
      }
      // Deduplicate by (entityType, entityId) within a tab — richer itemDetail rows win
      if (!g.rows.has(row.key)) {
        g.rows.set(row.key, row);
      }
    };

    // 1) Seed rich item-detail sources first (if present) so drop rates/reagents/prices are preserved
    const it = props.itemDetail;
    if (it && props.kind === "item" && it.id === props.id) {
      for (const d of it.droppedBy ?? []) {
        const meta = resolveTabMeta("in", "drops");
        pushRow({
          key: `npc:${d.npcId}`,
          tabKey: "in:drops",
          tabLabel: meta.label,
          tabOrder: meta.order,
          entityType: "npc",
          entityId: d.npcId,
          name: d.npcName,
          zoneName: d.zoneName,
          coords: d.x > 0 && d.y > 0 ? `${d.x.toFixed(1)}, ${d.y.toFixed(1)}` : undefined,
          levelText:
            d.maxLevel > 0
              ? d.minLevel > 0 && d.minLevel !== d.maxLevel
                ? `${d.minLevel}–${d.maxLevel}`
                : String(d.maxLevel)
              : undefined,
          chip:
            d.rank >= 3
              ? { label: "Boss", cls: "boss" }
              : d.rank === 1
                ? { label: "Elite", cls: "elite" }
                : d.rank === 2 || d.rank === 4
                  ? { label: "Rare", cls: "rare" }
                  : undefined,
          dropPct: d.dropPct,
          sampleText:
            d.isQuestOnly && (d.questKillSamples ?? 0) > 0
              ? `${d.questDropCount ?? d.dropCount}/${d.questKillSamples}`
              : d.killSamples > 0
                ? `${d.dropCount}/${d.killSamples}`
                : undefined,
          isQuestOnly: d.isQuestOnly,
        });
      }
      for (const o of it.containedIn ?? []) {
        const meta = resolveTabMeta("in", "contains");
        pushRow({
          key: `object:${o.objectId}`,
          tabKey: "in:contains",
          tabLabel: meta.label,
          tabOrder: meta.order,
          entityType: "object",
          entityId: o.objectId,
          name: o.objectName,
          zoneName: o.zoneName,
          coords: o.x > 0 && o.y > 0 ? `${o.x.toFixed(1)}, ${o.y.toFixed(1)}` : undefined,
          chip: o.objectType ? { label: o.objectType, cls: "neutral" } : undefined,
          dropPct: o.dropPct,
          sampleText: o.openSamples > 0 ? `${o.dropCount}/${o.openSamples}` : undefined,
        });
      }
      for (const v of it.soldBy ?? []) {
        const meta = resolveTabMeta("in", "sells");
        pushRow({
          key: `npc:${v.npcId}`,
          tabKey: "in:sells",
          tabLabel: meta.label,
          tabOrder: meta.order,
          entityType: "npc",
          entityId: v.npcId,
          name: v.npcName,
          subName: v.subName || undefined,
          zoneName: v.zoneName,
          coords: v.x > 0 && v.y > 0 ? `${v.x.toFixed(1)}, ${v.y.toFixed(1)}` : undefined,
          faction: v.faction,
          priceCopper: v.priceCopper,
        });
      }
      for (const rq of it.rewardFromQuests ?? []) {
        const meta = resolveTabMeta("in", "rewards");
        pushRow({
          key: `quest:${rq.id}`,
          tabKey: "in:rewards",
          tabLabel: meta.label,
          tabOrder: meta.order,
          entityType: "quest",
          entityId: rq.id,
          name: rq.name,
          zoneName: rq.zoneName,
          levelText: rq.questLevel || rq.reqLevel ? `Lv ${rq.questLevel || rq.reqLevel}` : undefined,
        });
      }
      for (const oq of it.objectiveOfQuests ?? []) {
        const meta = resolveTabMeta("in", "requires");
        pushRow({
          key: `quest:${oq.id}`,
          tabKey: "in:requires",
          tabLabel: meta.label,
          tabOrder: meta.order,
          entityType: "quest",
          entityId: oq.id,
          name: oq.name,
          zoneName: oq.zoneName,
          levelText: oq.questLevel || oq.reqLevel ? `Lv ${oq.questLevel || oq.reqLevel}` : undefined,
        });
      }
      for (const rec of it.craftedBy ?? []) {
        const meta = resolveTabMeta("in", "creates");
        pushRow({
          key: `spell:${rec.spellId}`,
          tabKey: "in:creates",
          tabLabel: meta.label,
          tabOrder: meta.order,
          entityType: "spell",
          entityId: rec.spellId,
          name: rec.name,
          profession: rec.profession || undefined,
          reagents: rec.reagents,
          craftCostCopper: rec.craftCostCopper,
          profitCopper: rec.profitCopper,
        });
      }
      for (const rec of it.reagentFor ?? []) {
        const meta = resolveTabMeta("in", "reagent");
        const targetIsItem = rec.outputItemId > 0;
        pushRow({
          key: targetIsItem ? `item:${rec.outputItemId}` : `spell:${rec.spellId}`,
          tabKey: "in:reagent",
          tabLabel: meta.label,
          tabOrder: meta.order,
          entityType: targetIsItem ? "item" : "spell",
          entityId: targetIsItem ? rec.outputItemId : rec.spellId,
          name: targetIsItem ? rec.outputName : rec.name,
          icon: targetIsItem ? rec.outputIcon : undefined,
          quality: targetIsItem ? rec.outputQuality : null,
          profession: rec.profession || undefined,
          reagents: rec.reagents,
          craftCostCopper: rec.craftCostCopper,
          profitCopper: rec.profitCopper,
          count: rec.outputCount > 1 ? rec.outputCount : undefined,
        });
      }
    }

    // 2) Merge all Postgres knowledge-graph 1st-level edges
    for (const e of edges) {
      const tabKey = `${e.direction}:${e.rel}`;
      const meta = resolveTabMeta(e.direction, e.rel);
      const priceCopper =
        typeof e.meta?.price_copper === "number" ? e.meta.price_copper : 0;
      const dropPct =
        e.samples > 0 && e.count > 0
          ? Math.min(100, (e.count / e.samples) * 100)
          : null;
      const profession =
        typeof e.meta?.profession === "string" && e.meta.profession
          ? e.meta.profession
          : undefined;
      pushRow({
        key: `${e.entityType}:${e.entityId}`,
        tabKey,
        tabLabel: meta.label,
        tabOrder: meta.order,
        entityType: e.entityType,
        entityId: e.entityId,
        name: e.name,
        icon: e.icon || undefined,
        quality: e.quality,
        zoneName: e.zoneName || undefined,
        profession,
        priceCopper: priceCopper > 0 ? priceCopper : undefined,
        dropPct,
        sampleText: e.samples > 0 ? `${e.count}/${e.samples}` : undefined,
        count: e.rel !== "grants" && e.count > 1 ? e.count : undefined,
        thresholdText: e.rel === "grants" && e.count > 0 ? `${e.count} pc` : undefined,
      });
    }

    return Array.from(byTab.values())
      .map((g) => ({
        key: g.key,
        label: g.label,
        order: g.order,
        rows: Array.from(g.rows.values()),
      }))
      .sort((a, b) => a.order - b.order || a.label.localeCompare(b.label));
  }, [edges, props.itemDetail, props.kind, props.id]);

  const currentGroup =
    groups.find((g) => g.key === activeKey) ?? groups[0] ?? null;

  const filteredRows = useMemo(() => {
    if (!currentGroup) return [];
    const q = filterText.trim().toLowerCase();
    if (!q) return currentGroup.rows;
    return currentGroup.rows.filter(
      (r) =>
        r.name.toLowerCase().includes(q) ||
        (r.zoneName || "").toLowerCase().includes(q) ||
        (r.profession || "").toLowerCase().includes(q),
    );
  }, [currentGroup, filterText]);

  if (!currentGroup) return null;

  const handleClick = (
    e: MouseEvent<HTMLAnchorElement>,
    entityType: string,
    entityId: number,
  ) => {
    if (
      !VALID_KINDS.has(entityType) ||
      e.metaKey ||
      e.ctrlKey ||
      e.shiftKey ||
      e.altKey ||
      e.button !== 0
    ) {
      return;
    }
    e.preventDefault();
    props.onSelectEntity({
      kind: entityType as "item" | "spell" | "quest" | "npc" | "object" | "area",
      id: entityId,
    });
  };

  const hasZoneCol = currentGroup.rows.some((r) => Boolean(r.zoneName));
  const hasLevelCol = currentGroup.rows.some((r) => Boolean(r.levelText));
  const hasProfCol = currentGroup.rows.some((r) => Boolean(r.profession));
  const hasFactionCol = currentGroup.rows.some((r) => Boolean(r.faction));
  const hasReagentsCol = currentGroup.rows.some(
    (r) => (r.reagents?.length ?? 0) > 0,
  );

  return (
    <div className="lf-rel-panel">
      {/* Wowhead-style horizontal relationship tab bar */}
      <div className="lf-rel-tabbar" role="tablist" aria-label="Relationships">
        {groups.map((g) => {
          const isActive = currentGroup.key === g.key;
          return (
            <button
              key={g.key}
              type="button"
              role="tab"
              aria-selected={isActive}
              className={`lf-rel-tab ${isActive ? "active" : ""}`}
              onClick={() => {
                setActiveKey(g.key);
                setFilterText("");
              }}
            >
              <span>{g.label}</span>
              <span className="lf-rel-tab-count">({g.rows.length})</span>
            </button>
          );
        })}

        {currentGroup.rows.length > 8 && (
          <div className="lf-rel-filter-wrap">
            <input
              type="search"
              className="lf-input lf-rel-filter-input"
              aria-label={`Filter ${currentGroup.label}`}
              placeholder={`Filter ${currentGroup.label.toLowerCase()}…`}
              value={filterText}
              onChange={(e) => setFilterText(e.currentTarget.value)}
            />
          </div>
        )}
      </div>

      {/* Dense, scannable data table for the active relationship tab */}
      <div className="lf-rel-table-wrap">
        <table className="lf-data-table lf-rel-table">
          <thead>
            <tr>
              <th>Name</th>
              {hasReagentsCol && <th>Reagents</th>}
              {hasProfCol && <th>Skill</th>}
              {hasZoneCol && <th>Zone</th>}
              {hasLevelCol && <th>Level</th>}
              {hasFactionCol && <th>Faction</th>}
              <th style={{ textAlign: "right" }}>Info</th>
            </tr>
          </thead>
          <tbody>
            {filteredRows.map((row) => {
              const href = VALID_KINDS.has(row.entityType)
                ? buildCodexPath(props.flavor, {
                    kind: row.entityType,
                    id: row.entityId,
                  })
                : undefined;

              const nameNode =
                row.entityType === "item" ? (
                  <WowItemTrigger
                    itemId={row.entityId}
                    flavor={props.flavor}
                    showIcon
                    iconSize={22}
                    seed={{
                      name: row.name,
                      quality: row.quality ?? 1,
                      icon: row.icon || "",
                    }}
                  >
                    <span style={{ color: qualityHex(row.quality ?? 1), fontWeight: 600 }}>
                      {row.count && row.count > 1 ? `${row.count}× ` : ""}
                      {row.name}
                    </span>
                  </WowItemTrigger>
                ) : row.entityType === "spell" ? (
                  <WowSpellTrigger
                    spellId={row.entityId}
                    flavor={props.flavor}
                    showIcon
                    iconSize={22}
                    seedName={row.name}
                    seedIcon={row.icon || ""}
                  >
                    <span style={{ fontWeight: 600 }}>{row.name}</span>
                  </WowSpellTrigger>
                ) : (
                  <span style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
                    {row.icon ? (
                      <WowIcon
                        icon={row.icon}
                        quality={row.quality ?? 1}
                        size={22}
                        alt={row.name}
                      />
                    ) : null}
                    <span style={{ fontWeight: 600 }}>{row.name}</span>
                  </span>
                );

              return (
                <tr key={row.key}>
                  <td>
                    <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                      {href ? (
                        <a
                          href={href}
                          className="lf-text-link"
                          style={{ textDecoration: "none" }}
                          onClick={(e) => handleClick(e, row.entityType, row.entityId)}
                        >
                          {nameNode}
                        </a>
                      ) : (
                        nameNode
                      )}
                      {row.chip && (
                        <span className={`lf-codex-chip ${row.chip.cls}`}>
                          {row.chip.label}
                        </span>
                      )}
                      {row.subName && (
                        <span className="meta" style={{ fontSize: "0.78rem" }}>
                          &lt;{row.subName}&gt;
                        </span>
                      )}
                    </div>
                  </td>

                  {hasReagentsCol && (
                    <td>
                      <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                        {(row.reagents ?? []).map((rg) => (
                          <a
                            key={rg.itemId}
                            href={buildCodexPath(props.flavor, { kind: "item", id: rg.itemId })}
                            className="lf-text-link"
                            style={{ fontSize: "0.82rem", textDecoration: "none" }}
                            onClick={(e) => handleClick(e, "item", rg.itemId)}
                          >
                            <WowItemTrigger
                              itemId={rg.itemId}
                              flavor={props.flavor}
                              showIcon
                              iconSize={16}
                              seed={{
                                name: rg.name,
                                quality: rg.quality,
                                icon: rg.icon,
                                marketCopper: rg.unitCopper,
                              }}
                            >
                              <span style={{ color: qualityHex(rg.quality) }}>
                                {rg.count}× {rg.name}
                              </span>
                            </WowItemTrigger>
                          </a>
                        ))}
                      </div>
                    </td>
                  )}

                  {hasProfCol && (
                    <td className="meta">
                      {row.profession ? (
                        <span className="lf-codex-chip neutral">{row.profession}</span>
                      ) : (
                        "—"
                      )}
                    </td>
                  )}

                  {hasZoneCol && (
                    <td className="meta">
                      {row.zoneName || "—"}
                      {row.coords ? ` (${row.coords})` : ""}
                    </td>
                  )}

                  {hasLevelCol && <td className="meta">{row.levelText || "—"}</td>}

                  {hasFactionCol && (
                    <td>
                      {row.faction ? <FactionBadge faction={row.faction} /> : <span className="meta">—</span>}
                    </td>
                  )}

                  <td style={{ textAlign: "right", whiteSpace: "nowrap" }}>
                    {row.dropPct != null ? (
                      <span className="gold-accent">
                        <strong>{row.dropPct.toFixed(1)}%</strong>
                        {row.sampleText ? (
                          <span className="meta"> ({row.sampleText})</span>
                        ) : null}
                      </span>
                    ) : row.priceCopper && row.priceCopper > 0 ? (
                      <CopperPrice copper={row.priceCopper} />
                    ) : row.profitCopper != null ? (
                      <span
                        className={
                          row.profitCopper >= 0
                            ? "lf-mover-delta up"
                            : "lf-mover-delta down"
                        }
                      >
                        {row.profitCopper >= 0 ? "+" : "−"}
                        <CopperPrice copper={Math.abs(row.profitCopper)} />
                      </span>
                    ) : row.craftCostCopper != null ? (
                      <span className="meta">
                        <CopperPrice copper={row.craftCostCopper} />
                      </span>
                    ) : row.thresholdText ? (
                      <span className="lf-codex-chip neutral">{row.thresholdText}</span>
                    ) : row.count && row.count > 1 ? (
                      <span className="meta">×{row.count}</span>
                    ) : (
                      <span className="meta">
                        {row.entityType.replace(/_/g, " ")}
                      </span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}
