import { useMemo, useState, type MouseEvent } from "react";
import { CopperPrice } from "./market-helpers";
import { buildCodexPath } from "../lib/flavors";
import type { CodexItemDetail } from "../lib/types";
import { FactionBadge, qualityHex } from "./ui";
import { WowItemTrigger } from "./wow-tooltip";

type SourceTab =
  | "dropped"
  | "quest"
  | "objective"
  | "vendor"
  | "container"
  | "crafted"
  | "reagent";

export interface CodexItemSourcesCardProps {
  flavor: string;
  item: CodexItemDetail;
  onSelectEntity: (ent: {
    kind: "item" | "quest" | "npc" | "object" | "spell";
    id: number;
  }) => void;
}

function QuestOnlyDropBadge() {
  return (
    <span
      className="lf-quest-only-pill"
      title="Quest-only item — drop rate is measured strictly against on-quest kills/opens so non-quest kills do not dilute it."
    >
      Quest Only
    </span>
  );
}

export function CodexItemSourcesCard({
  flavor,
  item,
  onSelectEntity,
}: CodexItemSourcesCardProps) {
  const counts = useMemo(
    () => ({
      dropped: item.droppedBy?.length ?? 0,
      quest: item.rewardFromQuests?.length ?? 0,
      objective: item.objectiveOfQuests?.length ?? 0,
      vendor: item.soldBy?.length ?? 0,
      container: item.containedIn?.length ?? 0,
      crafted: item.craftedBy?.length ?? 0,
      reagent: item.reagentFor?.length ?? 0,
    }),
    [item],
  );

  const availableTabs = useMemo(() => {
    const all: Array<{ id: SourceTab; label: string; count: number }> = [
      { id: "dropped", label: "Dropped By", count: counts.dropped },
      { id: "quest", label: "Quest Reward", count: counts.quest },
      { id: "objective", label: "Objective Of", count: counts.objective },
      { id: "vendor", label: "Sold By", count: counts.vendor },
      { id: "container", label: "Contained In", count: counts.container },
      { id: "crafted", label: "Crafted By", count: counts.crafted },
      { id: "reagent", label: "Reagent For", count: counts.reagent },
    ];
    return all.filter((t) => t.count > 0);
  }, [counts]);

  const defaultTab: SourceTab = availableTabs[0]?.id ?? "dropped";
  const [activeTab, setActiveTab] = useState<SourceTab>(defaultTab);
  const currentTab: SourceTab = availableTabs.some((t) => t.id === activeTab)
    ? activeTab
    : defaultTab;

  const handleEntityClick = (
    e: MouseEvent<HTMLAnchorElement>,
    kind: "item" | "quest" | "npc" | "object" | "spell",
    id: number,
  ) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) {
      return;
    }
    e.preventDefault();
    onSelectEntity({ kind, id });
  };

  return (
    <div className="lf-section-card" style={{ marginTop: 12 }}>
      <div
        className="lf-guides-row-head"
        style={{ marginBottom: 10, flexWrap: "wrap", gap: 8 }}
      >
        <h3 style={{ margin: 0 }}>How to Acquire &amp; Use</h3>
        {availableTabs.length > 0 && (
          <div className="lf-guides-spec-tabs" style={{ flexWrap: "wrap" }} role="tablist">
            {availableTabs.map((t) => (
              <button
                key={t.id}
                type="button"
                role="tab"
                aria-selected={currentTab === t.id}
                className={`lf-mini-btn ${currentTab === t.id ? "active" : ""}`}
                onClick={() => setActiveTab(t.id)}
              >
                {t.label} ({t.count})
              </button>
            ))}
          </div>
        )}
      </div>

      {availableTabs.length === 0 ? (
        <p className="meta" style={{ margin: 0 }}>
          No quest rewards, NPC drops, vendors, containers, or recipes have been
          observed for this item yet. Play with{" "}
          <strong>LiteForge Companion</strong> to populate sources automatically.
        </p>
      ) : currentTab === "quest" || currentTab === "objective" ? (
        <table className="lf-data-table">
          <thead>
            <tr>
              <th>Quest</th>
              <th>Zone</th>
              <th>Level</th>
            </tr>
          </thead>
          <tbody>
            {(currentTab === "quest"
              ? item.rewardFromQuests
              : (item.objectiveOfQuests ?? [])
            ).map((rq) => {
              const href = buildCodexPath(flavor, { kind: "quest", id: rq.id });
              return (
                <tr key={rq.id}>
                  <td>
                    <a
                      href={href}
                      className="lf-text-link"
                      onClick={(e) => handleEntityClick(e, "quest", rq.id)}
                    >
                      <strong>{rq.name}</strong>
                    </a>
                  </td>
                  <td className="meta">{rq.zoneName || "—"}</td>
                  <td className="meta">
                    Lv {rq.questLevel || rq.reqLevel || "?"}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      ) : currentTab === "dropped" ? (
        <table className="lf-data-table">
          <thead>
            <tr>
              <th>NPC</th>
              <th>Zone</th>
              <th>Level</th>
              <th style={{ textAlign: "right" }}>Drop Chance</th>
            </tr>
          </thead>
          <tbody>
            {item.droppedBy.map((d) => {
              const href = buildCodexPath(flavor, { kind: "npc", id: d.npcId });
              return (
                <tr key={`${d.npcId}-${d.zoneName}`}>
                  <td>
                    <a
                      href={href}
                      className="lf-text-link"
                      onClick={(e) => handleEntityClick(e, "npc", d.npcId)}
                    >
                      <strong>{d.npcName}</strong>
                    </a>
                    {d.rank >= 3 ? (
                      <span className="lf-codex-chip boss">Boss</span>
                    ) : d.rank === 1 ? (
                      <span className="lf-codex-chip elite">Elite</span>
                    ) : d.rank === 2 || d.rank === 4 ? (
                      <span className="lf-codex-chip rare">Rare</span>
                    ) : null}
                  </td>
                  <td>
                    {d.zoneName || "—"}
                    {d.x > 0 && d.y > 0 && (
                      <span className="meta">
                        {" "}
                        ({d.x.toFixed(1)}, {d.y.toFixed(1)})
                      </span>
                    )}
                  </td>
                  <td className="meta">
                    {d.maxLevel > 0
                      ? d.minLevel > 0 && d.minLevel !== d.maxLevel
                        ? `${d.minLevel}–${d.maxLevel}`
                        : d.maxLevel
                      : "—"}
                  </td>
                  <td style={{ textAlign: "right" }}>
                    {d.dropPct != null ? (
                      <div
                        style={{
                          display: "inline-flex",
                          flexDirection: "column",
                          alignItems: "flex-end",
                          gap: 3,
                        }}
                      >
                        <span className="gold-accent">
                          <strong>{d.dropPct.toFixed(1)}%</strong>{" "}
                          <span className="meta">
                            (
                            {d.isQuestOnly && (d.questKillSamples ?? 0) > 0
                              ? `${d.questDropCount ?? d.dropCount}/${d.questKillSamples}`
                              : `${d.dropCount}/${d.killSamples}`}
                            )
                          </span>
                        </span>
                        {d.isQuestOnly && <QuestOnlyDropBadge />}
                      </div>
                    ) : (
                      <span className="meta">
                        Confirmed Drop
                        {d.isQuestOnly && (
                          <>
                            {" "}
                            <QuestOnlyDropBadge />
                          </>
                        )}
                      </span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      ) : currentTab === "vendor" ? (
        <table className="lf-data-table">
          <thead>
            <tr>
              <th>Vendor</th>
              <th>Zone</th>
              <th>Faction</th>
              <th style={{ textAlign: "right" }}>Price</th>
            </tr>
          </thead>
          <tbody>
            {item.soldBy.map((v) => {
              const href = buildCodexPath(flavor, { kind: "npc", id: v.npcId });
              return (
                <tr key={v.npcId}>
                  <td>
                    <a
                      href={href}
                      className="lf-text-link"
                      onClick={(e) => handleEntityClick(e, "npc", v.npcId)}
                    >
                      <strong>{v.npcName}</strong>
                    </a>
                    {v.subName && (
                      <div className="meta">&lt;{v.subName}&gt;</div>
                    )}
                  </td>
                  <td>
                    {v.zoneName || "—"}
                    {v.x > 0 && v.y > 0 && (
                      <span className="meta">
                        {" "}
                        ({v.x.toFixed(1)}, {v.y.toFixed(1)})
                      </span>
                    )}
                  </td>
                  <td>
                    <FactionBadge faction={v.faction} />
                  </td>
                  <td style={{ textAlign: "right" }}>
                    {v.priceCopper > 0 ? (
                      <CopperPrice copper={v.priceCopper} />
                    ) : (
                      <span className="meta">Vendor</span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      ) : currentTab === "container" ? (
        <table className="lf-data-table">
          <thead>
            <tr>
              <th>Object / Node</th>
              <th>Zone</th>
              <th style={{ textAlign: "right" }}>Drop Rate</th>
            </tr>
          </thead>
          <tbody>
            {(item.containedIn || []).map((o) => {
              const href = buildCodexPath(flavor, {
                kind: "object",
                id: o.objectId,
              });
              return (
                <tr key={o.objectId}>
                  <td>
                    <a
                      href={href}
                      className="lf-text-link"
                      onClick={(e) =>
                        handleEntityClick(e, "object", o.objectId)
                      }
                    >
                      <strong>{o.objectName}</strong>
                    </a>{" "}
                    {o.objectType && (
                      <span className="lf-codex-chip neutral">
                        {o.objectType}
                      </span>
                    )}
                  </td>
                  <td>
                    {o.zoneName || "—"}
                    {o.x > 0 && o.y > 0 && (
                      <span className="meta">
                        {" "}
                        ({o.x.toFixed(1)}, {o.y.toFixed(1)})
                      </span>
                    )}
                  </td>
                  <td style={{ textAlign: "right" }}>
                    {o.dropPct != null ? (
                      <span className="gold-accent">
                        <strong>{o.dropPct.toFixed(1)}%</strong>{" "}
                        <span className="meta">
                          ({o.dropCount}/{o.openSamples})
                        </span>
                      </span>
                    ) : (
                      <span className="meta">Observed</span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      ) : currentTab === "crafted" ? (
        <div className="lf-recipe-list">
          {(item.craftedBy || []).map((rec) => {
            const spellHref = buildCodexPath(flavor, {
              kind: "spell",
              id: rec.spellId,
            });
            return (
              <div key={rec.spellId} className="lf-recipe-card">
                <div className="lf-recipe-head">
                  <a
                    href={spellHref}
                    className="lf-recipe-title-btn"
                    style={{ textDecoration: "none" }}
                    onClick={(e) => handleEntityClick(e, "spell", rec.spellId)}
                  >
                    {rec.name}
                  </a>
                  {rec.profession && (
                    <span className="lf-codex-chip neutral">
                      {rec.profession}
                    </span>
                  )}
                </div>
                {rec.reagents.length > 0 && (
                  <div className="lf-recipe-reagents">
                    {rec.reagents.map((rg) => {
                      const rgHref = buildCodexPath(flavor, {
                        kind: "item",
                        id: rg.itemId,
                      });
                      return (
                        <a
                          key={rg.itemId}
                          href={rgHref}
                          className="lf-recipe-reagent-pill"
                          style={{ textDecoration: "none" }}
                          onClick={(e) =>
                            handleEntityClick(e, "item", rg.itemId)
                          }
                        >
                          <WowItemTrigger
                            itemId={rg.itemId}
                            flavor={item.flavor}
                            showIcon
                            iconSize={18}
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
                      );
                    })}
                  </div>
                )}
                {(rec.craftCostCopper != null || rec.profitCopper != null) && (
                  <div className="lf-recipe-econ">
                    {rec.craftCostCopper != null && (
                      <span className="meta">
                        Craft Cost: <CopperPrice copper={rec.craftCostCopper} />
                      </span>
                    )}
                    {rec.profitCopper != null && (
                      <span
                        className={
                          rec.profitCopper >= 0
                            ? "lf-mover-delta up"
                            : "lf-mover-delta down"
                        }
                      >
                        {rec.profitCopper >= 0 ? "+" : "−"}
                        <CopperPrice copper={Math.abs(rec.profitCopper)} />{" "}
                        profit
                      </span>
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      ) : (
        <div className="lf-recipe-list">
          {(item.reagentFor || []).map((rec) => {
            const outHref = buildCodexPath(flavor, {
              kind: "item",
              id: rec.outputItemId,
            });
            return (
              <div key={rec.spellId} className="lf-recipe-card">
                <div className="lf-recipe-head">
                  <a
                    href={outHref}
                    className="lf-recipe-title-btn"
                    style={{ textDecoration: "none" }}
                    onClick={(e) =>
                      handleEntityClick(e, "item", rec.outputItemId)
                    }
                  >
                    <WowItemTrigger
                      itemId={rec.outputItemId}
                      flavor={item.flavor}
                      showIcon
                      iconSize={20}
                      seed={{
                        name: rec.outputName,
                        quality: rec.outputQuality,
                        icon: rec.outputIcon,
                        marketCopper: rec.outputMarketCopper,
                      }}
                    >
                      <span style={{ color: qualityHex(rec.outputQuality) }}>
                        {rec.outputCount > 1 ? `${rec.outputCount}× ` : ""}
                        {rec.outputName}
                      </span>
                    </WowItemTrigger>
                  </a>
                  {rec.profession && (
                    <span className="lf-codex-chip neutral">
                      {rec.profession}
                    </span>
                  )}
                </div>
                {(rec.craftCostCopper != null || rec.profitCopper != null) && (
                  <div className="lf-recipe-econ">
                    {rec.craftCostCopper != null && (
                      <span className="meta">
                        Reagents: <CopperPrice copper={rec.craftCostCopper} />
                      </span>
                    )}
                    {rec.profitCopper != null && (
                      <span
                        className={
                          rec.profitCopper >= 0
                            ? "lf-mover-delta up"
                            : "lf-mover-delta down"
                        }
                      >
                        {rec.profitCopper >= 0 ? "+" : "−"}
                        <CopperPrice copper={Math.abs(rec.profitCopper)} />
                      </span>
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
