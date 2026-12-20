import { useMemo, useState } from "react";

type WowClassId =
  | "warrior"
  | "paladin"
  | "hunter"
  | "rogue"
  | "priest"
  | "shaman"
  | "mage"
  | "warlock"
  | "druid";

interface SpecDef {
  id: string;
  label: string;
  role: "tank" | "healer" | "dps";
}

interface ClassDef {
  id: WowClassId;
  name: string;
  color: string;
  specs: SpecDef[];
  provides: string[];
}

const RAID_CLASSES: ClassDef[] = [
  {
    id: "warrior",
    name: "Warrior",
    color: "#c69b6d",
    specs: [
      { id: "arms", label: "Arms", role: "dps" },
      { id: "fury", label: "Fury", role: "dps" },
      { id: "prot", label: "Protection", role: "tank" },
    ],
    provides: ["Sunder Armor", "Battle Shout", "Interrupts"],
  },
  {
    id: "paladin",
    name: "Paladin",
    color: "#f48cba",
    specs: [
      { id: "holy", label: "Holy", role: "healer" },
      { id: "prot", label: "Protection", role: "tank" },
      { id: "ret", label: "Retribution", role: "dps" },
    ],
    provides: ["Blessings (Kings/Might)", "Magic Dispel", "Poison/Disease"],
  },
  {
    id: "hunter",
    name: "Hunter",
    color: "#aad372",
    specs: [
      { id: "bm", label: "Beast Mastery", role: "dps" },
      { id: "mm", label: "Marksmanship", role: "dps" },
      { id: "surv", label: "Survival", role: "dps" },
    ],
    provides: ["Trueshot Aura", "Tranq Shot"],
  },
  {
    id: "rogue",
    name: "Rogue",
    color: "#fff468",
    specs: [
      { id: "combat", label: "Combat", role: "dps" },
      { id: "assassination", label: "Assassination", role: "dps" },
      { id: "sub", label: "Subtlety", role: "dps" },
    ],
    provides: ["Interrupts", "Expose Armor"],
  },
  {
    id: "priest",
    name: "Priest",
    color: "#ffffff",
    specs: [
      { id: "disc", label: "Discipline", role: "healer" },
      { id: "holy", label: "Holy", role: "healer" },
      { id: "shadow", label: "Shadow", role: "dps" },
    ],
    provides: ["Fortitude", "Magic Dispel", "Poison/Disease", "Fear Ward"],
  },
  {
    id: "shaman",
    name: "Shaman",
    color: "#0070dd",
    specs: [
      { id: "resto", label: "Restoration", role: "healer" },
      { id: "enh", label: "Enhancement", role: "dps" },
      { id: "ele", label: "Elemental", role: "dps" },
    ],
    provides: ["Windfury Totem", "Poison/Disease", "Interrupts"],
  },
  {
    id: "mage",
    name: "Mage",
    color: "#3fc7eb",
    specs: [
      { id: "frost", label: "Frost", role: "dps" },
      { id: "fire", label: "Fire", role: "dps" },
      { id: "arcane", label: "Arcane", role: "dps" },
    ],
    provides: ["Arcane Intellect", "Decurse", "Interrupts"],
  },
  {
    id: "warlock",
    name: "Warlock",
    color: "#8788ee",
    specs: [
      { id: "aff", label: "Affliction", role: "dps" },
      { id: "demo", label: "Demonology", role: "dps" },
      { id: "destro", label: "Destruction", role: "dps" },
    ],
    provides: ["Curse of Elements", "Soulstone / Healthstone"],
  },
  {
    id: "druid",
    name: "Druid",
    color: "#ff7c0a",
    specs: [
      { id: "resto", label: "Restoration", role: "healer" },
      { id: "feral_cat", label: "Feral (Cat)", role: "dps" },
      { id: "feral_bear", label: "Feral (Bear)", role: "tank" },
      { id: "balance", label: "Balance", role: "dps" },
    ],
    provides: ["Mark of the Wild", "Faerie Fire", "Decurse", "Poison/Disease"],
  },
];

