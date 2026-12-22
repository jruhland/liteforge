import {
  useEffect,
  useMemo,
  useState,
  type FormEvent,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { UserIcon } from "./icons";
import {
  formatPublicHandle,
  isTauriDesktop,
  loadWebAuthSession,
  sharedClient,
} from "../lib/client";
import { getFlavorInfo } from "../lib/flavors";
import type { CodexComment, SharedAuthUser } from "../lib/types";
import { WowItemTrigger, WowSpellTrigger } from "./wow-tooltip";

export type CommentEntityKind =
  | "item"
  | "spell"
  | "quest"
  | "npc"
  | "object"
  | "zone";

type CommentSortMode = "top" | "newest" | "oldest";

interface CommentTreeNode {
  comment: CodexComment;
  children: CommentTreeNode[];
  descendantCount: number;
}

export function hashZoneEntityId(zoneName: string): number {
  let hash = 0x811c9dc5;
  const clean = zoneName.trim().toLowerCase();
  for (let i = 0; i < clean.length; i++) {
    hash ^= clean.charCodeAt(i);
    hash = Math.imul(hash, 0x01000193);
  }
  return (hash >>> 1) || 1;
}

function fmtRelativeCommentTime(unixSec: number): string {
  if (!unixSec) return "";
  const now = Math.floor(Date.now() / 1000);
  const diff = Math.max(0, now - unixSec);
  if (diff < 60) return "just now";
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  if (diff < 86400 * 14) return `${Math.floor(diff / 86400)}d ago`;
  return new Date(unixSec * 1000).toLocaleDateString("en-US", {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
}

const INLINE_TOKEN_RE =
  /(\[(?:item|quest|spell|npc|object)=\d+(?::[^\]]+)?\]|`[^`\n]+`|\*\*[^*\n]+\*\*|\b\d{1,2}(?:\.\d)?\s*,\s*\d{1,2}(?:\.\d)?\b)/gi;

function renderInlineRichTokens(
  line: string,
  flavor: string,
  onSelectEntity?: (ent: {
    kind: "item" | "spell" | "quest" | "npc" | "object";
    id: number;
  }) => void,
): ReactNode[] {
  const out: ReactNode[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  const re = new RegExp(INLINE_TOKEN_RE.source, "gi");
  let keySeq = 0;

  while ((match = re.exec(line)) !== null) {
    if (match.index > lastIndex) {
      out.push(line.slice(lastIndex, match.index));
    }
    const tok = match[0];
    if (tok.startsWith("[") && tok.endsWith("]")) {
      const inner = tok.slice(1, -1);
      const eqIdx = inner.indexOf("=");
      const kind = inner.slice(0, eqIdx).toLowerCase() as
        | "item"
        | "spell"
        | "quest"
        | "npc"
        | "object";
      const rest = inner.slice(eqIdx + 1);
      const colonIdx = rest.indexOf(":");
      const idStr = colonIdx >= 0 ? rest.slice(0, colonIdx) : rest;
      const customLabel = colonIdx >= 0 ? rest.slice(colonIdx + 1).trim() : "";
      const numId = Number(idStr);
      const display = customLabel || `${kind} #${numId}`;
      const innerChip =
        kind === "item" && Number.isFinite(numId) && numId > 0 ? (
          <WowItemTrigger
            itemId={numId}
            flavor={flavor}
            showIcon
            iconSize={16}
            seed={customLabel ? { name: customLabel } : undefined}
          />
        ) : kind === "spell" && Number.isFinite(numId) && numId > 0 ? (
          <WowSpellTrigger
            spellId={numId}
            flavor={flavor}
            showIcon
            iconSize={16}
            seedName={customLabel || undefined}
          />
        ) : (
          <span>[{display}]</span>
        );
      if (onSelectEntity && Number.isFinite(numId) && numId > 0) {
        out.push(
          <button
            key={`ref-${keySeq++}`}
            type="button"
            className="lf-cmt-entity-chip"
            onClick={() => onSelectEntity({ kind, id: numId })}
          >
            {innerChip}
          </button>,
        );
      } else {
        out.push(
          <span key={`ref-${keySeq++}`} className="lf-cmt-entity-chip">
            {innerChip}
          </span>,
        );
      }
    } else if (tok.startsWith("`") && tok.endsWith("`")) {
      out.push(
        <code key={`code-${keySeq++}`} className="lf-cmt-inline-code">
          {tok.slice(1, -1)}
        </code>,
      );
    } else if (tok.startsWith("**") && tok.endsWith("**")) {
      out.push(<strong key={`b-${keySeq++}`}>{tok.slice(2, -2)}</strong>);
    } else {
      // Map coordinates like `42.5, 68.1`
      const parts = tok.split(",").map((p) => Number(p.trim()));
      if (
        parts.length === 2 &&
        parts[0] >= 0 &&
        parts[0] <= 100 &&
        parts[1] >= 0 &&
        parts[1] <= 100
      ) {
        out.push(
          <span
            key={`coord-${keySeq++}`}
            className="lf-cmt-coord-chip"
            title="Map coordinates"
          >
            {parts[0].toFixed(1)}, {parts[1].toFixed(1)}
          </span>,
        );
      } else {
        out.push(tok);
      }
    }
    lastIndex = re.lastIndex;
  }

  if (lastIndex < line.length) {
    out.push(line.slice(lastIndex));
  }
  return out;
}

