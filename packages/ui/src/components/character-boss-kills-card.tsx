import { useEffect, useState } from "react";
import { resolveApiBase } from "../lib/client";

interface BossKillRow {
  bossName: string;
  zoneName: string;
  kills: number;
  bestDurationMs: number | null;
  bestDps: number;
  bestHps: number;
  latestReportCode: string;
}

function fmtDur(ms: number | null): string {
  if (!ms || ms <= 0) return "—";
  const s = Math.round(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

export function CharacterBossKillsCard(props: {
  realm: string;
  name: string;
  flavor: string;
}) {
  const [bosses, setBosses] = useState<BossKillRow[]>([]);
  const [loaded, setLoaded] = useState(false);

  useEffect(() => {
    if (!props.name) return;
    let cancelled = false;
    void fetch(
      `${resolveApiBase()}/api/v1/armory/character/${encodeURIComponent(props.realm || "pvp")}/${encodeURIComponent(props.name)}/kills?flavor=${encodeURIComponent(props.flavor || "forever")}`,
    )
      .then((r) => (r.ok ? r.json() : null))
      .then((d: { bosses?: BossKillRow[] } | null) => {
        if (!cancelled) {
          setBosses(Array.isArray(d?.bosses) ? d!.bosses : []);
          setLoaded(true);
        }
      })
      .catch(() => {
        if (!cancelled) setLoaded(true);
      });
    return () => {
      cancelled = true;
    };
  }, [props.realm, props.name, props.flavor]);

  if (!loaded || bosses.length === 0) return null;

  return (
    <div className="lf-section-card" style={{ marginTop: 14 }}>
      <h4 style={{ margin: "0 0 8px" }}>
        Boss Kills &amp; Fastest Times ({bosses.reduce((a, b) => a + b.kills, 0)} logged)
      </h4>
      <table className="lf-data-table">
        <thead>
          <tr>
            <th>Boss</th>
            <th>Zone</th>
            <th>Kills</th>
            <th>Best Time</th>
          </tr>
        </thead>
        <tbody>
          {bosses.map((b) => (
            <tr key={`${b.zoneName}:${b.bossName}`}>
              <td><strong>{b.bossName}</strong></td>
              <td className="meta">{b.zoneName}</td>
              <td>{b.kills}</td>
              <td className="meta">{fmtDur(b.bestDurationMs)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