const CORE_COVERAGE = [
  "Sunder Armor",
  "Faerie Fire",
  "Curse of Elements",
  "Battle Shout",
  "Fortitude",
  "Mark of the Wild",
  "Arcane Intellect",
  "Magic Dispel",
  "Decurse",
  "Poison/Disease",
  "Interrupts",
  "Fear Ward",
];

interface RosterSlot {
  id: number;
  name: string;
  classId: WowClassId;
  primarySpec: string;
  dualSpec: string;
  useDual: boolean;
}

export interface BossGuideOverlayOption {
  instanceName: string;
  bossName: string;
  tank: string;
  healer: string;
  dps: string;
  recommendedTanks: number;
  recommendedHealers: number;
  swapHint: string;
}

const BOSS_OVERLAYS: BossGuideOverlayOption[] = [
  {
    instanceName: "Onyxia's Lair",
    bossName: "Onyxia",
    tank: "Phase 1: face North wall; Phase 3: Fear Ward or Stance Dance on Fear.",
    healer: "Keep MT topped through Flame Breath; spot-heal whelp tanks.",
    dps: "Throttle threat in P1/P3; AoE whelps cleanly in P2.",
    recommendedTanks: 2,
    recommendedHealers: 4,
    swapHint: "Have 1 Warrior or Druid ready to dual-spec OT for whelps / Phase 3 adds.",
  },
  {
    instanceName: "Zul'Gurub",
    bossName: "Hakkar the Soulflayer",
    tank: "Clean tank swaps on Mind Control.",
    healer: "Heavy raid healing during Blood Siphon.",
    dps: "Catch Corrupted Blood poison just before Siphon to deny heal.",
    recommendedTanks: 2,
    recommendedHealers: 4,
    swapHint: "Swap extra healers into DPS if your raid survives Siphon easily.",
  },
  {
    instanceName: "Blackwing Lair",
    bossName: "Vaelastrasz the Corrupt",
    tank: "High-TPS tanking; swap before Burning Adrenaline kills MT.",
    healer: "Pre-heal tanks and raid-wide Fire Nova ticks.",
    dps: "Wait 2–3s for threat then push; run out with Burning Adrenaline.",
    recommendedTanks: 3,
    recommendedHealers: 5,
    swapHint: "Bring a third tank via Dual Spec so Burning Adrenaline swaps stay seamless.",
  },
  {
    instanceName: "Naxxramas",
    bossName: "Patchwerk",
    tank: "MT + 2–3 Hateful Strike soakers kept topped above 75% HP.",
    healer: "Spam big heals nonstop on Hateful Strike tanks.",
    dps: "Pure DPS race — bring full consumables.",
    recommendedTanks: 4,
    recommendedHealers: 8,
    swapHint: "Swap Fury/Arms Warriors & Feral Cats to Tank Dual Spec for Hateful Strike soaking.",
  },
  {
    instanceName: "Naxxramas",
    bossName: "Kel'Thuzad",
    tank: "Separate adds in P1; interrupt Frostbolt in P2.",
    healer: "Spread 10+ yards to prevent Frost Blast chains.",
    dps: "Dedicated kick rotation on Frostbolt; dodge Void Zones.",
    recommendedTanks: 3,
    recommendedHealers: 8,
    swapHint: "Ensure at least 4 reliable interrupts (Warriors/Rogues/Shamans/Mages) stay active.",
  },
];

const INITIAL_ROSTER: RosterSlot[] = [
  { id: 1, name: "MT", classId: "warrior", primarySpec: "prot", dualSpec: "fury", useDual: false },
  { id: 2, name: "OT", classId: "warrior", primarySpec: "fury", dualSpec: "prot", useDual: true },
  { id: 3, name: "H1", classId: "priest", primarySpec: "holy", dualSpec: "shadow", useDual: false },
  { id: 4, name: "H2", classId: "paladin", primarySpec: "holy", dualSpec: "ret", useDual: false },
  { id: 5, name: "H3", classId: "druid", primarySpec: "resto", dualSpec: "feral_bear", useDual: false },
  { id: 6, name: "D1", classId: "mage", primarySpec: "frost", dualSpec: "fire", useDual: false },
  { id: 7, name: "D2", classId: "warlock", primarySpec: "aff", dualSpec: "destro", useDual: false },
  { id: 8, name: "D3", classId: "rogue", primarySpec: "combat", dualSpec: "assassination", useDual: false },
  { id: 9, name: "D4", classId: "hunter", primarySpec: "bm", dualSpec: "mm", useDual: false },
];

