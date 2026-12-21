import { useEffect, useMemo, useState } from "react";
import { resolveApiBase } from "./client";
import { Button, Card, Input, RichSelect } from "./components";

function roleBadgeColor(role: string): string {
  if (role === "tank") return "#60a5fa";
  if (role === "healer") return "#4ade80";
  return "#f87171";
}

function roleShortLabel(role: string): string {
  if (role === "tank") return "TANK";
  if (role === "healer") return "HEAL";
  return "DPS";
}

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
  const [groups, setGroups] = useState<RosterSlot[][]>([]);
  const [assignments, setAssignments] = useState<
    Record<string, { kicks: string; dispels: string; tankSwap: string; notes: string }>
  >({});
  const [copiedMsg, setCopiedMsg] = useState<string | null>(null);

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
  const bossKey = boss ? `${boss.instanceName}:${boss.bossName}` : "default";
  const activeAssign = assignments[bossKey] ?? {
    kicks: "",
    dispels: "",
    tankSwap: "",
    notes: "",
  };

  const updateAssign = (
    field: "kicks" | "dispels" | "tankSwap" | "notes",
    value: string,
  ) => {
    setAssignments((prev) => ({
      ...prev,
      [bossKey]: {
        ...(prev[bossKey] ?? { kicks: "", dispels: "", tankSwap: "", notes: "" }),
        [field]: value,
      },
    }));
  };

  const autoBuildGroups = () => {
    const getRole = (slot: RosterSlot) => {
      const cls = classMap.get(slot.classId);
      const specId = slot.useDual ? slot.dualSpec : slot.primarySpec;
      return cls?.specs.find((s) => s.id === specId)?.role ?? "dps";
    };
    const tanks = roster.filter((s) => getRole(s) === "tank");
    const healers = roster.filter((s) => getRole(s) === "healer");
    const dps = roster.filter((s) => getRole(s) === "dps");
    const numGroups = Math.max(1, Math.ceil(roster.length / 5));
    const buckets: RosterSlot[][] = Array.from({ length: numGroups }, () => []);

    // Spread tanks & healers evenly across groups first
    tanks.forEach((p, i) => buckets[i % numGroups].push(p));
    healers.forEach((p, i) => buckets[i % numGroups].push(p));

    // Place remaining DPS, prioritizing groups with space and grouping similar classes/synergies
    dps.sort((a, b) => a.classId.localeCompare(b.classId));
    for (const p of dps) {
      const target =
        buckets.find((b) => b.length < 5) ?? buckets[buckets.length - 1];
      target.push(p);
    }
    setGroups(buckets.filter((b) => b.length > 0));
  };

  const copyRaidSheetForDiscord = () => {
    const lines: string[] = [];
    if (boss) {
      lines.push(`**${boss.bossName} (${boss.instanceName}) — Raid Sheet**`);
      lines.push(
        `Comp: **${activeCounts.tanks}** Tanks · **${activeCounts.healers}** Healers · **${activeCounts.dps}** DPS`,
      );
    } else {
      lines.push(`**LiteForge Raid Sheet (${roster.length} players)**`);
    }
    const missing = config.coreCoverage.filter(
      (cov) => !activeCounts.coverage.has(cov),
    );
    if (missing.length > 0) {
      lines.push(`⚠️ Missing Utility: ${missing.join(", ")}`);
    }
    if (groups.length > 0) {
      lines.push("");
      groups.forEach((g, idx) => {
        const names = g.map((p) => {
          const cls = classMap.get(p.classId);
          return `${p.name} (${cls?.name || p.classId})`;
        });
        lines.push(`**Group ${idx + 1}:** ${names.join(" · ")}`);
      });
    }
    if (
      activeAssign.kicks ||
      activeAssign.dispels ||
      activeAssign.tankSwap ||
      activeAssign.notes
    ) {
      lines.push("");
      lines.push("**Assignments:**");
      if (activeAssign.kicks) lines.push(`• Interrupts: ${activeAssign.kicks}`);
      if (activeAssign.dispels) lines.push(`• Dispels: ${activeAssign.dispels}`);
      if (activeAssign.tankSwap) lines.push(`• Tank Swap: ${activeAssign.tankSwap}`);
      if (activeAssign.notes) lines.push(`• Notes: ${activeAssign.notes}`);
    }
    const text = lines.join("\n");
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(text);
    }
    setCopiedMsg("Copied Discord raid sheet!");
    setTimeout(() => setCopiedMsg(null), 2200);
  };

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
            <RichSelect
              ariaLabel="Select raid boss overlay"
              minWidth={280}
              maxWidth={340}
              value={String(selectedBossIdx)}
              onChange={(val) => setSelectedBossIdx(Number(val))}
              options={config.bossOverlays.map((b, idx) => ({
                value: String(idx),
                label: b.bossName,
                subtitle: `${b.instanceName} · ${b.recommendedTanks}T / ${b.recommendedHealers}H`,
                badge: "BOSS",
                badgeColor: "#d4a853",
              }))}
            />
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
                      <Input
                        style={{ maxWidth: 120, padding: "4px 8px" }}
                        aria-label={`Player name for slot ${slot.id}`}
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
                      <RichSelect
                        compact
                        minWidth={155}
                        ariaLabel={`Primary spec for ${slot.name}`}
                        value={slot.primarySpec}
                        onChange={(val) =>
                          setRoster((prev) =>
                            prev.map((r) =>
                              r.id === slot.id
                                ? { ...r, primarySpec: val }
                                : r,
                            ),
                          )
                        }
                        options={cls.specs.map((s) => ({
                          value: s.id,
                          label: s.label,
                          color: cls.color,
                          badge: roleShortLabel(s.role),
                          badgeColor: roleBadgeColor(s.role),
                        }))}
                      />
                    </td>
                    <td>
                      <RichSelect
                        compact
                        minWidth={155}
                        ariaLabel={`Dual spec for ${slot.name}`}
                        value={slot.dualSpec}
                        onChange={(val) =>
                          setRoster((prev) =>
                            prev.map((r) =>
                              r.id === slot.id
                                ? { ...r, dualSpec: val }
                                : r,
                            ),
                          )
                        }
                        options={cls.specs.map((s) => ({
                          value: s.id,
                          label: s.label,
                          color: cls.color,
                          badge: roleShortLabel(s.role),
                          badgeColor: roleBadgeColor(s.role),
                        }))}
                      />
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

      {/* Auto-Generated 5-Player Groups & Boss Assignment Sheet */}
      <div
        className="lf-guides-detail-grid"
        style={{ gridTemplateColumns: "1.2fr 1fr", marginTop: 12 }}
      >
        <div className="lf-section-card">
          <div className="lf-guides-row-head" style={{ marginBottom: 10 }}>
            <h4 style={{ margin: 0 }}>5-Player Raid Groups</h4>
            <div style={{ display: "inline-flex", gap: 6, flexWrap: "wrap" }}>
              <Button
                variant="primary"
                size="sm"
                onClick={autoBuildGroups}
              >
                Auto-Build Groups
              </Button>
              <Button
                variant="secondary"
                size="sm"
                onClick={copyRaidSheetForDiscord}
              >
                {copiedMsg || "Copy for Discord"}
              </Button>
            </div>
          </div>
          {groups.length === 0 ? (
            <p className="meta" style={{ margin: 0 }}>
              Click <strong>Auto-Build Groups</strong> to distribute tanks,
              healers, and DPS into balanced 5-player parties.
            </p>
          ) : (
            <div
              className="lf-atlas-list-grid"
              style={{ gridTemplateColumns: "repeat(auto-fill, minmax(190px, 1fr))" }}
            >
              {groups.map((grp, idx) => (
                <div key={idx} className="lf-atlas-item-card">
                  <strong style={{ display: "block", marginBottom: 6 }}>
                    Group {idx + 1} ({grp.length}/5)
                  </strong>
                  <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
                    {grp.map((p) => {
                      const cls = classMap.get(p.classId);
                      const specId = p.useDual ? p.dualSpec : p.primarySpec;
                      const spec = cls?.specs.find((s) => s.id === specId);
                      return (
                        <div key={p.id} style={{ fontSize: "0.82rem" }}>
                          <span style={{ color: cls?.color, fontWeight: 600 }}>
                            {p.name}
                          </span>{" "}
                          <span className="meta">
                            ({spec?.role || "dps"})
                          </span>
                        </div>
                      );
                    })}
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>

        <Card>
          <h4 style={{ marginTop: 0 }}>
            Boss Assignments{boss ? ` — ${boss.bossName}` : ""}
          </h4>
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <label className="meta">
              Interrupt / Kick Order
              <Input
                style={{ width: "100%", marginTop: 3 }}
                placeholder="e.g. Rogue1 → Warrior1 → Shaman1"
                value={activeAssign.kicks}
                onChange={(e) => updateAssign("kicks", e.target.value)}
              />
            </label>
            <label className="meta">
              Dispel / Decurse Duty
              <Input
                style={{ width: "100%", marginTop: 3 }}
                placeholder="e.g. Priest1 (Magic), Druid1 (Curse)"
                value={activeAssign.dispels}
                onChange={(e) => updateAssign("dispels", e.target.value)}
              />
            </label>
            <label className="meta">
              Tank Swap / Taunt Rotation
              <Input
                style={{ width: "100%", marginTop: 3 }}
                placeholder="e.g. Swap at 3 stacks / Phase 3"
                value={activeAssign.tankSwap}
                onChange={(e) => updateAssign("tankSwap", e.target.value)}
              />
            </label>
            <label className="meta">
              Extra Callouts / Cooldowns
              <Input
                style={{ width: "100%", marginTop: 3 }}
                placeholder="e.g. Raid wall on AoE pulse"
                value={activeAssign.notes}
                onChange={(e) => updateAssign("notes", e.target.value)}
              />
            </label>
          </div>
        </Card>
      </div>
    </div>
  );
}
