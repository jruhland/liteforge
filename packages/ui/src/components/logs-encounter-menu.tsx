import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronDownIcon, ChevronLeftIcon, ChevronRightIcon, UserIcon } from "./icons";
import { flavorToSlug } from "../lib/flavors";
import type {
  LogFightPlayerStats,
  LogFightSummaryCard,
  LogReportOverview,
} from "../lib/types";
import { wowClassColor } from "./ui";

function fmtDur(ms: number): string {
  const totalSec = Math.max(0, Math.round(ms / 1000));
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  return `${m}:${s < 10 ? "0" : ""}${s}`;
}

function fmtCompact(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 10_000) return `${(n / 1_000).toFixed(1)}k`;
  return Math.round(n).toLocaleString();
}

export interface EncounterSelectorMenuProps {
  overview: LogReportOverview;
  activeFightId: number | null;
  flavor: string;
  showTrash: boolean;
  onToggleTrash: (show: boolean) => void;
  onSelectFight: (fightId: number) => void;
}

interface GroupedBossEntry {
  bossKey: string;
  bossName: string;
  isBoss: boolean;
  pulls: {
    fight: LogFightSummaryCard;
    pullIndex: number; // 1-based attempt number for this boss
  }[];
}

interface GroupedInstanceSection {
  instanceName: string;
  kills: number;
  wipes: number;
  bosses: GroupedBossEntry[];
}