export function WebRaidPlannerView() {
  const [roster, setRoster] = useState<RosterSlot[]>(INITIAL_ROSTER);
  const [selectedBossIdx, setSelectedBossIdx] = useState(0);
  const [nextId, setNextId] = useState(10);

  const classMap = useMemo(
    () => new Map(RAID_CLASSES.map((c) => [c.id, c])),
    [],
  );

  const activeCounts = useMemo(() => {
    let tanks = 0;
    let healers = 0;
    let dps = 0;
    const coverage = new Set<string>();
    for (const slot of roster) {
      const cls = classMap.get(slot.classId)!;
      const specId = slot.useDual ? slot.dualSpec : slot.primarySpec;
      const spec = cls.specs.find((s) => s.id === specId) ?? cls.specs[0];
      if (spec.role === "tank") tanks++;
      else if (spec.role === "healer") healers++;
      else dps++;
      for (const p of cls.provides) coverage.add(p);
    }
    return { tanks, healers, dps, coverage };
  }, [roster, classMap]);

  const boss = BOSS_OVERLAYS[selectedBossIdx] ?? BOSS_OVERLAYS[0];

  const addSlot = (classId: WowClassId) => {
    const cls = classMap.get(classId)!;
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
              Plan roster composition by class, primary spec &amp; dual spec —
              overlay an official boss guide to see when to swap.
            </span>
          </div>
          <select
            className="lf-input"
            style={{ maxWidth: 280 }}
            value={selectedBossIdx}
            onChange={(e) => setSelectedBossIdx(Number(e.target.value))}
          >
            {BOSS_OVERLAYS.map((b, idx) => (
              <option key={b.bossName} value={idx}>
                Overlay: {b.instanceName} — {b.bossName}
              </option>
            ))}
          </select>
        </div>

        <div className="lf-guides-boss-card">
          <div className="lf-guides-row-head">
            <strong>
              {boss.bossName} ({boss.instanceName})
            </strong>
            <span className="meta">
              Suggested:{" "}
              <strong style={{ color: activeCounts.tanks >= boss.recommendedTanks ? "#4ade80" : "#fbbf24" }}>
                {activeCounts.tanks}/{boss.recommendedTanks} Tanks
              </strong>{" "}
              ·{" "}
              <strong style={{ color: activeCounts.healers >= boss.recommendedHealers ? "#4ade80" : "#fbbf24" }}>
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
      </div>

      {/* Add Class Quick Bar + Buff Coverage */}
      <div className="lf-guides-detail-grid" style={{ gridTemplateColumns: "1.6fr 1fr" }}>
        <div className="lf-section-card">
          <div className="lf-guides-row-head" style={{ marginBottom: 8 }}>
            <h4 style={{ margin: 0 }}>Roster ({roster.length} players)</h4>
            <div className="lf-guides-class-bar">
              {RAID_CLASSES.map((c) => (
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
                const cls = classMap.get(slot.classId)!;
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
                              r.id === slot.id ? { ...r, name: e.target.value } : r,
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
                              r.id === slot.id ? { ...r, primarySpec: e.target.value } : r,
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
                              r.id === slot.id ? { ...r, dualSpec: e.target.value } : r,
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
                              r.id === slot.id ? { ...r, useDual: !r.useDual } : r,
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
                          setRoster((prev) => prev.filter((r) => r.id !== slot.id))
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
          <div className="lf-atlas-list-grid" style={{ gridTemplateColumns: "1fr 1fr" }}>
            {CORE_COVERAGE.map((cov) => {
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
