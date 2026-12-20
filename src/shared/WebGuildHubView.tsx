import { useMemo, useState } from "react";
import { getFlavorInfo } from "./flavors";
import { GuildOpsPanel } from "./GuildOpsPanel";
import { GuildRaidEventsPanel } from "./GuildRaidEventsPanel";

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
  onSelectGuild: (slug: string) => void;
}) {
  const flInfo = getFlavorInfo(props.flavor);
  const [query, setQuery] = useState("");
  const [factionFilter, setFactionFilter] = useState<"all" | "alliance" | "horde">("all");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return props.rankings.filter((r) => {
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
  }, [props.rankings, query, factionFilter]);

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
        <div className="lf-guides-spec-tabs">
          {(["all", "alliance", "horde"] as const).map((f) => (
            <button
              key={f}
              type="button"
              className={`lf-guides-class-pill ${factionFilter === f ? "active" : ""}`}
              onClick={() => setFactionFilter(f)}
            >
              {f === "all" ? "All Factions" : f === "alliance" ? "Alliance" : "Horde"}
            </button>
          ))}
          <input
            type="search"
            className="lf-input"
            style={{ maxWidth: 220 }}
            placeholder="Filter guilds…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </div>
      </div>

      <div className="lf-section-card">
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
                <th>Unique Bosses</th>
                <th>Total Kills</th>
                <th>Best Kill</th>
                <th>Members</th>
              </tr>
            </thead>
            <tbody>
              {filtered.map((g) => (
                <tr key={g.guildId}>
                  <td>
                    <strong>#{g.rank}</strong>
                  </td>
                  <td>
                    <button
                      type="button"
                      className="lf-text-link"
                      style={{ fontWeight: 700 }}
                      onClick={() => props.onSelectGuild(g.slug)}
                    >
                      {g.name}
                    </button>
                  </td>
                  <td className="meta">{g.realm}</td>
                  <td className="meta" style={{ textTransform: "capitalize" }}>
                    {g.faction}
                  </td>
                  <td>
                    <strong>{g.uniqueBossesKilled}</strong>
                  </td>
                  <td>{g.totalBossKills}</td>
                  <td className="meta">{fmtDur(g.bestKillMs)}</td>
                  <td className="meta">{g.memberCount}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}

export function WebGuildHubView(props: {
  data: GuildHubPayload;
  onBackToRankings: () => void;
  onOpenReport: (code: string, fightId?: number) => void;
  onOpenPacks: () => void;
}) {
  const { guild, bosses, recentReports, sharedPacks } = props.data;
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
          <p className="meta">
            <strong>{guild.uniqueBossesKilled}</strong> unique bosses killed ·{" "}
            <strong>{guild.totalBossKills}</strong> total kills ·{" "}
            <strong>{guild.memberCount}</strong> members
          </p>
        </div>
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
                <tr key={`${b.zoneName}-${b.bossName}`}>
                  <td>
                    <strong>{b.bossName}</strong>
                  </td>
                  <td className="meta">{b.zoneName}</td>
                  <td>{b.kills}</td>
                  <td className="meta">{b.wipes}</td>
                  <td className="meta">{fmtDur(b.bestDurationMs)}</td>
                  <td>
                    <button
                      type="button"
                      className="lf-text-link"
                      onClick={() =>
                        props.onOpenReport(b.latestReportCode, b.latestFightId)
                      }
                    >
                      View Pull →
                    </button>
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
                <button
                  key={r.code}
                  type="button"
                  className="lf-atlas-item-card"
                  onClick={() => props.onOpenReport(r.code)}
                >
                  <div className="lf-guides-row-head">
                    <strong>{r.title}</strong>
                    <span className="meta">{fmtDur(r.durationMs)}</span>
                  </div>
                  <span className="meta">
                    {r.zoneName} · {r.bossKills} kills · {r.wipes} wipes
                  </span>
                </button>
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
    </div>
  );
}
