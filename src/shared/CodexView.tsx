import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import {
  CopyIcon,
  GlobeIcon,
  RefreshIcon,
  SearchIcon,
  ShareIcon,
  TrashIcon,
  TrendingUpIcon,
  UploadIcon,
  UserIcon,
} from "../icons";
import { CopperPrice } from "../marketHelpers";
import {
  DEFAULT_SERVER_BASE,
  isTauriDesktop,
  loadWebAuthSession,
  sharedClient,
} from "./client";
import {
  buildCodexPath,
  getFlavorInfo,
  normalizeGameFlavor,
} from "./flavors";
import type {
  CodexComment,
  CodexEntityKind,
  CodexItemDetail,
  CodexNpcDetail,
  CodexObjectDetail,
  CodexQuestDetail,
  CodexSearchHit,
  CodexSpellDetail,
  CodexStats,
  CodexSyncSummary,
  CodexZoneSummary,
  SharedAuthUser,
} from "./types";
import {
  CrowdsourcedBadge,
  FactionBadge,
  ForeverCustomBadge,
  qualityHex,
  SpellTooltipCard,
  WowTooltipCard,
  ZoneMapPinCard,
} from "./ui";

export interface SelectedCodexEntity {
  kind: "item" | "spell" | "quest" | "npc" | "object";
  id: number;
}

export interface CodexSsrInitialData {
  flavor: string;
  stats?: CodexStats | null;
  zones?: CodexZoneSummary[];
  results?: CodexSearchHit[];
  itemDetail?: CodexItemDetail | null;
  spellDetail?: CodexSpellDetail | null;
  questDetail?: CodexQuestDetail | null;
  npcDetail?: CodexNpcDetail | null;
  objectDetail?: CodexObjectDetail | null;
  detailError?: string | null;
}