export function EncounterSelectorMenu({
  overview,
  activeFightId,
  flavor,
  showTrash,
  onToggleTrash,
  onSelectFight,
}: EncounterSelectorMenuProps) {
  const [open, setOpen] = useState(false);
  const [instanceFilter, setInstanceFilter] = useState<string>("__all__");
  const containerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    function onDocClick(e: MouseEvent) {
      if (
        containerRef.current &&
        !containerRef.current.contains(e.target as Node)
      ) {
        setOpen(false);
      }
    }
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") setOpen(false);
    }
    document.addEventListener("mousedown", onDocClick);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDocClick);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const hasTrash = useMemo(
    () => overview.fights.some((f) => !f.isBoss),
    [overview.fights],
  );
  const hasBosses = useMemo(
    () => overview.fights.some((f) => f.isBoss),
    [overview.fights],
  );

  const visibleFights = useMemo(() => {
    if (showTrash || !hasBosses) return overview.fights;
    return overview.fights.filter((f) => f.isBoss);
  }, [overview.fights, showTrash, hasBosses]);

  const activeFight = useMemo(
    () =>
      overview.fights.find((f) => f.fightId === activeFightId) ??
      visibleFights[0] ??
      null,
    [overview.fights, activeFightId, visibleFights],
  );

  // Build hierarchical Instance -> Encounter -> Pulls (with wipe # numbering)
  const sections: GroupedInstanceSection[] = useMemo(() => {
    const instOrder: string[] = [];
    const byInst = new Map<string, LogFightSummaryCard[]>();
    for (const f of visibleFights) {
      const inst = (f.zoneName || overview.zoneName || "Raid / Dungeon").trim();
      if (!byInst.has(inst)) {
        instOrder.push(inst);
        byInst.set(inst, []);
      }
      byInst.get(inst)!.push(f);
    }

    return instOrder.map((instanceName) => {
      const list = byInst.get(instanceName) || [];
      const bossOrder: string[] = [];
      const byBoss = new Map<string, LogFightSummaryCard[]>();
      let kills = 0;
      let wipes = 0;
      for (const f of list) {
        if (f.isBoss) {
          if (f.kill) kills += 1;
          else wipes += 1;
        }
        const key = `${f.isBoss ? "B" : "T"}:${f.encounterId || 0}:${f.name}`;
        if (!byBoss.has(key)) {
          bossOrder.push(key);
          byBoss.set(key, []);
        }
        byBoss.get(key)!.push(f);
      }

      const bosses: GroupedBossEntry[] = bossOrder.map((bossKey) => {
        const pullsList = byBoss.get(bossKey) || [];
        return {
          bossKey,
          bossName: pullsList[0]?.name || "Encounter",
          isBoss: pullsList[0]?.isBoss ?? true,
          pulls: pullsList.map((fight, idx) => ({
            fight,
            pullIndex: idx + 1,
          })),
        };
      });

      return { instanceName, kills, wipes, bosses };
    });
  }, [visibleFights, overview.zoneName]);

  // Reset instance filter if report changes and previous filter isn't present
  useEffect(() => {
    if (
      instanceFilter !== "__all__" &&
      !sections.some((s) => s.instanceName === instanceFilter)
    ) {
      setInstanceFilter("__all__");
    }
  }, [sections, instanceFilter]);

  const displayedSections = useMemo(() => {
    if (instanceFilter === "__all__") return sections;
    return sections.filter((s) => s.instanceName === instanceFilter);
  }, [sections, instanceFilter]);

  // Compute pull label for active fight (e.g. "Kill" or "Wipe #2")
  const activePullBadge = useMemo(() => {
    if (!activeFight) return null;
    if (!activeFight.isBoss) return { text: "Trash", cls: "trash" };
    if (activeFight.kill) return { text: "Kill", cls: "kill" };
    let wipeNum = 0;
    for (const f of overview.fights) {
      if (f.name === activeFight.name && !f.kill) {
        wipeNum += 1;
        if (f.fightId === activeFight.fightId) break;
      }
    }
    return { text: `Wipe #${Math.max(1, wipeNum)}`, cls: "wipe" };
  }, [activeFight, overview.fights]);

  const activeIdx = visibleFights.findIndex(
    (f) => f.fightId === activeFight?.fightId,
  );
  const prevFight = activeIdx > 0 ? visibleFights[activeIdx - 1] : null;
  const nextFight =
    activeIdx >= 0 && activeIdx < visibleFights.length - 1
      ? visibleFights[activeIdx + 1]
      : null;

  const flSlug = flavorToSlug(flavor || overview.flavor || "forever");
  const activeInstanceName =
    activeFight?.zoneName || overview.zoneName || "Raid / Dungeon";

  return (
    <div className="lf-log-selector-wrap" ref={containerRef}>
      <div className="lf-log-stepper-group">
        <button
          type="button"
          className="lf-log-step-btn"
          disabled={!prevFight}
          aria-label="Previous encounter"
          title={prevFight ? `Previous: ${prevFight.name}` : "No previous pull"}
          onClick={() => prevFight && onSelectFight(prevFight.fightId)}
        >
          <ChevronLeftIcon />
        </button>

        <button
          type="button"
          className={`lf-log-menu-trigger ${open ? "open" : ""}`}
          aria-expanded={open}
          aria-haspopup="listbox"
          onClick={() => setOpen((v) => !v)}
        >
          <span className="lf-log-trigger-instance">{activeInstanceName}</span>
          <span className="lf-log-trigger-sep">/</span>
          <strong className="lf-log-trigger-boss">
            {activeFight ? activeFight.name : "Select Encounter"}
          </strong>
          {activePullBadge && (
            <span className={`lf-log-pull-tag ${activePullBadge.cls}`}>
              {activePullBadge.cls === "kill"
                ? "✓"
                : activePullBadge.cls === "wipe"
                  ? "✕"
                  : "•"}{" "}
              {activePullBadge.text}
            </span>
          )}
          {activeFight && (
            <span className="lf-log-trigger-dur">
              {fmtDur(activeFight.durationMs)}
            </span>
          )}
          <ChevronDownIcon />
        </button>

        <button
          type="button"
          className="lf-log-step-btn"
          disabled={!nextFight}
          aria-label="Next encounter"
          title={nextFight ? `Next: ${nextFight.name}` : "No next pull"}
          onClick={() => nextFight && onSelectFight(nextFight.fightId)}
        >
          <ChevronRightIcon />
        </button>
      </div>

      {open && (
        <div
          className="lf-log-popover lf-encounter-popover"
          role="dialog"
          aria-label="Select instance and encounter"
        >
          {/* Instance Selector Pills when log spans multiple instances */}
          {sections.length > 1 && (
            <div className="lf-encounter-inst-tabs">
              <button
                type="button"
                className={instanceFilter === "__all__" ? "active" : ""}
                onClick={() => setInstanceFilter("__all__")}
              >
                All Instances ({sections.length})
              </button>
              {sections.map((sec) => (
                <button
                  type="button"
                  key={sec.instanceName}
                  className={
                    instanceFilter === sec.instanceName ? "active" : ""
                  }
                  onClick={() => setInstanceFilter(sec.instanceName)}
                >
                  <span>{sec.instanceName}</span>
                  <span className="lf-inst-tab-count">
                    {sec.kills}K{sec.wipes > 0 ? ` · ${sec.wipes}W` : ""}
                  </span>
                </button>
              ))}
            </div>
          )}

          <div className="lf-encounter-popover-scroll">
            {displayedSections.map((sec) => (
              <div key={sec.instanceName} className="lf-encounter-inst-group">
                <div className="lf-encounter-inst-head">
                  <a
                    href={`/${flSlug}/codex?q=${encodeURIComponent(sec.instanceName)}&kind=area`}
                    className="lf-encounter-inst-link"
                    title={`View ${sec.instanceName} in Codex`}
                  >
                    {sec.instanceName}
                  </a>
                  <span className="meta">
                    {sec.kills} {sec.kills === 1 ? "Kill" : "Kills"}
                    {sec.wipes > 0
                      ? ` · ${sec.wipes} ${sec.wipes === 1 ? "Wipe" : "Wipes"}`
                      : ""}
                  </span>
                </div>

                {sec.bosses.map((boss) => (
                  <div key={boss.bossKey} className="lf-encounter-boss-block">
                    {boss.pulls.length > 1 && (
                      <div className="lf-encounter-boss-subhead">
                        <span>{boss.bossName}</span>
                        <span className="meta">
                          {boss.pulls.length} pulls
                        </span>
                      </div>
                    )}
                    {boss.pulls.map(({ fight, pullIndex }) => {
                      const isActive = fight.fightId === activeFight?.fightId;
                      const pullStatus = !fight.isBoss
                        ? "trash"
                        : fight.kill
                          ? "kill"
                          : "wipe";
                      const pullTag = !fight.isBoss
                        ? "Trash"
                        : fight.kill
                          ? "Kill"
                          : `Wipe #${pullIndex}`;
                      return (
                        <button
                          type="button"
                          key={fight.fightId}
                          className={`lf-encounter-pull-row ${isActive ? "active" : ""} ${pullStatus}`}
                          onClick={() => {
                            onSelectFight(fight.fightId);
                            setOpen(false);
                          }}
                        >
                          <div className="lf-encounter-pull-left">
                            <span className={`lf-log-pull-tag ${pullStatus}`}>
                              {pullStatus === "kill"
                                ? "✓"
                                : pullStatus === "wipe"
                                  ? "✕"
                                  : "•"}{" "}
                              {pullTag}
                            </span>
                            <strong className="lf-encounter-pull-name">
                              {fight.name}
                            </strong>
                          </div>
                          <div className="lf-encounter-pull-right">
                            <span className="meta">
                              {fmtCompact(fight.raidDps)} DPS
                            </span>
                            {fight.deathsCount > 0 && (
                              <span className="lf-pull-deaths">
                                ☠ {fight.deathsCount}
                              </span>
                            )}
                            <span className="lf-pull-dur">
                              {fmtDur(fight.durationMs)}
                            </span>
                          </div>
                        </button>
                      );
                    })}
                  </div>
                ))}
              </div>
            ))}
          </div>

          {hasTrash && hasBosses && (
            <div className="lf-encounter-popover-foot">
              <label className="lf-encounter-trash-toggle">
                <input
                  type="checkbox"
                  checked={showTrash}
                  onChange={(e) => onToggleTrash(e.currentTarget.checked)}
                />
                <span>
                  Show Trash Pulls (
                  {overview.fights.filter((f) => !f.isBoss).length})
                </span>
              </label>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

export interface PlayerSelectorMenuProps {
  players: LogFightPlayerStats[];
  selectedPlayer: string | null;
  onSelectPlayer: (playerName: string | null) => void;
}

export function PlayerSelectorMenu({
  players,
  selectedPlayer,
  onSelectPlayer,
}: PlayerSelectorMenuProps) {
  const [open, setOpen] = useState(false);
  const [filterText, setFilterText] = useState("");
  const containerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    function onDocClick(e: MouseEvent) {
      if (
        containerRef.current &&
        !containerRef.current.contains(e.target as Node)
      ) {
        setOpen(false);
      }
    }
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") setOpen(false);
    }
    document.addEventListener("mousedown", onDocClick);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDocClick);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const activeObj = useMemo(() => {
    if (!selectedPlayer) return null;
    const needle = selectedPlayer.trim().toLowerCase();
    return (
      players.find((p) => p.name.trim().toLowerCase() === needle) ?? null
    );
  }, [players, selectedPlayer]);

  const grouped = useMemo(() => {
    const q = filterText.trim().toLowerCase();
    const list = q
      ? players.filter(
          (p) =>
            p.name.toLowerCase().includes(q) ||
            p.className.toLowerCase().includes(q) ||
            p.specName.toLowerCase().includes(q),
        )
      : players;
    const tanks = list
      .filter((p) => p.role === "tank")
      .sort((a, b) => b.damageTaken - a.damageTaken);
    const healers = list
      .filter((p) => p.role === "healer")
      .sort((a, b) => b.hps - a.hps);
    const dps = list
      .filter((p) => p.role !== "tank" && p.role !== "healer")
      .sort((a, b) => b.dps - a.dps);
    return [
      { label: "Tanks", items: tanks },
      { label: "Healers", items: healers },
      { label: "DPS", items: dps },
    ].filter((g) => g.items.length > 0);
  }, [players, filterText]);

  return (
    <div className="lf-log-selector-wrap" ref={containerRef}>
      <div className="lf-log-player-trigger-group">
        <button
          type="button"
          className={`lf-log-menu-trigger lf-player-menu-trigger ${open ? "open" : ""} ${activeObj ? "has-player" : ""}`}
          aria-expanded={open}
          aria-haspopup="listbox"
          onClick={() => setOpen((v) => !v)}
        >
          <UserIcon />
          {activeObj ? (
            <>
              <strong style={{ color: wowClassColor(activeObj.className) }}>
                {activeObj.name}
              </strong>
              {activeObj.avgItemLevel && activeObj.avgItemLevel > 0 ? (
                <span className="lf-log-ilvl-mini">
                  {activeObj.avgItemLevel}
                </span>
              ) : null}
            </>
          ) : (
            <span>All Players ({players.length})</span>
          )}
          <ChevronDownIcon />
        </button>

        {activeObj && (
          <button
            type="button"
            className="lf-log-step-btn lf-player-clear-btn"
            aria-label="Clear player filter and return to All Players"
            title="Return to All Players"
            onClick={() => {
              onSelectPlayer(null);
              setOpen(false);
            }}
          >
            ×
          </button>
        )}
      </div>

      {open && (
        <div
          className="lf-log-popover lf-player-popover"
          role="dialog"
          aria-label="Filter by player"
        >
          <div className="lf-player-popover-search">
            <input
              type="text"
              className="lf-input"
              placeholder="Filter raiders..."
              value={filterText}
              onChange={(e) => setFilterText(e.currentTarget.value)}
              autoFocus
            />
          </div>

          <div className="lf-encounter-popover-scroll">
            <button
              type="button"
              className={`lf-player-pick-row ${!activeObj ? "active" : ""}`}
              onClick={() => {
                onSelectPlayer(null);
                setOpen(false);
              }}
            >
              <strong>All Players (Raid View)</strong>
              <span className="meta">{players.length} raiders</span>
            </button>

            {grouped.map((g) => (
              <div key={g.label} className="lf-player-role-group">
                <div className="lf-player-role-head">{g.label}</div>
                {g.items.map((p) => {
                  const isSel =
                    activeObj &&
                    activeObj.name.toLowerCase() === p.name.toLowerCase();
                  return (
                    <button
                      type="button"
                      key={p.guid}
                      className={`lf-player-pick-row ${isSel ? "active" : ""}`}
                      onClick={() => {
                        onSelectPlayer(p.name);
                        setOpen(false);
                      }}
                    >
                      <div className="lf-player-pick-left">
                        <strong style={{ color: wowClassColor(p.className) }}>
                          {p.name}
                        </strong>
                        <span className="meta">{p.specName}</span>
                      </div>
                      <div className="lf-player-pick-right">
                        {p.avgItemLevel && p.avgItemLevel > 0 ? (
                          <span className="lf-log-ilvl-mini">
                            {p.avgItemLevel}
                          </span>
                        ) : null}
                        <span className="meta">
                          {p.role === "healer"
                            ? `${p.hps.toFixed(0)} HPS`
                            : `${p.dps.toFixed(0)} DPS`}
                        </span>
                      </div>
                    </button>
                  );
                })}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
