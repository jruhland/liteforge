import { useEffect, useMemo, useState } from "react";
import { useAccount } from "./AccountContext";
import { CharacterPicker } from "./CharacterPicker";
import { DEFAULT_SERVER_BASE, sharedClient, webAuthHeaders } from "./client";
import type { CodexSearchHit } from "./types";

interface PublicRaid {
  eventId: number;
  guildId: number;
  guildName: string;
  guildSlug: string;
  guildFaction: string;
  flavor: string;
  ruleset: string;
  realm: string;
  teamName: string;
  title: string;
  instanceName: string;
  startsAt: number;
  maxSize: number;
  lootRule: string;
  lootNotes: string;
  discordSynced: boolean;
  tanksConfirmed: number;
  healersConfirmed: number;
  dpsConfirmed: number;
}

const LOOT_RULE_LABELS: Record<string, string> = {
  ms_os: "MS > OS",
  sr: "Soft Reserve (SR)",
  plus_one: "+1",
  loot_council: "Loot Council",
  none: "Not Set",
};

export function PublicRaidFinderView({
  flavor,
  onOpenGuild,
}: {
  flavor: string;
  onOpenGuild: (slug: string) => void;
}) {
  const { isAuthed, characters: myChars } = useAccount();
  const [raids, setRaids] = useState<PublicRaid[]>([]);
  const [instances, setInstances] = useState<Array<{ name: string; maxPlayers: number }>>([]);
  const [instFilter, setInstFilter] = useState("");
  const [lootFilter, setLootFilter] = useState("all");
  const [roleFilter, setRoleFilter] = useState<"all" | "tank" | "healer" | "dps">("all");
  const [loading, setLoading] = useState(true);

  // 1-click RSVP state
  const [activeRaidId, setActiveRaidId] = useState<number | null>(null);
  const [rChar, setRChar] = useState("");
  const [rRole, setRRole] = useState<"tank" | "healer" | "dps">("dps");
  const [rSr, setRSr] = useState("");
  const [rSrItemId, setRSrItemId] = useState(0);
  const [srHits, setSrHits] = useState<CodexSearchHit[]>([]);
  const [msg, setMsg] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  async function loadRaids() {
    setLoading(true);
    try {
      const qs = new URLSearchParams({ flavor });
      if (instFilter) qs.set("instance", instFilter);
      if (lootFilter && lootFilter !== "all") qs.set("loot_rule", lootFilter);
      const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/raids/public?${qs.toString()}`);
      if (r.ok) {
        const d = (await r.json()) as { raids?: PublicRaid[] };
        setRaids(Array.isArray(d.raids) ? d.raids : []);
      }
    } catch {
      // Ignore network errors
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void loadRaids();
  }, [flavor, instFilter, lootFilter]);

  useEffect(() => {
    void fetch(`${DEFAULT_SERVER_BASE}/api/v1/db/raid-instances?flavor=${encodeURIComponent(flavor)}`)
      .then((r) => (r.ok ? r.json() : { instances: [] }))
      .then((d: { instances?: Array<{ name: string; maxPlayers: number }> }) => {
        setInstances(Array.isArray(d.instances) ? d.instances : []);
      })
      .catch(() => {});
  }, [flavor]);

  useEffect(() => {
    if (activeRaidId === null || rSr.trim().length < 2) {
      setSrHits([]);
      return;
    }
    const timer = setTimeout(() => {
      void sharedClient
        .searchCodex({ flavor, q: rSr.trim(), kind: "item", limit: 6 })
        .then((res) => setSrHits(res.results || []))
        .catch(() => setSrHits([]));
    }, 180);
    return () => clearTimeout(timer);
  }, [rSr, activeRaidId, flavor]);

  const visibleRaids = useMemo(() => {
    if (roleFilter === "all") return raids;
    return raids.filter((r) => {
      const total = r.tanksConfirmed + r.healersConfirmed + r.dpsConfirmed;
      if (total >= r.maxSize) return false;
      if (roleFilter === "tank") return r.tanksConfirmed < Math.max(2, Math.round(r.maxSize * 0.1));
      if (roleFilter === "healer") return r.healersConfirmed < Math.max(4, Math.round(r.maxSize * 0.22));
      return total < r.maxSize;
    });
  }, [raids, roleFilter]);

  async function submitRsvp(raid: PublicRaid) {
    setErr(null);
    setMsg(null);
    const chosen = myChars.find((c) => c.name === rChar);
    if (!chosen) {
      setErr("Connect Battle.net and select an Armory character to RSVP.");
      return;
    }
    const r = await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/guilds/${raid.guildId}/raid-events/${raid.eventId}/signups`,
      {
        method: "POST",
        headers: { ...webAuthHeaders(), "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify({
          characterName: chosen.name,
          className: chosen.className,
          role: rRole,
          status: "confirmed",
          isPug: true,
          srItem: rSr,
          srItemId: rSrItemId,
        }),
      },
    );
    if (!r.ok) {
      const d = (await r.json().catch(() => ({}))) as { error?: string };
      setErr(d.error || "Sign in with Battle.net to join this raid.");
      return;
    }
    setActiveRaidId(null);
    setRSr("");
    setRSrItemId(0);
    setMsg(`Signed up ${chosen.name} for ${raid.title}!`);
    await loadRaids();
  }

  return (
    <div className="lf-page-container" style={{ maxWidth: 1120, margin: "0 auto", padding: "18px 16px" }}>
      <div className="lf-section-card" style={{ marginBottom: 14 }}>
        <div className="lf-guides-row-head" style={{ flexWrap: "wrap", gap: 10 }}>
          <div>
            <h1 style={{ margin: 0, fontSize: 22 }}>Public PUG Raid Finder</h1>
            <p className="meta" style={{ margin: "4px 0 0" }}>
              Browse open raids, check Tank/Healer/DPS needs, lock your Codex Soft Reserve, and sync straight to Discord.
            </p>
          </div>
          <a href={`/${flavor}/guilds`} className="lf-btn-ghost" style={{ textDecoration: "none" }}>
            ← Guild Hub
          </a>
        </div>

        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginTop: 14, alignItems: "center" }}>
          <select
            className="lf-input"
            aria-label="Filter by raid instance"
            value={instFilter}
            onChange={(e) => setInstFilter(e.target.value)}
          >
            <option value="">All Instances</option>
            {instances.map((i) => (
              <option key={i.name} value={i.name}>
                {i.name} ({i.maxPlayers})
              </option>
            ))}
          </select>

          <select
            className="lf-input"
            aria-label="Filter by loot rule"
            value={lootFilter}
            onChange={(e) => setLootFilter(e.target.value)}
          >
            <option value="all">All Loot Rules</option>
            {Object.entries(LOOT_RULE_LABELS).map(([k, lbl]) => (
              <option key={k} value={k}>
                {lbl}
              </option>
            ))}
          </select>

          <div className="lf-kind-pills">
            {(["all", "tank", "healer", "dps"] as const).map((role) => (
              <button
                key={role}
                type="button"
                className={roleFilter === role ? "active" : ""}
                onClick={() => setRoleFilter(role)}
              >
                {role === "all" ? "All Roles" : `Needs ${role.toUpperCase()}`}
              </button>
            ))}
          </div>
        </div>
      </div>

      {err ? <div className="lf-armory-empty" style={{ color: "#fca5a5", marginBottom: 10 }}>{err}</div> : null}
      {msg ? <div className="lf-wow-tree-empty-note" style={{ borderRadius: 6, marginBottom: 10 }}>{msg}</div> : null}

      {loading ? (
        <div className="lf-section-card meta">Loading open raids…</div>
      ) : visibleRaids.length === 0 ? (
        <div className="lf-section-card meta">
          No open PUG raids match your filters yet. Guild officers can publish one by checking{" "}
          <strong>Allow PUG fills</strong> in Raid Events.
        </div>
      ) : (
        <div style={{ display: "grid", gap: 10 }}>
          {visibleRaids.map((raid) => {
            const total = raid.tanksConfirmed + raid.healersConfirmed + raid.dpsConfirmed;
            const isOpen = activeRaidId === raid.eventId;
            return (
              <div key={raid.eventId} className="lf-section-card" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                <div className="lf-guides-row-head" style={{ flexWrap: "wrap", gap: 8 }}>
                  <div>
                    <h3 style={{ margin: 0 }}>
                      {raid.title}
                      {raid.teamName ? <span style={{ color: "#d4a853" }}> · {raid.teamName}</span> : null}
                    </h3>
                    <div className="meta">
                      <button
                        type="button"
                        className="lf-text-link"
                        style={{ padding: 0 }}
                        onClick={() => onOpenGuild(raid.guildSlug)}
                      >
                        &lt;{raid.guildName}&gt;
                      </button>{" "}
                      · {raid.instanceName} · {new Date(raid.startsAt * 1000).toLocaleString()}
                      {raid.discordSynced ? " · Discord synced" : ""}
                    </div>
                  </div>
                  <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
                    <span className="lf-atlas-custom-pill">
                      {LOOT_RULE_LABELS[raid.lootRule] || raid.lootRule}
                    </span>
                    <span className="meta" style={{ fontWeight: 700 }}>
                      {total}/{raid.maxSize} · T:{raid.tanksConfirmed} H:{raid.healersConfirmed} D:{raid.dpsConfirmed}
                    </span>
                    <button
                      type="button"
                      className="lf-btn-primary"
                      onClick={() => setActiveRaidId(isOpen ? null : raid.eventId)}
                    >
                      {isOpen ? "Close" : "Join Raid"}
                    </button>
                  </div>
                </div>

                {raid.lootNotes ? <div className="meta">{raid.lootNotes}</div> : null}

                {isOpen ? (
                  <div style={{ padding: 10, borderRadius: 8, background: "rgba(0,0,0,0.28)", display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
                    {!isAuthed || myChars.length === 0 ? (
                      <a href={`/${flavor}/armory`} className="lf-btn-primary" style={{ textDecoration: "none" }}>
                        Connect Battle.net &amp; Sync Characters to RSVP
                      </a>
                    ) : (
                      <>
                        <CharacterPicker
                          ariaLabel="Select Armory character"
                          minWidth={250}
                          value={rChar}
                          onChange={(val) => setRChar(val)}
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
                        <select
                          className="lf-input"
                          aria-label="Select role"
                          value={rRole}
                          onChange={(e) => setRRole(e.target.value as "tank" | "healer" | "dps")}
                        >
                          <option value="tank">Tank</option>
                          <option value="healer">Healer</option>
                          <option value="dps">DPS</option>
                        </select>
                        {raid.lootRule === "sr" ? (
                          <div style={{ position: "relative", minWidth: 210 }}>
                            <input
                              className="lf-input"
                              placeholder="Search Codex for SR item…"
                              value={rSr}
                              onChange={(e) => {
                                setRSr(e.target.value);
                                setRSrItemId(0);
                              }}
                            />
                            {srHits.length > 0 ? (
                              <div
                                style={{
                                  position: "absolute",
                                  left: 0,
                                  right: 0,
                                  top: "100%",
                                  zIndex: 30,
                                  background: "#0f172a",
                                  border: "1px solid rgba(212,168,83,0.45)",
                                  borderRadius: 6,
                                  overflow: "hidden",
                                }}
                              >
                                {srHits.map((hit) => (
                                  <button
                                    key={hit.id}
                                    type="button"
                                    style={{
                                      display: "block",
                                      width: "100%",
                                      textAlign: "left",
                                      padding: "6px 8px",
                                      fontSize: 12,
                                      background: "transparent",
                                      border: "none",
                                      color: "#f3f4f6",
                                      cursor: "pointer",
                                    }}
                                    onClick={() => {
                                      setRSr(hit.name);
                                      setRSrItemId(hit.id);
                                      setSrHits([]);
                                    }}
                                  >
                                    {hit.name}
                                  </button>
                                ))}
                              </div>
                            ) : null}
                          </div>
                        ) : null}
                        <button type="button" className="lf-btn-primary" onClick={() => void submitRsvp(raid)}>
                          Confirm RSVP
                        </button>
                      </>
                    )}
                  </div>
                ) : null}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
