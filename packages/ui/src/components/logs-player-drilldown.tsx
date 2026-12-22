import type { MouseEvent } from "react";
import { useEffect, useMemo, useState } from "react";
import {
  ChevronLeftIcon,
  ChevronRightIcon,
  ExternalLinkIcon,
  RefreshIcon,
  ShieldIcon,
  UserIcon,
} from "./icons";
import { sharedClient } from "../lib/client";
import { buildCodexPath, flavorToSlug } from "../lib/flavors";
import type {
  LogAbilityBreakdownRow,
  LogAuraUptimeRow,
  LogCombatantGearItem,
  LogFightDetailPayload,
  LogFightPlayerStats,
  LogRawEventsPage,
  LogReportOverview,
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

function fmtDur(ms: number): string {
  const totalSec = Math.max(0, Math.round(ms / 1000));
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  return `${m}:${s < 10 ? "0" : ""}${s}`;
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

export function buildPlayerParseHref(
  flavor: string,
  reportCode: string,
  fightId: number,
  playerName: string,
  tab?: string | null,
): string {
  const flSlug = flavorToSlug(flavor || "forever");
  const base = `/${flSlug}/logs/report/${encodeURIComponent(reportCode)}/${fightId}/player/${encodeURIComponent(playerName.trim())}`;
  if (tab && tab !== "summary") {
    return `${base}?tab=${encodeURIComponent(tab)}`;
  }
  return base;
}

export function buildCodexNpcHref(flavor: string, name: string): string {
  return `/${flavorToSlug(flavor || "forever")}/codex?q=${encodeURIComponent(name.trim())}&kind=npc`;
}

export function buildCodexAreaHref(flavor: string, name: string): string {
  return `/${flavorToSlug(flavor || "forever")}/codex?q=${encodeURIComponent(name.trim())}&kind=area`;
}

export function buildCodexItemSearchHref(flavor: string, name: string): string {
  return `/${flavorToSlug(flavor || "forever")}/codex?q=${encodeURIComponent(name.trim())}&kind=item`;
}

export function buildCodexSpellSearchHref(flavor: string, name: string): string {
  return `/${flavorToSlug(flavor || "forever")}/codex?q=${encodeURIComponent(name.trim())}&kind=spell`;
}

export function CodexSpellLink({
  spellId,
  name,
  flavor,
  showIcon = false,
  iconSize = 18,
  className = "",
}: {
  spellId?: number | null;
  name: string;
  flavor: string;
  showIcon?: boolean;
  iconSize?: number;
  className?: string;
}) {
  const cleanName = (name || "").trim();
  if (!cleanName) return null;
  const isMelee =
    cleanName.toLowerCase() === "melee" ||
    cleanName.toLowerCase() === "auto attack" ||
    cleanName.toLowerCase() === "environment";
  if (spellId && spellId > 1) {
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
          seedName={cleanName}
          showIcon={showIcon}
          iconSize={iconSize}
        >
          <span className="lf-log-codex-spell-name">{cleanName}</span>
        </WowSpellTrigger>
      </a>
    );
  }
  if (isMelee) {
    return <strong className={className}>{cleanName}</strong>;
  }
  return (
    <a
      href={buildCodexSpellSearchHref(flavor, cleanName)}
      className={`lf-log-codex-link ${className}`.trim()}
      onClick={(e: MouseEvent) => e.stopPropagation()}
    >
      <span className="lf-log-codex-spell-name">{cleanName}</span>
    </a>
  );
}

export function CodexAuraChip({
  name,
  flavor,
  buffs,
  variant = "live",
}: {
  name: string;
  flavor: string;
  buffs?: LogAuraUptimeRow[];
  variant?: "forever" | "live";
}) {
  const matched = buffs?.find(
    (b) => b.name.trim().toLowerCase() === name.trim().toLowerCase(),
  );
  if (matched && matched.spellId > 1) {
    const href = buildCodexPath(flavor, { kind: "spell", id: matched.spellId });
    return (
      <a
        href={href}
        className={`lf-codex-chip ${variant} lf-log-codex-chip-link`}
        onClick={(e) => e.stopPropagation()}
      >
        <WowSpellTrigger
          spellId={matched.spellId}
          flavor={flavor}
          seedName={name}
        >
          <span>{name}</span>
        </WowSpellTrigger>
      </a>
    );
  }
  const href =
    variant === "live"
      ? buildCodexItemSearchHref(flavor, name)
      : buildCodexSpellSearchHref(flavor, name);
  return (
    <a
      href={href}
      className={`lf-codex-chip ${variant} lf-log-codex-chip-link`}
      onClick={(e) => e.stopPropagation()}
    >
      {name}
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
  accentColor?: string;
}) {
  if (props.rows.length === 0) {
    return (
      <div className="meta" style={{ padding: "10px 0" }}>
        No abilities recorded.
      </div>
    );
  }
  const topAmt = Math.max(1, ...props.rows.map((r) => r.total));
  const barCol =
    props.accentColor ||
    (props.isHealing ? "#34d399" : props.isDamageTaken ? "#f87171" : "#f59e0b");

  return (
    <table className="lf-sub-ability-table">
      <thead>
        <tr>
          <th>Ability</th>
          <th style={{ width: "26%" }}>Volume</th>
          <th style={{ textAlign: "right" }}>Share</th>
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
          const barW = Math.max(3, Math.round((a.total / topAmt) * 100));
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
              <td>
                <div className="lf-meter-bar-cell">
                  <div
                    className="lf-meter-bar-fill"
                    style={{
                      width: `${barW}%`,
                      background: `${barCol}33`,
                      borderLeft: `3px solid ${barCol}`,
                    }}
                  />
                  <span className="lf-meter-bar-label">
                    <strong>{fmtCompact(a.total)}</strong>
                  </span>
                </div>
              </td>
              <td style={{ textAlign: "right" }}>{share.toFixed(1)}%</td>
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

export function EquippedGearGrid({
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
        No equipped gear snapshot was recorded in this pull&apos;s combat log.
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
  overview: LogReportOverview;
  fightDetail: LogFightDetailPayload;
  flavor: string;
  defaultRealm: string;
  activeTab: string;
  onSelectTab: (tab: string) => void;
  onSelectPlayer: (playerName: string) => void;
  onSelectFightForPlayer: (fightId: number) => void;
  onClearPlayer: () => void;
  onOpenCharacterParses: (name: string, realm: string) => void;
}

export function PlayerDrilldownPanel({
  player,
  overview,
  fightDetail,
  flavor,
  defaultRealm,
  activeTab,
  onSelectTab,
  onSelectPlayer,
  onSelectFightForPlayer,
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
  const raidPullHref = `/${flSlug}/logs/report/${overview.code}/${fightDetail.summary.fightId}`;
  const instanceName =
    fightDetail.summary.zoneName || overview.zoneName || "Raid / Dungeon";

  // Compute raid rank & prev/next raider order (sorted by primary metric)
  const orderedRaiders = useMemo(() => {
    const arr = [...fightDetail.players];
    arr.sort((a, b) => b.damageDone - a.damageDone);
    return arr;
  }, [fightDetail.players]);

  const raiderIdx = orderedRaiders.findIndex(
    (p) => p.name.toLowerCase() === player.name.toLowerCase(),
  );
  const prevRaider = raiderIdx > 0 ? orderedRaiders[raiderIdx - 1] : null;
  const nextRaider =
    raiderIdx >= 0 && raiderIdx < orderedRaiders.length - 1
      ? orderedRaiders[raiderIdx + 1]
      : null;

  const raidRankInfo = useMemo(() => {
    if (player.role === "healer" && player.hps > player.dps) {
      const healers = [...fightDetail.players].sort((a, b) => b.hps - a.hps);
      const pos =
        healers.findIndex(
          (p) => p.name.toLowerCase() === player.name.toLowerCase(),
        ) + 1;
      return pos > 0 ? `#${pos} Healing in Raid` : null;
    }
    const pos = raiderIdx + 1;
    return pos > 0 ? `#${pos} DPS in Raid` : null;
  }, [fightDetail.players, player, raiderIdx]);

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

  const otherBossPulls = useMemo(
    () =>
      overview.fights.filter(
        (f) => f.isBoss && f.fightId !== fightDetail.summary.fightId,
      ),
    [overview.fights, fightDetail.summary.fightId],
  );

  const effectiveTab = [
    "summary",
    "damage",
    "healing",
    "casts",
    "taken",
    "buffs",
    "deaths",
    "events",
  ].includes(activeTab)
    ? activeTab
    : "summary";

  // Player-scoped Raw Events stream (lazy-loaded only when Events tab is open)
  const [playerEvents, setPlayerEvents] = useState<LogRawEventsPage | null>(
    null,
  );
  const [loadingEvents, setLoadingEvents] = useState(false);
  const [evCat, setEvCat] = useState<string>("all");
  const [evOffset, setEvOffset] = useState<number>(0);

  useEffect(() => {
    setEvOffset(0);
  }, [player.name, fightDetail.summary.fightId, evCat]);

  useEffect(() => {
    if (effectiveTab !== "events" || !overview.code || overview.code === "LOCAL")
      return;
    let cancelled = false;
    setLoadingEvents(true);
    void sharedClient
      .getLogRawEvents({
        code: overview.code,
        fightId: fightDetail.summary.fightId,
        eventType: evCat,
        actor: player.name,
        offset: evOffset,
        limit: 120,
      })
      .then((page) => {
        if (!cancelled) setPlayerEvents(page);
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setLoadingEvents(false);
      });
    return () => {
      cancelled = true;
    };
  }, [
    effectiveTab,
    overview.code,
    fightDetail.summary.fightId,
    player.name,
    evCat,
    evOffset,
  ]);

  const gearList = player.gear ?? [];
  const castList = player.castAbilities ?? [];
  const stats = player.stats ?? null;

  return (
    <div className="lf-player-drilldown">
      {/* Dedicated Player Parse Hero Banner */}
      <div className="lf-section-card lf-player-hero">
        <div className="lf-player-hero-top">
          <div className="lf-player-hero-id">
            <div className="lf-player-hero-title-row">
              <h1 className="lf-player-page-h1" style={{ color: cCol }}>
                {player.name}
              </h1>
              {player.parsePct != null && (
                <ParsePercentileBadge pct={player.parsePct} />
              )}
              {raidRankInfo && (
                <span className="lf-codex-chip">{raidRankInfo}</span>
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
            <div className="lf-player-hero-sub">
              <span>
                {player.specName} {player.className} ·{" "}
                {player.role.toUpperCase()} · {effectiveRealm}
              </span>
              <span className="lf-dot-sep">·</span>
              <a
                href={buildCodexNpcHref(flavor, fightDetail.summary.name)}
                className="lf-log-codex-link"
              >
                <strong className="lf-log-codex-spell-name">
                  {fightDetail.summary.name}
                </strong>
              </a>
              <span
                className={`lf-log-pull-tag ${!fightDetail.summary.isBoss ? "trash" : fightDetail.summary.kill ? "kill" : "wipe"}`}
              >
                {!fightDetail.summary.isBoss
                  ? "Trash"
                  : fightDetail.summary.kill
                    ? "✓ Kill"
                    : "✕ Wipe"}
              </span>
              <a
                href={buildCodexAreaHref(flavor, instanceName)}
                className="lf-codex-chip forever lf-log-codex-chip-link"
              >
                {instanceName}
              </a>
              <span className="meta">
                {fmtDur(fightDetail.summary.durationMs)}
              </span>
            </div>
          </div>

          <div className="lf-player-hero-actions">
            <div className="lf-log-stepper-group" style={{ height: "32px" }}>
              <a
                href={
                  prevRaider
                    ? buildPlayerParseHref(
                        flavor,
                        overview.code,
                        fightDetail.summary.fightId,
                        prevRaider.name,
                        effectiveTab,
                      )
                    : undefined
                }
                className={`lf-log-step-btn ${!prevRaider ? "disabled" : ""}`}
                aria-label="Previous raider"
                title={prevRaider ? `Previous: ${prevRaider.name}` : undefined}
                onClick={(e) => {
                  if (!prevRaider) {
                    e.preventDefault();
                    return;
                  }
                  if (
                    e.metaKey ||
                    e.ctrlKey ||
                    e.shiftKey ||
                    e.altKey ||
                    e.button !== 0
                  )
                    return;
                  e.preventDefault();
                  onSelectPlayer(prevRaider.name);
                }}
              >
                <ChevronLeftIcon />
              </a>
              <a
                href={
                  nextRaider
                    ? buildPlayerParseHref(
                        flavor,
                        overview.code,
                        fightDetail.summary.fightId,
                        nextRaider.name,
                        effectiveTab,
                      )
                    : undefined
                }
                className={`lf-log-step-btn ${!nextRaider ? "disabled" : ""}`}
                aria-label="Next raider"
                title={nextRaider ? `Next: ${nextRaider.name}` : undefined}
                onClick={(e) => {
                  if (!nextRaider) {
                    e.preventDefault();
                    return;
                  }
                  if (
                    e.metaKey ||
                    e.ctrlKey ||
                    e.shiftKey ||
                    e.altKey ||
                    e.button !== 0
                  )
                    return;
                  e.preventDefault();
                  onSelectPlayer(nextRaider.name);
                }}
              >
                <ChevronRightIcon />
              </a>
            </div>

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
            <a
              href={raidPullHref}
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
                onClearPlayer();
              }}
            >
              ← Raid Pull
            </a>
          </div>
        </div>

        {/* Combat KPIs */}
        <div className="lf-kpi-row" style={{ marginTop: "14px" }}>
          <div className="lf-kpi-box">
            <span className="meta">DPS</span>
            <strong style={{ color: "#fbbf24" }}>{player.dps.toFixed(1)}</strong>
            <span className="meta" style={{ fontSize: "11px" }}>
              {fmtCompact(player.damageDone)} ({player.damagePct.toFixed(1)}%
              raid)
            </span>
          </div>
          <div className="lf-kpi-box">
            <span className="meta">HPS</span>
            <strong style={{ color: "#34d399" }}>{player.hps.toFixed(1)}</strong>
            <span className="meta" style={{ fontSize: "11px" }}>
              {fmtCompact(player.healingDone)} · {player.overhealPct.toFixed(0)}
              % OH
            </span>
          </div>
          <div className="lf-kpi-box">
            <span className="meta">Casts &amp; CPM</span>
            <strong>{player.casts}</strong>
            <span className="meta" style={{ fontSize: "11px" }}>
              {player.cpm.toFixed(1)} casts/min
            </span>
          </div>
          <div className="lf-kpi-box">
            <span className="meta">Activity</span>
            <strong>{player.activePct.toFixed(0)}%</strong>
            <span className="meta" style={{ fontSize: "11px" }}>
              {player.interrupts} int · {player.dispels} disp
            </span>
          </div>
          <div className="lf-kpi-box">
            <span className="meta">Damage Taken</span>
            <strong>{fmtCompact(player.damageTaken)}</strong>
            <span className="meta" style={{ fontSize: "11px" }}>
              {(
                player.damageTaken /
                Math.max(1, fightDetail.summary.durationMs / 1000)
              ).toFixed(1)}{" "}
              DTPS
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
              {player.deaths === 0 ? "Deathless pull" : "See recap below"}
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

        {/* Clickable World Buffs & Consumables Strip (Deep-linked to Codex!) */}
        {(player.worldBuffs.length > 0 || player.consumables.length > 0) && (
          <div className="lf-player-consumes-strip">
            <span className="meta" style={{ fontWeight: 600 }}>
              Prep &amp; World Buffs:
            </span>
            <div className="lf-badge-wrap">
              {player.worldBuffs.map((wb) => (
                <CodexAuraChip
                  key={`wb:${wb}`}
                  name={wb}
                  flavor={flavor}
                  buffs={player.buffs}
                  variant="forever"
                />
              ))}
              {player.consumables.map((c) => (
                <CodexAuraChip
                  key={`cons:${c}`}
                  name={c}
                  flavor={flavor}
                  buffs={player.buffs}
                  variant="live"
                />
              ))}
            </div>
          </div>
        )}
      </div>

      {/* Player Parse Page Navigation Tabs */}
      <div className="lf-fight-subtabs">
        {(
          [
            ["summary", `Overview & Gear (${gearList.length})`],
            ["damage", `Damage Done (${player.damageAbilities.length})`],
            ["healing", `Healing (${player.healingAbilities.length})`],
            ["casts", `Casts & Rotation (${player.casts})`],
            ["taken", "Damage Taken"],
            ["buffs", `Buffs & Auras (${player.buffs.length})`],
            ["deaths", `Deaths (${playerDeaths.length})`],
            ...(overview.hasRawLog && overview.code !== "LOCAL"
              ? ([["events", "Raw Events"]] as const)
              : []),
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

      {/* TAB: RICH FULL-PAGE OVERVIEW & EQUIPPED GEAR */}
      {effectiveTab === "summary" && (
        <div className="lf-player-summary-layout">
          {/* 1. Equipped Gear Showcase */}
          <div className="lf-section-card">
            <div className="lf-section-head-row">
              <div>
                <h3 style={{ margin: 0 }}>
                  Equipped Gear ({gearList.length} slots)
                </h3>
                <div className="meta">
                  Hover any item for live tooltip · Click to inspect drops,
                  enchants &amp; market data in Codex
                </div>
              </div>
              <a href={armoryHref} className="lf-mini-btn lf-armory-cta">
                <ShieldIcon />
                <span>Full Armory &amp; Talents →</span>
              </a>
            </div>
            <EquippedGearGrid gear={gearList} flavor={flavor} />
          </div>

          {/* 2. Primary Throughput + Casts Side-by-Side */}
          <div className="lf-summary-columns">
            <div className="lf-section-card">
              <div className="lf-section-head-row">
                <h3 style={{ margin: 0 }}>
                  {player.role === "healer"
                    ? "Healing Breakdown"
                    : "Damage Breakdown"}
                </h3>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() =>
                    onSelectTab(player.role === "healer" ? "healing" : "damage")
                  }
                >
                  All Abilities →
                </button>
              </div>
              <AbilityBreakdownTable
                rows={(player.role === "healer"
                  ? player.healingAbilities
                  : player.damageAbilities
                ).slice(0, 10)}
                totalAmount={
                  player.role === "healer"
                    ? player.healingDone
                    : player.damageDone
                }
                flavor={flavor}
                isHealing={player.role === "healer"}
                accentColor={cCol}
                showIcons
              />
            </div>

            <div className="lf-section-card">
              <div className="lf-section-head-row">
                <h3 style={{ margin: 0 }}>
                  Spell Casts &amp; Rotation ({player.cpm.toFixed(1)} CPM)
                </h3>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => onSelectTab("casts")}
                >
                  All Casts ({player.casts}) →
                </button>
              </div>
              <CastsBreakdownTable
                rows={castList.slice(0, 10)}
                totalCasts={player.casts}
                durationMs={fightDetail.summary.durationMs}
                flavor={flavor}
              />
            </div>
          </div>

          {/* 3. Top Auras & Damage Taken */}
          <div className="lf-summary-columns">
            <div className="lf-section-card">
              <div className="lf-section-head-row">
                <h3 style={{ margin: 0 }}>
                  Top Aura &amp; Buff Uptimes ({player.buffs.length})
                </h3>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => onSelectTab("buffs")}
                >
                  All Auras →
                </button>
              </div>
              {player.buffs.length === 0 ? (
                <div className="meta">No buff uptimes recorded on this pull.</div>
              ) : (
                <table className="lf-sub-ability-table">
                  <thead>
                    <tr>
                      <th>Aura</th>
                      <th style={{ width: "38%" }}>Uptime</th>
                      <th style={{ textAlign: "right" }}>Apps</th>
                    </tr>
                  </thead>
                  <tbody>
                    {player.buffs.slice(0, 8).map((b) => (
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

            <div className="lf-section-card">
              <div className="lf-section-head-row">
                <h3 style={{ margin: 0 }}>
                  Damage Taken ({fmtCompact(player.damageTaken)})
                </h3>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => onSelectTab("taken")}
                >
                  Full Incoming →
                </button>
              </div>
              <AbilityBreakdownTable
                rows={player.damageTakenAbilities.slice(0, 8)}
                totalAmount={player.damageTaken}
                flavor={flavor}
                isDamageTaken
                showIcons
              />
            </div>
          </div>

          {/* 4. Inline Death Recap on Overview when the player died */}
          {playerDeaths.length > 0 && (
            <div className="lf-section-card">
              <h3 style={{ margin: "0 0 10px" }}>
                Death Recap ({playerDeaths.length})
              </h3>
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
                          killed by{" "}
                          <CodexSpellLink
                            name={d.killingAbility}
                            flavor={flavor}
                          />{" "}
                          (
                          <a
                            href={buildCodexNpcHref(flavor, d.killingSource)}
                            className="lf-log-codex-link"
                          >
                            {d.killingSource}
                          </a>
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
                                      ev.kind === "heal"
                                        ? "#4ade80"
                                        : "#f87171",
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
                              </td>
                              <td className="meta">
                                <a
                                  href={buildCodexNpcHref(flavor, ev.sourceName)}
                                  className="lf-log-codex-link"
                                >
                                  {ev.sourceName}
                                </a>
                              </td>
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
            </div>
          )}

          {/* 5. Other Pulls in This Report (Quick Player Pivot) */}
          {otherBossPulls.length > 0 && (
            <div className="lf-section-card">
              <h3 style={{ margin: "0 0 10px" }}>
                Other Encounters in This Report
              </h3>
              <div className="lf-other-pulls-grid">
                {otherBossPulls.map((f) => {
                  const href = buildPlayerParseHref(
                    flavor,
                    overview.code,
                    f.fightId,
                    player.name,
                    "summary",
                  );
                  return (
                    <a
                      key={f.fightId}
                      href={href}
                      className="lf-other-pull-card"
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
                        onSelectFightForPlayer(f.fightId);
                      }}
                    >
                      <div className="lf-other-pull-top">
                        <strong>{f.name}</strong>
                        <span
                          className={`lf-log-pull-tag ${f.kill ? "kill" : "wipe"}`}
                        >
                          {f.kill ? "✓ Kill" : "✕ Wipe"}
                        </span>
                      </div>
                      <div className="meta" style={{ fontSize: "11.5px" }}>
                        {f.zoneName || overview.zoneName} ·{" "}
                        {fmtDur(f.durationMs)}
                      </div>
                    </a>
                  );
                })}
              </div>
            </div>
          )}
        </div>
      )}

      {/* TAB: DAMAGE DONE */}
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
            accentColor={cCol}
            showIcons
          />
        </div>
      )}

      {/* TAB: HEALING */}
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

      {/* TAB: CASTS & CPM */}
      {effectiveTab === "casts" && (
        <div className="lf-section-card">
          <h3 style={{ margin: "0 0 10px" }}>
            {player.name} — Spell Casts &amp; Rotation ({player.casts} total ·{" "}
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
                        <CodexSpellLink
                          name={m.extraSpellName}
                          flavor={flavor}
                        />{" "}
                        <span className="meta">
                          on{" "}
                          <a
                            href={buildCodexNpcHref(flavor, m.targetName)}
                            className="lf-log-codex-link"
                          >
                            {m.targetName}
                          </a>
                        </span>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      )}

      {/* TAB: DAMAGE TAKEN */}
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

      {/* TAB: BUFFS & AURAS */}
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

      {/* TAB: DEATHS */}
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
                        killed by{" "}
                        <CodexSpellLink
                          name={d.killingAbility}
                          flavor={flavor}
                        />{" "}
                        (
                        <a
                          href={buildCodexNpcHref(flavor, d.killingSource)}
                          className="lf-log-codex-link"
                        >
                          {d.killingSource}
                        </a>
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
                            <td className="meta">
                              <a
                                href={buildCodexNpcHref(flavor, ev.sourceName)}
                                className="lf-log-codex-link"
                              >
                                {ev.sourceName}
                              </a>
                            </td>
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

      {/* TAB: PLAYER-SCOPED RAW EVENTS */}
      {effectiveTab === "events" && (
        <div className="lf-section-card">
          <div className="lf-section-head-row">
            <div>
              <h3 style={{ margin: 0 }}>
                {player.name} — Combat Events ({fightDetail.summary.name})
              </h3>
              <div className="meta">
                Streamed from Tigris raw archive scoped to {player.name}
              </div>
            </div>
            <div className="lf-kind-pills">
              {(
                [
                  ["all", "All"],
                  ["cast", "Casts"],
                  ["damage", "Damage"],
                  ["heal", "Healing"],
                  ["aura", "Auras"],
                ] as const
              ).map(([id, lbl]) => (
                <button
                  key={id}
                  type="button"
                  className={evCat === id ? "active" : ""}
                  onClick={() => setEvCat(id)}
                >
                  {lbl}
                </button>
              ))}
            </div>
          </div>

          {loadingEvents ? (
            <div className="empty-state">
              <RefreshIcon />
              <p>Streaming events for {player.name}...</p>
            </div>
          ) : !playerEvents || playerEvents.events.length === 0 ? (
            <div className="meta" style={{ padding: "12px 0" }}>
              No matching events for {player.name} in this filter.
            </div>
          ) : (
            <>
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  marginBottom: "8px",
                }}
              >
                <span className="meta">
                  Showing {playerEvents.offset + 1}–
                  {playerEvents.offset + playerEvents.events.length} of{" "}
                  {playerEvents.totalMatched.toLocaleString()} events
                </span>
                <div style={{ display: "flex", gap: "6px" }}>
                  <button
                    type="button"
                    className="lf-mini-btn"
                    disabled={evOffset === 0}
                    onClick={() => setEvOffset((o) => Math.max(0, o - 120))}
                  >
                    ← Prev
                  </button>
                  <button
                    type="button"
                    className="lf-mini-btn"
                    disabled={
                      playerEvents.offset + playerEvents.events.length >=
                      playerEvents.totalMatched
                    }
                    onClick={() => setEvOffset((o) => o + 120)}
                  >
                    Next →
                  </button>
                </div>
              </div>
              <table className="lf-sub-ability-table lf-raw-events-table">
                <thead>
                  <tr>
                    <th style={{ width: "92px" }}>Time</th>
                    <th style={{ width: "160px" }}>Event</th>
                    <th>Source → Target</th>
                    <th>Spell / Skill</th>
                    <th style={{ textAlign: "right" }}>Detail</th>
                  </tr>
                </thead>
                <tbody>
                  {playerEvents.events.map((ev) => (
                    <tr key={ev.lineNo}>
                      <td className="lf-mono-cell">{ev.timestamp}</td>
                      <td>
                        <span className="lf-event-badge">{ev.subevent}</span>
                      </td>
                      <td>
                        <strong>{ev.sourceName || "Environment"}</strong>
                        {ev.destName ? (
                          <>
                            {" "}
                            <span className="meta">→</span>{" "}
                            <span>{ev.destName}</span>
                          </>
                        ) : null}
                      </td>
                      <td>
                        {ev.spellName ? (
                          <CodexSpellLink
                            spellId={ev.spellId}
                            name={ev.spellName}
                            flavor={flavor}
                          />
                        ) : (
                          <span className="meta">—</span>
                        )}
                      </td>
                      <td
                        style={{ textAlign: "right" }}
                        className="lf-mono-cell"
                      >
                        {ev.detail || "—"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          )}
        </div>
      )}
    </div>
  );
}
