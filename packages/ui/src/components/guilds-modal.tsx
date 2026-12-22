import { useEffect, useState, type FormEvent } from "react";
import { CheckIcon, CopyIcon, ShieldIcon, TrashIcon, UserIcon } from "./icons";
import { sharedClient } from "../lib/client";
import { flavorToSlug, GAME_FLAVORS, getFlavorInfo } from "../lib/flavors";
import type { LiteForgeGuild, SharedAuthUser } from "../lib/types";

export interface GuildsModalProps {
  open: boolean;
  onClose: () => void;
  activeFlavor: string;
  authUser: SharedAuthUser | null;
  loginUrl?: string;
  onRequestDesktopLogin?: () => void;
  onGuildsChanged?: (guilds: LiteForgeGuild[]) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

export function GuildsModal(props: GuildsModalProps) {
  const [guilds, setGuilds] = useState<LiteForgeGuild[]>([]);
  const [loading, setLoading] = useState(false);
  const [name, setName] = useState("");
  const [realm, setRealm] = useState("Forever");
  const [flavor, setFlavor] = useState(props.activeFlavor || "forever");
  const [faction, setFaction] = useState("all");
  const [inviteInput, setInviteInput] = useState("");
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);

  async function refresh() {
    if (!props.authUser) {
      setGuilds([]);
      return;
    }
    setLoading(true);
    try {
      const list = await sharedClient.listMyGuilds();
      setGuilds(list);
      props.onGuildsChanged?.(list);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    if (!props.open) return;
    setFlavor(props.activeFlavor || "forever");
    void refresh();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") props.onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [props.open, props.authUser?.id]);

  if (!props.open) return null;

  async function handleCreate(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (!name.trim()) return;
    setBusy(true);
    try {
      const created = await sharedClient.createGuild({
        name: name.trim(),
        realm: realm.trim() || "Forever",
        flavor,
        faction,
      });
      setName("");
      props.showToast?.(`Created guild <${created.name}>!`);
      await refresh();
    } catch (err) {
      props.showToast?.(String(err), true);
    } finally {
      setBusy(false);
    }
  }

  async function handleJoin(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (!inviteInput.trim()) return;
    setBusy(true);
    try {
      const joined = await sharedClient.joinGuild(inviteInput.trim());
      setInviteInput("");
      props.showToast?.(`Joined guild <${joined.name}>!`);
      await refresh();
    } catch (err) {
      props.showToast?.(String(err), true);
    } finally {
      setBusy(false);
    }
  }

  async function handleLeave(g: LiteForgeGuild) {
    const promptMsg =
      g.role === "owner"
        ? `Disband guild <${g.name}>? Guild-shared logs and packs will no longer be accessible to members.`
        : `Leave guild <${g.name}>?`;
    if (!confirm(promptMsg)) return;
    setBusy(true);
    try {
      await sharedClient.leaveGuild(g.id);
      props.showToast?.(
        g.role === "owner" ? `Disbanded <${g.name}>.` : `Left <${g.name}>.`,
      );
      await refresh();
    } catch (err) {
      props.showToast?.(String(err), true);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="lf-modal-backdrop" onClick={props.onClose}>
      <div
        className="lf-modal-card"
        onClick={(e) => e.stopPropagation()}
      >
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            marginBottom: "14px",
          }}
        >
          <h3 style={{ margin: 0, display: "flex", alignItems: "center", gap: "8px" }}>
            <ShieldIcon />
            <span>My Guilds &amp; Private Sharing</span>
          </h3>
          <button type="button" className="lf-mini-btn" onClick={props.onClose}>
            Close
          </button>
        </div>

        <p className="meta" style={{ marginTop: 0, marginBottom: "16px", lineHeight: 1.5 }}>
          Share raid combat logs, mandatory raid addon stacks, and leveling routes
          exclusively with your guildmates — or keep uploads completely private.
        </p>

        {!props.authUser ? (
          <div className="lf-section-card" style={{ textAlign: "center", padding: "24px" }}>
            <p style={{ margin: "0 0 12px" }}>
              Sign in with Battle.net to create or join a guild.
            </p>
            {props.loginUrl ? (
              <a
                href={props.loginUrl}
                className="lf-top-signin-btn"
                style={{ display: "inline-flex", textDecoration: "none" }}
              >
                <UserIcon />
                <span>Sign In with Battle.net</span>
              </a>
            ) : (
              <button
                type="button"
                className="lf-top-signin-btn"
                onClick={props.onRequestDesktopLogin}
              >
                <UserIcon />
                <span>Sign In with Battle.net</span>
              </button>
            )}
          </div>
        ) : (
          <>
            <div style={{ marginBottom: "18px" }}>
              <div
                style={{
                  fontSize: "11.5px",
                  fontWeight: 700,
                  textTransform: "uppercase",
                  letterSpacing: "0.05em",
                  color: "var(--muted)",
                  marginBottom: "8px",
                }}
              >
                Your Guilds ({guilds.length})
              </div>
              {loading ? (
                <div className="meta">Loading guilds…</div>
              ) : guilds.length === 0 ? (
                <div className="lf-section-card" style={{ padding: "14px", color: "var(--muted)" }}>
                  You aren’t in any LiteForge guilds yet. Join with an invite code or
                  create your guild below.
                </div>
              ) : (
                <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
                  {guilds.map((g) => (
                    <div
                      key={g.id}
                      className="lf-section-card"
                      style={{
                        padding: "12px 14px",
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "center",
                        gap: "10px",
                        flexWrap: "wrap",
                      }}
                    >
                      <div>
                        <div style={{ fontWeight: 700, fontSize: "14px" }}>
                          &lt;{g.name}&gt;{" "}
                          <span className="lf-codex-chip" style={{ marginLeft: "6px" }}>
                            {getFlavorInfo(g.flavor).shortLabel} · {g.realm}
                          </span>
                        </div>
                        <div className="meta" style={{ marginTop: "3px" }}>
                          Role: <strong>{g.role}</strong> · {g.memberCount}{" "}
                          {g.memberCount === 1 ? "member" : "members"}
                        </div>
                      </div>
                      <div style={{ display: "flex", alignItems: "center", gap: "6px", flexWrap: "wrap" }}>
                        <a
                          href={`/${flavorToSlug(g.flavor)}/guild/${encodeURIComponent(g.slug)}`}
                          className="lf-mini-btn"
                          style={{ textDecoration: "none" }}
                          title="Open guild public profile"
                        >
                          Public Profile →
                        </a>
                        {g.inviteCode && (
                          <button
                            type="button"
                            className="lf-mini-btn"
                            title="Copy invite code to share with guildmates"
                            onClick={() => {
                              void navigator.clipboard?.writeText(g.inviteCode!);
                              setCopiedId(g.id);
                              setTimeout(() => setCopiedId(null), 2000);
                            }}
                          >
                            {copiedId === g.id ? <CheckIcon /> : <CopyIcon />}
                            <span>
                              {copiedId === g.id ? "Copied!" : `Invite: ${g.inviteCode}`}
                            </span>
                          </button>
                        )}
                        <button
                          type="button"
                          className="lf-mini-btn"
                          disabled={busy}
                          onClick={() => void handleLeave(g)}
                          title={g.role === "owner" ? "Disband guild" : "Leave guild"}
                        >
                          <TrashIcon />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>

            <div className="lf-guilds-forms-grid">
              <form
                onSubmit={handleJoin}
                className="lf-section-card"
                style={{ padding: "14px", display: "flex", flexDirection: "column", gap: "8px" }}
              >
                <strong style={{ fontSize: "13px" }}>Join Guild via Invite Code</strong>
                <input
                  type="text"
                  className="lf-input"
                  placeholder="Paste code (e.g. lfg_a1b2c3d4)"
                  value={inviteInput}
                  onChange={(e) => setInviteInput(e.currentTarget.value)}
                />
                <button
                  type="submit"
                  className="lf-mini-btn"
                  disabled={busy || !inviteInput.trim()}
                  style={{ justifyContent: "center" }}
                >
                  Join Guild
                </button>
              </form>

              <form
                onSubmit={handleCreate}
                className="lf-section-card"
                style={{ padding: "14px", display: "flex", flexDirection: "column", gap: "8px" }}
              >
                <strong style={{ fontSize: "13px" }}>Create a Guild</strong>
                <input
                  type="text"
                  className="lf-input"
                  placeholder="Guild Name"
                  value={name}
                  onChange={(e) => setName(e.currentTarget.value)}
                />
                <div className="lf-guilds-create-row">
                  <input
                    type="text"
                    className="lf-input"
                    placeholder="Realm"
                    value={realm}
                    onChange={(e) => setRealm(e.currentTarget.value)}
                    style={{ flex: 1, minWidth: 0 }}
                  />
                  <select
                    className="lf-select"
                    value={flavor}
                    onChange={(e) => setFlavor(e.currentTarget.value)}
                  >
                    {GAME_FLAVORS.map((f) => (
                      <option key={f.id} value={f.id}>
                        {f.shortLabel}
                      </option>
                    ))}
                  </select>
                </div>
                <select
                  className="lf-select"
                  value={faction}
                  onChange={(e) => setFaction(e.currentTarget.value)}
                >
                  <option value="all">Cross-Faction / Any</option>
                  <option value="horde">Horde</option>
                  <option value="alliance">Alliance</option>
                </select>
                <button
                  type="submit"
                  className="lf-mini-btn"
                  disabled={busy || name.trim().length < 2}
                  style={{ justifyContent: "center" }}
                >
                  Create Guild
                </button>
              </form>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
