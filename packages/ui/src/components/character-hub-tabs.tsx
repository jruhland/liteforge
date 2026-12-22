import React, { useEffect, useState } from "react";
import { DEFAULT_SERVER_BASE } from "../lib/client";

interface BossParseRow {
  encounterId: number;
  bossName: string;
  zoneName: string;
  specName: string;
  role: string;
  kills: number;
  bestDps: number;
  bestHps: number;
  bestParse: number;
  fastestKillMs: number;
  bestReportCode: string;
  bestFightId: number;
}

interface LootAwardRow {
  id: number;
  itemId: number;
  itemName: string;
  bossName: string;
  note: string;
  awardedBy: string;
  awardedAt: number;
}

interface ActiveReserveRow {
  eventId: number;
  eventTitle: string;
  startsAt: number;
  status: string;
  srItem: string;
  srItemId: number;
}

interface UiStringRow {
  id: number;
  authorName: string;
  flavor: string;
  className: string;
  specName: string;
  kind: string;
  title: string;
  version: string;
  bodyText: string;
  visibility: string;
  groupId: number | null;
  downloads: number;
  updatedAt: number;
}

function parseColor(pct: number): string {
  if (pct >= 99) return "#e268a8";
  if (pct >= 95) return "#ff8000";
  if (pct >= 75) return "#a335ee";
  if (pct >= 50) return "#0070dd";
  if (pct >= 25) return "#1eff00";
  return "#9d9d9d";
}

