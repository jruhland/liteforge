import { useEffect, useState } from "react";
import { useAccount } from "./AccountContext";
import { CharacterPicker } from "./CharacterPicker";
import { DEFAULT_SERVER_BASE, sharedClient, webAuthHeaders } from "./client";
import { useGuildRaidEvents, useGuildTeams, useInvalidateGuildQueries } from "./guildQueries";
import { WeeklyRaidCalendarPicker, WOW_CLASS_SPECS } from "./RecruitmentPickers";
import { RaidAssignmentsPanel } from "./RaidAssignmentsPanel";
import type { CodexSearchHit } from "./types";

function authHeaders(extra?: Record<string, string>): Record<string, string> {
  return { ...webAuthHeaders(), ...(extra || {}) };
}

const LOOT_RULES = [
  ["ms_os", "MS > OS"],
  ["sr", "Soft Reserve (SR)"],
  ["plus_one", "+1"],
  ["loot_council", "Loot Council"],
  ["none", "Not Set"],
] as const;

export function GuildRaidEventsPanel(props: {
  guildId: number;
  guildName: string;
  isMember: boolean;
}) {
  const [msg, setMsg] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  // Discord Link state
  const [discordConfigured, setDiscordConfigured] = useState(false);
  const [discordLinked, setDiscordLinked] = useState(false);
  const [discordUsername, setDiscordUsername] = useState("");

  // Multi-team state (shared TanStack Query cache with WebGuildHubView)
  const { data: teams = [] } = useGuildTeams(props.guildId);
  const [selectedTeamId, setSelectedTeamId] = useState<number | null>(null);
  const { data: raidData } = useGuildRaidEvents(props.guildId, selectedTeamId);
  const events = raidData?.events ?? [];
  const attendance = raidData?.attendance ?? [];
  const invalidateGuild = useInvalidateGuildQueries(props.guildId);
  const { characters: myChars } = useAccount();
  const [showNewTeam, setShowNewTeam] = useState(false);
  const [tName, setTName] = useState("");
  const [tDays, setTDays] = useState("");
  const [tLoot, setTLoot] = useState("ms_os");

  // Events & Attendance
  const [showNewEvent, setShowNewEvent] = useState(false);
  const [eTitle, setETitle] = useState("");
  const [eInst, setEInst] = useState("");
  const [codexInstances, setCodexInstances] = useState<
    Array<{ name: string; maxPlayers: number; kind: string }>
  >([]);
  const [eWhen, setEWhen] = useState("");
  const [eSize, setESize] = useState(40);
  const [eLoot, setELoot] = useState("ms_os");
  const [eLootNotes, setELootNotes] = useState("");
  const [eAllowPugs, setEAllowPugs] = useState(true);

  // Quick RSVP state per event
  const [rsvpEventId, setRsvpEventId] = useState<number | null>(null);
  const [rChar, setRChar] = useState("");
  const [rClass, setRClass] = useState("");
  const [rRole, setRRole] = useState<"tank" | "healer" | "dps">("dps");
  const [rStatus, setRStatus] = useState<"confirmed" | "bench" | "late" | "absent">("confirmed");
  const [rSr, setRSr] = useState("");
  const [rSrItemId, setRSrItemId] = useState(0);
  const [srSuggestions, setSrSuggestions] = useState<CodexSearchHit[]>([]);
  const [rIsPug, setRIsPug] = useState(false);

  // Live Codex autocomplete for Soft Reserve items
  useEffect(() => {
    const q = rSr.trim();
    if (rsvpEventId === null || q.length < 2) {
      setSrSuggestions([]);
      return;
    }
    let cancelled = false;
    const t = window.setTimeout(() => {
      sharedClient
        .searchCodex({ flavor: "forever", q, kind: "item", limit: 8 })
        .then((res) => {
          if (!cancelled) setSrSuggestions(res.results || []);
        })
        .catch(() => {
          if (!cancelled) setSrSuggestions([]);
        });
    }, 160);
    return () => {
      cancelled = true;
      window.clearTimeout(t);
    };
  }, [rSr, rsvpEventId]);

  async function loadDiscord() {
    try {
      const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/auth/discord/status`, {
        headers: authHeaders(),
      });
      if (r.ok) {
        const d = (await r.json()) as {
          configured?: boolean;
          linked?: boolean;
          discordUsername?: string;
        };
        setDiscordConfigured(Boolean(d.configured));
        setDiscordLinked(Boolean(d.linked));
        setDiscordUsername(d.discordUsername || "");
      }
    } catch {
      // Ignore
    }
  }

  async function loadTeams() {
    invalidateGuild();
  }

  async function loadEvents(_teamFilter = selectedTeamId) {
    invalidateGuild();
  }

  useEffect(() => {
    void loadDiscord();
    void fetch(`${DEFAULT_SERVER_BASE}/api/v1/db/raid-instances?flavor=forever`)
      .then((r) => (r.ok ? r.json() : { instances: [] }))
      .then((d: { instances?: Array<{ name: string; maxPlayers: number; kind: string }> }) => {
        const list = Array.isArray(d.instances) ? d.instances : [];
        setCodexInstances(list);
        if (list.length > 0 && !eInst) {
          setEInst(list[0].name);
          setESize(list[0].maxPlayers || 40);
        }
      })
      .catch(() => {});
  }, [props.guildId]);

  useEffect(() => {
    void loadEvents(selectedTeamId);
  }, [selectedTeamId]);

  async function handleLinkDiscord() {
    setErr(null);
    const r = await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/auth/discord/start?return_to=${encodeURIComponent(window.location.pathname)}`,
      { headers: authHeaders() },
    );
    const d = (await r.json().catch(() => ({}))) as { url?: string; error?: string };
    if (!r.ok || !d.url) {
      setErr(d.error || "Sign in with Battle.net first to link Discord.");
      return;
    }
    window.location.href = d.url;
  }

  async function handleUnlinkDiscord() {
    await fetch(`${DEFAULT_SERVER_BASE}/api/v1/auth/discord`, {
      method: "DELETE",
      headers: authHeaders(),
    });
    await loadDiscord();
    setMsg("Discord account unlinked.");
  }

  async function handleCreateTeam() {
    setErr(null);
    const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/teams`, {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        name: tName,
        raidDays: tDays,
        defaultLootRule: tLoot,
      }),
    });
    if (!r.ok) {
      const d = (await r.json().catch(() => ({}))) as { error?: string };
      setErr(d.error || "Failed to create team.");
      return;
    }
    setTName("");
    setTDays("");
    setShowNewTeam(false);
    setMsg("Raid team created.");
    await loadTeams();
  }

  async function handleCreateEvent() {
    setErr(null);
    const parsedTs = eWhen ? Math.floor(new Date(eWhen).getTime() / 1000) : Math.floor(Date.now() / 1000) + 86400;
    const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/raid-events`, {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        teamId: selectedTeamId,
        title: eTitle,
        instanceName: eInst,
        startsAt: Number.isFinite(parsedTs) ? parsedTs : Math.floor(Date.now() / 1000) + 86400,
        maxSize: eSize,
        lootRule: eLoot,
        lootNotes: eLootNotes,
        allowPugs: eAllowPugs,
      }),
    });
    if (!r.ok) {
      const d = (await r.json().catch(() => ({}))) as { error?: string };
      setErr(d.error || "Failed to schedule raid.");
      return;
    }
    setETitle("");
    setEInst("");
    setELootNotes("");
    setShowNewEvent(false);
    setMsg("Raid scheduled! If Discord webhook is enabled, the embed will auto-post and stay updated.");
    await loadEvents(selectedTeamId);
  }

  async function handleSubmitSignup(eventId: number) {
    setErr(null);
    const r = await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/raid-events/${eventId}/signups`,
      {
        method: "POST",
        headers: authHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({
          characterName: rChar,
          className: rClass,
          role: rRole,
          status: rStatus,
          isPug: rIsPug,
          srItem: rSr,
          srItemId: rSrItemId,
        }),
      },
    );
    if (!r.ok) {
      const d = (await r.json().catch(() => ({}))) as { error?: string };
      setErr(d.error || "Failed to submit signup.");
      return;
    }
    setRsvpEventId(null);
    setRChar("");
    setRSr("");
    setRSrItemId(0);
    setSrSuggestions([]);
    setRIsPug(false);
    setMsg("Signup saved — Discord message updated automatically.");
    await loadEvents(selectedTeamId);
  }

  async function handleRemoveSignup(eventId: number, signupId: number) {
    await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/raid-events/${eventId}/signups/${signupId}`,
      { method: "DELETE", headers: authHeaders() },
    );
    await loadEvents(selectedTeamId);
  }

  return (
    <div className="lf-section-card" style={{ marginTop: 18 }}>
      <div className="lf-guides-row-head" style={{ flexWrap: "wrap", gap: 10, marginBottom: 12 }}>
        <div>
          <h3 style={{ margin: 0 }}>Raid Signups &amp; Teams</h3>
          <span className="meta">
            Multi-team schedules, loot rules (MS &gt; OS, SR, +1, Loot Council), PUG fills &amp; auto-updating Discord embeds
          </span>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
          {discordLinked ? (
            <>
              <span className="lf-crafter-skill">Discord: @{discordUsername}</span>
              <button type="button" className="lf-mini-btn" onClick={() => void handleUnlinkDiscord()}>
                Unlink
              </button>
            </>
          ) : discordConfigured ? (
            <button type="button" className="lf-mini-btn" onClick={() => void handleLinkDiscord()}>
              Link Discord
            </button>
          ) : null}
          {props.isMember ? (
            <>
              <button type="button" className="lf-mini-btn" onClick={() => setShowNewTeam((v) => !v)}>
                + New Team
              </button>
              <button type="button" className="lf-btn-primary" onClick={() => setShowNewEvent((v) => !v)}>
                + Schedule Raid
              </button>
            </>
          ) : null}
        </div>
      </div>

      {/* Multi-Team Filter Strip */}
      <div className="lf-guides-spec-tabs" style={{ marginBottom: 12 }}>
        <button
          type="button"
          className={`lf-guides-class-pill ${selectedTeamId === null ? "active" : ""}`}
          onClick={() => setSelectedTeamId(null)}
        >
          All Teams
        </button>
        {teams.map((t) => (
          <button
            key={t.id}
            type="button"
            className={`lf-guides-class-pill ${selectedTeamId === t.id ? "active" : ""}`}
            onClick={() => {
              setSelectedTeamId(t.id);
              setELoot(t.defaultLootRule || "ms_os");
            }}
          >
            {t.name}
            {t.raidDays ? ` · ${t.raidDays}` : ""}
          </button>
        ))}
      </div>

      {err ? <div className="lf-armory-empty" style={{ color: "#fca5a5" }}>{err}</div> : null}
      {msg ? <div className="lf-wow-tree-empty-note" style={{ borderRadius: 6, marginBottom: 10 }}>{msg}</div> : null}

      {showNewTeam ? (
        <div className="lf-armory-pvp-card" style={{ marginBottom: 12, display: "flex", flexDirection: "column", gap: 8 }}>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
            <input className="lf-input" placeholder="Team name (e.g. Team Alpha)" value={tName} onChange={(e) => setTName(e.target.value)} />
            <select className="lf-input" value={tLoot} onChange={(e) => setTLoot(e.target.value)}>
              {LOOT_RULES.map(([id, lbl]) => <option key={id} value={id}>{lbl}</option>)}
            </select>
            <button type="button" className="lf-btn-primary" onClick={() => void handleCreateTeam()}>Create Team</button>
          </div>
          <WeeklyRaidCalendarPicker value={tDays} onChange={setTDays} />
        </div>
      ) : null}

      {showNewEvent ? (
        <div className="lf-armory-pvp-card" style={{ marginBottom: 12, display: "flex", flexDirection: "column", gap: 8 }}>
          <h4 style={{ margin: 0 }}>Schedule Raid Event</h4>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
            <select
              className="lf-input"
              aria-label="Select raid instance from Codex"
              value={eInst}
              onChange={(e) => {
                const name = e.target.value;
                setEInst(name);
                const found = codexInstances.find((x) => x.name === name);
                if (found) {
                  setESize(found.maxPlayers || 40);
                  if (!eTitle.trim()) setETitle(found.name);
                }
              }}
            >
              {codexInstances.length === 0 ? (
                <option value="">Loading Codex raids…</option>
              ) : (
                codexInstances.map((inst) => (
                  <option key={inst.name} value={inst.name}>
                    {inst.name} ({inst.maxPlayers}-player)
                  </option>
                ))
              )}
            </select>
            <input className="lf-input" placeholder="Title (defaults to instance)" value={eTitle} onChange={(e) => setETitle(e.target.value)} />
            <input type="datetime-local" className="lf-input" value={eWhen} onChange={(e) => setEWhen(e.target.value)} />
            <span style={{ fontSize: 12, color: "#d4a853", fontWeight: 600 }}>
              {eSize} players
            </span>
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
            <select className="lf-input" value={eLoot} onChange={(e) => setELoot(e.target.value)}>
              {LOOT_RULES.map(([id, lbl]) => <option key={id} value={id}>Loot: {lbl}</option>)}
            </select>
            <input className="lf-input" placeholder="Loot notes (e.g. 2x SR, HR binding)" value={eLootNotes} onChange={(e) => setELootNotes(e.target.value)} style={{ flex: 1, minWidth: 180 }} />
            <label style={{ fontSize: 12, color: "#d1d5db", display: "flex", alignItems: "center", gap: 6 }}>
              <input type="checkbox" checked={eAllowPugs} onChange={(e) => setEAllowPugs(e.target.checked)} />
              Allow PUG fills
            </label>
          </div>
          <div>
            <button type="button" className="lf-btn-primary" onClick={() => void handleCreateEvent()}>Publish Event</button>
          </div>
        </div>
      ) : null}

      {events.length === 0 ? (
        <p className="meta">No raid events scheduled yet.</p>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {events.map((ev) => {
            const tanks = ev.signups.filter((s) => s.status === "confirmed" && s.role === "tank");
            const heals = ev.signups.filter((s) => s.status === "confirmed" && s.role === "healer");
            const dps = ev.signups.filter((s) => s.status === "confirmed" && s.role === "dps");
            const totalConf = tanks.length + heals.length + dps.length;
            const dt = new Date(ev.startsAt * 1000).toLocaleString();
            return (
              <div key={ev.id} className="lf-armory-pvp-card">
                <div className="lf-guides-row-head" style={{ flexWrap: "wrap", gap: 8, marginBottom: 8 }}>
                  <div>
                    <h4 style={{ margin: 0 }}>
                      {ev.title}
                      {ev.teamName ? <span style={{ color: "#d4a853" }}> · {ev.teamName}</span> : null}
                    </h4>
                    <span className="meta">
                      {ev.instanceName ? `${ev.instanceName} · ` : ""}
                      {dt} · <strong>{totalConf}/{ev.maxSize}</strong> · Loot:{" "}
                      <strong>{ev.lootRuleLabel}</strong>
                      {ev.allowPugs ? " · PUGs open" : ""}
                      {ev.discordSynced ? " · Discord synced" : ""}
                    </span>
                    {ev.lootNotes ? <div className="meta">{ev.lootNotes}</div> : null}
                  </div>
                  <button
                    type="button"
                    className="lf-btn-primary"
                    onClick={() => setRsvpEventId(rsvpEventId === ev.id ? null : ev.id)}
                  >
                    {rsvpEventId === ev.id ? "Close" : "RSVP / Add PUG"}
                  </button>
                </div>

                {rsvpEventId === ev.id ? (
                  <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginBottom: 10, padding: 10, borderRadius: 8, background: "rgba(0,0,0,0.28)" }}>
                    {!rIsPug && myChars.length > 0 ? (
                      <CharacterPicker
                        ariaLabel="Select Armory character"
                        minWidth={240}
                        value={rChar}
                        onChange={(val) => {
                          setRChar(val);
                          const found = myChars.find((c) => c.name === val);
                          if (found?.className) setRClass(found.className);
                        }}
                        placeholder="Select character…"
                        options={myChars.map((c) => ({
                          value: c.name,
                          name: c.name,
                          realm: c.realm,
                          level: c.level,
                          className: c.className,
                          specName: c.specName,
                          avgItemLevel: c.avgItemLevel,
                          avatarUrl: c.avatarUrl,
                        }))}
                      />
                    ) : (
                      <input className="lf-input" placeholder="Character name" value={rChar} onChange={(e) => setRChar(e.target.value)} />
                    )}
                    <select className="lf-input" aria-label="Class" value={rClass} onChange={(e) => setRClass(e.target.value)} style={{ width: 130 }}>
                      <option value="">Class…</option>
                      {WOW_CLASS_SPECS.map((c) => (
                        <option key={c.name} value={c.name}>{c.name}</option>
                      ))}
                    </select>
                    <select className="lf-input" value={rRole} onChange={(e) => setRRole(e.target.value as "tank" | "healer" | "dps")}>
                      <option value="tank">Tank</option>
                      <option value="healer">Healer</option>
                      <option value="dps">DPS</option>
                    </select>
                    <select className="lf-input" value={rStatus} onChange={(e) => setRStatus(e.target.value as "confirmed" | "bench" | "late" | "absent")}>
                      <option value="confirmed">Confirmed</option>
                      <option value="bench">Bench</option>
                      <option value="late">Late</option>
                      <option value="absent">Absent</option>
                    </select>
                    {ev.lootRule === "sr" ? (
                      <div style={{ position: "relative", minWidth: 200 }}>
                        <input
                          className="lf-input"
                          placeholder="Search Codex for SR item…"
                          value={rSr}
                          onChange={(e) => {
                            setRSr(e.target.value);
                            setRSrItemId(0);
                          }}
                        />
                        {srSuggestions.length > 0 ? (
                          <div
                            style={{
                              position: "absolute",
                              top: "100%",
                              left: 0,
                              right: 0,
                              zIndex: 30,
                              background: "#0f1320",
                              border: "1px solid rgba(212,168,83,0.45)",
                              borderRadius: 6,
                              marginTop: 2,
                              maxHeight: 200,
                              overflowY: "auto",
                            }}
                          >
                            {srSuggestions.map((hit) => (
                              <button
                                key={hit.id}
                                type="button"
                                style={{
                                  display: "flex",
                                  justifyContent: "space-between",
                                  width: "100%",
                                  padding: "6px 10px",
                                  background: "transparent",
                                  border: "none",
                                  borderBottom: "1px solid rgba(148,163,184,0.12)",
                                  color: "#f3f4f6",
                                  textAlign: "left",
                                  cursor: "pointer",
                                  fontSize: 12,
                                }}
                                onClick={() => {
                                  setRSr(hit.name);
                                  setRSrItemId(hit.id);
                                  setSrSuggestions([]);
                                }}
                              >
                                <span>{hit.name}</span>
                                <span style={{ color: "#9ca3af" }}>
                                  #{hit.id}
                                </span>
                              </button>
                            ))}
                          </div>
                        ) : null}
                      </div>
                    ) : null}
                    {props.isMember ? (
                      <label style={{ fontSize: 12, color: "#d1d5db", display: "flex", alignItems: "center", gap: 4 }}>
                        <input type="checkbox" checked={rIsPug} onChange={(e) => setRIsPug(e.target.checked)} />
                        PUG fill
                      </label>
                    ) : null}
                    <button type="button" className="lf-btn-primary" onClick={() => void handleSubmitSignup(ev.id)}>
                      Save
                    </button>
                  </div>
                ) : null}

                <div className="lf-armory-pvp-stats">
                  {([
                    ["Tanks", tanks],
                    ["Healers", heals],
                    ["DPS", dps],
                  ] as const).map(([label, list]) => (
                    <div key={label}>
                      <span>{label} ({list.length})</span>
                      <div style={{ display: "flex", flexDirection: "column", gap: 3, marginTop: 4 }}>
                        {list.length === 0 ? (
                          <span className="meta">—</span>
                        ) : (
                          list.map((s) => (
                            <span key={s.id} style={{ fontSize: 12, color: "#e5e7eb", display: "flex", justifyContent: "space-between", gap: 6 }}>
                              <span>
                                {s.characterName}
                                {s.isPug ? " [PUG]" : ""}
                                {ev.lootRule === "sr" && s.srItem ? (
                                  s.srItemId && s.srItemId > 0 ? (
                                    <>
                                      {" "}
                                      (SR:{" "}
                                      <a
                                        href={`/forever/codex/item/${s.srItemId}`}
                                        style={{ color: "#d4a853" }}
                                      >
                                        {s.srItem}
                                      </a>
                                      )
                                    </>
                                  ) : (
                                    ` (SR: ${s.srItem})`
                                  )
                                ) : null}
                              </span>
                              {(s.isMine || props.isMember) ? (
                                <button
                                  type="button"
                                  className="lf-text-link"
                                  style={{ fontSize: 11 }}
                                  onClick={() => void handleRemoveSignup(ev.id, s.id)}
                                >
                                  ×
                                </button>
                              ) : null}
                            </span>
                          ))
                        )}
                      </div>
                    </div>
                  ))}
                </div>

                <RaidAssignmentsPanel
                  guildId={props.guildId}
                  eventId={ev.id}
                  instanceName={ev.instanceName}
                  confirmedRoster={ev.signups
                    .filter((s) => s.status === "confirmed")
                    .map((s) => ({
                      characterName: s.characterName,
                      className: s.className,
                      role: s.role,
                    }))}
                  isMember={props.isMember}
                />
              </div>
            );
          })}
        </div>
      )}

      {attendance.length > 0 ? (
        <div className="lf-armory-pvp-card" style={{ marginTop: 14 }}>
          <h4 style={{ margin: "0 0 8px" }}>Attendance %</h4>
          <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
            {attendance.slice(0, 20).map((a) => (
              <span key={a.characterName} className="lf-crafter-skill">
                {a.characterName}: {a.pct}% ({a.confirmed}/{a.total})
              </span>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}
