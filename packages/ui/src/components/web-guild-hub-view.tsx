import { useEffect, useMemo, useState } from "react";
import { useAccount } from "../contexts/account-context";
import { CharacterAvatar, CharacterPicker, classColor } from "./character-picker";
import { resolveApiBase, webAuthHeaders } from "../lib/client";
import { CreatorGroupsPanel } from "./creator-groups-panel";
import { flavorToSlug, getFlavorInfo } from "../lib/flavors";
import { useGuildRaidEvents, useGuildTeams } from "../hooks/use-guild-queries";
import { GuildOpsPanel } from "./guild-ops-panel";
import { GuildRaidEventsPanel } from "./guild-raid-events-panel";
import { parseRoleTags } from "./recruitment-pickers";

function slugifyRealm(realm: string): string {
  return realm
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
}

export interface GuildKillRankingRow {
  rank: number;
  guildId: number;
  name: string;
  slug: string;
  realm: string;
  flavor: string;
  faction: string;
  memberCount: number;
  uniqueBossesKilled: number;
  totalBossKills: number;
  totalReports: number;
  bestKillMs: number | null;
  latestKillAt: number | null;
  source?: string;
  raidName?: string;
  achievementKills?: number;
  region?: string;
  completedAt?: number | null;
}

export interface GuildAchievementItem {
  achievementId: number;
  achievementName: string;
  difficulty: string;
  isRaidKill: boolean;
  isMilestone: boolean;
  completedAt: number;
}

export interface GuildHallOfFameSummary {
  raidSlug: string;
  raidName: string;
  faction: string;
  region: string;
  factionRank: number;
  worldRank: number;
  completedAt: number;
}

export interface GuildHubPayload {
  guild: {
    id: number;
    name: string;
    slug: string;
    realm: string;
    flavor: string;
    faction: string;
    memberCount: number;
    createdAt: number;
    isMember: boolean;
    uniqueBossesKilled: number;
    totalBossKills: number;
  };
  hallOfFame?: GuildHallOfFameSummary | null;
  achievements?: GuildAchievementItem[];
  recruitment?: {
    title: string;
    roleTags: string;
    raidTimes: string;
    lootSystem: string;
    description: string;
    isOpen: boolean;
    updatedAt: number;
  } | null;
  roster?: Array<{
    name: string;
    realm: string;
    realmSlug: string;
    level: number;
    className: string;
    specName: string;
    avgItemLevel: number;
    avatarUrl?: string;
    kills: number;
    hasArmory: boolean;
  }>;
  bosses: Array<{
    bossName: string;
    zoneName: string;
    kills: number;
    wipes: number;
    bestDurationMs: number | null;
    latestReportCode: string;
    latestFightId: number;
    latestAt: number;
  }>;
  recentReports: Array<{
    code: string;
    title: string;
    zoneName: string;
    bossKills: number;
    wipes: number;
    durationMs: number;
    startedAt: number;
  }>;
  sharedPacks: Array<{
    id: string;
    kind: string;
    name: string;
    tagline: string;
    itemCount: number;
    downloads: number;
  }>;
}