function formatDuration(ms: number): string {
  if (!ms || ms <= 0) return "—";
  const totalSec = Math.round(ms / 1000);
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

export const CharacterHubTabs: React.FC<{
  flavor: string;
  realmSlug: string;
  characterName: string;
  className: string;
  authToken?: string | null;
  onOpenCodexItem?: (itemId: number) => void;
}> = ({ flavor, realmSlug, characterName, className, authToken, onOpenCodexItem }) => {
  const [tab, setTab] = useState<"parses" | "loot" | "strings">("parses");
  const [parses, setParses] = useState<BossParseRow[]>([]);
  const [awards, setAwards] = useState<LootAwardRow[]>([]);
  const [reserves, setReserves] = useState<ActiveReserveRow[]>([]);
  const [strings, setStrings] = useState<UiStringRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [copiedId, setCopiedId] = useState<number | null>(null);

  // Publish UI/Macro string form
  const [showPublish, setShowPublish] = useState(false);
  const [pubKind, setPubKind] = useState("macro");
  const [pubTitle, setPubTitle] = useState("");
  const [pubBody, setPubBody] = useState("");
  const [pubMsg, setPubMsg] = useState<string | null>(null);

  const encodedRealm = encodeURIComponent(realmSlug);
  const encodedName = encodeURIComponent(characterName);
  const baseUrl = DEFAULT_SERVER_BASE;

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    const headers: Record<string, string> = {};
    if (authToken) headers.Authorization = `Bearer ${authToken}`;

    if (tab === "parses") {
      fetch(
        `${baseUrl}/api/v1/armory/character/${encodedRealm}/${encodedName}/parses?flavor=${encodeURIComponent(flavor)}`,
        { headers },
      )
        .then((r) => (r.ok ? r.json() : { parses: [] }))
        .then((d) => {
          if (!cancelled) setParses(Array.isArray(d.parses) ? d.parses : []);
        })
        .catch(() => {})
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    } else if (tab === "loot") {
      fetch(
        `${baseUrl}/api/v1/armory/character/${encodedRealm}/${encodedName}/loot?flavor=${encodeURIComponent(flavor)}`,
        { headers },
      )
        .then((r) => (r.ok ? r.json() : { awards: [], activeReserves: [] }))
        .then((d) => {
          if (!cancelled) {
            setAwards(Array.isArray(d.awards) ? d.awards : []);
            setReserves(Array.isArray(d.activeReserves) ? d.activeReserves : []);
          }
        })
        .catch(() => {})
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    } else {
      fetch(
        `${baseUrl}/api/v1/strings?flavor=${encodeURIComponent(flavor)}&class=${encodeURIComponent(className)}`,
        { headers },
      )
        .then((r) => (r.ok ? r.json() : { strings: [] }))
        .then((d) => {
          if (!cancelled) setStrings(Array.isArray(d.strings) ? d.strings : []);
        })
        .catch(() => {})
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }

    return () => {
      cancelled = true;
    };
  }, [tab, flavor, encodedRealm, encodedName, className, authToken, baseUrl]);

  async function handleCopyString(row: UiStringRow) {
    try {
      await navigator.clipboard.writeText(row.bodyText);
      setCopiedId(row.id);
      setTimeout(() => setCopiedId(null), 1800);
      void fetch(`${baseUrl}/api/v1/strings/${row.id}/copy`, { method: "POST" });
      setStrings((prev) =>
        prev.map((s) => (s.id === row.id ? { ...s, downloads: s.downloads + 1 } : s)),
      );
    } catch {
      // Clipboard blocked
    }
  }

  async function handlePublish(e: React.FormEvent) {
    e.preventDefault();
    setPubMsg(null);
    if (!authToken) {
      setPubMsg("Sign in with Battle.net to publish strings.");
      return;
    }
    try {
      const r = await fetch(`${baseUrl}/api/v1/strings`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${authToken}`,
        },
        body: JSON.stringify({
          flavor,
          className,
          kind: pubKind,
          title: pubTitle,
          bodyText: pubBody,
          visibility: "public",
        }),
      });
      const d = await r.json();
      if (!r.ok) {
        setPubMsg(d.error || "Could not publish string.");
        return;
      }
      setPubTitle("");
      setPubBody("");
      setShowPublish(false);
      setPubMsg("Published!");
      const refreshed = await fetch(
        `${baseUrl}/api/v1/strings?flavor=${encodeURIComponent(flavor)}&class=${encodeURIComponent(className)}`,
        { headers: { Authorization: `Bearer ${authToken}` } },
      ).then((res) => res.json());
      setStrings(Array.isArray(refreshed.strings) ? refreshed.strings : []);
    } catch {
      setPubMsg("Network error publishing string.");
    }
  }

  const csvUrl = `${baseUrl}/api/v1/armory/character/${encodedRealm}/${encodedName}/loot?flavor=${encodeURIComponent(flavor)}&format=csv`;
  const jsonUrl = `${baseUrl}/api/v1/armory/character/${encodedRealm}/${encodedName}/loot?flavor=${encodeURIComponent(flavor)}&format=json`;

  const tabStyle = (active: boolean): React.CSSProperties => ({
    padding: "7px 14px",
    borderRadius: "6px",
    border: active
      ? "1px solid rgba(212, 168, 83, 0.7)"
      : "1px solid rgba(255,255,255,0.1)",
    background: active ? "rgba(212, 168, 83, 0.16)" : "rgba(255,255,255,0.03)",
    color: active ? "#f3d999" : "rgba(255,255,255,0.75)",
    fontWeight: 600,
    fontSize: "12px",
    cursor: "pointer",
  });

  return (
    <div
      style={{
        marginTop: "18px",
        padding: "16px",
        borderRadius: "10px",
        background: "rgba(11, 14, 22, 0.86)",
        border: "1px solid rgba(212, 168, 83, 0.28)",
      }}
    >
      <div
        style={{
          display: "flex",
          flexWrap: "wrap",
          gap: "8px",
          alignItems: "center",
          justifyContent: "space-between",
          marginBottom: "14px",
        }}
      >
        <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
          <button type="button" style={tabStyle(tab === "parses")} onClick={() => setTab("parses")}>
            Boss Parses
          </button>
          <button type="button" style={tabStyle(tab === "loot")} onClick={() => setTab("loot")}>
            Loot &amp; Reserves
          </button>
          <button type="button" style={tabStyle(tab === "strings")} onClick={() => setTab("strings")}>
            UI &amp; Macros
          </button>
        </div>
        {tab === "loot" && (
          <div style={{ display: "flex", gap: "8px" }}>
            <a
              href={csvUrl}
              target="_blank"
              rel="noreferrer"
              style={{ ...tabStyle(false), textDecoration: "none", fontSize: "11px" }}
            >
              Export CSV
            </a>
            <a
              href={jsonUrl}
              target="_blank"
              rel="noreferrer"
              style={{ ...tabStyle(false), textDecoration: "none", fontSize: "11px" }}
            >
              Export JSON
            </a>
          </div>
        )}
        {tab === "strings" && (
          <button
            type="button"
            style={tabStyle(showPublish)}
            onClick={() => setShowPublish((v) => !v)}
          >
            {showPublish ? "Cancel" : "+ Share String"}
          </button>
        )}
      </div>

      {loading && (
        <div style={{ fontSize: "12px", color: "rgba(255,255,255,0.55)" }}>Loading…</div>
      )}

      {!loading && tab === "parses" && (
        parses.length === 0 ? (
          <div style={{ fontSize: "12px", color: "rgba(255,255,255,0.55)" }}>
            No logged boss kills found for {characterName} yet.
          </div>
        ) : (
          <div style={{ overflowX: "auto" }}>
            <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "12px" }}>
              <thead>
                <tr style={{ color: "rgba(255,255,255,0.55)", textAlign: "left" }}>
                  <th style={{ padding: "6px 8px" }}>Boss</th>
                  <th style={{ padding: "6px 8px" }}>Best %</th>
                  <th style={{ padding: "6px 8px" }}>Spec</th>
                  <th style={{ padding: "6px 8px" }}>Kills</th>
                  <th style={{ padding: "6px 8px" }}>Fastest</th>
                  <th style={{ padding: "6px 8px" }}>Best DPS / HPS</th>
                  <th style={{ padding: "6px 8px" }}>Replay</th>
                </tr>
              </thead>
              <tbody>
                {parses.map((p) => (
                  <tr
                    key={p.encounterId}
                    style={{ borderTop: "1px solid rgba(255,255,255,0.06)" }}
                  >
                    <td style={{ padding: "7px 8px", fontWeight: 600 }}>
                      {p.bossName}
                      <div style={{ fontSize: "10px", color: "rgba(255,255,255,0.45)" }}>
                        {p.zoneName}
                      </div>
                    </td>
                    <td
                      style={{
                        padding: "7px 8px",
                        fontWeight: 800,
                        color: parseColor(p.bestParse),
                      }}
                    >
                      {Math.round(p.bestParse)}
                    </td>
                    <td style={{ padding: "7px 8px" }}>{p.specName || p.role}</td>
                    <td style={{ padding: "7px 8px" }}>{p.kills}</td>
                    <td style={{ padding: "7px 8px" }}>{formatDuration(p.fastestKillMs)}</td>
                    <td style={{ padding: "7px 8px" }}>
                      {Math.round(p.role === "healer" && p.bestHps > p.bestDps ? p.bestHps : p.bestDps).toLocaleString()}
                    </td>
                    <td style={{ padding: "7px 8px" }}>
                      <a
                        href={`/${flavor}/logs/report/${p.bestReportCode}/${p.bestFightId}`}
                        style={{ color: "#e5c171", textDecoration: "none", fontWeight: 600 }}
                      >
                        View PB →
                      </a>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )
      )}

      {!loading && tab === "loot" && (
        <div style={{ display: "grid", gap: "14px" }}>
          <div>
            <div style={{ fontSize: "11px", fontWeight: 700, color: "#d4a853", marginBottom: "6px" }}>
              Active Soft Reserves ({reserves.length})
            </div>
            {reserves.length === 0 ? (
              <div style={{ fontSize: "12px", color: "rgba(255,255,255,0.5)" }}>
                No active Soft Reserves on upcoming raids.
              </div>
            ) : (
              reserves.map((r) => (
                <div
                  key={`${r.eventId}-${r.srItem}`}
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    padding: "6px 8px",
                    borderRadius: "6px",
                    background: "rgba(255,255,255,0.03)",
                    marginBottom: "4px",
                    fontSize: "12px",
                  }}
                >
                  <span>
                    {r.srItemId > 0 && onOpenCodexItem ? (
                      <button
                        type="button"
                        onClick={() => onOpenCodexItem(r.srItemId)}
                        style={{
                          background: "none",
                          border: "none",
                          color: "#a78bfa",
                          cursor: "pointer",
                          fontWeight: 600,
                          padding: 0,
                        }}
                      >
                        {r.srItem}
                      </button>
                    ) : (
                      <strong>{r.srItem}</strong>
                    )}{" "}
                    · <span style={{ color: "rgba(255,255,255,0.6)" }}>{r.eventTitle}</span>
                  </span>
                  <span style={{ color: "rgba(255,255,255,0.55)" }}>{r.status}</span>
                </div>
              ))
            )}
          </div>

          <div>
            <div style={{ fontSize: "11px", fontWeight: 700, color: "#d4a853", marginBottom: "6px" }}>
              Awarded Loot History ({awards.length})
            </div>
            {awards.length === 0 ? (
              <div style={{ fontSize: "12px", color: "rgba(255,255,255,0.5)" }}>
                No loot awards recorded for {characterName} yet.
              </div>
            ) : (
              awards.map((a) => (
                <div
                  key={a.id}
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    gap: "10px",
                    padding: "6px 8px",
                    borderRadius: "6px",
                    background: "rgba(255,255,255,0.03)",
                    marginBottom: "4px",
                    fontSize: "12px",
                  }}
                >
                  <span>
                    {a.itemId > 0 && onOpenCodexItem ? (
                      <button
                        type="button"
                        onClick={() => onOpenCodexItem(a.itemId)}
                        style={{
                          background: "none",
                          border: "none",
                          color: "#e5c171",
                          cursor: "pointer",
                          fontWeight: 600,
                          padding: 0,
                        }}
                      >
                        {a.itemName}
                      </button>
                    ) : (
                      <strong>{a.itemName}</strong>
                    )}{" "}
                    {a.bossName && (
                      <span style={{ color: "rgba(255,255,255,0.5)" }}>({a.bossName})</span>
                    )}{" "}
                    {a.note && (
                      <span style={{ color: "#6ee7b7", fontSize: "11px" }}>{a.note}</span>
                    )}
                  </span>
                  <span style={{ color: "rgba(255,255,255,0.45)", whiteSpace: "nowrap" }}>
                    {a.awardedAt > 0 ? new Date(a.awardedAt * 1000).toLocaleDateString() : ""}
                  </span>
                </div>
              ))
            )}
          </div>
        </div>
      )}

      {tab === "strings" && (
        <div>
          {showPublish && (
            <form
              onSubmit={handlePublish}
              style={{
                display: "grid",
                gap: "8px",
                marginBottom: "14px",
                padding: "12px",
                borderRadius: "8px",
                background: "rgba(255,255,255,0.03)",
                border: "1px solid rgba(255,255,255,0.08)",
              }}
            >
              <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
                <select
                  value={pubKind}
                  onChange={(e) => setPubKind(e.target.value)}
                  style={{
                    padding: "6px 8px",
                    borderRadius: "6px",
                    background: "#0d1220",
                    color: "#fff",
                    border: "1px solid rgba(255,255,255,0.14)",
                  }}
                >
                  <option value="macro">Macro</option>
                  <option value="weakaura">WeakAura</option>
                  <option value="plater">Plater</option>
                  <option value="elvui">ElvUI</option>
                  <option value="mrt">MRT Note</option>
                </select>
                <input
                  value={pubTitle}
                  onChange={(e) => setPubTitle(e.target.value)}
                  placeholder={`Title (e.g. ${className} Mouseover Macro)`}
                  required
                  style={{
                    flex: 1,
                    minWidth: "180px",
                    padding: "6px 10px",
                    borderRadius: "6px",
                    background: "#0d1220",
                    color: "#fff",
                    border: "1px solid rgba(255,255,255,0.14)",
                  }}
                />
              </div>
              <textarea
                value={pubBody}
                onChange={(e) => setPubBody(e.target.value)}
                placeholder="Paste macro, WeakAura, Plater, ElvUI, or MRT string…"
                rows={3}
                required
                style={{
                  width: "100%",
                  padding: "8px 10px",
                  borderRadius: "6px",
                  background: "#0d1220",
                  color: "#fff",
                  border: "1px solid rgba(255,255,255,0.14)",
                  fontFamily: "monospace",
                  fontSize: "11px",
                }}
              />
              <div style={{ display: "flex", alignItems: "center", gap: "10px" }}>
                <button type="submit" style={tabStyle(true)}>
                  Publish String
                </button>
                {pubMsg && <span style={{ fontSize: "12px", color: "#e5c171" }}>{pubMsg}</span>}
              </div>
            </form>
          )}

          {!loading && strings.length === 0 ? (
            <div style={{ fontSize: "12px", color: "rgba(255,255,255,0.55)" }}>
              No UI or macro strings shared for {className} yet.
            </div>
          ) : (
            <div style={{ display: "grid", gap: "8px" }}>
              {strings.map((s) => (
                <div
                  key={s.id}
                  style={{
                    padding: "10px 12px",
                    borderRadius: "8px",
                    background: "rgba(255,255,255,0.03)",
                    border: "1px solid rgba(255,255,255,0.08)",
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    gap: "12px",
                  }}
                >
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontSize: "13px", fontWeight: 600 }}>
                      {s.title}{" "}
                      <span style={{ fontSize: "10px", color: "#d4a853", textTransform: "uppercase" }}>
                        {s.kind}
                      </span>
                    </div>
                    <div style={{ fontSize: "11px", color: "rgba(255,255,255,0.5)" }}>
                      by {s.authorName} · v{s.version} · {s.downloads} copies
                    </div>
                  </div>
                  <button
                    type="button"
                    style={tabStyle(copiedId === s.id)}
                    onClick={() => void handleCopyString(s)}
                  >
                    {copiedId === s.id ? "Copied!" : "Copy String"}
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
};