function renderCodexCommentBody(
  body: string,
  flavor: string,
  isDeleted?: boolean,
  onSelectEntity?: (ent: {
    kind: "item" | "spell" | "quest" | "npc" | "object";
    id: number;
  }) => void,
): ReactNode {
  if (isDeleted) {
    return <span className="lf-cmt-deleted-text">[Comment deleted by author]</span>;
  }
  const lines = body.split("\n");
  return lines.map((line, idx) => {
    const trimmed = line.trim();
    if (!trimmed) {
      return <div key={idx} className="lf-cmt-spacer" />;
    }
    if (trimmed.startsWith(">")) {
      return (
        <blockquote key={idx} className="lf-cmt-quote">
          {renderInlineRichTokens(
            trimmed.replace(/^>\s?/, ""),
            flavor,
            onSelectEntity,
          )}
        </blockquote>
      );
    }
    return (
      <p key={idx} className="lf-cmt-p">
        {renderInlineRichTokens(line, flavor, onSelectEntity)}
      </p>
    );
  });
}

function buildCommentTree(
  comments: CodexComment[],
  sortMode: CommentSortMode,
): CommentTreeNode[] {
  const byId = new Map<number, CommentTreeNode>();
  for (const c of comments) {
    byId.set(c.id, {
      comment: c,
      children: [],
      descendantCount: 0,
    });
  }

  const roots: CommentTreeNode[] = [];
  for (const c of comments) {
    const node = byId.get(c.id)!;
    const pid = c.parentId ?? null;
    if (pid && pid !== c.id && byId.has(pid)) {
      byId.get(pid)!.children.push(node);
    } else {
      roots.push(node);
    }
  }

  const computeMetaAndSortChildren = (node: CommentTreeNode): number => {
    let count = 0;
    node.children.sort(
      (a, b) =>
        a.comment.createdAt - b.comment.createdAt ||
        a.comment.id - b.comment.id,
    );
    for (const child of node.children) {
      count += 1 + computeMetaAndSortChildren(child);
    }
    node.descendantCount = count;
    return count;
  };

  for (const r of roots) {
    computeMetaAndSortChildren(r);
  }

  roots.sort((a, b) => {
    if (sortMode === "newest") {
      return b.comment.createdAt - a.comment.createdAt || b.comment.id - a.comment.id;
    }
    if (sortMode === "oldest") {
      return a.comment.createdAt - b.comment.createdAt || a.comment.id - b.comment.id;
    }
    const sa = a.comment.score ?? 0;
    const sb = b.comment.score ?? 0;
    if (sb !== sa) return sb - sa;
    if (Boolean(a.comment.isDeleted) !== Boolean(b.comment.isDeleted)) {
      return a.comment.isDeleted ? 1 : -1;
    }
    return b.comment.createdAt - a.comment.createdAt;
  });

  return roots;
}

