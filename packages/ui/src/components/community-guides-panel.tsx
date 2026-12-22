import { useEffect, useState } from "react";
import { sharedClient } from "../lib/client";
import { safeLinkHref } from "../lib/safe-url";
import type {
  CommunityGuideDetail,
  CommunityGuideSummary,
  LiteForgeGuild,
} from "../lib/types";

const CATEGORIES = [
  ["all", "All"],
  ["class", "Class"],
  ["dungeon", "Dungeon"],
  ["raid", "Raid"],
  ["reputation", "Reputation"],
  ["pvp", "PvP"],
  ["profession", "Profession"],
  ["general", "General"],
] as const;

function renderSimpleMarkdown(md: string) {
  const lines = md.split(/\r?\n/);
  return lines.map((line, i) => {
    const trimmed = line.trim();
    if (!trimmed) return <div key={i} style={{ height: 8 }} />;
    if (trimmed.startsWith("### ")) {
      return (
        <h4 key={i} style={{ margin: "10px 0 4px", color: "#f3f4f6" }}>
          {trimmed.slice(4)}
        </h4>
      );
    }
    if (trimmed.startsWith("## ")) {
      return (
        <h3 key={i} style={{ margin: "12px 0 4px", color: "#f5c542" }}>
          {trimmed.slice(3)}
        </h3>
      );
    }
    if (trimmed.startsWith("# ")) {
      return (
        <h2 key={i} style={{ margin: "12px 0 6px", color: "#f5c542" }}>
          {trimmed.slice(2)}
        </h2>
      );
    }
    const isBullet = trimmed.startsWith("- ") || trimmed.startsWith("* ");
    const content = isBullet ? trimmed.slice(2) : trimmed;
    const parts = content.split(/(\[[^\]]+\]\([^)]+\))/g);
    const rendered = parts.map((p, pi) => {
      const m = p.match(/^\[([^\]]+)\]\(([^)]+)\)$/);
      if (m) {
        const safeHref = safeLinkHref(m[2]);
        const isExternal = Boolean(safeHref && !safeHref.startsWith("/"));
        return safeHref ? (
          <a
            key={pi}
            href={safeHref}
            {...(isExternal
              ? { target: "_blank", rel: "noopener noreferrer" }
              : {})}
            style={{ color: "#60a5fa", textDecoration: "underline" }}
          >
            {m[1]}
          </a>
        ) : (
          <span key={pi}>{m[1]}</span>
        );
      }
      return <span key={pi}>{p}</span>;
    });
    return isBullet ? (
      <div key={i} style={{ paddingLeft: 14, color: "#d1d5db", lineHeight: 1.55 }}>
        • {rendered}
      </div>
    ) : (
      <p key={i} style={{ margin: "4px 0", color: "#d1d5db", lineHeight: 1.55 }}>
        {rendered}
      </p>
    );
  });
}

