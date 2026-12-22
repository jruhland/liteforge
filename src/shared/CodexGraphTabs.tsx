import { useEffect, useMemo, useState, type MouseEvent } from "react";
import { CopperPrice } from "../marketHelpers";
import { resolveApiBase } from "./client";
import { buildCodexPath } from "./flavors";
import { qualityHex } from "./ui";
import { WowIcon } from "./WowTooltip";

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

const VALID_KINDS = new Set(["item", "spell", "quest", "npc", "object", "area"]);

function edgeTabLabel(direction: "out" | "in", rel: string): string {
  const key = `${direction}:${rel}`;
  const labels: Record<string, string> = {
    "in:drops": "Dropped By",
    "out:drops": "Drops",
    "in:contains": "Contained In",
    "out:contains": "Contains",
    "in:sells": "Sold By",
    "out:sells": "Sells",
    "in:rewards": "Reward From",
    "out:rewards": "Rewards",
    "in:reward_choice": "Choice Reward From",
    "out:reward_choice": "Choice Rewards",
    "in:requires": "Objective Of",
    "out:requires": "Requires",
    "out:starts": "Starts Quest",
    "in:starts": "Started By",
    "in:creates": "Crafted By",
    "out:creates": "Creates",
    "in:reagent": "Reagent For",
    "out:reagent": "Reagents",
    "out:disenchants_into": "Disenchants Into",
    "in:disenchants_into": "Disenchanted From",
    "out:currency_for": "Currency For",
    "in:currency_for": "Bought With",
    "out:teaches": "Teaches",
    "in:teaches": "Taught By",
    "out:on_use": "On Use Effect",
    "in:on_use": "Used By Items",
    "out:on_equip": "Equip Effect",
    "in:on_equip": "Equipped On Items",
    "out:chance_on_hit": "Chance on Hit",
    "in:chance_on_hit": "Procced By Items",
    "out:part_of": "Part of Set",
    "in:part_of": "Set Pieces",
    "out:grants": "Set Bonuses",
    "in:grants": "Granted By Set",
    "out:in_skill": "Skill / Profession",
    "in:in_skill": "Abilities & Recipes",
    "out:child_of": "Parent",
    "in:child_of": "Sub-Entries",
    "out:in_map": "Instance / Continent",
    "in:in_map": "Areas in Map",
    "out:located_in": "Located In",
    "in:located_in": "Found Here",
  };
  if (labels[key]) return labels[key];
  const pretty = rel.replace(/_/g, " ").replace(/\b\w/g, (c) => c.toUpperCase());
  return direction === "in" ? `${pretty} (From)` : pretty;
}

export function CodexGraphTabs(props: {
  flavor: string;
  kind: "item" | "spell" | "quest" | "npc" | "object" | "area";
  id: number;
  onSelectEntity: (ent: {
    kind: "item" | "spell" | "quest" | "npc" | "object" | "area";
    id: number;
  }) => void;
}) {
  const [edges, setEdges] = useState<CodexGraphEdge[]>([]);
  const [activeKey, setActiveKey] = useState<string>("");

  useEffect(() => {
    if (!props.id || props.id <= 0) {
      setEdges([]);
      return;
    }
    let cancelled = false;
    void fetch(
      `${resolveApiBase()}/api/v1/db/edges/${encodeURIComponent(props.kind)}/${props.id}?flavor=${encodeURIComponent(props.flavor)}&limit=100`,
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
    const map = new Map<
      string,
      { key: string; label: string; rows: CodexGraphEdge[] }
    >();
    for (const e of edges) {
      const key = `${e.direction}:${e.rel}`;
      let g = map.get(key);
      if (!g) {
        g = { key, label: edgeTabLabel(e.direction, e.rel), rows: [] };
        map.set(key, g);
      }
      g.rows.push(e);
    }
    return Array.from(map.values());
  }, [edges]);

  const currentGroup =
    groups.find((g) => g.key === activeKey) ?? groups[0] ?? null;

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

  return (
    <div className="lf-section-card" style={{ marginTop: 12 }}>
      <div
        className="lf-guides-row-head"
        style={{ marginBottom: 10, flexWrap: "wrap", gap: 8 }}
      >
        <h3 style={{ margin: 0 }}>Related Connections</h3>
        <div
          className="lf-guides-spec-tabs"
          style={{ flexWrap: "wrap" }}
          role="tablist"
          aria-label="Knowledge graph relations"
        >
          {groups.map((g) => (
            <button
              key={g.key}
              type="button"
              role="tab"
              aria-selected={currentGroup.key === g.key}
              className={`lf-mini-btn ${currentGroup.key === g.key ? "active" : ""}`}
              onClick={() => setActiveKey(g.key)}
            >
              {g.label} ({g.rows.length})
            </button>
          ))}
        </div>
      </div>

      <table className="lf-data-table">
        <thead>
          <tr>
            <th>Entity</th>
            <th>Zone</th>
            <th style={{ textAlign: "right" }}>Details</th>
          </tr>
        </thead>
        <tbody>
          {currentGroup.rows.map((row) => {
            const href = VALID_KINDS.has(row.entityType)
              ? buildCodexPath(props.flavor, {
                  kind: row.entityType,
                  id: row.entityId,
                })
              : undefined;
            const priceCopper =
              typeof row.meta?.price_copper === "number"
                ? row.meta.price_copper
                : 0;
            const dropPct =
              row.samples > 0 && row.count > 0
                ? Math.min(100, (row.count / row.samples) * 100)
                : null;
            return (
              <tr
                key={`${row.direction}:${row.rel}:${row.entityType}:${row.entityId}`}
              >
                <td>
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    {row.icon ? (
                      <WowIcon
                        icon={row.icon}
                        quality={row.quality ?? 1}
                        size={22}
                        alt={row.name}
                      />
                    ) : null}
                    {href ? (
                      <a
                        href={href}
                        className="lf-text-link"
                        onClick={(e) =>
                          handleClick(e, row.entityType, row.entityId)
                        }
                      >
                        <strong
                          style={{
                            color:
                              row.entityType === "item" && row.quality != null
                                ? qualityHex(row.quality)
                                : undefined,
                          }}
                        >
                          {row.name}
                        </strong>
                      </a>
                    ) : (
                      <strong>{row.name}</strong>
                    )}
                    <span className="meta" style={{ fontSize: "0.78rem" }}>
                      {row.entityType}
                    </span>
                  </div>
                </td>
                <td className="meta">{row.zoneName || "—"}</td>
                <td style={{ textAlign: "right" }}>
                  {priceCopper > 0 ? (
                    <CopperPrice copper={priceCopper} />
                  ) : dropPct != null ? (
                    <span className="gold-accent">
                      <strong>{dropPct.toFixed(1)}%</strong>{" "}
                      <span className="meta">
                        ({row.count}/{row.samples})
                      </span>
                    </span>
                  ) : row.count > 1 ? (
                    <span className="meta">×{row.count}</span>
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
  );
}
