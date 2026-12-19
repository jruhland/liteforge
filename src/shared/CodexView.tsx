import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import {
  CopyIcon,
  GlobeIcon,
  RefreshIcon,
  SearchIcon,
  ShareIcon,
  TrendingUpIcon,
  UploadIcon,
} from "../icons";
import { CopperPrice } from "../marketHelpers";
import { DEFAULT_SERVER_BASE, isTauriDesktop, sharedClient } from "./client";
import type {
  CodexEntityKind,
  CodexItemDetail,
  CodexNpcDetail,
  CodexObjectDetail,
  CodexQuestDetail,
  CodexSearchHit,
  CodexStats,
  CodexZoneSummary,
} from "./types";
import {
  CrowdsourcedBadge,
  FactionBadge,
  ForeverCustomBadge,
  qualityHex,
  WowTooltipCard,
  ZoneMapPinCard,
} from "./ui";

export interface SelectedCodexEntity {
  kind: "item" | "quest" | "npc" | "object";
  id: number;
}

export interface CodexViewProps {
  defaultFlavor?: string;
  initialQuery?: string;
  /** Passed on Desktop so passive LiteForgeCompanionDB.codex observations sync automatically. */
  activeDesktopClient?: unknown | null;
  selectedEntity?: SelectedCodexEntity | null;
  onSelectEntity?: (entity: SelectedCodexEntity | null) => void;
  onJumpToMarket?: (itemName: string, itemId?: number) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

const FLAVOR_OPTIONS = [
  { id: "forever", label: "WoW Forever" },
  { id: "classic_era", label: "Classic Era" },
  { id: "classic_anniversary", label: "TBC / Anniversary" },
  { id: "classic", label: "MoP Classic" },
  { id: "retail", label: "Retail" },
];

export function CodexView(props: CodexViewProps) {
  const [flavor, setFlavor] = useState<string>(props.defaultFlavor || "forever");
  const [query, setQuery] = useState(props.initialQuery || "");

  useEffect(() => {
    if (props.initialQuery !== undefined && props.initialQuery !== "") {
      setQuery(props.initialQuery);
    }
  }, [props.initialQuery]);
  const [kindFilter, setKindFilter] = useState<CodexEntityKind>("all");
  const [zoneFilter, setZoneFilter] = useState("");
  const [stats, setStats] = useState<CodexStats | null>(null);
  const [zones, setZones] = useState<CodexZoneSummary[]>([]);
  const [results, setResults] = useState<CodexSearchHit[]>([]);
  const [loadingList, setLoadingList] = useState(false);
  const [syncingDesktop, setSyncingDesktop] = useState(false);

  const [internalSelected, setInternalSelected] =
    useState<SelectedCodexEntity | null>(props.selectedEntity ?? null);
  const selected =
    props.selectedEntity !== undefined ? props.selectedEntity : internalSelected;

  const [loadingDetail, setLoadingDetail] = useState(false);
  const [detailError, setDetailError] = useState<string | null>(null);
  const [itemDetail, setItemDetail] = useState<CodexItemDetail | null>(null);
  const [questDetail, setQuestDetail] = useState<CodexQuestDetail | null>(null);
  const [npcDetail, setNpcDetail] = useState<CodexNpcDetail | null>(null);
  const [objectDetail, setObjectDetail] = useState<CodexObjectDetail | null>(null);

  const autoSyncedClientRef = useRef<unknown>(null);

  function notify(msg: string, isErr = false) {
    props.showToast?.(msg, isErr);
  }

  function selectEntity(next: SelectedCodexEntity | null) {
    setInternalSelected(next);
    props.onSelectEntity?.(next);
  }

  useEffect(() => {
    if (props.defaultFlavor && props.defaultFlavor !== flavor) {
      const mapped = FLAVOR_OPTIONS.some((f) => f.id === props.defaultFlavor)
        ? props.defaultFlavor
        : "forever";
      setFlavor(mapped);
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
    void refreshOverview(flavor);
  }, [flavor]);

  // Passive auto-sync on Desktop when entering Codex with a WoW client
  useEffect(() => {
    const c = props.activeDesktopClient;
    if (!isTauriDesktop() || !c || autoSyncedClientRef.current === c) return;
    autoSyncedClientRef.current = c;
    void sharedClient
      .syncPassiveCodexFromClient(c)
      .then((res) => {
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
  }, [props.activeDesktopClient]);

  // Debounced search
  useEffect(() => {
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
      setQuestDetail(null);
      setNpcDetail(null);
      setObjectDetail(null);
      setDetailError(null);
      return;
    }
    let cancelled = false;
    setLoadingDetail(true);
    setDetailError(null);
    setItemDetail(null);
    setQuestDetail(null);
    setNpcDetail(null);
    setObjectDetail(null);

    const load = async () => {
      try {
        if (selected.kind === "item") {
          const d = await sharedClient.getCodexItem(selected.id, flavor);
          if (!cancelled) setItemDetail(d);
        } else if (selected.kind === "quest") {
          const d = await sharedClient.getCodexQuest(selected.id, flavor);
          if (!cancelled) setQuestDetail(d);
        } else if (selected.kind === "npc") {
          const d = await sharedClient.getCodexNpc(selected.id, flavor);
          if (!cancelled) setNpcDetail(d);
        } else if (selected.kind === "object") {
          const d = await sharedClient.getCodexObject(selected.id, flavor);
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
    const url = `${base}/db/${kind}/${id}?flavor=${encodeURIComponent(flavor)}`;
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(url);
    }
    notify(`Copied permalink: ${url}`);
  }

  const featuredZones = useMemo(() => zones.slice(0, 14), [zones]);

  return (
    <div class="lf-codex-wrap">
      {/* Header */}
      <div class="stage-header has-tabs">
        <div class="stage-title-row">
          <div>
            <h2 style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <GlobeIcon />
              <span>LiteForge Codex</span>
              <span class="lf-codex-chip forever">Global Open DB</span>
            </h2>
            <p class="stage-sub">
              Hybrid QuestieDB baseline + passive global item tooltips, real loot
              drop rates, vendor inventories &amp; quest rewards from LiteForge
              Companion.
            </p>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: "8px", flexWrap: "wrap" }}>
            <select
              class="lf-select"
              value={flavor}
              onChange={(e) => {
                setFlavor(e.currentTarget.value);
                selectEntity(null);
              }}
            >
              {FLAVOR_OPTIONS.map((f) => (
                <option key={f.id} value={f.id}>
                  {f.label}
                </option>
              ))}
            </select>

            {isTauriDesktop() && Boolean(props.activeDesktopClient) && (
              <button
                type="button"
                class="primary"
                disabled={syncingDesktop}
                onClick={() => void handleManualDesktopSync()}
                title="Upload newly observed items, quests, NPCs & loot drop counts from LiteForgeCompanion"
              >
                <UploadIcon />
                <span>{syncingDesktop ? "Syncing..." : "Sync Discoveries"}</span>
              </button>
            )}
          </div>
        </div>

        {/* Stats Strip */}
        {stats && (
          <div class="lf-codex-stats-strip">
            <span>
              <strong>{stats.itemCount.toLocaleString()}</strong> Items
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
            <span class="gold-accent">
              <strong>
                {(
                  stats.crowdsourcedItems +
                  stats.crowdsourcedQuests +
                  stats.crowdsourcedNpcs
                ).toLocaleString()}
              </strong>{" "}
              Live Enriched
            </span>
            {stats.dropSamples > 0 && (
              <>
                <span>•</span>
                <span>
                  <strong>{stats.dropSamples.toLocaleString()}</strong> Loot
                  Samples
                </span>
              </>
            )}
          </div>
        )}

        {/* Search & Kind Tabs */}
        <div class="lf-codex-toolbar">
          <div class="search-box" style={{ flex: "1", minWidth: "240px" }}>
            <SearchIcon />
            <input
              type="text"
              placeholder="Search items, quests, NPCs, zones, or exact ID (e.g. Thrash Blade, Mount Hyjal, #93269)..."
              value={query}
              onInput={(e) => {
                setQuery(e.currentTarget.value);
                if (selected) selectEntity(null);
              }}
            />
            {(query || zoneFilter) && (
              <button
                type="button"
                class="clear-btn"
                onClick={() => {
                  setQuery("");
                  setZoneFilter("");
                }}
              >
                ×
              </button>
            )}
          </div>

          <div class="lf-kind-pills">
            {(
              [
                ["all", "All"],
                ["item", "Items"],
                ["quest", "Quests"],
                ["npc", "NPCs"],
                ["object", "Objects"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                type="button"
                key={k}
                class={kindFilter === k ? "active" : ""}
                onClick={() => {
                  setKindFilter(k);
                  if (k === "item" && zoneFilter) setZoneFilter("");
                  if (selected) selectEntity(null);
                }}
              >
                {lbl}
              </button>
            ))}
          </div>
        </div>

        {/* Zone Quick-Filter Strip */}
        {featuredZones.length > 0 && kindFilter !== "item" && (
          <div class="lf-zone-pills-row">
            <span class="lf-zone-pills-label">Zones:</span>
            <button
              type="button"
              class={`lf-zone-pill ${zoneFilter === "" ? "active" : ""}`}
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
                class={`lf-zone-pill ${zoneFilter === z.zoneName ? "active" : ""} ${z.isCustomForever ? "forever" : ""}`}
                onClick={() => {
                  setZoneFilter(zoneFilter === z.zoneName ? "" : z.zoneName);
                  if (selected) selectEntity(null);
                }}
              >
                {z.zoneName}
                {z.maxLevel > 0 && (
                  <span class="lf-zone-pill-lvl">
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
      <div class="stage-body lf-codex-body">
        {selected ? (
          <div class="lf-codex-detail-pane">
            <div class="lf-codex-breadcrumb">
              <button
                type="button"
                class="lf-mini-btn"
                onClick={() => selectEntity(null)}
              >
                ← Back to Results
              </button>
              <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
                <span class="meta">
                  {selected.kind.toUpperCase()} #{selected.id}
                </span>
                <button
                  type="button"
                  class="lf-mini-btn"
                  onClick={() => copyPermalink(selected.kind, selected.id)}
                >
                  <ShareIcon />
                  <span>Copy Web Link</span>
                </button>
              </div>
            </div>

            {loadingDetail ? (
              <div class="empty-state">
                <RefreshIcon />
                <p>Loading {selected.kind} #{selected.id}...</p>
              </div>
            ) : detailError ? (
              <div class="empty-state">
                <p>{detailError}</p>
                <button type="button" onClick={() => selectEntity(null)}>
                  Back to Search
                </button>
              </div>
            ) : itemDetail ? (
              <div class="lf-entity-grid">
                <div class="lf-entity-main">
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
                    <div class="lf-section-card">
                      <h3>
                        Dropped By ({itemDetail.droppedBy.length})
                      </h3>
                      <table class="lf-data-table">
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
                              class="clickable"
                              onClick={() =>
                                selectEntity({ kind: "npc", id: d.npcId })
                              }
                            >
                              <td>
                                <strong>{d.npcName}</strong>
                                {d.rank >= 3 ? (
                                  <span class="lf-codex-chip boss">Boss</span>
                                ) : d.rank === 1 ? (
                                  <span class="lf-codex-chip elite">Elite</span>
                                ) : d.rank === 2 || d.rank === 4 ? (
                                  <span class="lf-codex-chip rare">Rare</span>
                                ) : null}
                              </td>
                              <td>
                                {d.zoneName || "—"}
                                {d.x > 0 && d.y > 0 && (
                                  <span class="meta">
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
                                  <span class="gold-accent">
                                    <strong>{d.dropPct.toFixed(1)}%</strong>{" "}
                                    <span class="meta">
                                      ({d.dropCount}/{d.killSamples})
                                    </span>
                                  </span>
                                ) : (
                                  <span class="meta">Confirmed Drop</span>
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
                    <div class="lf-section-card">
                      <h3>Sold By Vendors ({itemDetail.soldBy.length})</h3>
                      <table class="lf-data-table">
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
                              class="clickable"
                              onClick={() =>
                                selectEntity({ kind: "npc", id: v.npcId })
                              }
                            >
                              <td>
                                <strong>{v.npcName}</strong>
                                {v.subName && (
                                  <div class="meta">&lt;{v.subName}&gt;</div>
                                )}
                              </td>
                              <td>
                                {v.zoneName || "—"}
                                {v.x > 0 && v.y > 0 && (
                                  <span class="meta">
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
                                  <span class="meta">Vendor</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                </div>

                {/* Right Sidebar: Market Price + Quest Links + In-Game Link */}
                <div class="lf-entity-side">
                  <div class="lf-section-card">
                    <h4>Auction House Market</h4>
                    {itemDetail.market ? (
                      <div class="lf-market-mini">
                        <div class="lf-market-price-big">
                          <CopperPrice copper={itemDetail.market.latestCopper} />
                        </div>
                        <div class="meta">
                          Realm: <strong>{itemDetail.market.realm}</strong> •{" "}
                          {itemDetail.market.day}
                        </div>
                        <div class="meta" style={{ marginTop: "4px" }}>
                          Range:{" "}
                          <CopperPrice copper={itemDetail.market.lowCopper} /> –{" "}
                          <CopperPrice copper={itemDetail.market.highCopper} />
                        </div>
                        {props.onJumpToMarket && (
                          <button
                            type="button"
                            class="lf-mini-btn"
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
                      <p class="meta">
                        No recent Auction House scans uploaded for this item
                        (likely Bind on Pickup or unauctioned).
                      </p>
                    )}
                  </div>

                  {itemDetail.startsQuest && (
                    <div class="lf-section-card">
                      <h4>Starts Quest</h4>
                      <button
                        type="button"
                        class="lf-link-row"
                        onClick={() =>
                          selectEntity({
                            kind: "quest",
                            id: itemDetail.startsQuest!.id,
                          })
                        }
                      >
                        <strong>{itemDetail.startsQuest.name}</strong>
                        <span class="meta">
                          Lv {itemDetail.startsQuest.questLevel}
                        </span>
                      </button>
                    </div>
                  )}

                  {itemDetail.rewardFromQuests.length > 0 && (
                    <div class="lf-section-card">
                      <h4>
                        Reward From ({itemDetail.rewardFromQuests.length})
                      </h4>
                      <div class="lf-link-stack">
                        {itemDetail.rewardFromQuests.map((rq) => (
                          <button
                            type="button"
                            key={rq.id}
                            class="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: rq.id })
                            }
                          >
                            <span>{rq.name}</span>
                            <span class="meta">
                              {rq.zoneName ? `${rq.zoneName} · ` : ""}Lv{" "}
                              {rq.questLevel || rq.reqLevel}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  <div class="lf-section-card">
                    <h4>In-Game Macros</h4>
                    <button
                      type="button"
                      class="lf-mini-btn"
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
            ) : questDetail ? (
              <div class="lf-entity-grid">
                <div class="lf-entity-main">
                  <div class="lf-section-card">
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
                    <div class="lf-quest-meta-row">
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
                        <span class="gold-accent">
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
                      <div class="lf-quest-text-block">
                        <h4>Objectives</h4>
                        <p>{questDetail.objectives}</p>
                      </div>
                    )}

                    {questDetail.description && (
                      <div class="lf-quest-text-block">
                        <h4>Description</h4>
                        <p>{questDetail.description}</p>
                      </div>
                    )}

                    {(questDetail.choiceItems.length > 0 ||
                      questDetail.rewardItems.length > 0) && (
                      <div class="lf-quest-rewards-block">
                        {questDetail.choiceItems.length > 0 && (
                          <div>
                            <h4>Choose One of:</h4>
                            <div class="lf-item-pill-grid">
                              {questDetail.choiceItems.map((it) => (
                                <button
                                  type="button"
                                  key={it.id}
                                  class="lf-item-pill"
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
                                  <span class="meta">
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
                            <div class="lf-item-pill-grid">
                              {questDetail.rewardItems.map((it) => (
                                <button
                                  type="button"
                                  key={it.id}
                                  class="lf-item-pill"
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
                                  <span class="meta">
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
                </div>

                <div class="lf-entity-side">
                  <div class="lf-section-card">
                    <h4>Quest Givers &amp; Turn-In</h4>
                    {questDetail.startNpcs.length > 0 && (
                      <div style={{ marginBottom: "10px" }}>
                        <div class="meta" style={{ marginBottom: "4px" }}>
                          Starts at:
                        </div>
                        {questDetail.startNpcs.map((n) => (
                          <button
                            type="button"
                            key={n.id}
                            class="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "npc", id: n.id })
                            }
                          >
                            <strong>{n.name}</strong>
                            <span class="meta">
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
                        <div class="meta" style={{ marginBottom: "4px" }}>
                          Ends at:
                        </div>
                        {questDetail.endNpcs.map((n) => (
                          <button
                            type="button"
                            key={n.id}
                            class="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "npc", id: n.id })
                            }
                          >
                            <strong>{n.name}</strong>
                            <span class="meta">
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
                    <div class="lf-section-card">
                      <h4>Quest Chain</h4>
                      <div class="lf-link-stack">
                        {questDetail.preQuests.map((pq) => (
                          <button
                            type="button"
                            key={pq.id}
                            class="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: pq.id })
                            }
                          >
                            <span>← {pq.name}</span>
                            <span class="meta">Prereq</span>
                          </button>
                        ))}
                        <div class="lf-link-row current">
                          <strong>● {questDetail.name}</strong>
                          <span class="meta">#{questDetail.id}</span>
                        </div>
                        {questDetail.nextQuest && (
                          <button
                            type="button"
                            class="lf-link-row"
                            onClick={() =>
                              selectEntity({
                                kind: "quest",
                                id: questDetail.nextQuest!.id,
                              })
                            }
                          >
                            <span>→ {questDetail.nextQuest.name}</span>
                            <span class="meta">Follow-up</span>
                          </button>
                        )}
                      </div>
                    </div>
                  )}
                </div>
              </div>
            ) : npcDetail ? (
              <div class="lf-entity-grid">
                <div class="lf-entity-main">
                  <div class="lf-section-card">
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
                        <span class="meta" style={{ fontSize: "14px" }}>
                          &lt;{npcDetail.subName}&gt;
                        </span>
                      )}
                      {npcDetail.rank >= 3 ? (
                        <span class="lf-codex-chip boss">Boss</span>
                      ) : npcDetail.rank === 1 ? (
                        <span class="lf-codex-chip elite">Elite</span>
                      ) : npcDetail.rank === 2 || npcDetail.rank === 4 ? (
                        <span class="lf-codex-chip rare">Rare</span>
                      ) : null}
                      {npcDetail.isCustomForever && <ForeverCustomBadge />}
                      {npcDetail.crowdsourced && <CrowdsourcedBadge />}
                      <FactionBadge faction={npcDetail.faction} />
                    </div>
                    <div class="lf-quest-meta-row">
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
                      {npcDetail.zoneName && (
                        <span>
                          Zone: <strong>{npcDetail.zoneName}</strong>
                        </span>
                      )}
                      {npcDetail.killSamples > 0 && (
                        <span class="gold-accent">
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
                    label={npcDetail.name}
                    onCopyWay={(cmd) => notify(`Copied: ${cmd}`)}
                  />

                  {npcDetail.loot.length > 0 && (
                    <div class="lf-section-card">
                      <h3>Loot Table ({npcDetail.loot.length})</h3>
                      <table class="lf-data-table">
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
                              class="clickable"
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
                              <td class="meta">
                                {l.subtypeLabel || l.typeLabel}
                              </td>
                              <td>{l.itemLevel || "—"}</td>
                              <td style={{ textAlign: "right" }}>
                                {l.dropPct != null ? (
                                  <span class="gold-accent">
                                    <strong>{l.dropPct.toFixed(1)}%</strong>{" "}
                                    <span class="meta">
                                      ({l.dropCount}/{l.killSamples})
                                    </span>
                                  </span>
                                ) : (
                                  <span class="meta">Drops</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}

                  {npcDetail.vendorItems.length > 0 && (
                    <div class="lf-section-card">
                      <h3>Sells ({npcDetail.vendorItems.length})</h3>
                      <table class="lf-data-table">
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
                              class="clickable"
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
                              <td class="meta">{v.typeLabel}</td>
                              <td style={{ textAlign: "right" }}>
                                {v.priceCopper > 0 ? (
                                  <CopperPrice copper={v.priceCopper} />
                                ) : (
                                  <span class="meta">Sold</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                </div>

                <div class="lf-entity-side">
                  {npcDetail.startsQuests.length > 0 && (
                    <div class="lf-section-card">
                      <h4>Starts Quests ({npcDetail.startsQuests.length})</h4>
                      <div class="lf-link-stack">
                        {npcDetail.startsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            class="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>! {q.name}</span>
                            <span class="meta">
                              Lv {q.questLevel || q.reqLevel}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {npcDetail.endsQuests.length > 0 && (
                    <div class="lf-section-card">
                      <h4>Ends Quests ({npcDetail.endsQuests.length})</h4>
                      <div class="lf-link-stack">
                        {npcDetail.endsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            class="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>? {q.name}</span>
                            <span class="meta">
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
              <div class="lf-entity-grid">
                <div class="lf-entity-main">
                  <div class="lf-section-card">
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "8px",
                      }}
                    >
                      <h2 style={{ margin: 0 }}>{objectDetail.name}</h2>
                      {objectDetail.isCustomForever && <ForeverCustomBadge />}
                    </div>
                    <div class="lf-quest-meta-row">
                      <span>World Object #{objectDetail.id}</span>
                      {objectDetail.zoneName && (
                        <span>
                          Zone: <strong>{objectDetail.zoneName}</strong>
                        </span>
                      )}
                    </div>
                  </div>
                  <ZoneMapPinCard
                    zoneName={objectDetail.zoneName}
                    x={objectDetail.x}
                    y={objectDetail.y}
                    label={objectDetail.name}
                    onCopyWay={(cmd) => notify(`Copied: ${cmd}`)}
                  />
                </div>
                <div class="lf-entity-side">
                  {objectDetail.startsQuests.length > 0 && (
                    <div class="lf-section-card">
                      <h4>Starts Quests</h4>
                      <div class="lf-link-stack">
                        {objectDetail.startsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            class="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>! {q.name}</span>
                            <span class="meta">Lv {q.questLevel}</span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                  {objectDetail.endsQuests.length > 0 && (
                    <div class="lf-section-card">
                      <h4>Ends Quests</h4>
                      <div class="lf-link-stack">
                        {objectDetail.endsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            class="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>? {q.name}</span>
                            <span class="meta">Lv {q.questLevel}</span>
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
          <div class="empty-state">
            <RefreshIcon />
            <p>Searching LiteForge Codex...</p>
          </div>
        ) : results.length === 0 ? (
          <div class="empty-state">
            <GlobeIcon />
            <p>
              No matching entries found for{" "}
              <strong>{query || zoneFilter || flavor}</strong>.
            </p>
            <p class="meta">
              Explore in-game with LiteForge Companion enabled to passively
              discover new items, quests, and NPCs!
            </p>
          </div>
        ) : (
          <div class="lf-codex-results-wrap">
            <div class="lf-results-caption">
              <span>
                {query.trim() || zoneFilter
                  ? `Showing ${results.length} matches`
                  : `Featured & Custom ${flavor === "forever" ? "WoW Forever" : ""} Entries`}
              </span>
              {stats && stats.recentContributors.length > 0 && (
                <span class="meta">
                  Recent contributors:{" "}
                  <strong>{stats.recentContributors.slice(0, 4).join(", ")}</strong>
                </span>
              )}
            </div>
            <table class="lf-data-table">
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
                    class="clickable"
                    onClick={() =>
                      selectEntity({ kind: hit.kind, id: hit.id })
                    }
                  >
                    <td>
                      <span class={`lf-kind-tag ${hit.kind}`}>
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
                        <span class="meta">#{hit.id}</span>
                        {hit.isCustomForever && <ForeverCustomBadge />}
                        {hit.crowdsourced && <CrowdsourcedBadge />}
                        <FactionBadge faction={hit.faction} />
                      </div>
                    </td>
                    <td class="meta">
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
                        <span class="meta">—</span>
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
