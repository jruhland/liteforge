import { useEffect, useMemo, useState } from "react";
import { resolveApiBase, sharedClient } from "../lib/client";
import type { LogFightDetailPayload, LogFightSummaryCard } from "../lib/types";

function fmtDur(ms: number): string {
  if (!ms || ms <= 0) return "0:00";
  const s = Math.round(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

function fmtSigned(n: number): string {
  return `${n >= 0 ? "+" : ""}${Math.round(n).toLocaleString()}`;
}

export function PullComparePanel(props: {
  reportCode: string;
  currentFight: LogFightDetailPayload;
  allFights: LogFightSummaryCard[];
}) {
  const candidates = useMemo(
    () => props.allFights.filter((f) => f.fightId !== props.currentFight.summary.fightId),
    [props.allFights, props.currentFight.summary.fightId],
  );
  const [compareFightId, setCompareFightId] = useState<number>(
    () => candidates[0]?.fightId ?? 0,
  );
  const [other, setOther] = useState<LogFightDetailPayload | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    if (!compareFightId) {
      setOther(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    void sharedClient
      .getLogFightDetail(props.reportCode, compareFightId)
      .then((res) => {
        if (!cancelled) setOther(res);
      })
      .catch(() => {
        if (!cancelled) setOther(null);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [props.reportCode, compareFightId]);

  const playerDiffs = useMemo(() => {
    if (!other) return [];
    const mapA = new Map(props.currentFight.players.map((p) => [p.name, p]));
    const mapB = new Map(other.players.map((p) => [p.name, p]));
    const names = Array.from(new Set([...mapA.keys(), ...mapB.keys()]));
    return names
      .map((name) => {
        const a = mapA.get(name);
        const b = mapB.get(name);
        const dpsA = a?.dps ?? 0;
        const dpsB = b?.dps ?? 0;
        return {
          name,
          className: a?.className || b?.className || "",
          dpsA,
          dpsB,
          dpsDelta: dpsA - dpsB,
          deathsA: a?.deaths ?? 0,
          deathsB: b?.deaths ?? 0,
        };
      })
      .sort((x, y) => Math.abs(y.dpsDelta) - Math.abs(x.dpsDelta))
      .slice(0, 25);
  }, [props.currentFight, other]);

  if (candidates.length === 0) {
    return (
      <div className="lf-section-card">
        <h3 style={{ marginTop: 0 }}>Pull-by-Pull Comparison</h3>
        <p className="meta">Upload a report with at least 2 pulls to compare them side-by-side.</p>
      </div>
    );
  }

  const cur = props.currentFight.summary;
  const cmp = other?.summary;

  return (
    <div className="lf-section-card">
      <div className="lf-guides-row-head" style={{ marginBottom: 10 }}>
        <div>
          <h3 style={{ margin: 0 }}>Pull-by-Pull Comparison</h3>
          <span className="meta">
            Current: <strong>#{cur.fightId} {cur.name}</strong> ({cur.kill ? "Kill" : "Wipe"}) vs.
          </span>
        </div>
        <select
          className="lf-input"
          style={{ maxWidth: 280 }}
          value={compareFightId}
          onChange={(e) => setCompareFightId(Number(e.target.value))}
        >
          {candidates.map((f) => (
            <option key={f.fightId} value={f.fightId}>
              #{f.fightId} {f.name} ({f.kill ? "Kill" : "Wipe"} · {fmtDur(f.durationMs)})
            </option>
          ))}
        </select>
      </div>

      {loading && <p className="meta">Loading comparison pull…</p>}

      {cmp && (
        <>
          <div className="lf-atlas-list-grid" style={{ marginBottom: 12 }}>
            <div className="lf-atlas-item-card">
              <span className="meta">Raid DPS Delta</span>
              <strong style={{ color: cur.raidDps >= cmp.raidDps ? "#4ade80" : "#fca5a5" }}>
                {fmtSigned(cur.raidDps - cmp.raidDps)} /s
              </strong>
              <span className="meta">{Math.round(cur.raidDps)} vs {Math.round(cmp.raidDps)}</span>
            </div>
            <div className="lf-atlas-item-card">
              <span className="meta">Raid HPS Delta</span>
              <strong style={{ color: cur.raidHps >= cmp.raidHps ? "#4ade80" : "#fca5a5" }}>
                {fmtSigned(cur.raidHps - cmp.raidHps)} /s
              </strong>
              <span className="meta">{Math.round(cur.raidHps)} vs {Math.round(cmp.raidHps)}</span>
            </div>
            <div className="lf-atlas-item-card">
              <span className="meta">Duration</span>
              <strong>{fmtDur(cur.durationMs)} vs {fmtDur(cmp.durationMs)}</strong>
              <span className="meta">{Math.round((cur.durationMs - cmp.durationMs) / 1000)}s diff</span>
            </div>
            <div className="lf-atlas-item-card">
              <span className="meta">Deaths</span>
              <strong style={{ color: cur.deathsCount <= cmp.deathsCount ? "#4ade80" : "#fca5a5" }}>
                {cur.deathsCount} vs {cmp.deathsCount}
              </strong>
              <span className="meta">{cur.deathsCount - cmp.deathsCount >= 0 ? "+" : ""}{cur.deathsCount - cmp.deathsCount} deaths</span>
            </div>
          </div>

          <table className="lf-data-table">
            <thead>
              <tr>
                <th>Player</th>
                <th>Pull #{cur.fightId} DPS</th>
                <th>Pull #{cmp.fightId} DPS</th>
                <th>Delta</th>
                <th>Deaths</th>
              </tr>
            </thead>
            <tbody>
              {playerDiffs.map((pd) => (
                <tr key={pd.name}>
                  <td><strong>{pd.name}</strong></td>
                  <td>{Math.round(pd.dpsA).toLocaleString()}</td>
                  <td className="meta">{Math.round(pd.dpsB).toLocaleString()}</td>
                  <td style={{ color: pd.dpsDelta >= 0 ? "#4ade80" : "#fca5a5", fontWeight: 700 }}>
                    {fmtSigned(pd.dpsDelta)}
                  </td>
                  <td className="meta">{pd.deathsA} vs {pd.deathsB}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </div>
  );
}

interface SpeedrunData {
  fastestRuns: Array<{
    rank: number;
    code: string;
    title: string;
    zoneName: string;
    realm: string;
    durationMs: number;
    bossKills: number;
    wipes: number;
  }>;
  fastestBossKills: Array<{
    rank: number;
    bossName: string;
    zoneName: string;
    realm: string;
    reportCode: string;
    fightId: number;
    durationMs: number;
    raidDps: number;
    deaths: number;
  }>;
}

export function SpeedrunsLeaderboardPanel(props: {
  flavor: string;
  onOpenReport: (code: string, fightId?: number) => void;
}) {
  const [data, setData] = useState<SpeedrunData | null>(null);

  useEffect(() => {
    let cancelled = false;
    void fetch(
      `${resolveApiBase()}/api/v1/logs/speedruns?flavor=${encodeURIComponent(props.flavor)}`,
    )
      .then((r) => (r.ok ? r.json() : null))
      .then((d) => {
        if (!cancelled && d) setData(d as SpeedrunData);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [props.flavor]);

  if (!data || (data.fastestRuns.length === 0 && data.fastestBossKills.length === 0)) {
    return null;
  }

  return (
    <div className="lf-guides-detail-grid" style={{ gridTemplateColumns: "1fr 1fr", marginTop: 14 }}>
      <div className="lf-section-card">
        <h4 style={{ marginTop: 0 }}>Fastest Full Clears</h4>
        <table className="lf-data-table">
          <thead>
            <tr>
              <th>#</th>
              <th>Run</th>
              <th>Zone</th>
              <th>Time</th>
            </tr>
          </thead>
          <tbody>
            {data.fastestRuns.slice(0, 10).map((r) => (
              <tr key={r.code}>
                <td><strong>#{r.rank}</strong></td>
                <td>
                  <button
                    type="button"
                    className="lf-text-link"
                    onClick={() => props.onOpenReport(r.code)}
                  >
                    {r.title}
                  </button>
                </td>
                <td className="meta">{r.zoneName}</td>
                <td><strong>{fmtDur(r.durationMs)}</strong></td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="lf-section-card">
        <h4 style={{ marginTop: 0 }}>Fastest Boss Kills</h4>
        <table className="lf-data-table">
          <thead>
            <tr>
              <th>#</th>
              <th>Boss</th>
              <th>DPS</th>
              <th>Time</th>
            </tr>
          </thead>
          <tbody>
            {data.fastestBossKills.slice(0, 10).map((k) => (
              <tr key={`${k.reportCode}-${k.fightId}`}>
                <td><strong>#{k.rank}</strong></td>
                <td>
                  <button
                    type="button"
                    className="lf-text-link"
                    onClick={() => props.onOpenReport(k.reportCode, k.fightId)}
                  >
                    {k.bossName}
                  </button>
                </td>
                <td className="meta">{Math.round(k.raidDps).toLocaleString()}</td>
                <td><strong>{fmtDur(k.durationMs)}</strong></td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
