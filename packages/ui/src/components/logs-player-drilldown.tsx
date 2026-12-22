import type { MouseEvent } from "react";
import { useMemo } from "react";
import { ExternalLinkIcon, ShieldIcon, UserIcon } from "./icons";
import { buildCodexPath, flavorToSlug } from "../lib/flavors";
import type {
  LogAbilityBreakdownRow,
  LogCombatantGearItem,
  LogFightDetailPayload,
  LogFightPlayerStats,
} from "../lib/types";
import { ParsePercentileBadge, qualityHex, wowClassColor } from "./ui";
import { WowItemTrigger, WowSpellTrigger } from "./wow-tooltip";

const SLOT_LABELS: Record<number, string> = {
  1: "Head",
  2: "Neck",
  3: "Shoulders",
  4: "Shirt",
  5: "Chest",
  6: "Waist",
  7: "Legs",
  8: "Feet",
  9: "Wrist",
  10: "Hands",
  11: "Finger 1",
  12: "Finger 2",
  13: "Trinket 1",
  14: "Trinket 2",
  15: "Back",
  16: "Main Hand",
  17: "Off Hand",
  18: "Ranged",
  19: "Tabard",
};

const SLOT_DISPLAY_ORDER = [
  1, 2, 3, 15, 5, 9, 10, 6, 7, 8, 11, 12, 13, 14, 16, 17, 18, 4, 19,
];

function fmtCompact(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 10_000) return `${(n / 1_000).toFixed(1)}k`;
  return Math.round(n).toLocaleString();
}

function fmtOffsetSec(ms: number): string {
  const s = Math.max(0, ms / 1000);
  const m = Math.floor(s / 60);
  const rem = (s - m * 60).toFixed(1);
  return m > 0 ? `${m}:${Number(rem) < 10 ? "0" : ""}${rem}` : `${rem}s`;
}

