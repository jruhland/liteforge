import { useEffect, useMemo, useState } from "react";
import { resolveApiBase } from "./client";

interface SpecDef {
  id: string;
  label: string;
  role: "tank" | "healer" | "dps" | string;
}

interface ClassDef {
  id: string;
  name: string;
  color: string;
  specs: SpecDef[];
  provides: string[];
}

interface RosterSlot {
  id: number;
  name: string;
  classId: string;
  primarySpec: string;
  dualSpec: string;
  useDual: boolean;
}

interface BossGuideOverlayOption {
  instanceName: string;
  bossName: string;
  tank: string;
  healer: string;
  dps: string;
  recommendedTanks: number;
  recommendedHealers: number;
  swapHint: string;
}

interface RaidPlannerConfigResponse {
  flavor: string;
  version: number;
  classes: ClassDef[];
  coreCoverage: string[];
  bossOverlays: BossGuideOverlayOption[];
  initialRoster: RosterSlot[];
}

export function WebRaidPlannerView(props: { flavor?: string }) {
  const flavor = props.flavor || "forever";
  const [config, setConfig] = useState<RaidPlannerConfigResponse | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [roster, setRoster] = useState<RosterSlot[]>([]);
  const [selectedBossIdx, setSelectedBossIdx] = useState(0);
  const [nextId, setNextId] = useState(1);

  useEffect(() => {
    let cancelled = false;
    setLoadError(null);
    void fetch(
      `${resolveApiBase()}/api/v1/config/raid-planner?flavor=${encodeURIComponent(flavor)}`,
    )
      .then((res) => {
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return res.json() as Promise<RaidPlannerConfigResponse>;
      })
      .then((cfg) => {
        if (cancelled) return;
        setConfig(cfg);
        setRoster(cfg.initialRoster || []);
        const maxId = (cfg.initialRoster || []).reduce(
          (m, s) => Math.max(m, s.id),
          0,
        );
        setNextId(maxId + 1);
        setSelectedBossIdx(0);
      })
      .catch((err) => {
        if (!cancelled) setLoadError(String(err));
      });
    return () => {
      cancelled = true;
    };
  }, [flavor]);

  const classMap = useMemo(
    () => new Map((config?.classes || []).map((c) => [c.id, c])),
    [config],
  );

  const activeCounts = useMemo(() => {
    let tanks = 0;
    let healers = 0;
    let dps = 0;
    const coverage = new Set<string>();
    for (const slot of roster) {
      const cls = classMap.get(slot.classId);
      if (!cls) continue;
      const specId = slot.useDual ? slot.dualSpec : slot.primarySpec;
      const spec = cls.specs.find((s) => s.id === specId) ?? cls.specs[0];
      if (!spec) continue;
      if (spec.role === "tank") tanks++;
      else if (spec.role === "healer") healers++;
      else dps++;
      for (const p of cls.provides) coverage.add(p);
    }
    return { tanks, healers, dps, coverage };
  }, [roster, classMap]);

  if (loadError) {
    return (
      <div className="lf-section-card">
        <h3 style={{ marginTop: 0 }}>Raid &amp; Dual-Spec Planner</h3>
        <p className="meta">
          Failed to load raid planner configuration from server ({loadError}).
        </p>
      </div>
    );
  }

  if (!config) {
    return (
      <div className="lf-section-card">
        <h3 style={{ marginTop: 0 }}>Raid &amp; Dual-Spec Planner</h3>
        <p className="meta">Loading backend raid configuration…</p>
      </div>
    );
  }

  const boss = config.bossOverlays[selectedBossIdx] ?? config.bossOverlays[0];

  const addSlot = (classId: string) => {
    const cls = classMap.get(classId);
    if (!cls || cls.specs.length === 0) return;
    setRoster((prev) => [
      ...prev,
      {
        id: nextId,
        name: `Player ${nextId}`,
        classId,
        primarySpec: cls.specs[0].id,
        dualSpec: cls.specs[1]?.id ?? cls.specs[0].id,
        useDual: false,
      },
    ]);
    setNextId((v) => v + 1);
  };

  return (
    <div className="lf-guides-section">
      {/* Boss Guide Overlay Selector */}
      <div className="lf-section-card">
        <div className="lf-guides-row-head" style={{ marginBottom: 10 }}>
          <div>
            <h3 style={{ margin: 0 }}>Raid &amp; Dual-Spec Planner</h3>
            <span className="meta">
              Driven by server game config v{config.version} ({config.flavor}) —
              build rosters by class, primary spec &amp; dual spec.
            </span>
          </div>
          {config.bossOverlays.length > 0 && (
            <select
              className="lf-input"
              style={{ maxWidth: 280 }}
              value={selectedBossIdx}
              onChange={(e) => setSelectedBossIdx(Number(e.target.value))}
            >
              {config.bossOverlays.map((b, idx) => (
                <option key={`${b.instanceName}-${b.bossName}`} value={idx}>
                  Overlay: {b.instanceName} — {b.bossName}
                </option>
              ))}
            </select>
          )}
        </div>

        {boss && (
          <div className="lf-guides-boss-card">
            <div className="lf-guides-row-head">
              <strong>
                {boss.bossName} ({boss.instanceName})
              </strong>
              <span className="meta">
                Suggested:{" "}
                <strong
                  style={{
                    color:
                      activeCounts.tanks >= boss.recommendedTanks
                        ? "#4ade80"
                        : "#fbbf24",
                  }}
                >
                  {activeCounts.tanks}/{boss.recommendedTanks} Tanks
                </strong>{" "}
                ·{" "}
                <strong
                  style={{
                    color:
                      activeCounts.healers >= boss.recommendedHealers
                        ? "#4ade80"
                        : "#fbbf24",
                  }}
                >
                  {activeCounts.healers}/{boss.recommendedHealers} Healers
                </strong>{" "}
                · <strong>{activeCounts.dps} DPS</strong>
              </span>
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
            <div className="meta" style={{ color: "#fde68a" }}>
              Dual-Spec Tip: {boss.swapHint}
            </div>
          </div>
        )}
      </div>

      {/* Roster + Coverage Matrix */}
      <div
        className="lf-guides-detail-grid"
        style={{ gridTemplateColumns: "1.6fr 1fr" }}
      >
        <div className="lf-section-card">
          <div className="lf-guides-row-head" style={{ marginBottom: 8 }}>
            <h4 style={{ margin: 0 }}>Roster ({roster.length} players)</h4>
            <div className="lf-guides-class-bar">
              {config.classes.map((c) => (
                <button
                  key={c.id}
                  type="button"
                  className="lf-mini-btn"
                  style={{ borderColor: c.color, color: c.color }}
                  onClick={() => addSlot(c.id)}
                >
                  + {c.name}
                </button>
              ))}
            </div>
          </div>
          <table className="lf-data-table">
            <thead>
              <tr>
                <th>Player</th>
                <th>Class</th>
                <th>Primary Spec</th>
                <th>Dual Spec</th>
                <th>Active</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {roster.map((slot) => {
                const cls = classMap.get(slot.classId);
                if (!cls) return null;
                return (
                  <tr key={slot.id}>
                    <td>
                      <input
                        className="lf-input"
                        style={{ maxWidth: 110, padding: "4px 6px" }}
                        value={slot.name}
                        onChange={(e) =>
                          setRoster((prev) =>
                            prev.map((r) =>
                              r.id === slot.id
                                ? { ...r, name: e.target.value }
                                : r,
                            ),
                          )
                        }
                      />
                    </td>
                    <td style={{ color: cls.color, fontWeight: 700 }}>
                      {cls.name}
                    </td>
                    <td>
                      <select
                        className="lf-input"
                        style={{ padding: "4px 6px" }}
                        value={slot.primarySpec}
                        onChange={(e) =>
                          setRoster((prev) =>
                            prev.map((r) =>
                              r.id === slot.id
                                ? { ...r, primarySpec: e.target.value }
                                : r,
                            ),
                          )
                        }
                      >
                        {cls.specs.map((s) => (
                          <option key={s.id} value={s.id}>
                            {s.label} ({s.role})
                          </option>
                        ))}
                      </select>
                    </td>
                    <td>
                      <select
                        className="lf-input"
                        style={{ padding: "4px 6px" }}
                        value={slot.dualSpec}
                        onChange={(e) =>
                          setRoster((prev) =>
                            prev.map((r) =>
                              r.id === slot.id
                                ? { ...r, dualSpec: e.target.value }
                                : r,
                            ),
                          )
                        }
                      >
                        {cls.specs.map((s) => (
                          <option key={s.id} value={s.id}>
                            {s.label} ({s.role})
                          </option>
                        ))}
                      </select>
                    </td>
                    <td>
                      <button
                        type="button"
                        className={`lf-mini-btn ${slot.useDual ? "active" : ""}`}
                        onClick={() =>
                          setRoster((prev) =>
                            prev.map((r) =>
                              r.id === slot.id
                                ? { ...r, useDual: !r.useDual }
                                : r,
                            ),
                          )
                        }
                      >
                        {slot.useDual ? "Dual" : "Primary"}
                      </button>
                    </td>
                    <td>
                      <button
                        type="button"
                        className="lf-compare-remove"
                        onClick={() =>
                          setRoster((prev) =>
                            prev.filter((r) => r.id !== slot.id),
                          )
                        }
                      >
                        ×
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>

        <div className="lf-section-card">
          <h4 style={{ marginTop: 0 }}>Buff &amp; Utility Coverage</h4>
          <div
            className="lf-atlas-list-grid"
            style={{ gridTemplateColumns: "1fr 1fr" }}
          >
            {config.coreCoverage.map((cov) => {
              const has = activeCounts.coverage.has(cov);
              return (
                <div
                  key={cov}
                  className="lf-atlas-item-card"
                  style={{
                    borderColor: has
                      ? "rgba(74, 222, 128, 0.45)"
                      : "rgba(239, 68, 68, 0.35)",
                  }}
                >
                  <strong style={{ color: has ? "#86efac" : "#fca5a5" }}>
                    {has ? "✓ " : "✗ "}
                    {cov}
                  </strong>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
