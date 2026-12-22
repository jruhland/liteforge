import { useEffect, useMemo, useState } from "react";
import { useAccount } from "../contexts/account-context";
import { CharacterAvatar, CharacterPicker } from "./character-picker";
import { ItemPicker } from "./item-picker";
import { DEFAULT_SERVER_BASE, webAuthHeaders } from "../lib/client";
import { ClassSpecNeedsPicker, WeeklyRaidCalendarPicker } from "./recruitment-pickers";

interface RecruitmentPost {
  guildId: number;
  title: string;
  roleTags: string;
  raidTimes: string;
  lootSystem: string;
  description: string;
  isOpen: boolean;
}

interface GuildApplication {
  id: number;
  applicantName: string;
  characterName: string;
  realm: string;
  specNote: string;
  message: string;
  status: string;
  createdAt: number;
}

interface WishlistEntry {
  memberName: string;
  characterName: string;
  itemId: number;
  itemName: string;
  bossName: string;
  priority: string;
  isMine: boolean;
}

interface LootAward {
  id: number;
  itemName: string;
  bossName: string;
  awardedTo: string;
  note: string;
  awardedBy: string;
  awardedAt: number;
}

interface AttendanceEntry {
  id: number;
  raidDate: string;
  playerName: string;
  status: string;
  source: string;
  bossKills: number;
  note: string;
  updatedBy: string;
  updatedAt: number;
}

function authHeaders(extra?: Record<string, string>): Record<string, string> {
  return { ...webAuthHeaders(), ...(extra || {}) };
}