function fmtDur(ms: number | null | undefined): string {
  if (!ms || ms <= 0) return "—";
  const s = Math.round(ms / 1000);
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${String(rem).padStart(2, "0")}`;
}

export function WebGuildRankingsView(props: {
  flavor: string;
  rankings: GuildKillRankingRow[];
  initialTab?: "rankings" | "lfg";
  initialQuery?: string;
  initialFaction?: "all" | "alliance" | "horde";
  initialRealm?: string;
  initialLfgRole?: "all" | "tank" | "healer" | "dps";
  onFiltersChange?: (next: {
    tab?: "lfg";
    q?: string;
    faction?: "alliance" | "horde";
    realm?: string;
    role?: "tank" | "healer" | "dps";
  }) => void;
  onSelectGuild: (slug: string) => void;
}) {
  const flInfo = getFlavorInfo(props.flavor);
  const flSlug = flavorToSlug(props.flavor);
  const { isAuthed, isLoaded, characters } = useAccount();
  const flavorChars = useMemo(
    () =>
      characters.filter(
        (c) => (c.flavor || "").toLowerCase() === props.flavor.toLowerCase(),
      ),
    [characters, props.flavor],
  );
  const [query, setQuery] = useState(props.initialQuery || "");
  const [factionFilter, setFactionFilter] = useState<"all" | "alliance" | "horde">(
    props.initialFaction || "all",
  );
  const [realmFilter, setRealmFilter] = useState(props.initialRealm || "all");
  const [viewMode, setViewMode] = useState<"rankings" | "lfg">(
    props.initialTab || "rankings",
  );
  const [liveRaids, setLiveRaids] = useState<
    Array<{
      guildName: string;
      guildSlug: string;
      realm: string;
      zoneName: string;
      reportCode: string;
      bossKills: number;
      wipes: number;
    }>
  >([]);
  const [lfgPosts, setLfgPosts] = useState<
    Array<{
      id: number;
      characterName: string;
      realm: string;
      realmSlug: string;
      className: string;
      specName: string;
      level: number;
      avgItemLevel: number;
      avatarUrl?: string;
      hasArmory: boolean;
      isMine: boolean;
      role: string;
      availability: string;
      note: string;
    }>
  >([]);
  const [lfgRoleFilter, setLfgRoleFilter] = useState<"all" | "tank" | "healer" | "dps">(
    props.initialLfgRole || "all",
  );

  const pushFilters = (patch: Partial<{
    tab: "rankings" | "lfg";
    q: string;
    faction: "all" | "alliance" | "horde";
    realm: string;
    role: "all" | "tank" | "healer" | "dps";
  }>) => {
    const nextTab = patch.tab ?? viewMode;
    const nextQ = patch.q ?? query;
    const nextFaction = patch.faction ?? factionFilter;
    const nextRealm = patch.realm ?? realmFilter;
    const nextRole = patch.role ?? lfgRoleFilter;
    props.onFiltersChange?.({
      tab: nextTab === "lfg" ? "lfg" : undefined,
      q: nextQ.trim() || undefined,
      faction: nextFaction !== "all" ? nextFaction : undefined,
      realm: nextRealm !== "all" ? nextRealm : undefined,
      role: nextRole !== "all" ? nextRole : undefined,
    });
  };
  const [selectedCharId, setSelectedCharId] = useState<string>("");
  const [lfgRole, setLfgRole] = useState<"tank" | "healer" | "dps">("dps");
  const [lfgAvail, setLfgAvail] = useState("");
  const [lfgNote, setLfgNote] = useState("");
  const [lfgMsg, setLfgMsg] = useState<string | null>(null);

  useEffect(() => {
    if (!selectedCharId && flavorChars.length > 0) {
      setSelectedCharId(String(flavorChars[0].id));
    }
  }, [flavorChars, selectedCharId]);

  useEffect(() => {
    let cancelled = false;
    void fetch(`${resolveApiBase()}/api/v1/guilds/live-progress?flavor=${encodeURIComponent(props.flavor)}`)
      .then((r) => (r.ok ? r.json() : null))
      .then((d: { activeRaids?: typeof liveRaids } | null) => {
        if (!cancelled && d?.activeRaids) setLiveRaids(d.activeRaids);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [props.flavor]);

  const loadLfg = () => {
    void fetch(
      `${resolveApiBase()}/api/v1/lfg?flavor=${encodeURIComponent(props.flavor)}&role=${encodeURIComponent(lfgRoleFilter)}`,
      { headers: webAuthHeaders(), credentials: "include" },
    )
      .then((r) => (r.ok ? r.json() : null))
      .then((d: { posts?: typeof lfgPosts } | null) => {
        if (d?.posts) setLfgPosts(d.posts);
      })
      .catch(() => {});
  };

  useEffect(() => {
    if (viewMode === "lfg") loadLfg();
  }, [viewMode, props.flavor, lfgRoleFilter]);

  const postLfg = async () => {
    setLfgMsg(null);
    const chosen = flavorChars.find((c) => String(c.id) === selectedCharId);
    if (!chosen) {
      setLfgMsg(`Select one of your synced ${flInfo.label} Armory characters first.`);
      return;
    }
    const res = await fetch(`${resolveApiBase()}/api/v1/lfg`, {
      method: "POST",
      headers: { ...webAuthHeaders(), "Content-Type": "application/json" },
      credentials: "include",
      body: JSON.stringify({
        flavor: props.flavor,
        characterName: chosen.name,
        realm: chosen.realm,
        className: chosen.className,
        specName: chosen.specName ?? "",
        role: lfgRole,
        availability: lfgAvail.trim(),
        note: lfgNote.trim(),
      }),
    });
    const d = (await res.json().catch(() => ({}))) as { error?: string };
    if (!res.ok) {
      setLfgMsg(d.error || "Sign in with Battle.net to list your character.");
      return;
    }
    setLfgNote("");
    setLfgMsg(`Listed ${chosen.name} (${chosen.realm}) as Looking for Guild!`);
    loadLfg();
  };

  const removeLfg = async (realm: string, characterName: string) => {
    setLfgMsg(null);
    const res = await fetch(`${resolveApiBase()}/api/v1/lfg`, {
      method: "DELETE",
      headers: { ...webAuthHeaders(), "Content-Type": "application/json" },
      credentials: "include",
      body: JSON.stringify({
        flavor: props.flavor,
        realm,
        characterName,
      }),
    });
    if (res.ok) {
      setLfgMsg(`Removed ${characterName} from LFG.`);
      loadLfg();
    }
  };

  const uniqueRealms = useMemo(
    () => Array.from(new Set(props.rankings.map((r) => r.realm).filter(Boolean))).sort(),
    [props.rankings],
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return props.rankings.filter((r) => {
      if (realmFilter !== "all" && r.realm !== realmFilter) return false;
      if (
        factionFilter !== "all" &&
        r.faction.toLowerCase() !== factionFilter
      ) {
        return false;
      }
      if (
        q &&
        !r.name.toLowerCase().includes(q) &&
        !r.realm.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  }, [props.rankings, query, factionFilter, realmFilter]);

  return (
    <div className="lf-atlas-shell">
      <div className="lf-atlas-head">
        <div>
          <span className="lf-guides-kicker">
            {flInfo.label} · Guild Progression Leaderboard
          </span>
          <h1>Guild Kill Rankings</h1>
          <p className="meta">
            Ranked by unique bosses killed, total boss kills, and fastest clear
            time from uploaded Combat Logs.
          </p>
        </div>
        <div className="lf-guides-spec-tabs" style={{ flexWrap: "wrap" }}>
          <button
            type="button"
            className={`lf-mini-btn ${viewMode === "rankings" ? "active" : ""}`}
            onClick={() => {
              setViewMode("rankings");
              pushFilters({ tab: "rankings" });
            }}
          >
            Kill Rankings
          </button>
          <button
            type="button"
            className={`lf-mini-btn ${viewMode === "lfg" ? "active" : ""}`}
            onClick={() => {
              setViewMode("lfg");
              pushFilters({ tab: "lfg" });
            }}
          >
            Players LFG
          </button>
          <a
            href={`/${props.flavor}/raids`}
            className="lf-mini-btn"
            style={{ textDecoration: "none", display: "inline-flex", alignItems: "center" }}
          >
            Public Raid Finder →
          </a>
          {viewMode === "rankings" &&
            (["all", "alliance", "horde"] as const).map((f) => (
              <button
                key={f}
                type="button"
                className={`lf-guides-class-pill ${factionFilter === f ? "active" : ""}`}
                onClick={() => {
                  setFactionFilter(f);
                  pushFilters({ faction: f });
                }}
              >
                {f === "all" ? "All Factions" : f === "alliance" ? "Alliance" : "Horde"}
              </button>
            ))}
          {viewMode === "rankings" && uniqueRealms.length > 1 && (
            <select
              className="lf-input"
              style={{ maxWidth: 160 }}
              value={realmFilter}
              onChange={(e) => {
                const next = e.target.value;
                setRealmFilter(next);
                pushFilters({ realm: next });
              }}
            >
              <option value="all">All Realms</option>
              {uniqueRealms.map((rm) => (
                <option key={rm} value={rm}>{rm}</option>
              ))}
            </select>
          )}
          {viewMode === "rankings" && (
            <input
              type="search"
              className="lf-input"
              style={{ maxWidth: 220 }}
              placeholder="Filter guilds…"
              value={query}
              onChange={(e) => {
                const next = e.target.value;
                setQuery(next);
                pushFilters({ q: next });
              }}
            />
          )}
        </div>
      </div>

      {liveRaids.length > 0 && viewMode === "rankings" && (
        <div className="lf-section-card" style={{ marginBottom: 12 }}>
          <div className="lf-guides-row-head" style={{ marginBottom: 8 }}>
            <strong style={{ fontSize: "0.9rem" }}>Recent Raid Activity (48h)</strong>
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            {liveRaids.map((lr) => (
              <a
                key={lr.reportCode}
                href={`/${flSlug}/guild/${encodeURIComponent(lr.guildSlug)}`}
                className="lf-mini-btn"
                style={{ textDecoration: "none" }}
                onClick={(e) => {
                  e.preventDefault();
                  props.onSelectGuild(lr.guildSlug);
                }}
              >
                <strong>{lr.guildName}</strong> · {lr.zoneName} ({lr.bossKills} kills / {lr.wipes} wipes)
              </a>
            ))}
          </div>
        </div>
      )}

      {viewMode === "lfg" ? (
        <div className="lf-section-card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div className="lf-guides-row-head" style={{ flexWrap: "wrap", gap: 8 }}>
            <h4 style={{ margin: 0 }}>Players Looking for Guild ({lfgPosts.length})</h4>
            <div className="lf-guides-spec-tabs">
              {(["all", "tank", "healer", "dps"] as const).map((r) => (
                <button
                  key={r}
                  type="button"
                  className={`lf-guides-class-pill ${lfgRoleFilter === r ? "active" : ""}`}
                  onClick={() => {
                    setLfgRoleFilter(r);
                    pushFilters({ role: r });
                  }}
                >
                  {r === "all" ? "All Roles" : r.toUpperCase()}
                </button>
              ))}
            </div>
          </div>

          {isLoaded && !isAuthed ? (
            <div className="meta">
              Sign in with Battle.net and sync your characters on the{" "}
              <a href={`/${flSlug}/armory`} className="lf-text-link">Armory</a> to list a character as LFG.
            </div>
          ) : flavorChars.length === 0 ? (
            <div className="meta">
              No synced {flInfo.label} characters found on your account yet.{" "}
              <a href={`/${flSlug}/armory`} className="lf-text-link">
                Sync your Armory characters →
              </a>
            </div>
          ) : (
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
              <CharacterPicker
                ariaLabel="Select synced Armory character"
                minWidth={280}
                value={selectedCharId}
                onChange={(val) => setSelectedCharId(val)}
                placeholder="Choose character…"
                options={flavorChars.map((c) => ({
                  value: String(c.id),
                  name: c.name,
                  realm: c.realm,
                  level: c.level,
                  className: c.className,
                  specName: c.specName,
                  avgItemLevel: c.avgItemLevel,
                  avatarUrl: c.avatarUrl,
                }))}
              />
              <select className="lf-input" style={{ width: 110 }} value={lfgRole} onChange={(e) => setLfgRole(e.target.value as "tank" | "healer" | "dps")}>
                <option value="tank">Tank</option>
                <option value="healer">Healer</option>
                <option value="dps">DPS</option>
              </select>
              <input className="lf-input" style={{ flex: "1 1 150px" }} placeholder="Raid days / times" value={lfgAvail} onChange={(e) => setLfgAvail(e.target.value)} />
              <input className="lf-input" style={{ flex: "1 1 180px" }} placeholder="Short note" value={lfgNote} onChange={(e) => setLfgNote(e.target.value)} />
              <button type="button" className="lf-btn-primary" onClick={() => void postLfg()}>
                List Character
              </button>
            </div>
          )}
          {lfgMsg ? <div className="meta">{lfgMsg}</div> : null}

          {lfgPosts.length === 0 ? (
            <p className="meta" style={{ margin: 0 }}>
              No players listed as Looking for Guild yet for {flInfo.label}.
            </p>
          ) : (
            <table className="lf-data-table">
              <thead>
                <tr>
                  <th>Character</th>
                  <th>Realm</th>
                  <th>Role</th>
                  <th>Availability</th>
                  <th>Note</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {lfgPosts.map((p) => {
                  const armoryHref = `/${flSlug}/armory/character/${encodeURIComponent(p.realmSlug || slugifyRealm(p.realm))}/${encodeURIComponent(p.characterName)}`;
                  return (
                    <tr key={p.id}>
                      <td>
                        <a
                          href={armoryHref}
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 10,
                            textDecoration: "none",
                          }}
                        >
                          <CharacterAvatar
                            name={p.characterName}
                            className={p.className}
                            avatarUrl={p.avatarUrl}
                            size={30}
                          />
                          <span>
                            <strong style={{ color: classColor(p.className), display: "block" }}>
                              {p.characterName}
                            </strong>
                            <span className="meta" style={{ fontSize: "0.75rem" }}>
                              {p.level > 0 ? `Lv ${p.level} ` : ""}
                              {p.specName ? `${p.specName} ` : ""}
                              {p.className}
                              {p.avgItemLevel > 0 ? ` · ${p.avgItemLevel} ilvl` : ""}
                            </span>
                          </span>
                        </a>
                      </td>
                      <td className="meta">{p.realm}</td>
                      <td style={{ textTransform: "uppercase" }}>{p.role}</td>
                      <td className="meta">{p.availability || "—"}</td>
                      <td className="meta">{p.note || "—"}</td>
                      <td style={{ textAlign: "right" }}>
                        {p.isMine ? (
                          <button
                            type="button"
                            className="lf-mini-btn"
                            onClick={() => void removeLfg(p.realm, p.characterName)}
                          >
                            Remove
                          </button>
                        ) : (
                          <a href={armoryHref} className="lf-text-link" style={{ fontSize: "0.8rem" }}>
                            Armory →
                          </a>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      ) : (
      <div className="lf-section-card">
        {filtered.some((g) => g.source === "hall_of_fame" && g.raidName) && (
          <div
            className="meta"
            style={{
              marginBottom: 12,
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 8,
              flexWrap: "wrap",
            }}
          >
            <span>
              Official Blizzard Hall of Fame ·{" "}
              <strong style={{ color: "var(--web-ink)" }}>
                {filtered.find((g) => g.raidName)?.raidName}
              </strong>
            </span>
            <span>Synced automatically from Battle.net</span>
          </div>
        )}
        {filtered.length === 0 ? (
          <p className="meta">
            No guilds ranked yet for {flInfo.label}. Create a guild and upload
            guild-scoped Combat Logs to appear on the progression board.
          </p>
        ) : (
          <table className="lf-data-table">
            <thead>
              <tr>
                <th>#</th>
                <th>Guild</th>
                <th>Realm</th>
                <th>Faction</th>
                <th>Progress</th>
                <th>Total Kills</th>
                <th>Best Kill</th>
                <th>Members</th>
              </tr>
            </thead>
            <tbody>
              {filtered.map((g) => (
                <tr key={`${g.guildId}-${g.slug}`}>
                  <td>
                    <strong>#{g.rank}</strong>
                  </td>
                  <td>
                    <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                      <a
                        href={`/${flSlug}/guild/${encodeURIComponent(g.slug)}`}
                        className="lf-text-link"
                        style={{ fontWeight: 700, textDecoration: "none" }}
                        onClick={(e) => {
                          if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
                          e.preventDefault();
                          props.onSelectGuild(g.slug);
                        }}
                      >
                        {g.name}
                      </a>
                      {g.source === "hall_of_fame" && (
                        <span className="lf-blue-badge hotfix">Hall of Fame</span>
                      )}
                    </div>
                  </td>
                  <td className="meta">
                    {g.region ? `${g.region.toUpperCase()} · ` : ""}
                    {g.realm}
                  </td>
                  <td className="meta" style={{ textTransform: "capitalize" }}>
                    {g.faction}
                  </td>
                  <td>
                    {g.source === "hall_of_fame" && g.completedAt ? (
                      <strong>
                        Cleared{" "}
                        {new Date(g.completedAt * 1000).toLocaleDateString("en-US", {
                          month: "short",
                          day: "numeric",
                          year: "numeric",
                        })}
                      </strong>
                    ) : g.uniqueBossesKilled > 0 ? (
                      <strong>{g.uniqueBossesKilled} bosses</strong>
                    ) : (g.achievementKills ?? 0) > 0 ? (
                      <strong>{g.achievementKills} raid achv</strong>
                    ) : (
                      <span className="meta">—</span>
                    )}
                  </td>
                  <td>{g.totalBossKills || g.achievementKills || "—"}</td>
                  <td className="meta">{fmtDur(g.bestKillMs)}</td>
                  <td className="meta">{g.memberCount || "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
      )}

      <CreatorGroupsPanel flavor={props.flavor} />
    </div>
  );
}

export function WebGuildHubView(props: {
  data: GuildHubPayload;
  onBackToRankings: () => void;
  onOpenReport: (code: string, fightId?: number) => void;
  onOpenPacks: () => void;
}) {
  const {
    guild,
    hallOfFame,
    achievements = [],
    recruitment,
    roster = [],
    bosses,
    recentReports,
    sharedPacks,
  } = props.data;
  const flSlug = flavorToSlug(guild.flavor);
  const [copiedUrl, setCopiedUrl] = useState(false);
  const { data: teams = [] } = useGuildTeams(guild.id);
  const { data: raidEventsData } = useGuildRaidEvents(guild.id, null);
  const pastRaids = useMemo(() => {
    const nowSec = Math.floor(Date.now() / 1000);
    return (raidEventsData?.events ?? [])
      .filter((e) => e.startsAt < nowSec)
      .sort((a, b) => b.startsAt - a.startsAt)
      .slice(0, 12)
      .map((e) => ({
        id: e.id,
        teamName: e.teamName || "",
        title: e.title,
        instanceName: e.instanceName,
        startsAt: e.startsAt,
        lootRuleLabel: e.lootRuleLabel,
        reportCode: e.reportCode || "",
        signupCount: Array.isArray(e.signups) ? e.signups.length : 0,
      }));
  }, [raidEventsData]);

  function findMatchingLog(raid: { instanceName: string; startsAt: number; reportCode?: string }) {
    if (raid.reportCode) {
      const explicit = recentReports.find((rep) => rep.code === raid.reportCode);
      if (explicit) return explicit;
      return { code: raid.reportCode, title: raid.instanceName, zoneName: raid.instanceName, bossKills: 0, wipes: 0, durationMs: 0, startedAt: raid.startsAt };
    }
    const instLow = raid.instanceName.trim().toLowerCase();
    return recentReports.find((rep) => {
      const zoneLow = rep.zoneName.trim().toLowerCase();
      const closeInTime =
        rep.startedAt > 0 && Math.abs(rep.startedAt - raid.startsAt) < 3 * 86400;
      const zoneMatch =
        instLow.length > 0 && (zoneLow.includes(instLow) || instLow.includes(zoneLow));
      return zoneMatch && closeInTime;
    }) ?? recentReports.find((rep) => {
      const zoneLow = rep.zoneName.trim().toLowerCase();
      return instLow.length > 0 && (zoneLow.includes(instLow) || instLow.includes(zoneLow));
    });
  }
  const flInfo = getFlavorInfo(guild.flavor);

  return (
    <div className="lf-atlas-shell">
      <div className="lf-atlas-head">
        <div>
          <button
            type="button"
            className="lf-text-link"
            style={{ marginBottom: 6 }}
            onClick={props.onBackToRankings}
          >
            ← Back to Guild Rankings
          </button>
          <span className="lf-guides-kicker">
            {flInfo.label} · {guild.realm} · {guild.faction}
          </span>
          <h1>{guild.name}</h1>
          {hallOfFame && (
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap", marginBottom: 6 }}>
              <span className="lf-blue-badge hotfix">
                Hall of Fame · World #{hallOfFame.worldRank}
              </span>
              <span className="meta">
                {hallOfFame.raidName} · Cleared{" "}
                {new Date(hallOfFame.completedAt * 1000).toLocaleDateString("en-US", {
                  month: "short",
                  day: "numeric",
                  year: "numeric",
                })}
              </span>
            </div>
          )}
          <p className="meta">
            <strong>{guild.uniqueBossesKilled}</strong> unique bosses killed ·{" "}
            <strong>{guild.totalBossKills}</strong> total kills ·{" "}
            <strong>{roster.length || guild.memberCount}</strong> roster members
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "flex-start" }}>
          <button
            type="button"
            className="lf-mini-btn"
            onClick={() => {
              const url =
                typeof window !== "undefined"
                  ? `${window.location.origin}/${flSlug}/guild/${encodeURIComponent(guild.slug)}`
                  : `/${flSlug}/guild/${encodeURIComponent(guild.slug)}`;
              void navigator.clipboard?.writeText(url);
              setCopiedUrl(true);
              setTimeout(() => setCopiedUrl(false), 2000);
            }}
          >
            {copiedUrl ? "Copied Link!" : "Share Profile"}
          </button>
        </div>
      </div>

      {recruitment && recruitment.isOpen ? (
        <div className="lf-section-card" style={{ marginBottom: 12 }}>
          <div className="lf-guides-row-head" style={{ flexWrap: "wrap", gap: 8, marginBottom: 6 }}>
            <h3 style={{ margin: 0 }}>
              {recruitment.title || `${guild.name} is Recruiting`}
            </h3>
            <span className="lf-atlas-custom-pill">Recruiting</span>
          </div>
          <div className="meta" style={{ display: "flex", gap: 12, flexWrap: "wrap", marginBottom: 6 }}>
            {recruitment.raidTimes ? <span>Schedule: <strong>{recruitment.raidTimes}</strong></span> : null}
            {recruitment.lootSystem ? <span>Loot: <strong>{recruitment.lootSystem}</strong></span> : null}
          </div>
          {recruitment.roleTags ? (
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginBottom: recruitment.description ? 8 : 0 }}>
              {parseRoleTags(recruitment.roleTags).map((tag) => (
                <span key={tag} className="lf-codex-chip">{tag}</span>
              ))}
            </div>
          ) : null}
          {recruitment.description ? (
            <p className="meta" style={{ margin: 0, lineHeight: 1.5 }}>{recruitment.description}</p>
          ) : null}
        </div>
      ) : null}

      {achievements.length > 0 && (
        <div className="lf-section-card" style={{ marginBottom: 12 }}>
          <div
            className="lf-guides-row-head"
            style={{ flexWrap: "wrap", gap: 8, marginBottom: 10 }}
          >
            <h3 style={{ margin: 0 }}>
              Blizzard Guild Raid Achievements ({achievements.length})
            </h3>
            <span className="meta">Synced from Battle.net</span>
          </div>
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fill, minmax(260px, 1fr))",
              gap: 8,
            }}
          >
            {achievements.slice(0, 24).map((ach) => (
              <div
                key={ach.achievementId}
                className="lf-atlas-item-card"
                style={{ display: "flex", flexDirection: "column", gap: 4 }}
              >
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 8,
                  }}
                >
                  <strong style={{ fontSize: "0.86rem" }}>
                    {ach.achievementName}
                  </strong>
                  {ach.difficulty && (
                    <span
                      className={`lf-blue-badge ${ach.isMilestone ? "hotfix" : ach.difficulty === "mythic" ? "ptr" : "patch"}`}
                    >
                      {ach.difficulty}
                    </span>
                  )}
                </div>
                <span className="meta" style={{ fontSize: "0.76rem" }}>
                  {new Date(ach.completedAt * 1000).toLocaleDateString("en-US", {
                    month: "short",
                    day: "numeric",
                    year: "numeric",
                  })}
                </span>
              </div>
            ))}
          </div>
        </div>
      )}

      <div className="lf-section-card" style={{ marginBottom: 12 }}>
        <h3 style={{ marginTop: 0 }}>Public Roster ({roster.length})</h3>
        {roster.length === 0 ? (
          <p className="meta" style={{ margin: 0 }}>
            No public guild characters synced or logged yet. Members can sync their Battle.net Armory or upload a guild combat log to appear here.
          </p>
        ) : (
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(210px, 1fr))", gap: 8 }}>
            {roster.map((m) => {
              const href = `/${flSlug}/armory/character/${encodeURIComponent(m.realmSlug || slugifyRealm(m.realm))}/${encodeURIComponent(m.name)}`;
              return (
                <a
                  key={`${m.realm}-${m.name}`}
                  href={href}
                  className="lf-atlas-item-card"
                  style={{ textDecoration: "none", display: "flex", alignItems: "center", gap: 10 }}
                >
                  <CharacterAvatar
                    name={m.name}
                    className={m.className}
                    avatarUrl={m.avatarUrl}
                    size={34}
                  />
                  <div style={{ display: "flex", flexDirection: "column", gap: 2, minWidth: 0, flex: 1 }}>
                    <div className="lf-guides-row-head">
                      <strong style={{ color: classColor(m.className) }}>{m.name}</strong>
                      {m.hasArmory && m.avgItemLevel > 0 ? (
                        <span className="meta">{m.avgItemLevel} ilvl</span>
                      ) : m.kills > 0 ? (
                        <span className="meta">{m.kills} kills</span>
                      ) : null}
                    </div>
                    <span className="meta" style={{ fontSize: "0.76rem", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                      {m.level > 0 ? `Lv ${m.level} ` : ""}
                      {m.specName ? `${m.specName} ` : ""}
                      {m.className || "Adventurer"} · {m.realm}
                    </span>
                  </div>
                </a>
              );
            })}
          </div>
        )}
      </div>

      <div className="lf-section-card">
        <h3 style={{ marginTop: 0 }}>Boss Kill Progression ({bosses.length})</h3>
        {bosses.length === 0 ? (
          <p className="meta">No boss kills logged for this guild yet.</p>
        ) : (
          <table className="lf-data-table">
            <thead>
              <tr>
                <th>Boss</th>
                <th>Zone</th>
                <th>Kills</th>
                <th>Wipes</th>
                <th>Best Time</th>
                <th>Latest Log</th>
              </tr>
            </thead>
            <tbody>
              {bosses.map((b) => (
                <tr
                  key={`${b.zoneName}-${b.bossName}`}
                  className="lf-clickable-row"
                  onClick={() =>
                    props.onOpenReport(b.latestReportCode, b.latestFightId)
                  }
                >
                  <td>
                    <strong>{b.bossName}</strong>
                  </td>
                  <td className="meta">{b.zoneName}</td>
                  <td>{b.kills}</td>
                  <td className="meta">{b.wipes}</td>
                  <td className="meta">{fmtDur(b.bestDurationMs)}</td>
                  <td className="meta" style={{ color: "#e5c171", fontWeight: 600 }}>
                    View Pull →
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      <div className="lf-guides-detail-grid" style={{ gridTemplateColumns: "1.4fr 1fr" }}>
        <div className="lf-section-card">
          <h3 style={{ marginTop: 0 }}>Recent Raid Logs ({recentReports.length})</h3>
          {recentReports.length === 0 ? (
            <p className="meta">No guild-scoped combat logs uploaded yet.</p>
          ) : (
            <div className="lf-guides-boss-list">
              {recentReports.map((r) => (
                <a
                  key={r.code}
                  href={`/${flSlug}/logs/report/${encodeURIComponent(r.code)}`}
                  className="lf-atlas-item-card"
                  style={{ textDecoration: "none", display: "block" }}
                  onClick={(e) => {
                    if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
                    e.preventDefault();
                    props.onOpenReport(r.code);
                  }}
                >
                  <div className="lf-guides-row-head">
                    <strong>{r.title}</strong>
                    <span className="meta">{fmtDur(r.durationMs)}</span>
                  </div>
                  <span className="meta">
                    {r.zoneName} · {r.bossKills} kills · {r.wipes} wipes
                  </span>
                </a>
              ))}
            </div>
          )}
        </div>

        <div className="lf-section-card">
          <div className="lf-guides-row-head">
            <h3 style={{ margin: 0 }}>Shared Packs ({sharedPacks.length})</h3>
            <button type="button" className="lf-text-link" onClick={props.onOpenPacks}>
              All Packs →
            </button>
          </div>
          {sharedPacks.length === 0 ? (
            <p className="meta" style={{ marginTop: 10 }}>
              No public or guild packs shared yet.
            </p>
          ) : (
            <div className="lf-guides-boss-list">
              {sharedPacks.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  className="lf-atlas-item-card"
                  onClick={props.onOpenPacks}
                >
                  <div className="lf-guides-row-head">
                    <strong>{p.name}</strong>
                    <span className="lf-atlas-custom-pill">{p.kind}</span>
                  </div>
                  <span className="meta">
                    {p.tagline || `${p.itemCount} items`} · {p.downloads} pulls
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>
      {/* Teams & Previous Raids with navigable Log links */}
      <div className="lf-guides-detail-grid" style={{ gridTemplateColumns: "1fr 1.5fr", marginTop: 14 }}>
        <div className="lf-section-card">
          <h3 style={{ marginTop: 0 }}>Raid Teams ({teams.length})</h3>
          {teams.length === 0 ? (
            <p className="meta">No raid teams configured yet.</p>
          ) : (
            <div className="lf-guides-boss-list">
              {teams.map((t) => (
                <div key={t.id} className="lf-atlas-item-card" style={{ cursor: "default" }}>
                  <div className="lf-guides-row-head">
                    <strong>{t.name}</strong>
                    <span className="lf-atlas-custom-pill">{t.defaultLootRuleLabel}</span>
                  </div>
                  {t.raidDays ? <span className="meta">{t.raidDays}</span> : null}
                  {t.description ? <span className="meta">{t.description}</span> : null}
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="lf-section-card">
          <h3 style={{ marginTop: 0 }}>Previous Raids &amp; Logs ({pastRaids.length})</h3>
          {pastRaids.length === 0 ? (
            <p className="meta">No past scheduled raids recorded yet.</p>
          ) : (
            <div className="lf-guides-boss-list">
              {pastRaids.map((raid) => {
                const matchedLog = findMatchingLog(raid);
                return (
                  <div
                    key={raid.id}
                    className={`lf-atlas-item-card${matchedLog ? " lf-addon-card-clickable" : ""}`}
                    role={matchedLog ? "button" : undefined}
                    tabIndex={matchedLog ? 0 : undefined}
                    onClick={
                      matchedLog
                        ? () => props.onOpenReport(matchedLog.code)
                        : undefined
                    }
                    onKeyDown={
                      matchedLog
                        ? (e) => {
                            if (e.key === "Enter" || e.key === " ") {
                              e.preventDefault();
                              props.onOpenReport(matchedLog.code);
                            }
                          }
                        : undefined
                    }
                    style={{
                      cursor: matchedLog ? "pointer" : "default",
                      display: "flex",
                      flexDirection: "column",
                      gap: 4,
                    }}
                  >
                    <div className="lf-guides-row-head">
                      <strong>
                        {raid.title}
                        {raid.teamName ? (
                          <span className="meta" style={{ fontWeight: 400 }}> · {raid.teamName}</span>
                        ) : null}
                      </strong>
                      <span className="meta">
                        {new Date(raid.startsAt * 1000).toLocaleDateString()}
                      </span>
                    </div>
                    <div className="lf-guides-row-head">
                      <span className="meta">
                        {raid.instanceName} · {raid.lootRuleLabel} · {raid.signupCount} signups
                      </span>
                      {matchedLog ? (
                        <span style={{ color: "#e5c171", fontWeight: 600, fontSize: 12 }}>
                          View Log →
                        </span>
                      ) : (
                        <span className="meta">No log linked</span>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      {guild.id > 0 && (
        <>
          <GuildRaidEventsPanel
            guildId={guild.id}
            guildName={guild.name}
            isMember={guild.isMember}
          />

          <GuildOpsPanel
            guildId={guild.id}
            guildName={guild.name}
            realm={guild.realm}
            flavor={guild.flavor}
            isMember={guild.isMember}
            latestReportCode={recentReports[0]?.code}
          />
        </>
      )}
    </div>
  );
}