export interface CodexViewProps {
  defaultFlavor?: string;
  initialQuery?: string;
  initialData?: CodexSsrInitialData;
  /** Passed on Desktop so passive LiteForgeCompanionDB.codex observations sync automatically. */
  activeDesktopClient?: unknown | null;
  companionInstalled?: boolean;
  companionOutdated?: boolean;
  externalSyncSummary?: CodexSyncSummary | null;
  onInstallCompanion?: () => void;
  onOpenCompanionHub?: () => void;
  authUser?: SharedAuthUser | null;
  onRequestLogin?: (afterLogin?: () => void) => void;
  selectedEntity?: SelectedCodexEntity | null;
  onSelectEntity?: (entity: SelectedCodexEntity | null) => void;
  onJumpToMarket?: (itemName: string, itemId?: number) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

function CodexCommentsSection(props: {
  flavor: string;
  kind: SelectedCodexEntity["kind"];
  entityId: number;
  initialComments?: CodexComment[];
  authUser?: SharedAuthUser | null;
  onRequestLogin?: () => void;
  notify: (msg: string, isErr?: boolean) => void;
}) {
  const [comments, setComments] = useState<CodexComment[]>(
    props.initialComments ?? [],
  );
  const [draft, setDraft] = useState("");
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    setComments(props.initialComments ?? []);
  }, [props.flavor, props.kind, props.entityId, props.initialComments]);

  const effectiveUser =
    props.authUser !== undefined
      ? props.authUser
      : loadWebAuthSession()?.user ?? null;

  async function handlePost(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const body = draft.trim();
    if (body.length < 3) return;
    setSubmitting(true);
    try {
      const created = await sharedClient.postCodexComment({
        flavor: props.flavor === "all" ? "forever" : props.flavor,
        kind: props.kind,
        id: props.entityId,
        body,
      });
      setComments((prev) => [created, ...prev]);
      setDraft("");
      props.notify("Posted comment to LiteForge Codex!");
    } catch (err) {
      props.notify(String(err), true);
    } finally {
      setSubmitting(false);
    }
  }

  async function handleDelete(commentId: number) {
    try {
      await sharedClient.deleteCodexComment(commentId);
      setComments((prev) => prev.filter((c) => c.id !== commentId));
      props.notify("Deleted comment.");
    } catch (err) {
      props.notify(String(err), true);
    }
  }

  return (
    <div className="lf-section-card" style={{ marginTop: "14px" }}>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          gap: "8px",
          marginBottom: "10px",
          flexWrap: "wrap",
        }}
      >
        <h3 style={{ margin: 0 }}>
          Community Tips &amp; Comments ({comments.length})
        </h3>
        {!effectiveUser &&
          (isTauriDesktop() && props.onRequestLogin ? (
            <button
              type="button"
              className="lf-mini-btn"
              onClick={() => props.onRequestLogin?.()}
            >
              <UserIcon />
              <span>Sign in with Battle.net to Comment</span>
            </button>
          ) : !isTauriDesktop() ? (
            <a
              href={sharedClient.getWebServerLoginUrl(
                typeof window !== "undefined"
                  ? window.location.pathname + window.location.search
                  : "/db",
              )}
              className="lf-mini-btn"
              style={{ textDecoration: "none" }}
            >
              <UserIcon />
              <span>Sign in with Battle.net to Comment</span>
            </a>
          ) : null)}
      </div>

      {effectiveUser && (
        <form onSubmit={(e) => void handlePost(e)} style={{ marginBottom: "12px" }}>
          <textarea
            className="lf-input"
            rows={3}
            style={{
              width: "100%",
              resize: "vertical",
              padding: "9px 11px",
              fontFamily: "inherit",
              marginBottom: "8px",
            }}
            placeholder={`Share drop tips, coordinates, or strategies as ${effectiveUser.battletag}...`}
            value={draft}
            onChange={(e) => setDraft(e.currentTarget.value)}
          />
          <div style={{ display: "flex", justifyContent: "flex-end" }}>
            <button
              type="submit"
              className="primary"
              disabled={submitting || draft.trim().length < 3}
            >
              <span>{submitting ? "Posting..." : "Post Comment"}</span>
            </button>
          </div>
        </form>
      )}

      {comments.length === 0 ? (
        <p className="meta" style={{ margin: 0 }}>
          No community comments yet. Be the first to share tips, drop
          locations, or quest notes!
        </p>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
          {comments.map((c) => (
            <div
              key={c.id}
              style={{
                padding: "10px 12px",
                borderRadius: "8px",
                background: "rgba(255,255,255,0.025)",
                border: "1px solid rgba(255,255,255,0.07)",
              }}
            >
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  gap: "8px",
                  marginBottom: "5px",
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
                  <strong className="gold-accent">{c.authorBattletag}</strong>
                  <span className="meta">
                    {new Date(c.createdAt * 1000).toLocaleDateString()}
                  </span>
                </div>
                {effectiveUser && effectiveUser.id === c.authorUserId && (
                  <button
                    type="button"
                    className="lf-mini-btn"
                    onClick={() => void handleDelete(c.id)}
                    title="Delete your comment"
                  >
                    <TrashIcon />
                  </button>
                )}
              </div>
              <div
                style={{
                  whiteSpace: "pre-wrap",
                  lineHeight: 1.5,
                  fontSize: "13px",
                }}
              >
                {c.body}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export function CodexView(props: CodexViewProps) {
  const [flavor, setFlavor] = useState<string>(() =>
    normalizeGameFlavor(props.defaultFlavor || "forever"),
  );
  const [query, setQuery] = useState(props.initialQuery || "");

  useEffect(() => {
    if (props.initialQuery !== undefined && props.initialQuery !== "") {
      setQuery(props.initialQuery);
    }
  }, [props.initialQuery]);
  const [kindFilter, setKindFilter] = useState<CodexEntityKind>("all");
  const [zoneFilter, setZoneFilter] = useState("");
  const [stats, setStats] = useState<CodexStats | null>(
    () => props.initialData?.stats ?? null,
  );
  const [zones, setZones] = useState<CodexZoneSummary[]>(
    () => props.initialData?.zones ?? [],
  );
  const [results, setResults] = useState<CodexSearchHit[]>(
    () => props.initialData?.results ?? [],
  );
  const [loadingList, setLoadingList] = useState(false);
  const [syncingDesktop, setSyncingDesktop] = useState(false);
  const [syncState, setSyncState] = useState<CodexSyncSummary | null>(null);

  const effectiveUser =
    props.authUser !== undefined
      ? props.authUser
      : loadWebAuthSession()?.user ?? null;

  const pendingLocalCount =
    (syncState?.pendingItems ?? 0) +
    (syncState?.pendingQuests ?? 0) +
    (syncState?.pendingNpcs ?? 0) +
    (syncState?.pendingObjects ?? 0) +
    (syncState?.pendingSpells ?? 0);

  const [internalSelected, setInternalSelected] =
    useState<SelectedCodexEntity | null>(props.selectedEntity ?? null);
  const selected =
    props.selectedEntity !== undefined ? props.selectedEntity : internalSelected;

  const [loadingDetail, setLoadingDetail] = useState(false);
  const [detailError, setDetailError] = useState<string | null>(
    () => props.initialData?.detailError ?? null,
  );
  const [itemDetail, setItemDetail] = useState<CodexItemDetail | null>(
    () => props.initialData?.itemDetail ?? null,
  );
  const [spellDetail, setSpellDetail] = useState<CodexSpellDetail | null>(
    () => props.initialData?.spellDetail ?? null,
  );
  const [questDetail, setQuestDetail] = useState<CodexQuestDetail | null>(
    () => props.initialData?.questDetail ?? null,
  );
  const [npcDetail, setNpcDetail] = useState<CodexNpcDetail | null>(
    () => props.initialData?.npcDetail ?? null,
  );
  const [objectDetail, setObjectDetail] = useState<CodexObjectDetail | null>(
    () => props.initialData?.objectDetail ?? null,
  );

  const autoSyncedKeyRef = useRef<string>("");

  function notify(msg: string, isErr = false) {
    props.showToast?.(msg, isErr);
  }

  function selectEntity(next: SelectedCodexEntity | null) {
    setInternalSelected(next);
    props.onSelectEntity?.(next);
  }

  useEffect(() => {
    const next = normalizeGameFlavor(props.defaultFlavor || "forever");
    if (next !== flavor) {
      setFlavor(next);
      setZoneFilter("");
    }
  }, [props.defaultFlavor]);

  async function refreshOverview(targetFlavor = flavor) {
    try {
      const [st, zs] = await Promise.all([
        sharedClient.getCodexStats(targetFlavor),
        sharedClient.listCodexZones(targetFlavor),
      ]);
      setStats(st);
      setZones(zs);
    } catch {
      // Keep UI responsive offline
    }
  }

  useEffect(() => {
    if (
      props.initialData?.stats &&
      normalizeGameFlavor(props.initialData.flavor) === flavor
    ) {
      setStats(props.initialData.stats);
      if (props.initialData.zones) setZones(props.initialData.zones);
      return;
    }
    void refreshOverview(flavor);
  }, [flavor, props.initialData]);

  // Passive auto-harvest & catch-up sync on Desktop when entering Codex or signing into Battle.net
  useEffect(() => {
    const c = props.activeDesktopClient;
    if (!isTauriDesktop() || !c) return;
    const syncKey = `${String((c as { id?: string })?.id ?? "client")}:${effectiveUser?.id ?? "anon"}`;
    if (autoSyncedKeyRef.current === syncKey) return;
    autoSyncedKeyRef.current = syncKey;
    void sharedClient
      .syncPassiveCodexFromClient(c)
      .then((res) => {
        setSyncState(res);
        if (
          res.uploadedItems > 0 ||
          res.uploadedQuests > 0 ||
          res.uploadedNpcs > 0 ||
          res.uploadedDropSamples > 0
        ) {
          notify(
            `Synced ${res.uploadedItems} items, ${res.uploadedQuests} quests & ${res.uploadedDropSamples} loot samples to LiteForge DB.`,
          );
          void refreshOverview(flavor);
        }
      })
      .catch(() => {});
  }, [props.activeDesktopClient, effectiveUser?.id]);

  useEffect(() => {
    if (!props.externalSyncSummary) return;
    setSyncState(props.externalSyncSummary);
    const upTotal =
      props.externalSyncSummary.uploadedItems +
      props.externalSyncSummary.uploadedQuests +
      props.externalSyncSummary.uploadedNpcs +
      (props.externalSyncSummary.uploadedObjects ?? 0) +
      (props.externalSyncSummary.uploadedSpells ?? 0) +
      props.externalSyncSummary.uploadedDropSamples;
    if (upTotal > 0) {
      void refreshOverview(flavor);
    }
  }, [props.externalSyncSummary]);

  // Debounced search
  useEffect(() => {
    if (
      props.initialData?.results &&
      normalizeGameFlavor(props.initialData.flavor) === flavor &&
      query === (props.initialQuery || "") &&
      kindFilter === "all" &&
      zoneFilter === ""
    ) {
      setResults(props.initialData.results);
      setLoadingList(false);
      return;
    }
    let cancelled = false;
    setLoadingList(true);
    const timer = setTimeout(() => {
      void sharedClient
        .searchCodex({
          q: query,
          kind: kindFilter,
          flavor,
          zone: zoneFilter,
          limit: 60,
        })
        .then((resp) => {
          if (!cancelled) setResults(resp.results);
        })
        .catch((err) => {
          if (!cancelled) notify(String(err), true);
        })
        .finally(() => {
          if (!cancelled) setLoadingList(false);
        });
    }, query.trim() ? 140 : 10);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [query, kindFilter, flavor, zoneFilter]);

  // Entity detail loader
  useEffect(() => {
    if (!selected) {
      setItemDetail(null);
      setSpellDetail(null);
      setQuestDetail(null);
      setNpcDetail(null);
      setObjectDetail(null);
      setDetailError(null);
      return;
    }
    if (
      props.initialData &&
      normalizeGameFlavor(props.initialData.flavor) === flavor &&
      ((selected.kind === "item" && props.initialData.itemDetail?.id === selected.id) ||
        (selected.kind === "spell" && props.initialData.spellDetail?.id === selected.id) ||
        (selected.kind === "quest" && props.initialData.questDetail?.id === selected.id) ||
        (selected.kind === "npc" && props.initialData.npcDetail?.id === selected.id) ||
        (selected.kind === "object" && props.initialData.objectDetail?.id === selected.id))
    ) {
      setItemDetail(selected.kind === "item" ? (props.initialData.itemDetail ?? null) : null);
      setSpellDetail(selected.kind === "spell" ? (props.initialData.spellDetail ?? null) : null);
      setQuestDetail(selected.kind === "quest" ? (props.initialData.questDetail ?? null) : null);
      setNpcDetail(selected.kind === "npc" ? (props.initialData.npcDetail ?? null) : null);
      setObjectDetail(selected.kind === "object" ? (props.initialData.objectDetail ?? null) : null);
      setDetailError(props.initialData.detailError ?? null);
      setLoadingDetail(false);
      return;
    }
    let cancelled = false;
    setDetailError(null);
    setItemDetail(null);
    setSpellDetail(null);
    setQuestDetail(null);
    setNpcDetail(null);
    setObjectDetail(null);

    const targetFlavor = flavor === "all" ? "forever" : flavor;
    const load = async () => {
      try {
        if (selected.kind === "item") {
          const d = await sharedClient.getCodexItem(selected.id, targetFlavor);
          if (!cancelled) setItemDetail(d);
        } else if (selected.kind === "spell") {
          const d = await sharedClient.getCodexSpell(selected.id, targetFlavor);
          if (!cancelled) setSpellDetail(d);
        } else if (selected.kind === "quest") {
          const d = await sharedClient.getCodexQuest(selected.id, targetFlavor);
          if (!cancelled) setQuestDetail(d);
        } else if (selected.kind === "npc") {
          const d = await sharedClient.getCodexNpc(selected.id, targetFlavor);
          if (!cancelled) setNpcDetail(d);
        } else if (selected.kind === "object") {
          const d = await sharedClient.getCodexObject(selected.id, targetFlavor);
          if (!cancelled) setObjectDetail(d);
        }
      } catch (err) {
        if (!cancelled) setDetailError(String(err));
      } finally {
        if (!cancelled) setLoadingDetail(false);
      }
    };
    void load();
    return () => {
      cancelled = true;
    };
  }, [selected?.kind, selected?.id, flavor]);

  async function handleManualDesktopSync() {
    if (!props.activeDesktopClient) return;
    setSyncingDesktop(true);
    try {
      const res = await sharedClient.syncPassiveCodexFromClient(
        props.activeDesktopClient,
      );
      setSyncState(res);
      if (res.requiresAuth || !effectiveUser) {
        const queued =
          (res.pendingItems ?? 0) +
          (res.pendingQuests ?? 0) +
          (res.pendingNpcs ?? 0) +
          (res.pendingObjects ?? 0) +
          (res.pendingSpells ?? 0);
        notify(
          queued > 0
            ? `Saved ${queued.toLocaleString()} Companion discoveries locally on disk — sign in with Battle.net to sync them to LiteForge Codex.`
            : "Sign in with Battle.net to sync Companion discoveries to LiteForge Codex.",
        );
        props.onRequestLogin?.(() => {
          void handleManualDesktopSync();
        });
        return;
      }
      if (
        res.uploadedItems === 0 &&
        res.uploadedQuests === 0 &&
        res.uploadedNpcs === 0 &&
        res.uploadedDropSamples === 0
      ) {
        notify(
          `Codex is up to date (${res.localItemsTracked} items, ${res.localQuestsTracked} quests & ${res.localNpcsTracked} NPCs tracked locally).`,
        );
      } else {
        notify(
          `Uploaded ${res.uploadedItems} items, ${res.uploadedQuests} quests, ${res.uploadedNpcs} NPCs & ${res.uploadedDropSamples} drop samples!`,
        );
        await refreshOverview(flavor);
      }
    } catch (err) {
      notify(String(err), true);
    } finally {
      setSyncingDesktop(false);
    }
  }

  function copyPermalink(kind: string, id: number) {
    const base =
      !isTauriDesktop() && typeof window !== "undefined"
        ? window.location.origin
        : DEFAULT_SERVER_BASE;
    const url = `${base}${buildCodexPath(flavor, { kind, id })}`;
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(url);
    }
    notify(`Copied permalink: ${url}`);
  }

  const featuredZones = useMemo(() => zones.slice(0, 14), [zones]);

  return (
    <div className="lf-codex-wrap">
      {/* Header */}
      <div className="stage-header has-tabs">
        <div className="stage-title-row">
          <div>
            <h2 style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <GlobeIcon />
              <span>LiteForge Codex</span>
              <span className="lf-codex-chip forever">
                {getFlavorInfo(flavor).label}
              </span>
            </h2>
            <p className="stage-sub">
              Live persistent server database of items, searchable tooltip
              stats, spells, quests, multi-pin NPC &amp; node spawn maps, real
              drop rates, and Battle.net comments.
            </p>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: "8px", flexWrap: "wrap" }}>
            {isTauriDesktop() &&
              Boolean(props.activeDesktopClient) &&
              props.companionInstalled !== undefined &&
              (!props.companionInstalled || props.companionOutdated ? (
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => props.onInstallCompanion?.()}
                  title="Install or update the modular LiteForge Companion WoW addon (includes Codex Collector, Leveling Guide HUD & Cooldowns)"
                >
                  <RefreshIcon />
                  <span>
                    {props.companionInstalled
                      ? "Update Companion Addon"
                      : "Install Companion Addon"}
                  </span>
                </button>
              ) : props.onOpenCompanionHub ? (
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => props.onOpenCompanionHub?.()}
                  title="Open LiteForge Companion Hub"
                >
                  <span>● Companion Active</span>
                </button>
              ) : null)}
            {isTauriDesktop() &&
              Boolean(props.activeDesktopClient) &&
              effectiveUser && (
                <span
                  className="lf-codex-chip live"
                  title={
                    syncState?.fileSha256
                      ? `SavedVariables SHA-256 ${syncState.fileSha256.slice(0, 10)}…${syncState.batchSha256 ? ` • Batch SHA-256 ${syncState.batchSha256.slice(0, 10)}…` : ""}${syncState.lastUploadedAt ? ` • Last uploaded ${new Date(syncState.lastUploadedAt * 1000).toLocaleString()}` : ""} • Checked automatically every 10 minutes`
                      : "Companion discoveries are SHA-256 hashed to prevent duplicates and auto-uploaded every 10 minutes"
                  }
                >
                  Auto-Sync (10m)
                </span>
              )}
            {isTauriDesktop() && Boolean(props.activeDesktopClient) && (
              <button
                type="button"
                className="primary"
                disabled={syncingDesktop}
                onClick={() => void handleManualDesktopSync()}
                title={
                  effectiveUser
                    ? "Upload newly observed items, quests, NPCs & loot drop counts from LiteForgeCompanion"
                    : "Companion discoveries are spooled locally on disk until you sign in with Battle.net"
                }
              >
                {effectiveUser ? <UploadIcon /> : <UserIcon />}
                <span>
                  {syncingDesktop
                    ? "Syncing..."
                    : effectiveUser
                      ? pendingLocalCount > 0
                        ? `Sync Discoveries (${pendingLocalCount.toLocaleString()})`
                        : "Sync Discoveries"
                      : pendingLocalCount > 0
                        ? `Sign in to Sync (${pendingLocalCount.toLocaleString()} local)`
                        : "Sign in to Sync"}
                </span>
              </button>
            )}
          </div>
        </div>

        {/* Stats Strip */}
        {stats && (
          <div className="lf-codex-stats-strip">
            <span>
              <strong>{stats.itemCount.toLocaleString()}</strong> Items
            </span>
            <span>•</span>
            <span>
              <strong>{(stats.spellCount ?? 0).toLocaleString()}</strong> Spells
            </span>
            <span>•</span>
            <span>
              <strong>{stats.questCount.toLocaleString()}</strong> Quests
            </span>
            <span>•</span>
            <span>
              <strong>{stats.npcCount.toLocaleString()}</strong> NPCs
            </span>
            <span>•</span>
            <span>
              <strong>{stats.objectCount.toLocaleString()}</strong> Objects
            </span>
            <span>•</span>
            <span className="gold-accent">
              <strong>{stats.dropSamples.toLocaleString()}</strong> Loot Samples
            </span>
            {(stats.commentCount ?? 0) > 0 && (
              <>
                <span>•</span>
                <span>
                  <strong>{(stats.commentCount ?? 0).toLocaleString()}</strong>{" "}
                  Comments
                </span>
              </>
            )}
          </div>
        )}

        {/* Search & Kind Tabs */}
        <div className="lf-codex-toolbar">
          <div className="search-box" style={{ flex: "1", minWidth: "240px" }}>
            <SearchIcon />
            <input
              type="text"
              placeholder="Search item names, tooltip stats (+hit, spell power), spells, quests, NPCs, nodes, or #ID..."
              value={query}
              onChange={(e) => {
                setQuery(e.currentTarget.value);
                if (selected) selectEntity(null);
              }}
            />
            {(query || zoneFilter) && (
              <button
                type="button"
                className="clear-btn"
                onClick={() => {
                  setQuery("");
                  setZoneFilter("");
                }}
              >
                ×
              </button>
            )}
          </div>

          <div className="lf-kind-pills">
            {(
              [
                ["all", "All"],
                ["item", "Items"],
                ["spell", "Spells"],
                ["quest", "Quests"],
                ["npc", "NPCs"],
                ["object", "Objects"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                type="button"
                key={k}
                className={kindFilter === k ? "active" : ""}
                onClick={() => {
                  setKindFilter(k);
                  if ((k === "item" || k === "spell") && zoneFilter) {
                    setZoneFilter("");
                  }
                  if (selected) selectEntity(null);
                }}
              >
                {lbl}
              </button>
            ))}
          </div>
        </div>

        {/* Zone Quick-Filter Strip */}
        {featuredZones.length > 0 &&
          kindFilter !== "item" &&
          kindFilter !== "spell" && (
          <div className="lf-zone-pills-row">
            <span className="lf-zone-pills-label">Zones:</span>
            <button
              type="button"
              className={`lf-zone-pill ${zoneFilter === "" ? "active" : ""}`}
              onClick={() => {
                setZoneFilter("");
                if (selected) selectEntity(null);
              }}
            >
              All Zones
            </button>
            {featuredZones.map((z) => (
              <button
                type="button"
                key={z.zoneName}
                className={`lf-zone-pill ${zoneFilter === z.zoneName ? "active" : ""} ${z.isCustomForever ? "forever" : ""}`}
                onClick={() => {
                  setZoneFilter(zoneFilter === z.zoneName ? "" : z.zoneName);
                  if (selected) selectEntity(null);
                }}
              >
                {z.zoneName}
                {z.maxLevel > 0 && (
                  <span className="lf-zone-pill-lvl">
                    {z.minLevel > 0 && z.minLevel !== z.maxLevel
                      ? `${z.minLevel}–${z.maxLevel}`
                      : z.maxLevel}
                  </span>
                )}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* Main Content Body */}
      <div className="stage-body lf-codex-body">
        {selected ? (
          <div className="lf-codex-detail-pane">
            <div className="lf-codex-breadcrumb">
              <button
                type="button"
                className="lf-mini-btn"
                onClick={() => selectEntity(null)}
              >
                ← Back to Results
              </button>
              <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
                <span className="meta">
                  {selected.kind.toUpperCase()} #{selected.id}
                </span>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => copyPermalink(selected.kind, selected.id)}
                >
                  <ShareIcon />
                  <span>Copy Web Link</span>
                </button>
              </div>
            </div>

            {loadingDetail ? (
              <div className="empty-state">
                <RefreshIcon />
                <p>Loading {selected.kind} #{selected.id}...</p>
              </div>
            ) : detailError ? (
              <div className="empty-state">
                <p>{detailError}</p>
                <button type="button" onClick={() => selectEntity(null)}>
                  Back to Search
                </button>
              </div>
            ) : itemDetail ? (
              <div className="lf-entity-grid">
                <div className="lf-entity-main">
                  <WowTooltipCard
                    name={itemDetail.name}
                    quality={itemDetail.quality}
                    itemLevel={itemDetail.itemLevel}
                    reqLevel={itemDetail.reqLevel}
                    typeLabel={itemDetail.typeLabel}
                    subtypeLabel={itemDetail.subtypeLabel}
                    equipLoc={itemDetail.equipLoc}
                    sellCopper={itemDetail.sellCopper}
                    tooltipLines={itemDetail.tooltipLines}
                    isCustomForever={itemDetail.isCustomForever}
                    crowdsourced={itemDetail.crowdsourced}
                  />

                  {/* Dropped By NPCs */}
                  {itemDetail.droppedBy.length > 0 && (
                    <div className="lf-section-card">
                      <h3>
                        Dropped By ({itemDetail.droppedBy.length})
                      </h3>
                      <table className="lf-data-table">
                        <thead>
                          <tr>
                            <th>NPC</th>
                            <th>Zone</th>
                            <th>Level</th>
                            <th style={{ textAlign: "right" }}>Drop Chance</th>
                          </tr>
                        </thead>
                        <tbody>
                          {itemDetail.droppedBy.map((d) => (
                            <tr
                              key={d.npcId}
                              className="clickable"
                              onClick={() =>
                                selectEntity({ kind: "npc", id: d.npcId })
                              }
                            >
                              <td>
                                <strong>{d.npcName}</strong>
                                {d.rank >= 3 ? (
                                  <span className="lf-codex-chip boss">Boss</span>
                                ) : d.rank === 1 ? (
                                  <span className="lf-codex-chip elite">Elite</span>
                                ) : d.rank === 2 || d.rank === 4 ? (
                                  <span className="lf-codex-chip rare">Rare</span>
                                ) : null}
                              </td>
                              <td>
                                {d.zoneName || "—"}
                                {d.x > 0 && d.y > 0 && (
                                  <span className="meta">
                                    {" "}
                                    ({d.x.toFixed(1)}, {d.y.toFixed(1)})
                                  </span>
                                )}
                              </td>
                              <td>
                                {d.maxLevel > 0
                                  ? d.minLevel > 0 && d.minLevel !== d.maxLevel
                                    ? `${d.minLevel}–${d.maxLevel}`
                                    : d.maxLevel
                                  : "—"}
                              </td>
                              <td style={{ textAlign: "right" }}>
                                {d.dropPct != null ? (
                                  <span className="gold-accent">
                                    <strong>{d.dropPct.toFixed(1)}%</strong>{" "}
                                    <span className="meta">
                                      ({d.dropCount}/{d.killSamples})
                                    </span>
                                  </span>
                                ) : (
                                  <span className="meta">Confirmed Drop</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}

                  {/* Contained In Chests / Nodes */}
                  {(itemDetail.containedIn?.length ?? 0) > 0 && (
                    <div className="lf-section-card">
                      <h3>
                        Contained In Chests &amp; Nodes (
                        {itemDetail.containedIn!.length})
                      </h3>
                      <table className="lf-data-table">
                        <thead>
                          <tr>
                            <th>Object / Node</th>
                            <th>Zone</th>
                            <th style={{ textAlign: "right" }}>Drop Rate</th>
                          </tr>
                        </thead>
                        <tbody>
                          {itemDetail.containedIn!.map((o) => (
                            <tr
                              key={o.objectId}
                              className="clickable"
                              onClick={() =>
                                selectEntity({
                                  kind: "object",
                                  id: o.objectId,
                                })
                              }
                            >
                              <td>
                                <strong>{o.objectName}</strong>{" "}
                                <span className="lf-codex-chip neutral">
                                  {o.objectType}
                                </span>
                              </td>
                              <td>
                                {o.zoneName || "—"}
                                {o.x > 0 && o.y > 0 && (
                                  <span className="meta">
                                    {" "}
                                    ({o.x.toFixed(1)}, {o.y.toFixed(1)})
                                  </span>
                                )}
                              </td>
                              <td style={{ textAlign: "right" }}>
                                {o.dropPct != null ? (
                                  <span className="gold-accent">
                                    <strong>{o.dropPct.toFixed(1)}%</strong>{" "}
                                    <span className="meta">
                                      ({o.dropCount}/{o.openSamples})
                                    </span>
                                  </span>
                                ) : (
                                  <span className="meta">Observed</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}

                  {/* Sold By Vendors */}
                  {itemDetail.soldBy.length > 0 && (
                    <div className="lf-section-card">
                      <h3>Sold By Vendors ({itemDetail.soldBy.length})</h3>
                      <table className="lf-data-table">
                        <thead>
                          <tr>
                            <th>Vendor</th>
                            <th>Zone</th>
                            <th>Faction</th>
                            <th style={{ textAlign: "right" }}>Price</th>
                          </tr>
                        </thead>
                        <tbody>
                          {itemDetail.soldBy.map((v) => (
                            <tr
                              key={v.npcId}
                              className="clickable"
                              onClick={() =>
                                selectEntity({ kind: "npc", id: v.npcId })
                              }
                            >
                              <td>
                                <strong>{v.npcName}</strong>
                                {v.subName && (
                                  <div className="meta">&lt;{v.subName}&gt;</div>
                                )}
                              </td>
                              <td>
                                {v.zoneName || "—"}
                                {v.x > 0 && v.y > 0 && (
                                  <span className="meta">
                                    {" "}
                                    ({v.x.toFixed(1)}, {v.y.toFixed(1)})
                                  </span>
                                )}
                              </td>
                              <td>
                                <FactionBadge faction={v.faction} />
                              </td>
                              <td style={{ textAlign: "right" }}>
                                {v.priceCopper > 0 ? (
                                  <CopperPrice copper={v.priceCopper} />
                                ) : (
                                  <span className="meta">Vendor</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}

                  <CodexCommentsSection
                    flavor={itemDetail.flavor}
                    kind="item"
                    entityId={itemDetail.id}
                    initialComments={itemDetail.comments}
                    authUser={props.authUser}
                    onRequestLogin={props.onRequestLogin}
                    notify={notify}
                  />
                </div>

                {/* Right Sidebar: Market Price + Quest Links + In-Game Link */}
                <div className="lf-entity-side">
                  <div className="lf-section-card">
                    <h4>Auction House Market</h4>
                    {itemDetail.market ? (
                      <div className="lf-market-mini">
                        <div className="lf-market-price-big">
                          <CopperPrice copper={itemDetail.market.latestCopper} />
                        </div>
                        <div className="meta">
                          Realm: <strong>{itemDetail.market.realm}</strong> •{" "}
                          {itemDetail.market.day}
                        </div>
                        <div className="meta" style={{ marginTop: "4px" }}>
                          Range:{" "}
                          <CopperPrice copper={itemDetail.market.lowCopper} /> –{" "}
                          <CopperPrice copper={itemDetail.market.highCopper} />
                        </div>
                        {props.onJumpToMarket && (
                          <button
                            type="button"
                            className="lf-mini-btn"
                            style={{ marginTop: "10px", width: "100%" }}
                            onClick={() =>
                              props.onJumpToMarket?.(
                                itemDetail.name,
                                itemDetail.id,
                              )
                            }
                          >
                            <TrendingUpIcon />
                            <span>Open OHLC Chart in Market</span>
                          </button>
                        )}
                      </div>
                    ) : (
                      <p className="meta">
                        No recent Auction House scans uploaded for this item
                        (likely Bind on Pickup or unauctioned).
                      </p>
                    )}
                  </div>

                  {itemDetail.startsQuest && (
                    <div className="lf-section-card">
                      <h4>Starts Quest</h4>
                      <button
                        type="button"
                        className="lf-link-row"
                        onClick={() =>
                          selectEntity({
                            kind: "quest",
                            id: itemDetail.startsQuest!.id,
                          })
                        }
                      >
                        <strong>{itemDetail.startsQuest.name}</strong>
                        <span className="meta">
                          Lv {itemDetail.startsQuest.questLevel}
                        </span>
                      </button>
                    </div>
                  )}

                  {itemDetail.rewardFromQuests.length > 0 && (
                    <div className="lf-section-card">
                      <h4>
                        Reward From ({itemDetail.rewardFromQuests.length})
                      </h4>
                      <div className="lf-link-stack">
                        {itemDetail.rewardFromQuests.map((rq) => (
                          <button
                            type="button"
                            key={rq.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: rq.id })
                            }
                          >
                            <span>{rq.name}</span>
                            <span className="meta">
                              {rq.zoneName ? `${rq.zoneName} · ` : ""}Lv{" "}
                              {rq.questLevel || rq.reqLevel}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  <div className="lf-section-card">
                    <h4>In-Game Macros</h4>
                    <button
                      type="button"
                      className="lf-mini-btn"
                      style={{ width: "100%" }}
                      onClick={() => {
                        const script = `/run DEFAULT_CHAT_FRAME:AddMessage("\\124cffffffff\\124Hitem:${itemDetail.id}:0:0:0\\124h[${itemDetail.name}]\\124h\\124r")`;
                        if (
                          typeof navigator !== "undefined" &&
                          navigator.clipboard
                        ) {
                          void navigator.clipboard.writeText(script);
                        }
                        notify("Copied in-game chat item link command!");
                      }}
                    >
                      <CopyIcon />
                      <span>Copy In-Game Item Link</span>
                    </button>
                  </div>
                </div>
              </div>
            ) : spellDetail ? (
              <div className="lf-entity-grid">
                <div className="lf-entity-main">
                  <SpellTooltipCard
                    name={spellDetail.name}
                    rankText={spellDetail.rankText}
                    school={spellDetail.school}
                    className={spellDetail.className}
                    reqLevel={spellDetail.reqLevel}
                    costText={spellDetail.costText}
                    rangeText={spellDetail.rangeText}
                    castTimeText={spellDetail.castTimeText}
                    cooldownText={spellDetail.cooldownText}
                    tooltipLines={spellDetail.tooltipLines}
                    isCustomForever={spellDetail.isCustomForever}
                  />
                  <CodexCommentsSection
                    flavor={spellDetail.flavor}
                    kind="spell"
                    entityId={spellDetail.id}
                    initialComments={spellDetail.comments}
                    authUser={props.authUser}
                    onRequestLogin={props.onRequestLogin}
                    notify={notify}
                  />
                </div>
                <div className="lf-entity-side">
                  <div className="lf-section-card">
                    <h4>Spell Metadata</h4>
                    <div className="meta" style={{ lineHeight: 1.6 }}>
                      <div>
                        Spell ID: <strong>#{spellDetail.id}</strong>
                      </div>
                      {spellDetail.className && (
                        <div>
                          Class: <strong>{spellDetail.className}</strong>
                        </div>
                      )}
                      {spellDetail.rankText && (
                        <div>
                          Rank: <strong>{spellDetail.rankText}</strong>
                        </div>
                      )}
                      <div>
                        Observed Samples:{" "}
                        <strong>{spellDetail.sampleCount}</strong>
                      </div>
                    </div>
                    <button
                      type="button"
                      className="lf-mini-btn"
                      style={{ width: "100%", marginTop: "10px" }}
                      onClick={() => {
                        const macro = `/cast ${spellDetail.name}${spellDetail.rankText ? `(${spellDetail.rankText})` : ""}`;
                        if (
                          typeof navigator !== "undefined" &&
                          navigator.clipboard
                        ) {
                          void navigator.clipboard.writeText(macro);
                        }
                        notify(`Copied macro: ${macro}`);
                      }}
                    >
                      <CopyIcon />
                      <span>Copy /cast Macro</span>
                    </button>
                  </div>
                </div>
              </div>
            ) : questDetail ? (
              <div className="lf-entity-grid">
                <div className="lf-entity-main">
                  <div className="lf-section-card">
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "8px",
                        flexWrap: "wrap",
                      }}
                    >
                      <h2 style={{ margin: 0 }}>{questDetail.name}</h2>
                      {questDetail.isCustomForever && <ForeverCustomBadge />}
                      {questDetail.crowdsourced && <CrowdsourcedBadge />}
                      <FactionBadge faction={questDetail.faction} />
                    </div>
                    <div className="lf-quest-meta-row">
                      {questDetail.questLevel > 0 && (
                        <span>
                          Level <strong>{questDetail.questLevel}</strong>
                        </span>
                      )}
                      {questDetail.reqLevel > 0 && (
                        <span>
                          Requires Level <strong>{questDetail.reqLevel}</strong>
                        </span>
                      )}
                      {questDetail.zoneName && (
                        <span>
                          Zone: <strong>{questDetail.zoneName}</strong>
                        </span>
                      )}
                      {questDetail.classNames.length > 0 && (
                        <span>
                          Class:{" "}
                          <strong>{questDetail.classNames.join(", ")}</strong>
                        </span>
                      )}
                      {questDetail.xpReward > 0 && (
                        <span className="gold-accent">
                          <strong>
                            {questDetail.xpReward.toLocaleString()} XP
                          </strong>
                        </span>
                      )}
                      {questDetail.moneyCopper > 0 && (
                        <span>
                          Reward:{" "}
                          <CopperPrice copper={questDetail.moneyCopper} />
                        </span>
                      )}
                    </div>

                    {questDetail.objectives && (
                      <div className="lf-quest-text-block">
                        <h4>Objectives</h4>
                        <p>{questDetail.objectives}</p>
                      </div>
                    )}

                    {questDetail.description && (
                      <div className="lf-quest-text-block">
                        <h4>Description</h4>
                        <p>{questDetail.description}</p>
                      </div>
                    )}

                    {(questDetail.choiceItems.length > 0 ||
                      questDetail.rewardItems.length > 0) && (
                      <div className="lf-quest-rewards-block">
                        {questDetail.choiceItems.length > 0 && (
                          <div>
                            <h4>Choose One of:</h4>
                            <div className="lf-item-pill-grid">
                              {questDetail.choiceItems.map((it) => (
                                <button
                                  type="button"
                                  key={it.id}
                                  className="lf-item-pill"
                                  onClick={() =>
                                    selectEntity({ kind: "item", id: it.id })
                                  }
                                >
                                  <span
                                    style={{
                                      color: qualityHex(it.quality),
                                      fontWeight: 600,
                                    }}
                                  >
                                    {it.name}
                                  </span>
                                  <span className="meta">
                                    {it.subtypeLabel || it.typeLabel}
                                    {it.itemLevel > 0
                                      ? ` · iLvl ${it.itemLevel}`
                                      : ""}
                                  </span>
                                </button>
                              ))}
                            </div>
                          </div>
                        )}
                        {questDetail.rewardItems.length > 0 && (
                          <div style={{ marginTop: "12px" }}>
                            <h4>Rewards:</h4>
                            <div className="lf-item-pill-grid">
                              {questDetail.rewardItems.map((it) => (
                                <button
                                  type="button"
                                  key={it.id}
                                  className="lf-item-pill"
                                  onClick={() =>
                                    selectEntity({ kind: "item", id: it.id })
                                  }
                                >
                                  <span
                                    style={{
                                      color: qualityHex(it.quality),
                                      fontWeight: 600,
                                    }}
                                  >
                                    {it.name}
                                  </span>
                                  <span className="meta">
                                    {it.subtypeLabel || it.typeLabel}
                                    {it.itemLevel > 0
                                      ? ` · iLvl ${it.itemLevel}`
                                      : ""}
                                  </span>
                                </button>
                              ))}
                            </div>
                          </div>
                        )}
                      </div>
                    )}
                  </div>

                  {questDetail.startNpcs[0] && (
                    <ZoneMapPinCard
                      zoneName={
                        questDetail.startNpcs[0].zoneName || questDetail.zoneName
                      }
                      x={questDetail.startNpcs[0].x}
                      y={questDetail.startNpcs[0].y}
                      label={questDetail.startNpcs[0].name}
                      onCopyWay={(cmd) => notify(`Copied: ${cmd}`)}
                    />
                  )}

                  <CodexCommentsSection
                    flavor={questDetail.flavor}
                    kind="quest"
                    entityId={questDetail.id}
                    initialComments={questDetail.comments}
                    authUser={props.authUser}
                    onRequestLogin={props.onRequestLogin}
                    notify={notify}
                  />
                </div>

                <div className="lf-entity-side">
                  <div className="lf-section-card">
                    <h4>Quest Givers &amp; Turn-In</h4>
                    {questDetail.startNpcs.length > 0 && (
                      <div style={{ marginBottom: "10px" }}>
                        <div className="meta" style={{ marginBottom: "4px" }}>
                          Starts at:
                        </div>
                        {questDetail.startNpcs.map((n) => (
                          <button
                            type="button"
                            key={n.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "npc", id: n.id })
                            }
                          >
                            <strong>{n.name}</strong>
                            <span className="meta">
                              {n.zoneName}
                              {n.x > 0
                                ? ` (${n.x.toFixed(1)}, ${n.y.toFixed(1)})`
                                : ""}
                            </span>
                          </button>
                        ))}
                      </div>
                    )}
                    {questDetail.endNpcs.length > 0 && (
                      <div>
                        <div className="meta" style={{ marginBottom: "4px" }}>
                          Ends at:
                        </div>
                        {questDetail.endNpcs.map((n) => (
                          <button
                            type="button"
                            key={n.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "npc", id: n.id })
                            }
                          >
                            <strong>{n.name}</strong>
                            <span className="meta">
                              {n.zoneName}
                              {n.x > 0
                                ? ` (${n.x.toFixed(1)}, ${n.y.toFixed(1)})`
                                : ""}
                            </span>
                          </button>
                        ))}
                      </div>
                    )}
                  </div>

                  {(questDetail.preQuests.length > 0 ||
                    questDetail.nextQuest) && (
                    <div className="lf-section-card">
                      <h4>Quest Chain</h4>
                      <div className="lf-link-stack">
                        {questDetail.preQuests.map((pq) => (
                          <button
                            type="button"
                            key={pq.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: pq.id })
                            }
                          >
                            <span>← {pq.name}</span>
                            <span className="meta">Prereq</span>
                          </button>
                        ))}
                        <div className="lf-link-row current">
                          <strong>● {questDetail.name}</strong>
                          <span className="meta">#{questDetail.id}</span>
                        </div>
                        {questDetail.nextQuest && (
                          <button
                            type="button"
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({
                                kind: "quest",
                                id: questDetail.nextQuest!.id,
                              })
                            }
                          >
                            <span>→ {questDetail.nextQuest.name}</span>
                            <span className="meta">Follow-up</span>
                          </button>
                        )}
                      </div>
                    </div>
                  )}
                </div>
              </div>
            ) : npcDetail ? (
              <div className="lf-entity-grid">
                <div className="lf-entity-main">
                  <div className="lf-section-card">
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "8px",
                        flexWrap: "wrap",
                      }}
                    >
                      <h2 style={{ margin: 0 }}>{npcDetail.name}</h2>
                      {npcDetail.subName && (
                        <span className="meta" style={{ fontSize: "14px" }}>
                          &lt;{npcDetail.subName}&gt;
                        </span>
                      )}
                      {npcDetail.rank >= 3 ? (
                        <span className="lf-codex-chip boss">Boss</span>
                      ) : npcDetail.rank === 1 ? (
                        <span className="lf-codex-chip elite">Elite</span>
                      ) : npcDetail.rank === 2 || npcDetail.rank === 4 ? (
                        <span className="lf-codex-chip rare">Rare</span>
                      ) : null}
                      {npcDetail.isCustomForever && <ForeverCustomBadge />}
                      {npcDetail.crowdsourced && <CrowdsourcedBadge />}
                      <FactionBadge faction={npcDetail.faction} />
                    </div>
                    <div className="lf-quest-meta-row">
                      {npcDetail.maxLevel > 0 && (
                        <span>
                          Level{" "}
                          <strong>
                            {npcDetail.minLevel > 0 &&
                            npcDetail.minLevel !== npcDetail.maxLevel
                              ? `${npcDetail.minLevel}–${npcDetail.maxLevel}`
                              : npcDetail.maxLevel}
                          </strong>
                        </span>
                      )}
                      <span>
                        Classification: <strong>{npcDetail.classification}</strong>
                      </span>
                      {npcDetail.creatureType && (
                        <span>
                          Type: <strong>{npcDetail.creatureType}</strong>
                        </span>
                      )}
                      {(npcDetail.maxHealth ?? 0) > 0 && (
                        <span>
                          Health:{" "}
                          <strong>
                            {npcDetail.maxHealth!.toLocaleString()}
                          </strong>
                        </span>
                      )}
                      {npcDetail.zoneName && (
                        <span>
                          Zone: <strong>{npcDetail.zoneName}</strong>
                        </span>
                      )}
                      {npcDetail.killSamples > 0 && (
                        <span className="gold-accent">
                          <strong>
                            {npcDetail.killSamples.toLocaleString()}
                          </strong>{" "}
                          Looted Kills Sampled
                        </span>
                      )}
                    </div>
                  </div>

                  <ZoneMapPinCard
                    zoneName={npcDetail.zoneName}
                    x={npcDetail.x}
                    y={npcDetail.y}
                    spawns={npcDetail.spawns}
                    label={npcDetail.name}
                    onCopyWay={(cmd) => notify(`Copied: ${cmd}`)}
                  />

                  {npcDetail.loot.length > 0 && (
                    <div className="lf-section-card">
                      <h3>Loot Table ({npcDetail.loot.length})</h3>
                      <table className="lf-data-table">
                        <thead>
                          <tr>
                            <th>Item</th>
                            <th>Type</th>
                            <th>iLvl</th>
                            <th style={{ textAlign: "right" }}>Drop Rate</th>
                          </tr>
                        </thead>
                        <tbody>
                          {npcDetail.loot.map((l) => (
                            <tr
                              key={l.itemId}
                              className="clickable"
                              onClick={() =>
                                selectEntity({ kind: "item", id: l.itemId })
                              }
                            >
                              <td>
                                <strong
                                  style={{ color: qualityHex(l.quality) }}
                                >
                                  {l.itemName}
                                </strong>
                              </td>
                              <td className="meta">
                                {l.subtypeLabel || l.typeLabel}
                              </td>
                              <td>{l.itemLevel || "—"}</td>
                              <td style={{ textAlign: "right" }}>
                                {l.dropPct != null ? (
                                  <span className="gold-accent">
                                    <strong>{l.dropPct.toFixed(1)}%</strong>{" "}
                                    <span className="meta">
                                      ({l.dropCount}/{l.killSamples})
                                    </span>
                                  </span>
                                ) : (
                                  <span className="meta">Drops</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}

                  {npcDetail.vendorItems.length > 0 && (
                    <div className="lf-section-card">
                      <h3>Sells ({npcDetail.vendorItems.length})</h3>
                      <table className="lf-data-table">
                        <thead>
                          <tr>
                            <th>Item</th>
                            <th>Type</th>
                            <th style={{ textAlign: "right" }}>Price</th>
                          </tr>
                        </thead>
                        <tbody>
                          {npcDetail.vendorItems.map((v) => (
                            <tr
                              key={v.itemId}
                              className="clickable"
                              onClick={() =>
                                selectEntity({ kind: "item", id: v.itemId })
                              }
                            >
                              <td>
                                <strong
                                  style={{ color: qualityHex(v.quality) }}
                                >
                                  {v.itemName}
                                </strong>
                              </td>
                              <td className="meta">{v.typeLabel}</td>
                              <td style={{ textAlign: "right" }}>
                                {v.priceCopper > 0 ? (
                                  <CopperPrice copper={v.priceCopper} />
                                ) : (
                                  <span className="meta">Sold</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}

                  <CodexCommentsSection
                    flavor={npcDetail.flavor}
                    kind="npc"
                    entityId={npcDetail.id}
                    initialComments={npcDetail.comments}
                    authUser={props.authUser}
                    onRequestLogin={props.onRequestLogin}
                    notify={notify}
                  />
                </div>

                <div className="lf-entity-side">
                  {npcDetail.startsQuests.length > 0 && (
                    <div className="lf-section-card">
                      <h4>Starts Quests ({npcDetail.startsQuests.length})</h4>
                      <div className="lf-link-stack">
                        {npcDetail.startsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>! {q.name}</span>
                            <span className="meta">
                              Lv {q.questLevel || q.reqLevel}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {npcDetail.endsQuests.length > 0 && (
                    <div className="lf-section-card">
                      <h4>Ends Quests ({npcDetail.endsQuests.length})</h4>
                      <div className="lf-link-stack">
                        {npcDetail.endsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>? {q.name}</span>
                            <span className="meta">
                              Lv {q.questLevel || q.reqLevel}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              </div>
            ) : objectDetail ? (
              <div className="lf-entity-grid">
                <div className="lf-entity-main">
                  <div className="lf-section-card">
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "8px",
                        flexWrap: "wrap",
                      }}
                    >
                      <h2 style={{ margin: 0 }}>{objectDetail.name}</h2>
                      {objectDetail.objectType && (
                        <span className="lf-codex-chip neutral">
                          {objectDetail.objectType.toUpperCase()}
                        </span>
                      )}
                      {objectDetail.isCustomForever && <ForeverCustomBadge />}
                      <CrowdsourcedBadge />
                    </div>
                    <div className="lf-quest-meta-row">
                      <span>World Object #{objectDetail.id}</span>
                      {objectDetail.zoneName && (
                        <span>
                          Zone: <strong>{objectDetail.zoneName}</strong>
                        </span>
                      )}
                      {(objectDetail.openSamples ?? 0) > 0 && (
                        <span className="gold-accent">
                          <strong>
                            {objectDetail.openSamples!.toLocaleString()}
                          </strong>{" "}
                          Loots / Gathers Sampled
                        </span>
                      )}
                    </div>
                  </div>
                  <ZoneMapPinCard
                    zoneName={objectDetail.zoneName}
                    x={objectDetail.x}
                    y={objectDetail.y}
                    spawns={objectDetail.spawns}
                    label={objectDetail.name}
                    onCopyWay={(cmd) => notify(`Copied: ${cmd}`)}
                  />
                  {(objectDetail.loot?.length ?? 0) > 0 && (
                    <div className="lf-section-card">
                      <h3>
                        Contained Loot ({objectDetail.loot!.length})
                      </h3>
                      <table className="lf-data-table">
                        <thead>
                          <tr>
                            <th>Item</th>
                            <th>Type</th>
                            <th style={{ textAlign: "right" }}>Drop Rate</th>
                          </tr>
                        </thead>
                        <tbody>
                          {objectDetail.loot!.map((l) => (
                            <tr
                              key={l.itemId}
                              className="clickable"
                              onClick={() =>
                                selectEntity({ kind: "item", id: l.itemId })
                              }
                            >
                              <td>
                                <strong
                                  style={{ color: qualityHex(l.quality) }}
                                >
                                  {l.itemName}
                                </strong>
                              </td>
                              <td className="meta">
                                {l.subtypeLabel || l.typeLabel}
                              </td>
                              <td style={{ textAlign: "right" }}>
                                {l.dropPct != null ? (
                                  <span className="gold-accent">
                                    <strong>{l.dropPct.toFixed(1)}%</strong>{" "}
                                    <span className="meta">
                                      ({l.dropCount}/{l.killSamples})
                                    </span>
                                  </span>
                                ) : (
                                  <span className="meta">Observed</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                  <CodexCommentsSection
                    flavor={objectDetail.flavor}
                    kind="object"
                    entityId={objectDetail.id}
                    initialComments={objectDetail.comments}
                    authUser={props.authUser}
                    onRequestLogin={props.onRequestLogin}
                    notify={notify}
                  />
                </div>
                <div className="lf-entity-side">
                  {objectDetail.startsQuests.length > 0 && (
                    <div className="lf-section-card">
                      <h4>Starts Quests</h4>
                      <div className="lf-link-stack">
                        {objectDetail.startsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>! {q.name}</span>
                            <span className="meta">Lv {q.questLevel}</span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                  {objectDetail.endsQuests.length > 0 && (
                    <div className="lf-section-card">
                      <h4>Ends Quests</h4>
                      <div className="lf-link-stack">
                        {objectDetail.endsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>? {q.name}</span>
                            <span className="meta">Lv {q.questLevel}</span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              </div>
            ) : null}
          </div>
        ) : loadingList ? (
          <div className="empty-state">
            <RefreshIcon />
            <p>Searching LiteForge Codex...</p>
          </div>
        ) : results.length === 0 ? (
          <div className="empty-state">
            <GlobeIcon />
            <p>
              {query || zoneFilter ? (
                <>
                  No matching entries found for{" "}
                  <strong>{query || zoneFilter}</strong> in{" "}
                  <strong>{flavor}</strong>.
                </>
              ) : (
                <>
                  No live Codex discoveries uploaded for{" "}
                  <strong>{flavor}</strong> yet.
                </>
              )}
            </p>
            <p className="meta" style={{ maxWidth: "520px" }}>
              LiteForge Codex is 100% live persistent server storage — play with{" "}
              <strong>LiteForge Companion</strong> installed and LiteForge
              passively indexes items, full tooltip stats, spells, quests,
              multi-pin NPC &amp; node spawn maps, and real drop rates as
              players explore!
            </p>
          </div>
        ) : (
          <div className="lf-codex-results-wrap">
            <div className="lf-results-caption">
              <span>
                {query.trim() || zoneFilter
                  ? `Showing ${results.length} matches`
                  : `Recently Discovered & Verified Entries (${results.length})`}
              </span>
              {stats && stats.recentContributors.length > 0 && (
                <span className="meta">
                  Recent contributors:{" "}
                  <strong>{stats.recentContributors.slice(0, 4).join(", ")}</strong>
                </span>
              )}
            </div>
            <table className="lf-data-table">
              <thead>
                <tr>
                  <th style={{ width: "84px" }}>Type</th>
                  <th>Name</th>
                  <th>Category / Zone</th>
                  <th style={{ width: "90px", textAlign: "right" }}>Level</th>
                </tr>
              </thead>
              <tbody>
                {results.map((hit) => (
                  <tr
                    key={`${hit.kind}:${hit.id}`}
                    className="clickable"
                    onClick={() =>
                      selectEntity({ kind: hit.kind, id: hit.id })
                    }
                  >
                    <td>
                      <span className={`lf-kind-tag ${hit.kind}`}>
                        {hit.kind.toUpperCase()}
                      </span>
                    </td>
                    <td>
                      <div
                        style={{
                          display: "flex",
                          alignItems: "center",
                          gap: "7px",
                          flexWrap: "wrap",
                        }}
                      >
                        <strong
                          style={{
                            color:
                              hit.kind === "item"
                                ? qualityHex(hit.quality)
                                : "#eef2f9",
                          }}
                        >
                          {hit.name}
                        </strong>
                        <span className="meta">#{hit.id}</span>
                        {hit.isCustomForever && <ForeverCustomBadge />}
                        {hit.crowdsourced && <CrowdsourcedBadge />}
                        <FactionBadge faction={hit.faction} />
                      </div>
                      {hit.matchedLine && (
                        <div
                          className="meta"
                          style={{
                            marginTop: "3px",
                            color: "#5eead4",
                            fontSize: "12px",
                          }}
                        >
                          Matched: &ldquo;{hit.matchedLine}&rdquo;
                        </div>
                      )}
                    </td>
                    <td className="meta">
                      {hit.subtitle}
                      {hit.zone && !hit.subtitle.includes(hit.zone)
                        ? ` · ${hit.zone}`
                        : ""}
                    </td>
                    <td style={{ textAlign: "right" }}>
                      {hit.level > 0 ? (
                        <span>
                          {hit.kind === "item" ? `iLvl ${hit.level}` : `Lv ${hit.level}`}
                        </span>
                      ) : (
                        <span className="meta">—</span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  );
}