export function CommunityGuidesPanel({ flavor }: { flavor: string }) {
  const [scope, setScope] = useState<"all" | "mine" | "guild" | "pending">("all");
  const [category, setCategory] = useState("all");
  const [query, setQuery] = useState("");
  const [guides, setGuides] = useState<CommunityGuideSummary[]>([]);
  const [isReviewer, setIsReviewer] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [guilds, setGuilds] = useState<LiteForgeGuild[]>([]);
  const [selected, setSelected] = useState<CommunityGuideDetail | null>(null);
  const [editing, setEditing] = useState(false);
  const [editingSlug, setEditingSlug] = useState<string | null>(null);

  // Composer state
  const [title, setTitle] = useState("");
  const [formCat, setFormCat] = useState("general");
  const [classTag, setClassTag] = useState("");
  const [summary, setSummary] = useState("");
  const [bodyMd, setBodyMd] = useState("");
  const [visibility, setVisibility] = useState<"private" | "guild" | "public">("private");
  const [guildId, setGuildId] = useState<number | null>(null);
  const [saving, setSaving] = useState(false);
  const [reviewNote, setReviewNote] = useState("");

  async function refresh() {
    setLoading(true);
    setError(null);
    try {
      if (scope === "pending") {
        const res = await sharedClient.listPendingGuides();
        setGuides(res.guides || []);
      } else {
        const res = await sharedClient.listCommunityGuides({
          flavor,
          category,
          q: query,
          scope,
        });
        setGuides(res.guides || []);
        setIsReviewer(Boolean(res.isReviewer));
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : "Unable to load guides.");
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void refresh();
  }, [flavor, scope, category]);

  useEffect(() => {
    sharedClient
      .listMyGuilds()
      .then((res) => {
        const list = Array.isArray(res) ? res : [];
        setGuilds(list);
        if (list.length > 0 && guildId === null) setGuildId(list[0].id);
      })
      .catch(() => setGuilds([]));
  }, []);

  function openNewComposer() {
    setEditingSlug(null);
    setTitle("");
    setFormCat("general");
    setClassTag("");
    setSummary("");
    setBodyMd("");
    setVisibility("private");
    setEditing(true);
    setSelected(null);
    setNotice(null);
    setError(null);
  }

  function openEditComposer(g: CommunityGuideDetail) {
    setEditingSlug(g.slug);
    setTitle(g.title);
    setFormCat(g.category || "general");
    setClassTag(g.classTag || "");
    setSummary(g.summary || "");
    setBodyMd(g.bodyMd || "");
    setVisibility((g.visibility as "private" | "guild" | "public") || "private");
    setGuildId(g.guildId ?? (guilds[0]?.id ?? null));
    setEditing(true);
    setNotice(null);
    setError(null);
  }

  async function handleOpenGuide(slug: string) {
    setError(null);
    try {
      const detail = await sharedClient.getCommunityGuide(slug);
      setSelected(detail);
      setEditing(false);
      setReviewNote("");
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to load guide.");
    }
  }

  async function handleSave() {
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const payload = {
        flavor,
        title,
        category: formCat,
        classTag,
        summary,
        bodyMd,
        visibility,
        guildId: visibility === "guild" ? guildId : null,
      };
      const res = editingSlug
        ? await sharedClient.updateCommunityGuide(editingSlug, payload)
        : await sharedClient.createCommunityGuide(payload);
      setEditing(false);
      setNotice(
        res.reviewStatus === "pending"
          ? "Guide submitted for review. It will appear publicly once approved."
          : res.visibility === "guild"
            ? "Guild guide saved and visible to your guild members."
            : "Private guide saved.",
      );
      await refresh();
      if (res.slug) await handleOpenGuide(res.slug);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to save guide.");
    } finally {
      setSaving(false);
    }
  }

  async function handleDelete(slug: string) {
    setError(null);
    try {
      await sharedClient.deleteCommunityGuide(slug);
      setSelected(null);
      setNotice("Guide deleted.");
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to delete guide.");
    }
  }

  async function handleReview(slug: string, action: "approve" | "reject") {
    setError(null);
    try {
      await sharedClient.reviewCommunityGuide(slug, action, reviewNote);
      setNotice(action === "approve" ? "Guide approved and now public." : "Guide rejected.");
      setSelected(null);
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : "Review failed.");
    }
  }

  return (
    <section className="lf-guides-section">
      <div className="lf-guides-row-head" style={{ gap: 10, flexWrap: "wrap" }}>
        <div className="lf-guides-spec-tabs">
          {(
            [
              ["all", "Public"],
              ["mine", "My Guides"],
              ["guild", "Guild Guides"],
              ...(isReviewer ? [["pending", "Review Queue"] as const] : []),
            ] as const
          ).map(([id, lbl]) => (
            <button
              key={id}
              type="button"
              className={`lf-guides-class-pill ${scope === id ? "active" : ""}`}
              onClick={() => {
                setScope(id as "all" | "mine" | "guild" | "pending");
                setSelected(null);
                setEditing(false);
              }}
            >
              {lbl}
            </button>
          ))}
        </div>

        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <input
            type="search"
            className="lf-input"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void refresh();
            }}
            placeholder="Search community guides…"
          />
          <select
            className="lf-input"
            value={category}
            onChange={(e) => setCategory(e.target.value)}
            aria-label="Guide category"
          >
            {CATEGORIES.map(([id, lbl]) => (
              <option key={id} value={id}>
                {lbl}
              </option>
            ))}
          </select>
          <button type="button" className="lf-btn-primary" onClick={openNewComposer}>
            + Write Guide
          </button>
        </div>
      </div>

      {error ? (
        <div className="lf-armory-empty" style={{ color: "#fca5a5" }}>
          {error}
        </div>
      ) : null}
      {notice ? (
        <div className="lf-wow-tree-empty-note" role="status" style={{ marginTop: 10, borderRadius: 8 }}>
          {notice}
        </div>
      ) : null}

      {editing ? (
        <div className="lf-armory-pvp-card" style={{ marginTop: 12, display: "flex", flexDirection: "column", gap: 10 }}>
          <h3 style={{ margin: 0 }}>{editingSlug ? "Edit Guide" : "Write a Guide"}</h3>
          <input
            type="text"
            className="lf-input"
            placeholder="Guide title…"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
          />
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <select className="lf-input" value={formCat} onChange={(e) => setFormCat(e.target.value)}>
              {CATEGORIES.filter(([id]) => id !== "all").map(([id, lbl]) => (
                <option key={id} value={id}>
                  {lbl}
                </option>
              ))}
            </select>
            <input
              type="text"
              className="lf-input"
              placeholder="Class tag (optional)"
              value={classTag}
              onChange={(e) => setClassTag(e.target.value)}
            />
            <select
              className="lf-input"
              value={visibility}
              onChange={(e) => setVisibility(e.target.value as "private" | "guild" | "public")}
            >
              <option value="private">Private (only you)</option>
              <option value="guild">Guild (members only)</option>
              <option value="public">Public (requires review)</option>
            </select>
            {visibility === "guild" ? (
              <select
                className="lf-input"
                value={guildId ?? ""}
                onChange={(e) => setGuildId(Number(e.target.value) || null)}
              >
                <option value="">Select guild…</option>
                {guilds.map((g) => (
                  <option key={g.id} value={g.id}>
                    {g.name}
                  </option>
                ))}
              </select>
            ) : null}
          </div>
          <input
            type="text"
            className="lf-input"
            placeholder="Short summary (optional)"
            value={summary}
            onChange={(e) => setSummary(e.target.value)}
          />
          <textarea
            className="lf-input"
            rows={10}
            value={bodyMd}
            onChange={(e) => setBodyMd(e.target.value)}
            placeholder="Write markdown… Paste /codex/items/123 or codex:quest:42 links to automatically back-link this guide on those Codex pages."
            style={{ fontFamily: "inherit", resize: "vertical" }}
          />
          <div style={{ display: "flex", gap: 8 }}>
            <button type="button" className="lf-btn-primary" disabled={saving} onClick={() => void handleSave()}>
              {saving ? "Saving…" : visibility === "public" ? "Submit for Review" : "Save Guide"}
            </button>
            <button type="button" className="lf-btn-ghost" onClick={() => setEditing(false)}>
              Cancel
            </button>
          </div>
        </div>
      ) : selected ? (
        <div className="lf-armory-pvp-card" style={{ marginTop: 12 }}>
          <div className="lf-guides-row-head" style={{ gap: 8, flexWrap: "wrap", marginBottom: 10 }}>
            <div>
              <h2 style={{ margin: 0 }}>{selected.title}</h2>
              <span style={{ fontSize: 12, color: "#9ca3af" }}>
                by <strong>{selected.authorName}</strong> · {selected.category} · {selected.visibility}
                {selected.guildName ? ` (${selected.guildName})` : ""}
                {selected.reviewStatus === "pending" ? " · Pending review" : ""}
                {selected.reviewStatus === "rejected" ? " · Rejected" : ""}
              </span>
            </div>
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
              {selected.isAuthor ? (
                <>
                  <button type="button" className="lf-mini-btn" onClick={() => openEditComposer(selected)}>
                    Edit
                  </button>
                  <button type="button" className="lf-mini-btn" onClick={() => void handleDelete(selected.slug)}>
                    Delete
                  </button>
                </>
              ) : null}
              <button type="button" className="lf-mini-btn" onClick={() => setSelected(null)}>
                ← Back
              </button>
            </div>
          </div>
          {selected.reviewNote ? (
            <div className="lf-wow-tree-empty-note" style={{ marginBottom: 10, borderRadius: 6 }}>
              Reviewer note: {selected.reviewNote}
            </div>
          ) : null}
          <div>{renderSimpleMarkdown(selected.bodyMd)}</div>
          {isReviewer && selected.visibility === "public" && selected.reviewStatus === "pending" ? (
            <div style={{ marginTop: 14, display: "flex", gap: 8, flexWrap: "wrap", borderTop: "1px solid rgba(148,163,184,0.2)", paddingTop: 12 }}>
              <input
                type="text"
                className="lf-input"
                placeholder="Optional review note…"
                value={reviewNote}
                onChange={(e) => setReviewNote(e.target.value)}
                style={{ flex: 1, minWidth: 200 }}
              />
              <button type="button" className="lf-btn-primary" onClick={() => void handleReview(selected.slug, "approve")}>
                Approve Public
              </button>
              <button type="button" className="lf-mini-btn" onClick={() => void handleReview(selected.slug, "reject")}>
                Reject
              </button>
            </div>
          ) : null}
        </div>
      ) : loading ? (
        <div className="lf-armory-empty">Loading guides…</div>
      ) : guides.length === 0 ? (
        <div className="lf-armory-empty">
          No guides in this view yet. Sign in with Battle.net and click <strong>+ Write Guide</strong> to create a private, guild, or public guide.
        </div>
      ) : (
        <div className="lf-crafter-grid" style={{ marginTop: 12 }}>
          {guides.map((g) => (
            <button
              key={g.slug}
              type="button"
              className="lf-crafter-card"
              onClick={() => void handleOpenGuide(g.slug)}
            >
              <div className="lf-crafter-card-top">
                <strong>{g.title}</strong>
                <span className="lf-crafter-skill">
                  {g.reviewStatus === "pending"
                    ? "Pending Review"
                    : g.visibility === "guild"
                      ? g.guildName || "Guild"
                      : g.visibility === "private"
                        ? "Private"
                        : g.category}
                </span>
              </div>
              <div className="lf-crafter-card-sub">
                <span>{g.summary || `by ${g.authorName}`}</span>
              </div>
            </button>
          ))}
        </div>
      )}
    </section>
  );
}