export function CodexCommentsSection(props: {
  flavor: string;
  kind: CommentEntityKind;
  entityId: number;
  entityName?: string;
  initialComments?: CodexComment[];
  loadOnMount?: boolean;
  authUser?: SharedAuthUser | null;
  onRequestLogin?: () => void;
  onSelectEntity?: (ent: {
    kind: "item" | "spell" | "quest" | "npc" | "object";
    id: number;
  }) => void;
  notify: (msg: string, isErr?: boolean) => void;
}) {
  const [comments, setComments] = useState<CodexComment[]>(
    () => props.initialComments ?? [],
  );
  const [loading, setLoading] = useState(false);
  const [sortMode, setSortMode] = useState<CommentSortMode>("top");
  const [draft, setDraft] = useState("");
  const [submittingRoot, setSubmittingRoot] = useState(false);

  const [replyingToId, setReplyingToId] = useState<number | null>(null);
  const [replyDraft, setReplyDraft] = useState("");
  const [submittingReply, setSubmittingReply] = useState(false);

  const [editingId, setEditingId] = useState<number | null>(null);
  const [editDraft, setEditDraft] = useState("");
  const [submittingEdit, setSubmittingEdit] = useState(false);

  const [collapsedIds, setCollapsedIds] = useState<Record<number, boolean>>({});

  const normalizedFlavor = props.flavor === "all" ? "forever" : props.flavor;
  const flInfo = getFlavorInfo(normalizedFlavor);

  useEffect(() => {
    if (props.initialComments !== undefined) {
      setComments(props.initialComments);
    }
  }, [props.flavor, props.kind, props.entityId, props.initialComments]);

  useEffect(() => {
    if (!props.loadOnMount && props.initialComments !== undefined) {
      return;
    }
    let cancelled = false;
    setLoading(true);
    void sharedClient
      .listCodexComments({
        flavor: normalizedFlavor,
        kind: props.kind,
        id: props.entityId,
      })
      .then((res) => {
        if (!cancelled) setComments(res.comments ?? []);
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [normalizedFlavor, props.kind, props.entityId, props.loadOnMount]);

  const effectiveUser =
    props.authUser !== undefined
      ? props.authUser
      : loadWebAuthSession()?.user ?? null;

  const tree = useMemo(
    () => buildCommentTree(comments, sortMode),
    [comments, sortMode],
  );

  const activeCount = useMemo(
    () => comments.filter((c) => !c.isDeleted).length,
    [comments],
  );

  function promptSignIn() {
    if (isTauriDesktop() && props.onRequestLogin) {
      props.onRequestLogin();
      return;
    }
    if (!isTauriDesktop() && typeof window !== "undefined") {
      window.location.href = sharedClient.getWebBnetSignInUrl(
        window.location.pathname + window.location.search,
      );
      return;
    }
    props.notify("Sign in with Battle.net to participate in Codex discussions.");
  }

  function appendDraftToken(snippet: string) {
    setDraft((prev) => (prev ? `${prev}${prev.endsWith(" ") ? "" : " "}${snippet}` : snippet));
  }

  async function submitComment(bodyText: string, parentId: number | null) {
    const clean = bodyText.trim();
    if (clean.length < 3) return;
    if (parentId) setSubmittingReply(true);
    else setSubmittingRoot(true);
    try {
      const created = await sharedClient.postCodexComment({
        flavor: normalizedFlavor,
        kind: props.kind,
        id: props.entityId,
        body: clean,
        parentId,
        patchTag: flInfo.patchTag,
      });
      setComments((prev) => [...prev, created]);
      if (parentId) {
        setReplyDraft("");
        setReplyingToId(null);
        setCollapsedIds((prev) => ({ ...prev, [parentId]: false }));
      } else {
        setDraft("");
      }
      props.notify(parentId ? "Posted reply." : "Posted comment to Codex.");
    } catch (err) {
      props.notify(String(err), true);
    } finally {
      if (parentId) setSubmittingReply(false);
      else setSubmittingRoot(false);
    }
  }

  async function handleRootSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    await submitComment(draft, null);
  }

  async function handleSaveEdit(commentId: number) {
    const clean = editDraft.trim();
    if (clean.length < 3) return;
    setSubmittingEdit(true);
    try {
      const res = await sharedClient.editCodexComment(commentId, clean);
      setComments((prev) =>
        prev.map((c) =>
          c.id === commentId
            ? { ...c, body: res.body, updatedAt: res.updatedAt }
            : c,
        ),
      );
      setEditingId(null);
      setEditDraft("");
      props.notify("Updated comment.");
    } catch (err) {
      props.notify(String(err), true);
    } finally {
      setSubmittingEdit(false);
    }
  }

  async function handleDelete(commentId: number) {
    try {
      const res = await sharedClient.deleteCodexComment(commentId);
      if (res.softDeleted) {
        setComments((prev) =>
          prev.map((c) =>
            c.id === commentId
              ? {
                  ...c,
                  isDeleted: true,
                  authorUserId: 0,
                  authorName: "[deleted]",
                  authorBattletag: "[deleted]",
                  body: "[Comment deleted by author]",
                }
              : c,
          ),
        );
      } else {
        setComments((prev) => prev.filter((c) => c.id !== commentId));
      }
      props.notify("Comment deleted.");
    } catch (err) {
      props.notify(String(err), true);
    }
  }

  async function handleVote(comment: CodexComment, direction: -1 | 1) {
    if (!effectiveUser) {
      promptSignIn();
      return;
    }
    const prevVote = comment.viewerVote ?? 0;
    const nextVote: -1 | 0 | 1 = prevVote === direction ? 0 : direction;
    const prevScore = comment.score ?? 0;
    const optimisticScore = prevScore - prevVote + nextVote;

    setComments((prev) =>
      prev.map((c) =>
        c.id === comment.id
          ? { ...c, score: optimisticScore, viewerVote: nextVote }
          : c,
      ),
    );

    try {
      const res = await sharedClient.voteCodexComment(comment.id, nextVote);
      setComments((prev) =>
        prev.map((c) =>
          c.id === comment.id
            ? { ...c, score: res.score, viewerVote: res.viewerVote }
            : c,
        ),
      );
    } catch (err) {
      setComments((prev) =>
        prev.map((c) =>
          c.id === comment.id
            ? { ...c, score: prevScore, viewerVote: prevVote }
            : c,
        ),
      );
      props.notify(String(err), true);
    }
  }

  function handleComposerKeyDown(
    e: KeyboardEvent<HTMLTextAreaElement>,
    parentId: number | null,
    value: string,
  ) {
    if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
      e.preventDefault();
      void submitComment(value, parentId);
    } else if (e.key === "Escape" && parentId !== null) {
      setReplyingToId(null);
      setReplyDraft("");
    }
  }

  function renderNode(node: CommentTreeNode, depth: number): ReactNode {
    const c = node.comment;
    const isCollapsed = Boolean(collapsedIds[c.id]);
    const isOwner =
      !c.isDeleted && Boolean(effectiveUser && effectiveUser.id === c.authorUserId);
    const handle = c.isDeleted
      ? "[deleted]"
      : formatPublicHandle(c.authorName || c.authorBattletag);
    const score = c.score ?? 0;
    const myVote = c.viewerVote ?? 0;
    const patch = c.patchTag || flInfo.patchTag;

    return (
      <div
        key={c.id}
        id={`comment-${c.id}`}
        className={`lf-cmt-node ${depth > 0 ? "is-reply" : "is-root"}`}
      >
        <div className="lf-cmt-row">
          {/* Vote Rail */}
          <div className="lf-cmt-vote-col">
            <button
              type="button"
              className={`lf-cmt-vote-btn ${myVote === 1 ? "upvoted" : ""}`}
              disabled={Boolean(c.isDeleted)}
              onClick={() => void handleVote(c, 1)}
              title="Upvote helpful tip"
              aria-label="Upvote"
            >
              ▲
            </button>
            <span
              className={`lf-cmt-score ${score > 0 ? "pos" : score < 0 ? "neg" : ""}`}
            >
              {score}
            </span>
            <button
              type="button"
              className={`lf-cmt-vote-btn ${myVote === -1 ? "downvoted" : ""}`}
              disabled={Boolean(c.isDeleted)}
              onClick={() => void handleVote(c, -1)}
              title="Downvote inaccurate info"
              aria-label="Downvote"
            >
              ▼
            </button>
          </div>

          {/* Main Comment Content */}
          <div className="lf-cmt-main">
            <div className="lf-cmt-byline">
              <span
                className={`lf-cmt-author ${c.isDeleted ? "deleted" : isOwner ? "self" : ""}`}
              >
                {handle}
              </span>
              {patch && !c.isDeleted && (
                <span className="lf-cmt-patch">Patch {patch}</span>
              )}
              <a href={`#comment-${c.id}`} className="lf-cmt-time">
                {fmtRelativeCommentTime(c.createdAt)}
              </a>
              {(c.updatedAt ?? 0) > c.createdAt && !c.isDeleted && (
                <span className="lf-cmt-edited">(edited)</span>
              )}
              {node.children.length > 0 && (
                <button
                  type="button"
                  className="lf-cmt-collapse-btn"
                  onClick={() =>
                    setCollapsedIds((prev) => ({
                      ...prev,
                      [c.id]: !prev[c.id],
                    }))
                  }
                >
                  {isCollapsed
                    ? `[+] ${node.descendantCount} ${node.descendantCount === 1 ? "reply" : "replies"}`
                    : "[–]"}
                </button>
              )}
            </div>

            {!isCollapsed && (
              <>
                {editingId === c.id ? (
                  <div className="lf-cmt-inline-editor">
                    <textarea
                      className="lf-cmt-textarea"
                      rows={3}
                      value={editDraft}
                      onChange={(e) => setEditDraft(e.currentTarget.value)}
                    />
                    <div className="lf-cmt-editor-actions">
                      <button
                        type="button"
                        className="lf-cmt-action-link"
                        onClick={() => {
                          setEditingId(null);
                          setEditDraft("");
                        }}
                      >
                        Cancel
                      </button>
                      <button
                        type="button"
                        className="lf-cmt-submit-btn"
                        disabled={submittingEdit || editDraft.trim().length < 3}
                        onClick={() => void handleSaveEdit(c.id)}
                      >
                        {submittingEdit ? "Saving…" : "Save Changes"}
                      </button>
                    </div>
                  </div>
                ) : (
                  <div className="lf-cmt-body">
                    {renderCodexCommentBody(
                      c.body,
                      props.flavor,
                      c.isDeleted,
                      props.onSelectEntity,
                    )}
                  </div>
                )}

                {!c.isDeleted && (
                  <div className="lf-cmt-actions-bar">
                    <button
                      type="button"
                      className="lf-cmt-action-link"
                      onClick={() => {
                        if (!effectiveUser) {
                          promptSignIn();
                          return;
                        }
                        if (replyingToId === c.id) {
                          setReplyingToId(null);
                          setReplyDraft("");
                        } else {
                          setReplyingToId(c.id);
                          setReplyDraft("");
                        }
                      }}
                    >
                      Reply
                    </button>
                    {isOwner && editingId !== c.id && (
                      <>
                        <button
                          type="button"
                          className="lf-cmt-action-link"
                          onClick={() => {
                            setEditingId(c.id);
                            setEditDraft(c.body);
                          }}
                        >
                          Edit
                        </button>
                        <button
                          type="button"
                          className="lf-cmt-action-link danger"
                          onClick={() => void handleDelete(c.id)}
                        >
                          Delete
                        </button>
                      </>
                    )}
                  </div>
                )}

                {replyingToId === c.id && (
                  <div className="lf-cmt-reply-box">
                    <textarea
                      className="lf-cmt-textarea"
                      rows={3}
                      autoFocus
                      placeholder={`Reply to ${handle}… (coords like 42.5, 68.1 and [item=19019] auto-link)`}
                      value={replyDraft}
                      onChange={(e) => setReplyDraft(e.currentTarget.value)}
                      onKeyDown={(e) =>
                        handleComposerKeyDown(e, c.id, replyDraft)
                      }
                    />
                    <div className="lf-cmt-editor-actions">
                      <span className="lf-cmt-hint">⌘/Ctrl + Enter to post</span>
                      <div style={{ display: "flex", gap: "8px" }}>
                        <button
                          type="button"
                          className="lf-cmt-action-link"
                          onClick={() => {
                            setReplyingToId(null);
                            setReplyDraft("");
                          }}
                        >
                          Cancel
                        </button>
                        <button
                          type="button"
                          className="lf-cmt-submit-btn"
                          disabled={
                            submittingReply || replyDraft.trim().length < 3
                          }
                          onClick={() => void submitComment(replyDraft, c.id)}
                        >
                          {submittingReply ? "Posting…" : "Post Reply"}
                        </button>
                      </div>
                    </div>
                  </div>
                )}

                {node.children.length > 0 && (
                  <div className="lf-cmt-children">
                    <button
                      type="button"
                      className="lf-cmt-rail"
                      onClick={() =>
                        setCollapsedIds((prev) => ({ ...prev, [c.id]: true }))
                      }
                      title="Collapse thread"
                      aria-label="Collapse thread"
                    />
                    <div className="lf-cmt-children-list">
                      {node.children.map((child) =>
                        renderNode(child, Math.min(depth + 1, 6)),
                      )}
                    </div>
                  </div>
                )}
              </>
            )}
          </div>
        </div>
      </div>
    );
  }

  return (
    <section className="lf-cmt-section" aria-label="Codex Discussion & Comments">
      <header className="lf-cmt-header">
        <div className="lf-cmt-title-group">
          <h3 className="lf-cmt-heading">
            Community Notes &amp; Discussion
            <span className="lf-cmt-count">{activeCount}</span>
          </h3>
          {props.entityName && (
            <span className="lf-cmt-sub">
              on {props.entityName} ({flInfo.shortLabel})
            </span>
          )}
        </div>

        <div className="lf-cmt-controls">
          <div className="lf-cmt-sort-tabs" role="tablist">
            {(
              [
                ["top", "Top"],
                ["newest", "Newest"],
                ["oldest", "Oldest"],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className={`lf-cmt-sort-tab ${sortMode === id ? "active" : ""}`}
                onClick={() => setSortMode(id)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
      </header>

      {/* Root Comment Composer or Sign-In Prompt */}
      {effectiveUser ? (
        <form onSubmit={(e) => void handleRootSubmit(e)} className="lf-cmt-composer">
          <div className="lf-cmt-composer-top">
            <span className="lf-cmt-posting-as">
              Commenting as{" "}
              <strong>{formatPublicHandle(effectiveUser.battletag)}</strong> ·{" "}
              <span className="lf-cmt-patch">Patch {flInfo.patchTag}</span>
            </span>
            <div className="lf-cmt-format-tools">
              <button
                type="button"
                onClick={() => appendDraftToken("45.0, 52.0")}
                title="Insert map coordinates"
              >
                + Coords
              </button>
              {props.kind !== "zone" && (
                <button
                  type="button"
                  onClick={() =>
                    appendDraftToken(
                      `[${props.kind}=${props.entityId}${props.entityName ? `:${props.entityName}` : ""}]`,
                    )
                  }
                  title="Insert Codex entity tag"
                >
                  + Link Entry
                </button>
              )}
              <button
                type="button"
                onClick={() => appendDraftToken("`macro or command`")}
                title="Insert inline code"
              >
                + Code
              </button>
            </div>
          </div>
          <textarea
            className="lf-cmt-textarea"
            rows={3}
            placeholder="Share verified drop locations, spawn coordinates (e.g. 42.5, 68.1), quest chain notes, or mechanics…"
            value={draft}
            onChange={(e) => setDraft(e.currentTarget.value)}
            onKeyDown={(e) => handleComposerKeyDown(e, null, draft)}
          />
          <div className="lf-cmt-editor-actions">
            <span className="lf-cmt-hint">
              Supports <code>42.5, 68.1</code> coords,{" "}
              <code>[item=19019]</code> links, <code>**bold**</code>, and{" "}
              <code>&gt; quotes</code>
            </span>
            <button
              type="submit"
              className="lf-cmt-submit-btn"
              disabled={submittingRoot || draft.trim().length < 3}
            >
              {submittingRoot ? "Posting…" : "Post Comment"}
            </button>
          </div>
        </form>
      ) : (
        <div className="lf-cmt-signin-bar">
          <span>
            Have verified coordinates, drop notes, or mechanics tips for{" "}
            <strong>{props.entityName || `this ${props.kind}`}</strong>?
          </span>
          {isTauriDesktop() && props.onRequestLogin ? (
            <button
              type="button"
              className="lf-cmt-signin-btn"
              onClick={() => props.onRequestLogin?.()}
            >
              <UserIcon />
              <span>Sign in to Comment</span>
            </button>
          ) : !isTauriDesktop() ? (
            <a
              href={sharedClient.getWebBnetSignInUrl(
                typeof window !== "undefined"
                  ? window.location.pathname + window.location.search
                  : `/${flInfo.slug}/codex`,
              )}
              className="lf-cmt-signin-btn"
            >
              <UserIcon />
              <span>Sign in to Comment</span>
            </a>
          ) : null}
        </div>
      )}

      {/* Thread List */}
      {loading ? (
        <div className="lf-cmt-empty">Loading discussion threads…</div>
      ) : tree.length === 0 ? (
        <div className="lf-cmt-empty">
          No community notes or threads yet. Start the first discussion above.
        </div>
      ) : (
        <div className="lf-cmt-tree">{tree.map((n) => renderNode(n, 0))}</div>
      )}
    </section>
  );
}
