import { useMemo, useState } from "react";
import type { CodexItemDetail } from "./types";

type SourceTab =
  | "dropped"
  | "quest"
  | "vendor"
  | "container"
  | "crafted"
  | "reagent";

export interface CodexItemSourcesCardProps {
  item: CodexItemDetail;
  onSelectEntity: (ent: {
    kind: "item" | "quest" | "npc" | "object" | "spell";
    id: number;
  }) => void;
}

export function CodexItemSourcesCard({
  item,
  onSelectEntity,
}: CodexItemSourcesCardProps) {
  const counts = useMemo(
    () => ({
      dropped: item.droppedBy?.length ?? 0,
      quest: item.rewardFromQuests?.length ?? 0,
      vendor: item.soldBy?.length ?? 0,
      container: item.containedIn?.length ?? 0,
      crafted: item.craftedBy?.length ?? 0,
      reagent: item.reagentFor?.length ?? 0,
    }),
    [item],
  );

  const availableTabs = useMemo(() => {
    const all: Array<{ id: SourceTab; label: string; count: number }> = [
      { id: "quest", label: "Quest Reward", count: counts.quest },
      { id: "dropped", label: "Dropped By", count: counts.dropped },
      { id: "vendor", label: "Sold By", count: counts.vendor },
      { id: "container", label: "Contained In", count: counts.container },
      { id: "crafted", label: "Crafted By", count: counts.crafted },
      { id: "reagent", label: "Reagent For", count: counts.reagent },
    ];
    return all.filter((t) => t.count > 0);
  }, [counts]);

  const defaultTab: SourceTab =
    availableTabs[0]?.id ?? (counts.quest > 0 ? "quest" : "dropped");
  const [activeTab, setActiveTab] = useState<SourceTab>(defaultTab);
  const currentTab: SourceTab = availableTabs.some((t) => t.id === activeTab)
    ? activeTab
    : defaultTab;

  return (
    <div className="lf-section-card" style={{ marginTop: 12 }}>
      <div className="lf-guides-row-head" style={{ marginBottom: 10, flexWrap: "wrap", gap: 8 }}>
        <h3 style={{ margin: 0 }}>How to Acquire &amp; Use</h3>
        {availableTabs.length > 0 && (
          <div className="lf-guides-spec-tabs" style={{ flexWrap: "wrap" }}>
            {availableTabs.map((t) => (
              <button
                key={t.id}
                type="button"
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
      ) : currentTab === "quest" ? (
        <table className="lf-data-table">
          <thead>
            <tr>
              <th>Quest</th>
              <th>Zone</th>
              <th>Level</th>
              <th>Action</th>
            </tr>
          </thead>
          <tbody>
            {item.rewardFromQuests.map((rq) => (
              <tr key={rq.id}>
                <td>
                  <button
                    type="button"
                    className="lf-text-link"
                    onClick={() => onSelectEntity({ kind: "quest", id: rq.id })}
                  >
                    <strong>{rq.name}</strong>
                  </button>
                </td>
                <td className="meta">{rq.zoneName || "—"}</td>
                <td className="meta">
                  Lv {rq.questLevel || rq.reqLevel || "?"}
                </td>
                <td>
                  <button
                    type="button"
                    className="lf-mini-btn"
                    onClick={() => onSelectEntity({ kind: "quest", id: rq.id })}
                  >
                    View Quest →
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : currentTab === "dropped" ? (
        <table className="lf-data-table">
          <thead>
            <tr>
              <th>NPC</th>
              <th>Zone</th>
              <th>Level</th>
              <th>Drop Rate</th>
            </tr>
          </thead>
          <tbody>
            {item.droppedBy.map((d) => (
              <tr key={`${d.npcId}-${d.zoneName}`}>
                <td>
                  <button
                    type="button"
                    className="lf-text-link"
                    onClick={() => onSelectEntity({ kind: "npc", id: d.npcId })}
                  >
                    <strong>{d.npcName}</strong>
                  </button>
                </td>
                <td className="meta">{d.zoneName || "—"}</td>
                <td className="meta">
                  {d.minLevel > 0
                    ? d.maxLevel > d.minLevel
                      ? `${d.minLevel}–${d.maxLevel}`
                      : String(d.minLevel)
                    : "—"}
                </td>
                <td>
                  {d.dropPct !== null && d.dropPct !== undefined
                    ? `${d.dropPct.toFixed(1)}%`
                    : "—"}
                  {d.killSamples > 0 ? (
                    <span className="meta"> ({d.killSamples} kills)</span>
                  ) : null}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : currentTab === "vendor" ? (
        <table className="lf-data-table">
          <thead>
            <tr>
              <th>Vendor</th>
              <th>Zone</th>
              <th>Action</th>
            </tr>
          </thead>
          <tbody>
            {item.soldBy.map((v) => (
              <tr key={v.npcId}>
                <td>
                  <button
                    type="button"
                    className="lf-text-link"
                    onClick={() => onSelectEntity({ kind: "npc", id: v.npcId })}
                  >
                    <strong>{v.npcName}</strong>
                  </button>
                </td>
                <td className="meta">{v.zoneName || "—"}</td>
                <td>
                  <button
                    type="button"
                    className="lf-mini-btn"
                    onClick={() => onSelectEntity({ kind: "npc", id: v.npcId })}
                  >
                    View Vendor →
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : currentTab === "container" ? (
        <table className="lf-data-table">
          <thead>
            <tr>
              <th>Object / Container</th>
              <th>Zone</th>
              <th>Drop Rate</th>
            </tr>
          </thead>
          <tbody>
            {(item.containedIn || []).map((o) => (
              <tr key={o.objectId}>
                <td>
                  <button
                    type="button"
                    className="lf-text-link"
                    onClick={() =>
                      onSelectEntity({ kind: "object", id: o.objectId })
                    }
                  >
                    <strong>{o.objectName}</strong>
                  </button>
                </td>
                <td className="meta">{o.zoneName || "—"}</td>
                <td>
                  {o.dropPct !== null && o.dropPct !== undefined
                    ? `${o.dropPct.toFixed(1)}%`
                    : "—"}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : currentTab === "crafted" ? (
        <div className="lf-link-stack">
          {(item.craftedBy || []).map((rec) => (
            <button
              key={rec.spellId}
              type="button"
              className="lf-link-row"
              onClick={() =>
                onSelectEntity({ kind: "spell", id: rec.spellId })
              }
            >
              <strong>{rec.name}</strong>
              <span className="meta">{rec.profession || "Recipe"} →</span>
            </button>
          ))}
        </div>
      ) : (
        <div className="lf-link-stack">
          {(item.reagentFor || []).map((rec) => (
            <button
              key={rec.spellId}
              type="button"
              className="lf-link-row"
              onClick={() =>
                onSelectEntity({ kind: "spell", id: rec.spellId })
              }
            >
              <strong>{rec.name}</strong>
              <span className="meta">{rec.profession || "Recipe"} →</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