export function slugifyRealmClient(raw: string): string {
  const cleaned = raw
    .trim()
    .replace(/['’]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return cleaned || "forever";
}

export function buildArmoryCharacterHref(
  flavor: string,
  realm: string,
  name: string,
): string {
  const flSlug = flavorToSlug(flavor || "forever");
  const realmSlug = slugifyRealmClient(
    realm || (flSlug === "forever" ? "pvp" : "forever"),
  );
  return `/${flSlug}/armory/character/${encodeURIComponent(realmSlug)}/${encodeURIComponent(name.trim())}`;
}

export function CodexSpellLink({
  spellId,
  name,
  flavor,
  showIcon = false,
  iconSize = 18,
  className = "",
}: {
  spellId: number;
  name: string;
  flavor: string;
  showIcon?: boolean;
  iconSize?: number;
  className?: string;
}) {
  if (!spellId || spellId <= 1) {
    return <strong className={className}>{name}</strong>;
  }
  const href = buildCodexPath(flavor, { kind: "spell", id: spellId });
  return (
    <a
      href={href}
      className={`lf-log-codex-link ${className}`.trim()}
      onClick={(e: MouseEvent) => e.stopPropagation()}
    >
      <WowSpellTrigger
        spellId={spellId}
        flavor={flavor}
        seedName={name}
        showIcon={showIcon}
        iconSize={iconSize}
      >
        <span className="lf-log-codex-spell-name">{name}</span>
      </WowSpellTrigger>
    </a>
  );
}

export function AbilityBreakdownTable(props: {
  rows: LogAbilityBreakdownRow[];
  totalAmount: number;
  flavor: string;
  isHealing?: boolean;
  isDamageTaken?: boolean;
  showIcons?: boolean;
}) {
  if (props.rows.length === 0) {
    return (
      <div className="meta" style={{ padding: "10px 0" }}>
        No abilities recorded.
      </div>
    );
  }
  return (
    <table className="lf-sub-ability-table">
      <thead>
        <tr>
          <th>Ability</th>
          <th style={{ textAlign: "right" }}>Share</th>
          <th style={{ textAlign: "right" }}>Total</th>
          <th style={{ textAlign: "right" }}>Hits</th>
          <th style={{ textAlign: "right" }}>Crit %</th>
          {!props.isHealing && (
            <th style={{ textAlign: "right" }}>
              {props.isDamageTaken ? "Crush" : "Glance / Miss"}
            </th>
          )}
          {props.isHealing && (
            <th style={{ textAlign: "right" }}>Overheal</th>
          )}
          <th style={{ textAlign: "right" }}>Max</th>
        </tr>
      </thead>
      <tbody>
        {props.rows.map((a) => {
          const share =
            props.totalAmount > 0 ? (a.total / props.totalAmount) * 100 : 0;
          const critPct = a.hits > 0 ? (a.crits / a.hits) * 100 : 0;
          const misses = a.misses + a.dodges + a.parries;
          const rawHeal = a.total + a.overheal;
          const ohPct = rawHeal > 0 ? (a.overheal / rawHeal) * 100 : 0;
          return (
            <tr key={`${a.spellId}:${a.name}`}>
              <td>
                <CodexSpellLink
                  spellId={a.spellId}
                  name={a.name}
                  flavor={props.flavor}
                  showIcon={props.showIcons}
                />
                {a.isPet && (
                  <span
                    className="lf-codex-chip"
                    style={{ marginLeft: "6px", fontSize: "10px" }}
                  >
                    Pet
                  </span>
                )}
              </td>
              <td style={{ textAlign: "right" }}>{share.toFixed(1)}%</td>
              <td style={{ textAlign: "right" }}>
                <strong>{fmtCompact(a.total)}</strong>
              </td>
              <td style={{ textAlign: "right" }}>{a.hits}</td>
              <td style={{ textAlign: "right" }}>{critPct.toFixed(1)}%</td>
              {!props.isHealing && (
                <td style={{ textAlign: "right" }} className="meta">
                  {props.isDamageTaken
                    ? a.crushing > 0
                      ? `${a.crushing} crush`
                      : "—"
                    : a.glancing > 0 || misses > 0
                      ? `${a.glancing}g / ${misses}m`
                      : "—"}
                </td>
              )}
              {props.isHealing && (
                <td style={{ textAlign: "right" }} className="meta">
                  {ohPct > 0 ? `${ohPct.toFixed(1)}%` : "—"}
                </td>
              )}
              <td style={{ textAlign: "right" }}>{fmtCompact(a.maxHit)}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

export function CastsBreakdownTable({
  rows,
  totalCasts,
  durationMs,
  flavor,
}: {
  rows: LogAbilityBreakdownRow[];
  totalCasts: number;
  durationMs: number;
  flavor: string;
}) {
  const mins = Math.max(durationMs / 60_000, 1 / 60);
  if (!rows || rows.length === 0) {
    return (
      <div className="meta" style={{ padding: "10px 0" }}>
        No individual spell casts recorded for this pull.
      </div>
    );
  }
  const denom = Math.max(
    1,
    totalCasts || rows.reduce((acc, r) => acc + (r.hits || r.total), 0),
  );
  const topHits = Math.max(1, ...rows.map((r) => r.hits || r.total));

  return (
    <table className="lf-sub-ability-table">
      <thead>
        <tr>
          <th>Spell Cast</th>
          <th style={{ width: "30%" }}>Cast Volume</th>
          <th style={{ textAlign: "right" }}>Casts</th>
          <th style={{ textAlign: "right" }}>Share</th>
          <th style={{ textAlign: "right" }}>CPM</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => {
          const count = row.hits || row.total;
          const share = (count / denom) * 100;
          const cpm = count / mins;
          const barW = Math.max(3, Math.round((count / topHits) * 100));
          return (
            <tr key={`${row.spellId}:${row.name}`}>
              <td>
                <CodexSpellLink
                  spellId={row.spellId}
                  name={row.name}
                  flavor={flavor}
                  showIcon
                />
              </td>
              <td>
                <div className="lf-meter-bar-cell">
                  <div
                    className="lf-meter-bar-fill"
                    style={{
                      width: `${barW}%`,
                      background: "rgba(96, 165, 250, 0.25)",
                      borderLeft: "3px solid #60a5fa",
                    }}
                  />
                  <span className="lf-meter-bar-label">
                    {count} {count === 1 ? "cast" : "casts"}
                  </span>
                </div>
              </td>
              <td style={{ textAlign: "right" }}>
                <strong>{count}</strong>
              </td>
              <td style={{ textAlign: "right" }} className="meta">
                {share.toFixed(1)}%
              </td>
              <td style={{ textAlign: "right" }}>
                <strong>{cpm.toFixed(1)}</strong>
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

function EquippedGearGrid({
  gear,
  flavor,
}: {
  gear: LogCombatantGearItem[];
  flavor: string;
}) {
  const orderedGear = useMemo(() => {
    const bySlot = new Map<number, LogCombatantGearItem>();
    for (const g of gear) {
      if (g.itemId > 0) bySlot.set(g.slot, g);
    }
    return SLOT_DISPLAY_ORDER.map((s) => bySlot.get(s)).filter(
      (x): x is LogCombatantGearItem => Boolean(x),
    );
  }, [gear]);

  if (orderedGear.length === 0) {
    return (
      <div className="meta" style={{ padding: "8px 0" }}>
        No equipped gear snapshot was present in this pull&apos;s combat log.
      </div>
    );
  }

  return (
    <div className="lf-log-gear-grid">
      {orderedGear.map((item) => {
        const href = buildCodexPath(flavor, { kind: "item", id: item.itemId });
        const qColor = qualityHex(item.quality || 3);
        const slotName = SLOT_LABELS[item.slot] || `Slot ${item.slot}`;
        return (
          <a
            key={`${item.slot}:${item.itemId}`}
            href={href}
            className="lf-log-gear-slot"
          >
            <WowItemTrigger
              itemId={item.itemId}
              flavor={flavor}
              showIcon
              iconSize={34}
              seed={{
                name: item.name || undefined,
                icon: item.icon || undefined,
                quality: item.quality || undefined,
                itemLevel: item.itemLevel || undefined,
              }}
            >
              <div className="lf-log-gear-meta">
                <div className="lf-log-gear-top">
                  <span className="lf-log-gear-slot-label">{slotName}</span>
                  {item.itemLevel > 0 && (
                    <span className="lf-log-gear-ilvl">
                      iLvl {item.itemLevel}
                    </span>
                  )}
                </div>
                <div
                  className="lf-log-gear-name"
                  style={{ color: item.name ? qColor : undefined }}
                >
                  {item.name || "Inspect Item"}
                </div>
                {item.enchantId && item.enchantId > 0 ? (
                  <div className="lf-log-gear-enchant">✦ Enchanted</div>
                ) : null}
              </div>
            </WowItemTrigger>
          </a>
        );
      })}
    </div>
  );
}

export interface PlayerDrilldownPanelProps {
  player: LogFightPlayerStats;
  fightDetail: LogFightDetailPayload;
  flavor: string;
  defaultRealm: string;
  activeTab: string;
  onSelectTab: (tab: string) => void;
  onClearPlayer: () => void;
  onOpenCharacterParses: (name: string, realm: string) => void;
}

export function PlayerDrilldownPanel({
  player,
  fightDetail,
  flavor,
  defaultRealm,
  activeTab,
  onSelectTab,
  onClearPlayer,
  onOpenCharacterParses,
}: PlayerDrilldownPanelProps) {
  const cCol = wowClassColor(player.className);
  const effectiveRealm = player.realm || defaultRealm || "Forever";
  const armoryHref = buildArmoryCharacterHref(
    flavor,
    effectiveRealm,
    player.name,
  );
  const flSlug = flavorToSlug(flavor || "forever");
  const parsesHref = `/${flSlug}/logs/character/${encodeURIComponent(effectiveRealm)}/${encodeURIComponent(player.name)}`;

  const playerDeaths = useMemo(
    () =>
      fightDetail.deaths.filter(
        (d) => d.playerName.toLowerCase() === player.name.toLowerCase(),
      ),
    [fightDetail.deaths, player.name],
  );

  const playerMechanics = useMemo(
    () =>
      fightDetail.mechanics.filter(
        (m) => m.actorName.toLowerCase() === player.name.toLowerCase(),
      ),
    [fightDetail.mechanics, player.name],
  );

  const effectiveTab = [
    "summary",
    "damage",
    "healing",
    "casts",
    "taken",
    "buffs",
    "deaths",
  ].includes(activeTab)
    ? activeTab
    : "summary";

  const gearList = player.gear ?? [];
  const castList = player.castAbilities ?? [];
  const stats = player.stats ?? null;

  return (
    <div className="lf-player-drilldown">
      {/* Player Identity Banner + Armory / Parses Links */}
      <div className="lf-section-card lf-player-hero">
        <div className="lf-player-hero-top">
          <div className="lf-player-hero-id">
            <div className="lf-player-hero-title-row">
              <h2 style={{ margin: 0, color: cCol }}>{player.name}</h2>
              {player.parsePct != null && (
                <ParsePercentileBadge pct={player.parsePct} />
              )}
              {player.avgItemLevel && player.avgItemLevel > 0 ? (
                <span className="lf-codex-chip forever">
                  iLvl {player.avgItemLevel}
                </span>
              ) : null}
              {player.faction && (
                <span className="lf-codex-chip">{player.faction}</span>
              )}
            </div>
            <div className="meta">
              {player.specName} {player.className} ·{" "}
              {player.role.toUpperCase()} · {effectiveRealm} ·{" "}
              {fightDetail.summary.name}
            </div>
          </div>

          <div className="lf-player-hero-actions">
            <a href={armoryHref} className="lf-mini-btn lf-armory-cta">
              <ShieldIcon />
              <span>Armory Profile</span>
              <ExternalLinkIcon />
            </a>
            <a
              href={parsesHref}
              className="lf-mini-btn"
              onClick={(e) => {
                if (
                  e.metaKey ||
                  e.ctrlKey ||
                  e.shiftKey ||
                  e.altKey ||
                  e.button !== 0
                )
                  return;
                e.preventDefault();
                onOpenCharacterParses(player.name, effectiveRealm);
              }}
            >
              <UserIcon />
              <span>All Parses</span>
            </a>
            <button
              type="button"
              className="lf-mini-btn"
              onClick={onClearPlayer}
            >
              ← All Players
            </button>
          </div>
        </div>

        {/* Combat KPIs */}
        <div className="lf-kpi-row" style={{ marginTop: "12px" }}>
          <div className="lf-kpi-box">
            <span className="meta">DPS</span>
            <strong>{player.dps.toFixed(1)}</strong>
            <span className="meta" style={{ fontSize: "11px" }}>
              {fmtCompact(player.damageDone)} ({player.damagePct.toFixed(1)}%)
            </span>
          </div>
          <div className="lf-kpi-box">
            <span className="meta">HPS</span>
            <strong>{player.hps.toFixed(1)}</strong>
            <span className="meta" style={{ fontSize: "11px" }}>
              {fmtCompact(player.healingDone)} · {player.overhealPct.toFixed(0)}
              % OH
            </span>
          </div>
          <div className="lf-kpi-box">
            <span className="meta">Casts</span>
            <strong>{player.casts}</strong>
            <span className="meta" style={{ fontSize: "11px" }}>
              {player.cpm.toFixed(1)} CPM
            </span>
          </div>
          <div className="lf-kpi-box">
            <span className="meta">Active</span>
            <strong>{player.activePct.toFixed(0)}%</strong>
            <span className="meta" style={{ fontSize: "11px" }}>
              {player.interrupts} int · {player.dispels} disp
            </span>
          </div>
          <div className="lf-kpi-box">
            <span className="meta">Deaths</span>
            <strong
              style={{ color: player.deaths > 0 ? "#f87171" : "#4ade80" }}
            >
              {player.deaths}
            </strong>
            <span className="meta" style={{ fontSize: "11px" }}>
              {fmtCompact(player.damageTaken)} taken
            </span>
          </div>
        </div>

        {/* COMBATANT_INFO Attribute Strip */}
        {stats &&
          (stats.stamina > 0 ||
            stats.armor > 0 ||
            stats.strength > 0 ||
            stats.agility > 0 ||
            stats.intellect > 0) && (
            <div className="lf-player-stats-strip">
              <span>
                <em className="meta">STR</em> <strong>{stats.strength}</strong>
              </span>
              <span>
                <em className="meta">AGI</em> <strong>{stats.agility}</strong>
              </span>
              <span>
                <em className="meta">STA</em> <strong>{stats.stamina}</strong>
              </span>
              <span>
                <em className="meta">INT</em> <strong>{stats.intellect}</strong>
              </span>
              <span>
                <em className="meta">SPI</em> <strong>{stats.spirit}</strong>
              </span>
              <span>
                <em className="meta">ARMOR</em>{" "}
                <strong>{stats.armor.toLocaleString()}</strong>
              </span>
            </div>
          )}
      </div>

      {/* Player Drilldown Sub-Tabs */}
      <div className="lf-fight-subtabs">
        {(
          [
            ["summary", `Gear & Summary (${gearList.length})`],
            ["damage", "Damage Done"],
            ["healing", "Healing"],
            ["casts", `Casts (${player.casts})`],
            ["taken", "Damage Taken"],
            ["buffs", `Buffs & Auras (${player.buffs.length})`],
            ["deaths", `Deaths (${playerDeaths.length})`],
          ] as const
        ).map(([tid, lbl]) => (
          <button
            type="button"
            key={tid}
            className={effectiveTab === tid ? "active" : ""}
            onClick={() => onSelectTab(tid)}
          >
            {lbl}
          </button>
        ))}
      </div>

      {/* SUB-TAB: SUMMARY & EQUIPPED GEAR */}
      {effectiveTab === "summary" && (
        <div className="lf-player-summary-layout">
          <div className="lf-section-card">
            <div className="lf-section-head-row">
              <h3 style={{ margin: 0 }}>
                Equipped Gear ({gearList.length} slots)
              </h3>
              <a href={armoryHref} className="lf-mini-btn">
                <span>Full Armory &amp; Talents →</span>
              </a>
            </div>
            <EquippedGearGrid gear={gearList} flavor={flavor} />
          </div>

          <div className="lf-summary-columns">
            <div className="lf-section-card">
              <div className="lf-section-head-row">
                <h4 style={{ margin: 0 }}>
                  {player.role === "healer"
                    ? "Top Healing Abilities"
                    : "Top Damage Abilities"}
                </h4>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() =>
                    onSelectTab(player.role === "healer" ? "healing" : "damage")
                  }
                >
                  Full Breakdown →
                </button>
              </div>
              <AbilityBreakdownTable
                rows={(player.role === "healer"
                  ? player.healingAbilities
                  : player.damageAbilities
                ).slice(0, 8)}
                totalAmount={
                  player.role === "healer"
                    ? player.healingDone
                    : player.damageDone
                }
                flavor={flavor}
                isHealing={player.role === "healer"}
                showIcons
              />
            </div>

            <div className="lf-section-card">
              <div className="lf-section-head-row">
                <h4 style={{ margin: 0 }}>Top Spell Casts</h4>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => onSelectTab("casts")}
                >
                  All Casts ({player.casts}) →
                </button>
              </div>
              <CastsBreakdownTable
                rows={castList.slice(0, 8)}
                totalCasts={player.casts}
                durationMs={fightDetail.summary.durationMs}
                flavor={flavor}
              />

              {(player.worldBuffs.length > 0 ||
                player.consumables.length > 0) && (
                <div style={{ marginTop: "14px" }}>
                  <h4 style={{ margin: "0 0 8px" }}>
                    World Buffs &amp; Consumables
                  </h4>
                  <div className="lf-badge-wrap">
                    {player.worldBuffs.map((wb) => (
                      <span key={wb} className="lf-codex-chip forever">
                        {wb}
                      </span>
                    ))}
                    {player.consumables.map((c) => (
                      <span key={c} className="lf-codex-chip live">
                        {c}
                      </span>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>
      )}

      {/* SUB-TAB: DAMAGE DONE */}
      {effectiveTab === "damage" && (
        <div className="lf-section-card">
          <h3 style={{ margin: "0 0 10px" }}>
            {player.name} — Damage Done ({fmtCompact(player.damageDone)} ·{" "}
            {player.dps.toFixed(1)} DPS)
          </h3>
          <AbilityBreakdownTable
            rows={player.damageAbilities}
            totalAmount={player.damageDone}
            flavor={flavor}
            showIcons
          />
        </div>
      )}

      {/* SUB-TAB: HEALING */}
      {effectiveTab === "healing" && (
        <div className="lf-section-card">
          <h3 style={{ margin: "0 0 10px" }}>
            {player.name} — Healing Done ({fmtCompact(player.healingDone)} ·{" "}
            {player.hps.toFixed(1)} HPS · {player.overhealPct.toFixed(1)}%
            Overheal)
          </h3>
          <AbilityBreakdownTable
            rows={player.healingAbilities}
            totalAmount={player.healingDone}
            flavor={flavor}
            isHealing
            showIcons
          />
        </div>
      )}

      {/* SUB-TAB: CASTS & CPM */}
      {effectiveTab === "casts" && (
        <div className="lf-section-card">
          <h3 style={{ margin: "0 0 10px" }}>
            {player.name} — Casts ({player.casts} total ·{" "}
            {player.cpm.toFixed(1)} CPM)
          </h3>
          <CastsBreakdownTable
            rows={castList}
            totalCasts={player.casts}
            durationMs={fightDetail.summary.durationMs}
            flavor={flavor}
          />

          {playerMechanics.length > 0 && (
            <div style={{ marginTop: "16px" }}>
              <h4 style={{ margin: "0 0 8px" }}>
                Interrupts &amp; Dispels ({playerMechanics.length})
              </h4>
              <table className="lf-sub-ability-table">
                <thead>
                  <tr>
                    <th>Time</th>
                    <th>Action</th>
                    <th>Spell / Target</th>
                  </tr>
                </thead>
                <tbody>
                  {playerMechanics.map((m, idx) => (
                    <tr key={idx}>
                      <td className="meta">{fmtOffsetSec(m.offsetMs)}</td>
                      <td>
                        <span className="lf-codex-chip">
                          {m.kind.toUpperCase()}
                        </span>
                      </td>
                      <td>
                        <strong>{m.extraSpellName}</strong>{" "}
                        <span className="meta">on {m.targetName}</span>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      )}

      {/* SUB-TAB: DAMAGE TAKEN */}
      {effectiveTab === "taken" && (
        <div className="lf-section-card">
          <h3 style={{ margin: "0 0 10px" }}>
            {player.name} — Damage Taken ({fmtCompact(player.damageTaken)})
          </h3>
          <AbilityBreakdownTable
            rows={player.damageTakenAbilities}
            totalAmount={player.damageTaken}
            flavor={flavor}
            isDamageTaken
            showIcons
          />
        </div>
      )}

      {/* SUB-TAB: BUFFS & AURAS */}
      {effectiveTab === "buffs" && (
        <div className="lf-section-card">
          <h3 style={{ margin: "0 0 10px" }}>
            {player.name} — Buffs &amp; Aura Uptimes ({player.buffs.length})
          </h3>
          {player.buffs.length === 0 ? (
            <div className="meta">No buff uptimes recorded on this pull.</div>
          ) : (
            <table className="lf-sub-ability-table">
              <thead>
                <tr>
                  <th>Aura</th>
                  <th>Category</th>
                  <th style={{ width: "32%" }}>Uptime</th>
                  <th style={{ textAlign: "right" }}>Apps</th>
                </tr>
              </thead>
              <tbody>
                {player.buffs.map((b) => (
                  <tr key={`${b.spellId}:${b.name}`}>
                    <td>
                      <CodexSpellLink
                        spellId={b.spellId}
                        name={b.name}
                        flavor={flavor}
                        showIcon
                      />
                    </td>
                    <td>
                      {b.isWorldBuff ? (
                        <span className="lf-codex-chip forever">
                          World Buff
                        </span>
                      ) : b.isConsumable ? (
                        <span className="lf-codex-chip live">Consumable</span>
                      ) : (
                        <span className="meta">Buff</span>
                      )}
                    </td>
                    <td>
                      <div className="lf-meter-bar-cell">
                        <div
                          className="lf-meter-bar-fill"
                          style={{
                            width: `${Math.max(2, Math.min(100, b.uptimePct))}%`,
                            background: "rgba(52, 211, 153, 0.24)",
                            borderLeft: "3px solid #34d399",
                          }}
                        />
                        <span className="lf-meter-bar-label">
                          {b.uptimePct.toFixed(1)}%
                        </span>
                      </div>
                    </td>
                    <td style={{ textAlign: "right" }} className="meta">
                      {b.applications}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}

      {/* SUB-TAB: DEATHS */}
      {effectiveTab === "deaths" && (
        <div className="lf-section-card">
          <h3 style={{ margin: "0 0 10px" }}>
            {player.name} — Deaths ({playerDeaths.length})
          </h3>
          {playerDeaths.length === 0 ? (
            <div className="meta">
              {player.name} survived the entire pull with zero deaths!
            </div>
          ) : (
            <div className="lf-deaths-list">
              {playerDeaths.map((d, idx) => (
                <div key={idx} className="lf-death-card">
                  <div className="lf-death-header">
                    <div>
                      <span className="lf-death-time">
                        {fmtOffsetSec(d.offsetMs)}
                      </span>
                      <strong style={{ color: cCol }}>{d.playerName}</strong>{" "}
                      <span className="meta">
                        killed by <strong>{d.killingAbility}</strong> (
                        {d.killingSource}
                        {d.killingAmount > 0
                          ? ` · ${d.killingAmount.toLocaleString()} dmg`
                          : ""}
                        )
                      </span>
                    </div>
                  </div>
                  {d.events.length > 0 && (
                    <table className="lf-sub-ability-table">
                      <thead>
                        <tr>
                          <th>Time</th>
                          <th>Type</th>
                          <th>Ability</th>
                          <th>Source</th>
                          <th style={{ textAlign: "right" }}>Amount</th>
                        </tr>
                      </thead>
                      <tbody>
                        {d.events.map((ev, ei) => (
                          <tr key={ei}>
                            <td className="meta">
                              {fmtOffsetSec(ev.offsetMs)}
                            </td>
                            <td>
                              <span
                                style={{
                                  color:
                                    ev.kind === "heal" ? "#4ade80" : "#f87171",
                                  fontWeight: 600,
                                }}
                              >
                                {ev.kind === "heal" ? "+HEAL" : "-DMG"}
                              </span>
                            </td>
                            <td>
                              <CodexSpellLink
                                spellId={ev.spellId}
                                name={ev.abilityName}
                                flavor={flavor}
                              />
                              {ev.crit && (
                                <span
                                  className="lf-codex-chip elite"
                                  style={{ marginLeft: "6px" }}
                                >
                                  Crit
                                </span>
                              )}
                              {ev.crushing && (
                                <span
                                  className="lf-codex-chip boss"
                                  style={{ marginLeft: "6px" }}
                                >
                                  Crushing
                                </span>
                              )}
                            </td>
                            <td className="meta">{ev.sourceName}</td>
                            <td
                              style={{
                                textAlign: "right",
                                color:
                                  ev.kind === "heal" ? "#4ade80" : "#fca5a5",
                              }}
                            >
                              {ev.kind === "heal" ? "+" : "-"}
                              {ev.amount.toLocaleString()}
                              {ev.overkill > 0
                                ? ` (${ev.overkill} overkill)`
                                : ""}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