export function GuildOpsPanel(props: {
  guildId: number;
  guildName: string;
  realm: string;
  flavor: string;
  isMember: boolean;
  latestReportCode?: string;
}) {
  const [tab, setTab] = useState<"recruitment" | "wishlist" | "ledger" | "discord">("recruitment");
  const [ledgerAwards, setLedgerAwards] = useState<LootAward[]>([]);
  const [ledgerAttendance, setLedgerAttendance] = useState<AttendanceEntry[]>([]);
  const [ledgerDates, setLedgerDates] = useState<string[]>([]);
  const [ledgerDateFilter, setLedgerDateFilter] = useState("");
  const [attDate, setAttDate] = useState(() => new Date().toISOString().slice(0, 10));
  const [attPlayer, setAttPlayer] = useState("");
  const [attStatus, setAttStatus] = useState<"present" | "bench" | "late" | "absent">("present");
  const [attKills, setAttKills] = useState("0");
  const [attNote, setAttNote] = useState("");
  const [msg, setMsg] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  // Recruitment state
  const [post, setPost] = useState<RecruitmentPost | null>(null);
  const [apps, setApps] = useState<GuildApplication[]>([]);
  const [editingPost, setEditingPost] = useState(false);
  const [pTitle, setPTitle] = useState("");
  const [pRoles, setPRoles] = useState("");
  const [pTimes, setPTimes] = useState("");
  const [pLoot, setPLoot] = useState("");
  const [pDesc, setPDesc] = useState("");
  const [pOpen, setPOpen] = useState(true);

  const [appSpec, setAppSpec] = useState("");
  const [appMsg, setAppMsg] = useState("");
  const {
    isLoaded: myCharsLoaded,
    isAuthed: bnetAuthed,
    characters: myChars,
  } = useAccount();
  const [selectedCharId, setSelectedCharId] = useState<string>("");

  useEffect(() => {
    if (myChars.length > 0 && !selectedCharId) {
      const preferred = myChars.find((c) => c.flavor === props.flavor) ?? myChars[0];
      setSelectedCharId(String(preferred.id));
      setAppSpec([preferred.specName, preferred.className].filter(Boolean).join(" "));
    }
  }, [myChars, props.flavor, selectedCharId]);

  // Wishlist state
  const [wishItems, setWishItems] = useState<WishlistEntry[]>([]);
  const [awards, setAwards] = useState<LootAward[]>([]);
  const [wChar, setWChar] = useState("");
  const [wItem, setWItem] = useState("");
  const [wBoss, setWBoss] = useState("");
  const [wPrio, setWPrio] = useState<"high" | "med" | "low">("high");
  const [aItem, setAItem] = useState("");
  const [aBoss, setABoss] = useState("");
  const [aTo, setATo] = useState("");
  const [aNote, setANote] = useState("");

  // Webhook state
  const [whConfigured, setWhConfigured] = useState(false);
  const [whMasked, setWhMasked] = useState("");
  const [whEnabled, setWhEnabled] = useState(false);
  const [whInput, setWhInput] = useState("");

  async function loadRecruitment() {
    try {
      const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/recruitment`);
      if (r.ok) {
        const d = (await r.json()) as { post?: RecruitmentPost | null };
        setPost(d.post ?? null);
        if (d.post) {
          setPTitle(d.post.title || "");
          setPRoles(d.post.roleTags || "");
          setPTimes(d.post.raidTimes || "");
          setPLoot(d.post.lootSystem || "");
          setPDesc(d.post.description || "");
          setPOpen(Boolean(d.post.isOpen));
        }
      }
      const ar = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/applications`, {
        headers: authHeaders(),
      });
      if (ar.ok) {
        const ad = (await ar.json()) as { applications?: GuildApplication[] };
        setApps(ad.applications || []);
      }
    } catch {
      // Ignore unauthenticated fetch errors
    }
  }

  async function loadWishlist() {
    try {
      const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/wishlist`, {
        headers: authHeaders(),
      });
      if (r.ok) {
        const d = (await r.json()) as { items?: WishlistEntry[]; awards?: LootAward[] };
        setWishItems(d.items || []);
        setAwards(d.awards || []);
      }
    } catch {
      // Ignore transient errors
    }
  }

  async function loadWebhook() {
    if (!props.isMember) return;
    try {
      const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/webhook`, {
        headers: authHeaders(),
      });
      if (r.ok) {
        const d = (await r.json()) as {
          configured?: boolean;
          maskedUrl?: string;
          enabled?: boolean;
        };
        setWhConfigured(Boolean(d.configured));
        setWhMasked(d.maskedUrl || "");
        setWhEnabled(Boolean(d.enabled));
      }
    } catch {
      // Ignore
    }
  }

  useEffect(() => {
    void loadRecruitment();
    void loadWishlist();
    void loadWebhook();
  }, [props.guildId, props.isMember]);

  const wishByBoss = useMemo(() => {
    const map = new Map<string, WishlistEntry[]>();
    for (const it of wishItems) {
      const key = it.bossName || "General";
      const list = map.get(key) || [];
      list.push(it);
      map.set(key, list);
    }
    return Array.from(map.entries());
  }, [wishItems]);

  async function saveRecruitmentPost() {
    setErr(null);
    setMsg(null);
    const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/recruitment`, {
      method: "PUT",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        flavor: props.flavor,
        title: pTitle,
        roleTags: pRoles,
        raidTimes: pTimes,
        lootSystem: pLoot,
        description: pDesc,
        isOpen: pOpen,
      }),
    });
    if (!r.ok) {
      const d = (await r.json().catch(() => ({}))) as { error?: string };
      setErr(d.error || "Failed to save recruitment post.");
      return;
    }
    setEditingPost(false);
    setMsg("Recruitment post updated.");
    await loadRecruitment();
  }

  async function submitApplication() {
    setErr(null);
    setMsg(null);
    const chosen = myChars.find((c) => String(c.id) === selectedCharId);
    if (!chosen) {
      setErr("Connect Battle.net and select an Armory character to apply.");
      return;
    }
    const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/applications`, {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        characterName: chosen.name,
        realm: chosen.realm || props.realm,
        flavor: chosen.flavor || props.flavor,
        specNote: [chosen.specName, chosen.className].filter(Boolean).join(" ") || appSpec,
        message: appMsg,
      }),
    });
    if (!r.ok) {
      const d = (await r.json().catch(() => ({}))) as { error?: string };
      setErr(d.error || "Sign in with Battle.net to apply.");
      return;
    }
    setAppSpec("");
    setAppMsg("");
    setMsg("Application submitted!");
    await loadRecruitment();
  }

  async function decideApp(appId: number, action: "accept" | "decline") {
    setErr(null);
    await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/applications/${appId}/decide`,
      {
        method: "POST",
        headers: authHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ action }),
      },
    );
    await loadRecruitment();
  }

  async function addWishlistItem() {
    setErr(null);
    setMsg(null);
    const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/wishlist`, {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        characterName: wChar,
        itemName: wItem,
        bossName: wBoss || "General",
        priority: wPrio,
      }),
    });
    if (!r.ok) {
      const d = (await r.json().catch(() => ({}))) as { error?: string };
      setErr(d.error || "Join this guild to add wishlist items.");
      return;
    }
    setWItem("");
    setWBoss("");
    setMsg("Added to wishlist.");
    await loadWishlist();
  }

  async function removeWishlistItem(itemName: string) {
    await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/wishlist`, {
      method: "DELETE",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({ itemName }),
    });
    await loadWishlist();
  }

  async function recordAward() {
    setErr(null);
    setMsg(null);
    const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/loot-awards`, {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        itemName: aItem,
        bossName: aBoss,
        awardedTo: aTo,
        note: aNote,
      }),
    });
    if (!r.ok) {
      const d = (await r.json().catch(() => ({}))) as { error?: string };
      setErr(d.error || "Failed to record loot award.");
      return;
    }
    setAItem("");
    setABoss("");
    setATo("");
    setANote("");
    setMsg("Loot award logged.");
    await loadWishlist();
  }

  async function saveWebhook() {
    setErr(null);
    setMsg(null);
    const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/webhook`, {
      method: "PUT",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        discordWebhookUrl: whInput,
        enabled: whEnabled,
      }),
    });
    if (!r.ok) {
      const d = (await r.json().catch(() => ({}))) as { error?: string };
      setErr(d.error || "Failed to save webhook.");
      return;
    }
    const d = (await r.json()) as { configured?: boolean; maskedUrl?: string; enabled?: boolean };
    setWhConfigured(Boolean(d.configured));
    setWhMasked(d.maskedUrl || "");
    setWhEnabled(Boolean(d.enabled));
    setWhInput("");
    setMsg("Discord webhook updated.");
  }

  async function sendWebhookTest() {
    setErr(null);
    setMsg(null);
    const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/webhook/test`, {
      method: "POST",
      headers: authHeaders(),
    });
    if (!r.ok) {
      const d = (await r.json().catch(() => ({}))) as { error?: string };
      setErr(d.error || "Webhook test failed.");
      return;
    }
    setMsg("Test embed sent to Discord!");
  }

  async function loadLedger() {
    if (!props.isMember) return;
    try {
      const res = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/ledger`, {
        headers: authHeaders(),
      });
      if (!res.ok) return;
      const d = (await res.json()) as {
        awards?: LootAward[];
        attendance?: AttendanceEntry[];
        dates?: string[];
      };
      setLedgerAwards(Array.isArray(d.awards) ? d.awards : []);
      setLedgerAttendance(Array.isArray(d.attendance) ? d.attendance : []);
      setLedgerDates(Array.isArray(d.dates) ? d.dates : []);
    } catch {
      // silent
    }
  }

  useEffect(() => {
    if (tab === "ledger" && props.isMember) {
      void loadLedger();
    }
  }, [tab, props.guildId, props.isMember]);

  async function saveAttendanceOverride() {
    setErr(null);
    setMsg(null);
    const res = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${props.guildId}/attendance`, {
      method: "PUT",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        raidDate: attDate.trim(),
        playerName: attPlayer.trim(),
        status: attStatus,
        bossKills: Number(attKills) || 0,
        note: attNote.trim(),
      }),
    });
    const d = (await res.json().catch(() => ({}))) as { error?: string };
    if (!res.ok) {
      setErr(d.error || "Failed saving attendance.");
      return;
    }
    setAttPlayer("");
    setAttNote("");
    setMsg("Saved attendance entry.");
    void loadLedger();
  }

  const filteredAttendance = useMemo(
    () =>
      ledgerDateFilter
        ? ledgerAttendance.filter((a) => a.raidDate === ledgerDateFilter)
        : ledgerAttendance,
    [ledgerAttendance, ledgerDateFilter],
  );

  const recapUrl = props.latestReportCode
    ? `${DEFAULT_SERVER_BASE}/api/v1/og/raid-recap/${encodeURIComponent(props.latestReportCode)}.png`
    : "";

  return (
    <div className="lf-section-card" style={{ marginTop: 18 }}>
      <div className="lf-guides-row-head" style={{ marginBottom: 12, flexWrap: "wrap", gap: 8 }}>
        <div className="lf-guides-spec-tabs">
          <button
            type="button"
            className={`lf-guides-class-pill ${tab === "recruitment" ? "active" : ""}`}
            onClick={() => setTab("recruitment")}
          >
            Recruitment
          </button>
          <button
            type="button"
            className={`lf-guides-class-pill ${tab === "wishlist" ? "active" : ""}`}
            onClick={() => setTab("wishlist")}
          >
            Loot Wishlist ({wishItems.length})
          </button>
          {props.isMember ? (
            <button
              type="button"
              className={`lf-guides-class-pill ${tab === "ledger" ? "active" : ""}`}
              onClick={() => setTab("ledger")}
            >
              Ledger
            </button>
          ) : null}
          <button
            type="button"
            className={`lf-guides-class-pill ${tab === "discord" ? "active" : ""}`}
            onClick={() => setTab("discord")}
          >
            Raid Recap &amp; Discord
          </button>
        </div>
      </div>

      {err ? <div className="lf-armory-empty" style={{ color: "#fca5a5" }}>{err}</div> : null}
      {msg ? <div className="lf-wow-tree-empty-note" style={{ borderRadius: 6, marginBottom: 10 }}>{msg}</div> : null}

      {tab === "recruitment" ? (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {post && !editingPost ? (
            <div className="lf-armory-pvp-card">
              <div className="lf-guides-row-head">
                <div>
                  <h3 style={{ margin: 0 }}>{post.title || `${props.guildName} is Recruiting`}</h3>
                  <span style={{ fontSize: 12, color: "#9ca3af" }}>
                    {post.roleTags ? `Seeking: ${post.roleTags}` : ""}
                    {post.raidTimes ? ` · ${post.raidTimes}` : ""}
                  </span>
                </div>
                {props.isMember ? (
                  <button type="button" className="lf-mini-btn" onClick={() => setEditingPost(true)}>
                    Edit Post
                  </button>
                ) : null}
              </div>
              {post.description ? <p className="meta" style={{ marginBottom: 0 }}>{post.description}</p> : null}
            </div>
          ) : props.isMember ? (
            <div className="lf-armory-pvp-card" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <h4 style={{ margin: 0 }}>Recruitment Post</h4>
              <input className="lf-input" placeholder="Headline (e.g. Semi-hardcore progression)" value={pTitle} onChange={(e) => setPTitle(e.target.value)} />
              <ClassSpecNeedsPicker value={pRoles} onChange={setPRoles} />
              <WeeklyRaidCalendarPicker value={pTimes} onChange={setPTimes} />
              <textarea className="lf-input" rows={3} placeholder="Details & expectations…" value={pDesc} onChange={(e) => setPDesc(e.target.value)} />
              <label style={{ fontSize: 12, color: "#d1d5db", display: "flex", alignItems: "center", gap: 6 }}>
                <input type="checkbox" checked={pOpen} onChange={(e) => setPOpen(e.target.checked)} />
                Open for applications
              </label>
              <div style={{ display: "flex", gap: 8 }}>
                <button type="button" className="lf-btn-primary" onClick={() => void saveRecruitmentPost()}>Save Post</button>
                {post ? <button type="button" className="lf-btn-ghost" onClick={() => setEditingPost(false)}>Cancel</button> : null}
              </div>
            </div>
          ) : (
            <p className="meta">No open recruitment post yet.</p>
          )}

          {/* 1-Click Application Form (Armory Character Selector — requires Battle.net) */}
          <div className="lf-armory-pvp-card" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <h4 style={{ margin: 0 }}>Apply to {props.guildName}</h4>
            {!myCharsLoaded ? (
              <div className="meta">Loading your Armory characters…</div>
            ) : !bnetAuthed ? (
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
                <span className="meta">Connect Battle.net to apply with one of your Armory characters.</span>
                <a
                  href={`/${props.flavor}/armory`}
                  className="lf-btn-primary"
                  style={{ textDecoration: "none" }}
                >
                  Connect Battle.net
                </a>
              </div>
            ) : myChars.length === 0 ? (
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
                <span className="meta">No synced Armory characters found yet.</span>
                <a
                  href={`/${props.flavor}/armory`}
                  className="lf-btn-primary"
                  style={{ textDecoration: "none" }}
                >
                  Sync Characters in Armory
                </a>
              </div>
            ) : (
              <>
                <CharacterPicker
                  ariaLabel="Select Armory character"
                  minWidth={280}
                  value={selectedCharId}
                  onChange={(id) => {
                    setSelectedCharId(id);
                    const c = myChars.find((x) => String(x.id) === id);
                    if (c) {
                      setAppSpec([c.specName, c.className].filter(Boolean).join(" "));
                    }
                  }}
                  placeholder="Select Armory character…"
                  options={myChars.map((c) => ({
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
                <textarea
                  className="lf-input"
                  rows={2}
                  maxLength={500}
                  placeholder="Short blurb (experience, availability, goals)…"
                  value={appMsg}
                  onChange={(e) => setAppMsg(e.target.value)}
                />
                <div>
                  <button
                    type="button"
                    className="lf-btn-primary"
                    disabled={!selectedCharId}
                    onClick={() => void submitApplication()}
                  >
                    Submit Application
                  </button>
                </div>
              </>
            )}
          </div>

          {apps.length > 0 ? (
            <div className="lf-armory-pvp-card">
              <h4 style={{ margin: "0 0 8px" }}>Applications ({apps.length})</h4>
              <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                {apps.map((a) => (
                  <div key={a.id} style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8, flexWrap: "wrap", borderBottom: "1px solid rgba(148,163,184,0.14)", paddingBottom: 8 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                      <CharacterAvatar name={a.characterName} size={30} />
                      <div>
                        <a
                          href={`/${props.flavor}/armory/character/${encodeURIComponent(a.realm || props.realm)}/${encodeURIComponent(a.characterName)}`}
                          style={{ fontWeight: 700, textDecoration: "none", color: "#e5e7eb" }}
                        >
                          {a.characterName}
                        </a>
                        {a.specNote ? <span style={{ color: "#9ca3af" }}> · {a.specNote}</span> : null}
                        <span className="lf-crafter-skill" style={{ marginLeft: 8 }}>{a.status}</span>
                        {a.message ? <div className="meta">{a.message}</div> : null}
                      </div>
                    </div>
                    {props.isMember && a.status === "pending" ? (
                      <div style={{ display: "flex", gap: 6 }}>
                        <button type="button" className="lf-mini-btn" onClick={() => void decideApp(a.id, "accept")}>Accept</button>
                        <button type="button" className="lf-mini-btn" onClick={() => void decideApp(a.id, "decline")}>Decline</button>
                      </div>
                    ) : null}
                  </div>
                ))}
              </div>
            </div>
          ) : null}
        </div>
      ) : tab === "wishlist" ? (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {props.isMember ? (
            <div className="lf-armory-pvp-card" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <h4 style={{ margin: 0 }}>Pin Target Upgrade</h4>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                {myChars.length > 0 ? (
                  <CharacterPicker
                    ariaLabel="Select Armory character"
                    minWidth={240}
                    value={wChar}
                    onChange={(val) => setWChar(val)}
                    placeholder="Character…"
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
                  <input className="lf-input" placeholder="Character name" value={wChar} onChange={(e) => setWChar(e.target.value)} />
                )}
                <ItemPicker
                  flavor={props.flavor}
                  value={wItem}
                  minWidth={210}
                  placeholder="Search Codex item…"
                  ariaLabel="Search Wishlist item"
                  onChange={(name) => setWItem(name)}
                />
                <input className="lf-input" placeholder="Boss name (e.g. Onyxia)" value={wBoss} onChange={(e) => setWBoss(e.target.value)} />
                <select className="lf-input" value={wPrio} onChange={(e) => setWPrio(e.target.value as "high" | "med" | "low")}>
                  <option value="high">High / BiS</option>
                  <option value="med">Medium</option>
                  <option value="low">Low / OS</option>
                </select>
                <button type="button" className="lf-btn-primary" onClick={() => void addWishlistItem()}>Add</button>
              </div>
            </div>
          ) : null}

          {wishByBoss.length === 0 ? (
            <p className="meta">No wishlist items pinned yet.</p>
          ) : (
            wishByBoss.map(([boss, list]) => (
              <div key={boss} className="lf-armory-pvp-card">
                <h4 style={{ margin: "0 0 8px" }}>{boss} ({list.length})</h4>
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                  {list.map((it) => (
                    <div key={`${it.memberName}:${it.itemName}`} style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
                      <span>
                        <strong>{it.itemName}</strong> · {it.characterName || it.memberName}
                        <span className="lf-crafter-skill" style={{ marginLeft: 8 }}>{it.priority}</span>
                      </span>
                      {it.isMine ? (
                        <button type="button" className="lf-mini-btn" onClick={() => void removeWishlistItem(it.itemName)}>Remove</button>
                      ) : null}
                    </div>
                  ))}
                </div>
              </div>
            ))
          )}

          {props.isMember ? (
            <div className="lf-armory-pvp-card" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <h4 style={{ margin: 0 }}>Log Loot Award</h4>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <input className="lf-input" placeholder="Item name" value={aItem} onChange={(e) => setAItem(e.target.value)} />
                <input className="lf-input" placeholder="Boss" value={aBoss} onChange={(e) => setABoss(e.target.value)} />
                <input className="lf-input" placeholder="Awarded to" value={aTo} onChange={(e) => setATo(e.target.value)} />
                <input className="lf-input" placeholder="Note (optional)" value={aNote} onChange={(e) => setANote(e.target.value)} />
                <button type="button" className="lf-btn-primary" onClick={() => void recordAward()}>Log Award</button>
              </div>
            </div>
          ) : null}

          {awards.length > 0 ? (
            <div className="lf-armory-pvp-card">
              <h4 style={{ margin: "0 0 8px" }}>Recent Loot Awards</h4>
              {awards.map((a) => (
                <div key={a.id} className="meta" style={{ padding: "4px 0", borderBottom: "1px solid rgba(148,163,184,0.12)" }}>
                  <strong>{a.itemName}</strong> → <strong>{a.awardedTo}</strong>
                  {a.bossName ? ` (${a.bossName})` : ""}
                  {a.note ? ` · ${a.note}` : ""}
                </div>
              ))}
            </div>
          ) : null}
        </div>
      ) : tab === "ledger" ? (
        <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          <div className="lf-armory-pvp-card" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <div className="lf-guides-row-head" style={{ flexWrap: "wrap", gap: 8 }}>
              <h4 style={{ margin: 0 }}>Attendance Ledger ({filteredAttendance.length})</h4>
              <select
                className="lf-input"
                style={{ maxWidth: 180 }}
                value={ledgerDateFilter}
                onChange={(e) => setLedgerDateFilter(e.target.value)}
              >
                <option value="">All Raid Dates</option>
                {ledgerDates.map((dt) => (
                  <option key={dt} value={dt}>{dt}</option>
                ))}
              </select>
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(120px, 1fr))", gap: 6 }}>
              <input
                type="date"
                className="lf-input"
                value={attDate}
                onChange={(e) => setAttDate(e.target.value)}
              />
              <input
                type="text"
                className="lf-input"
                placeholder="Player name"
                value={attPlayer}
                onChange={(e) => setAttPlayer(e.target.value)}
              />
              <select
                className="lf-input"
                value={attStatus}
                onChange={(e) => setAttStatus(e.target.value as "present" | "bench" | "late" | "absent")}
              >
                <option value="present">present</option>
                <option value="bench">bench</option>
                <option value="late">late</option>
                <option value="absent">absent</option>
              </select>
              <input
                type="number"
                min={0}
                className="lf-input"
                placeholder="Boss kills"
                value={attKills}
                onChange={(e) => setAttKills(e.target.value)}
              />
              <input
                type="text"
                className="lf-input"
                placeholder="Note (optional)"
                value={attNote}
                onChange={(e) => setAttNote(e.target.value)}
              />
              <button
                type="button"
                className="lf-btn-primary"
                onClick={() => void saveAttendanceOverride()}
              >
                Save / Override
              </button>
            </div>
            {filteredAttendance.length === 0 ? (
              <p className="meta" style={{ margin: "4px 0 0" }}>
                No attendance records yet. Log kills or add an entry above.
              </p>
            ) : (
              <table className="lf-data-table">
                <thead>
                  <tr>
                    <th>Date</th>
                    <th>Player</th>
                    <th>Status</th>
                    <th>Source</th>
                    <th>Kills</th>
                    <th>Note</th>
                    <th>Updated By</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredAttendance.map((row) => (
                    <tr key={row.id}>
                      <td>{row.raidDate}</td>
                      <td><strong>{row.playerName}</strong></td>
                      <td>{row.status}</td>
                      <td className="meta">{row.source}</td>
                      <td>{row.bossKills}</td>
                      <td className="meta">{row.note || "—"}</td>
                      <td className="meta">{row.updatedBy || "—"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>

          <div className="lf-armory-pvp-card">
            <h4 style={{ margin: "0 0 8px" }}>Loot Awarded Ledger ({ledgerAwards.length})</h4>
            {ledgerAwards.length === 0 ? (
              <p className="meta" style={{ margin: 0 }}>
                No loot awards recorded yet.
              </p>
            ) : (
              <table className="lf-data-table">
                <thead>
                  <tr>
                    <th>Date</th>
                    <th>Item</th>
                    <th>Boss</th>
                    <th>Recipient</th>
                    <th>Note</th>
                    <th>Recorded By</th>
                  </tr>
                </thead>
                <tbody>
                  {ledgerAwards.map((aw) => (
                    <tr key={aw.id}>
                      <td className="meta">
                        {new Date(aw.awardedAt * 1000).toISOString().slice(0, 10)}
                      </td>
                      <td><strong>{aw.itemName}</strong></td>
                      <td className="meta">{aw.bossName || "—"}</td>
                      <td>{aw.awardedTo}</td>
                      <td className="meta">{aw.note || "—"}</td>
                      <td className="meta">{aw.awardedBy || "—"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </div>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {recapUrl ? (
            <div className="lf-armory-pvp-card">
              <h4 style={{ margin: "0 0 8px" }}>Latest Raid Recap Card</h4>
              <img
                src={recapUrl}
                alt="Raid Recap Card"
                style={{ width: "100%", maxWidth: 640, borderRadius: 8, border: "1px solid rgba(148,163,184,0.22)" }}
              />
              <div style={{ marginTop: 8 }}>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => {
                    void navigator.clipboard?.writeText(recapUrl);
                    setMsg("Recap card URL copied!");
                  }}
                >
                  Copy Recap PNG URL
                </button>
              </div>
            </div>
          ) : (
            <p className="meta">Upload a raid log for this guild to generate a shareable Raid Recap PNG card.</p>
          )}

          {props.isMember ? (
            <div className="lf-armory-pvp-card" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <h4 style={{ margin: 0 }}>Discord Webhook</h4>
              {whConfigured ? (
                <span className="meta">Current webhook: <code>{whMasked}</code></span>
              ) : null}
              <input
                type="url"
                className="lf-input"
                placeholder="https://discord.com/api/webhooks/..."
                value={whInput}
                onChange={(e) => setWhInput(e.target.value)}
              />
              <label style={{ fontSize: 12, color: "#d1d5db", display: "flex", alignItems: "center", gap: 6 }}>
                <input type="checkbox" checked={whEnabled} onChange={(e) => setWhEnabled(e.target.checked)} />
                Enable Discord raid recap posts
              </label>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <button type="button" className="lf-btn-primary" onClick={() => void saveWebhook()}>Save Webhook</button>
                {whConfigured ? (
                  <button type="button" className="lf-mini-btn" onClick={() => void sendWebhookTest()}>Send Test Embed</button>
                ) : null}
              </div>
            </div>
          ) : null}
        </div>
      )}
    </div>
  );
}
