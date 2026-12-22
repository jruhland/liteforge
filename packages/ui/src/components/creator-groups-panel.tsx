import { useEffect, useState } from "react";
import { useAccount } from "../contexts/account-context";
import { DEFAULT_SERVER_BASE, webAuthHeaders } from "../lib/client";
import { GAME_FLAVORS } from "../lib/flavors";
import { WOW_CLASS_SPECS } from "./recruitment-pickers";

interface GroupItem {
  id: number;
  name: string;
  slug: string;
  realm: string;
  ruleset: string;
  flavor: string;
  kind: string;
  source: string;
  visibility: string;
  role: string;
  memberCount: number;
  inviteCode?: string;
}

export function CreatorGroupsPanel({ flavor }: { flavor: string }) {
  const { isAuthed } = useAccount();
  const [groups, setGroups] = useState<GroupItem[]>([]);
  const [showCreate, setShowCreate] = useState(false);
  const [gName, setGName] = useState("");
  const [gKind, setGKind] = useState<"creator" | "custom">("creator");
  const [gVis, setGVis] = useState<"public" | "invite_only" | "paid">("invite_only");
  const [gFlavor, setGFlavor] = useState(flavor);
  const [gRuleset, setGRuleset] = useState("pvp");
  const [publishingGroupId, setPublishingGroupId] = useState<number | null>(null);
  const [sKind, setSKind] = useState("weakaura");
  const [sClass, setSClass] = useState("Warrior");
  const [sTitle, setSTitle] = useState("");
  const [sBody, setSBody] = useState("");
  const [msg, setMsg] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  async function loadGroups() {
    if (!isAuthed) return;
    try {
      const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/groups`, {
        headers: webAuthHeaders(),
        credentials: "include",
      });
      if (r.ok) {
        const d = (await r.json()) as { groups?: GroupItem[] };
        setGroups(
          (Array.isArray(d.groups) ? d.groups : []).filter((g) => g.kind !== "guild"),
        );
      }
    } catch {
      // Ignore
    }
  }

  useEffect(() => {
    void loadGroups();
  }, [isAuthed]);

  async function handleCreate() {
    setErr(null);
    setMsg(null);
    const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/groups`, {
      method: "POST",
      headers: { ...webAuthHeaders(), "Content-Type": "application/json" },
      credentials: "include",
      body: JSON.stringify({
        name: gName,
        kind: gKind,
        visibility: gVis,
        flavor: gFlavor,
        ruleset: gFlavor === "forever" ? gRuleset : "default",
      }),
    });
    const d = (await r.json().catch(() => ({}))) as { error?: string };
    if (!r.ok) {
      setErr(d.error || "Could not create group.");
      return;
    }
    setGName("");
    setShowCreate(false);
    setMsg("Group created!");
    await loadGroups();
  }

  async function handlePublishString(groupId: number) {
    setErr(null);
    setMsg(null);
    const group = groups.find((g) => g.id === groupId);
    const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/strings`, {
      method: "POST",
      headers: { ...webAuthHeaders(), "Content-Type": "application/json" },
      credentials: "include",
      body: JSON.stringify({
        flavor: group?.flavor || flavor,
        className: sClass,
        kind: sKind,
        title: sTitle,
        bodyText: sBody,
        visibility: group?.visibility === "paid" ? "paid" : "invite_only",
        groupId,
      }),
    });
    const d = (await r.json().catch(() => ({}))) as { error?: string };
    if (!r.ok) {
      setErr(d.error || "Could not publish string.");
      return;
    }
    setSTitle("");
    setSBody("");
    setPublishingGroupId(null);
    setMsg("Gated string published to group!");
  }

  if (!isAuthed) return null;

  return (
    <div className="lf-section-card" style={{ marginTop: 14 }}>
      <div className="lf-guides-row-head" style={{ flexWrap: "wrap", gap: 8 }}>
        <div>
          <h3 style={{ margin: 0 }}>Creator &amp; Custom Groups ({groups.length})</h3>
          <span className="meta">
            In-game guilds auto-sync from your characters. Create special groups here for private or paid addon/UI string distribution.
          </span>
        </div>
        <button
          type="button"
          className="lf-btn-primary"
          onClick={() => setShowCreate((v) => !v)}
        >
          {showCreate ? "Close" : "+ New Group"}
        </button>
      </div>

      {err ? <div className="lf-armory-empty" style={{ color: "#fca5a5", marginTop: 8 }}>{err}</div> : null}
      {msg ? <div className="lf-wow-tree-empty-note" style={{ borderRadius: 6, marginTop: 8 }}>{msg}</div> : null}

      {showCreate ? (
        <div
          className="lf-armory-pvp-card"
          style={{ marginTop: 10, display: "flex", flexDirection: "column", gap: 8 }}
        >
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <input
              className="lf-input"
              placeholder="Group name"
              value={gName}
              onChange={(e) => setGName(e.target.value)}
            />
            <select
              className="lf-input"
              aria-label="Group type"
              value={gKind}
              onChange={(e) => setGKind(e.target.value as "creator" | "custom")}
            >
              <option value="creator">Creator Group</option>
              <option value="custom">Custom Group</option>
            </select>
            <select
              className="lf-input"
              aria-label="Group visibility"
              value={gVis}
              onChange={(e) => setGVis(e.target.value as "public" | "invite_only" | "paid")}
            >
              <option value="public">Public</option>
              <option value="invite_only">Invite-Only</option>
              <option value="paid">Paid / Supporter</option>
            </select>
            <select
              className="lf-input"
              aria-label="Edition"
              value={gFlavor}
              onChange={(e) => setGFlavor(e.target.value)}
            >
              {GAME_FLAVORS.map((f) => (
                <option key={f.id} value={f.id}>
                  {f.shortLabel}
                </option>
              ))}
            </select>
            {gFlavor === "forever" ? (
              <select
                className="lf-input"
                aria-label="Ruleset"
                value={gRuleset}
                onChange={(e) => setGRuleset(e.target.value)}
              >
                <option value="pvp">PvP</option>
                <option value="pve">Normal</option>
                <option value="hardcore">Hardcore</option>
                <option value="roleplay">Roleplay</option>
                <option value="roleplay-pvp">RP-PvP</option>
              </select>
            ) : null}
            <button type="button" className="lf-btn-primary" onClick={() => void handleCreate()}>
              Create
            </button>
          </div>
        </div>
      ) : null}

      {groups.length > 0 ? (
        <div style={{ display: "grid", gap: 8, marginTop: 10 }}>
          {groups.map((g) => (
            <div key={g.id} className="lf-armory-pvp-card">
              <div className="lf-guides-row-head" style={{ flexWrap: "wrap", gap: 8 }}>
                <div>
                  <strong>{g.name}</strong>{" "}
                  <span className="lf-atlas-custom-pill">{g.kind}</span>{" "}
                  <span className="lf-atlas-custom-pill">{g.visibility}</span>
                  <div className="meta">
                    {g.memberCount} members
                    {g.inviteCode ? ` · Invite: ${g.inviteCode}` : ""}
                  </div>
                </div>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() =>
                    setPublishingGroupId(publishingGroupId === g.id ? null : g.id)
                  }
                >
                  {publishingGroupId === g.id ? "Close" : "Publish String"}
                </button>
              </div>
              {publishingGroupId === g.id ? (
                <div style={{ marginTop: 8, display: "grid", gap: 6 }}>
                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                    <select className="lf-input" value={sKind} onChange={(e) => setSKind(e.target.value)}>
                      <option value="weakaura">WeakAura</option>
                      <option value="macro">Macro</option>
                      <option value="plater">Plater</option>
                      <option value="elvui">ElvUI</option>
                      <option value="mrt">MRT Note</option>
                    </select>
                    <select className="lf-input" value={sClass} onChange={(e) => setSClass(e.target.value)}>
                      {WOW_CLASS_SPECS.map((c) => (
                        <option key={c.name} value={c.name}>
                          {c.name}
                        </option>
                      ))}
                    </select>
                    <input
                      className="lf-input"
                      placeholder="String title"
                      value={sTitle}
                      onChange={(e) => setSTitle(e.target.value)}
                      style={{ flex: 1, minWidth: 160 }}
                    />
                  </div>
                  <textarea
                    className="lf-input"
                    rows={3}
                    placeholder="Paste WeakAura / Macro / Plater / ElvUI / MRT string…"
                    value={sBody}
                    onChange={(e) => setSBody(e.target.value)}
                  />
                  <div>
                    <button
                      type="button"
                      className="lf-btn-primary"
                      onClick={() => void handlePublishString(g.id)}
                    >
                      Publish to {g.name}
                    </button>
                  </div>
                </div>
              ) : null}
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}
