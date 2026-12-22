import { useEffect, useMemo, useState } from "react";
import {
  FolderPlusIcon,
  GlobeIcon,
  RefreshIcon,
  SearchIcon,
  TrashIcon,
  TrendingUpIcon,
} from "../icons";
import { CandlestickChart, CopperPrice, Sparkline } from "../marketHelpers";
import type { OhlcCandle } from "../types";
import { sharedClient } from "./client";
import { buildCodexPath, getFlavorInfo } from "./flavors";
import { ItemPicker } from "./ItemPicker";
import {
  DEFAULT_GAME_REGION,
  DEFAULT_MARKET_DAYS,
  MARKET_DAYS_OPTIONS,
  setClientMarketDays,
  type GameRegion,
  type MarketDays,
} from "./preferences";
import type {
  CodexItemDetail,
  WebRealmMarketItem,
  WebRealmSummary,
} from "./types";
import { equipLocLabel, qualityHex, WowTooltipCard } from "./ui";
import {
  fetchCachedCodexItem,
  WowIcon,
  WowItemTrigger,
} from "./WowTooltip";

export interface WebMarketInitialData {
  realms: WebRealmSummary[];
  selectedIdx?: number;
  items?: WebRealmMarketItem[];
  totalItemCount?: number;
  days?: MarketDays;
  region?: GameRegion;
}

export interface WebMarketViewProps {
  activeFlavor?: string;
  activeRegion?: GameRegion;
  days?: MarketDays;
  initialQuery?: string;
  initialRealm?: string;
  initialItemId?: number;
  initialData?: WebMarketInitialData;
  onChangeDays?: (days: MarketDays) => void;
  onChangeRegion?: (region: GameRegion) => void;
  onOpenCodexItem?: (itemId: number, flavor: string) => void;
  onOpenCodexEntity?: (
    kind: "item" | "quest" | "npc" | "object" | "spell",
    id: number,
    flavor: string,
  ) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

interface MarketList {
  id: string;
  name: string;
  itemIds: number[];
}

interface ResolvedItemMeta {
  name: string;
  quality: number;
  icon: string;
  itemLevel: number;
  reqLevel: number;
  typeLabel: string;
  subtypeLabel: string;
  equipLoc: string;
  sellCopper: number;
}

const POPULAR_LIMIT = 12;
const SEARCH_LIMIT = 25;

function marketListsStorageKey(flavor: string): string {
  return `lf_market_lists_v1:${flavor || "forever"}`;
}

function loadMarketLists(flavor: string): MarketList[] {
  if (typeof window === "undefined") return [];
  try {
    const raw = window.localStorage.getItem(marketListsStorageKey(flavor));
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (x): x is MarketList =>
          x &&
          typeof x.id === "string" &&
          typeof x.name === "string" &&
          Array.isArray(x.itemIds),
      )
      .map((x) => ({
        id: x.id,
        name: x.name.trim().slice(0, 48) || "Untitled List",
        itemIds: Array.from(
          new Set(x.itemIds.filter((id) => typeof id === "number" && id > 0)),
        ),
      }));
  } catch {
    return [];
  }
}

function saveMarketLists(flavor: string, lists: MarketList[]): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(
      marketListsStorageKey(flavor),
      JSON.stringify(lists),
    );
  } catch {
    // Ignore storage quota errors
  }
}

function makeListId(): string {
  return `list-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
}

export function WebMarketView(props: WebMarketViewProps) {
  const targetFlavor = props.activeFlavor || "forever";
  const activeFlavor = targetFlavor;
  const activeRegion: GameRegion =
    props.activeRegion ?? props.initialData?.region ?? DEFAULT_GAME_REGION;
  const [internalDays, setInternalDays] = useState<MarketDays>(
    () => props.days ?? props.initialData?.days ?? DEFAULT_MARKET_DAYS,
  );
  const days: MarketDays = props.days ?? internalDays;

  useEffect(() => {
    if (props.days) setInternalDays(props.days);
  }, [props.days]);

  function handleSelectDays(next: MarketDays) {
    setInternalDays(next);
    setClientMarketDays(next);
    props.onChangeDays?.(next);
  }

  const [realms, setRealms] = useState<WebRealmSummary[]>(
    () => props.initialData?.realms ?? [],
  );
  const [selectedIdx, setSelectedIdx] = useState(
    () => props.initialData?.selectedIdx ?? 0,
  );
  const [items, setItems] = useState<WebRealmMarketItem[]>(
    () => props.initialData?.items ?? [],
  );
  const [listItemsMap, setListItemsMap] = useState<
    Record<number, WebRealmMarketItem>
  >({});
  const [resolvedMap, setResolvedMap] = useState<
    Record<number, ResolvedItemMeta>
  >({});
  const [query, setQuery] = useState(props.initialQuery ?? "");
  const [loading, setLoading] = useState(!props.initialData);
  const [selectedItemId, setSelectedItemId] = useState<number | null>(
    () => props.initialItemId ?? props.initialData?.items?.[0]?.id ?? null,
  );
  const [selectedCodexDetail, setSelectedCodexDetail] =
    useState<CodexItemDetail | null>(null);
  const [loadingCodexDetail, setLoadingCodexDetail] = useState(false);

  // User-created Market Lists (persisted per-flavor in localStorage)
  const [lists, setLists] = useState<MarketList[]>([]);
  const [listsLoaded, setListsLoaded] = useState(false);
  const [activeListId, setActiveListId] = useState<string>("popular");
  const [creatingList, setCreatingList] = useState(false);
  const [newListName, setNewListName] = useState("");
  const [addItemText, setAddItemText] = useState("");

  useEffect(() => {
    const loaded = loadMarketLists(activeFlavor);
    setLists(loaded);
    setListsLoaded(true);
    // Default Market home page to the user's first populated list, else Popular
    const firstWithItems = loaded.find((l) => l.itemIds.length > 0);
    setActiveListId(firstWithItems ? firstWithItems.id : "popular");
  }, [activeFlavor]);

  useEffect(() => {
    if (!listsLoaded) return;
    saveMarketLists(activeFlavor, lists);
  }, [activeFlavor, lists, listsLoaded]);

  useEffect(() => {
    if (props.initialQuery !== undefined) {
      setQuery(props.initialQuery);
    }
  }, [props.initialQuery]);

  useEffect(() => {
    if (props.initialItemId && props.initialItemId > 0) {
      setSelectedItemId(props.initialItemId);
    }
  }, [props.initialItemId]);

  const flavorRealms = useMemo(
    () => realms.filter((r) => r.flavor === targetFlavor),
    [realms, targetFlavor],
  );
  const scopedRealms = useMemo(
    () =>
      flavorRealms.filter(
        (r) => (r.region || "us").toLowerCase() === activeRegion,
      ),
    [flavorRealms, activeRegion],
  );
  const fallbackOtherRegion: GameRegion | null = useMemo(() => {
    if (scopedRealms.length > 0 || flavorRealms.length === 0) return null;
    const other: GameRegion = activeRegion === "us" ? "eu" : "us";
    return flavorRealms.some((r) => (r.region || "us").toLowerCase() === other)
      ? other
      : null;
  }, [scopedRealms.length, flavorRealms, activeRegion]);

  useEffect(() => {
    setSelectedIdx(0);
    setItems([]);
  }, [activeRegion]);

  useEffect(() => {
    if (props.initialData) {
      setRealms(props.initialData.realms);
      setSelectedIdx(props.initialData.selectedIdx ?? 0);
      if (props.initialData.items) {
        setItems(props.initialData.items);
        setSelectedItemId(
          props.initialItemId ?? props.initialData.items[0]?.id ?? null,
        );
      } else {
        setItems([]);
        setSelectedItemId(props.initialItemId ?? null);
      }
      setLoading(false);
      return;
    }
    setLoading(true);
    setSelectedIdx(0);
    setItems([]);
    setSelectedItemId(props.initialItemId ?? null);
    void sharedClient
      .listRealms()
      .then((rs) => {
        setRealms(rs);
        const filtered = rs.filter(
          (r) =>
            r.flavor === targetFlavor &&
            (r.region || "us").toLowerCase() === activeRegion,
        );
        if (props.initialRealm) {
          const matchIdx = filtered.findIndex(
            (r) => r.realm.toLowerCase() === props.initialRealm!.toLowerCase(),
          );
          if (matchIdx >= 0) {
            setSelectedIdx(matchIdx);
            return;
          }
        }
        setSelectedIdx(0);
      })
      .catch((err) => props.showToast?.(String(err), true))
      .finally(() => setLoading(false));
  }, [props.initialData, targetFlavor]);

  const activeRealm = scopedRealms[selectedIdx] ?? scopedRealms[0] ?? null;

  // Fetch bounded Popular items or targeted search results (never unbounded dumps)
  useEffect(() => {
    if (!activeRealm) return;
    let cancelled = false;
    const trimmed = query.trim();
    const t = setTimeout(
      () => {
        setLoading(true);
        void sharedClient
          .getRealmMarket({
            flavor: activeRealm.flavor,
            region: activeRealm.region,
            ruleset: activeRealm.ruleset,
            realm: activeRealm.realm,
            days,
            limit: trimmed ? SEARCH_LIMIT : POPULAR_LIMIT,
            q: trimmed || undefined,
          })
          .then((snap) => {
            if (cancelled) return;
            setItems(snap.items);
            if (snap.items.length > 0 && !selectedItemId) {
              setSelectedItemId(snap.items[0].id);
            }
          })
          .catch((err) => {
            if (!cancelled) props.showToast?.(String(err), true);
          })
          .finally(() => {
            if (!cancelled) setLoading(false);
          });
      },
      trimmed ? 180 : 0,
    );
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [
    activeRealm?.flavor,
    activeRealm?.region,
    activeRealm?.ruleset,
    activeRealm?.realm,
    days,
    query,
  ]);

  const activeList = useMemo(
    () => lists.find((l) => l.id === activeListId) ?? null,
    [lists, activeListId],
  );

  // Fetch market prices for items saved in the active custom list (by exact #ID)
  useEffect(() => {
    if (!activeRealm || !activeList || activeList.itemIds.length === 0) return;
    let cancelled = false;
    const missing = activeList.itemIds.filter(
      (id) => !items.some((it) => it.id === id) && !listItemsMap[id],
    );
    if (missing.length === 0) return;
    void Promise.all(
      missing.slice(0, 30).map((id) =>
        sharedClient
          .getRealmMarket({
            flavor: activeRealm.flavor,
            region: activeRealm.region,
            ruleset: activeRealm.ruleset,
            realm: activeRealm.realm,
            days,
            limit: 1,
            q: `#${id}`,
          })
          .then((snap) => snap.items.find((it) => it.id === id) ?? null)
          .catch(() => null),
      ),
    ).then((results) => {
      if (cancelled) return;
      const updates: Record<number, WebRealmMarketItem> = {};
      for (const hit of results) {
        if (hit) updates[hit.id] = hit;
      }
      if (Object.keys(updates).length > 0) {
        setListItemsMap((prev) => ({ ...prev, ...updates }));
      }
    });
    return () => {
      cancelled = true;
    };
  }, [
    activeRealm?.flavor,
    activeRealm?.region,
    activeRealm?.ruleset,
    activeRealm?.realm,
    days,
    activeList?.id,
    activeList?.itemIds.join(","),
    items,
  ]);

  // Also resolve missing Codex metadata for items saved in the active custom list
  useEffect(() => {
    if (!activeList || activeList.itemIds.length === 0) return;
    let cancelled = false;
    const missing = activeList.itemIds.filter((id) => !resolvedMap[id]);
    if (missing.length === 0) return;
    void Promise.all(
      missing.slice(0, 30).map((id) => fetchCachedCodexItem(id, activeFlavor)),
    ).then((details) => {
      if (cancelled) return;
      const updates: Record<number, ResolvedItemMeta> = {};
      for (const d of details) {
        if (!d) continue;
        updates[d.id] = {
          name: d.name,
          quality: d.quality,
          icon: d.icon,
          itemLevel: d.itemLevel,
          reqLevel: d.reqLevel,
          typeLabel: d.typeLabel,
          subtypeLabel: d.subtypeLabel,
          equipLoc: d.equipLoc,
          sellCopper: d.sellCopper,
        };
      }
      if (Object.keys(updates).length > 0) {
        setResolvedMap((prev) => ({ ...prev, ...updates }));
      }
    });
    return () => {
      cancelled = true;
    };
  }, [activeList?.id, activeList?.itemIds.join(","), activeFlavor]);

  // Clear per-realm cached list items when realm or timeframe changes
  useEffect(() => {
    setListItemsMap({});
  }, [
    activeRealm?.flavor,
    activeRealm?.region,
    activeRealm?.ruleset,
    activeRealm?.realm,
    days,
  ]);

  function getItemMeta(it: WebRealmMarketItem): ResolvedItemMeta {
    const cached = resolvedMap[it.id];
    const fallbackName =
      activeFlavor === "forever" && it.id >= 50000
        ? `Custom Forever Item #${it.id}`
        : `Item #${it.id}`;
    return {
      name: it.name || cached?.name || fallbackName,
      quality: it.quality ?? cached?.quality ?? 1,
      icon: it.icon || cached?.icon || "",
      itemLevel: it.itemLevel ?? cached?.itemLevel ?? 0,
      reqLevel: it.reqLevel ?? cached?.reqLevel ?? 0,
      typeLabel: it.typeLabel || cached?.typeLabel || "",
      subtypeLabel: it.subtypeLabel || cached?.subtypeLabel || "",
      equipLoc: it.equipLoc || cached?.equipLoc || "",
      sellCopper: it.sellCopper ?? cached?.sellCopper ?? 0,
    };
  }

  const isSearching = query.trim().length > 0;

  const displayedItems = useMemo(() => {
    if (isSearching) {
      return items.slice(0, SEARCH_LIMIT);
    }
    if (activeList) {
      return activeList.itemIds.map((id) => {
        const live = items.find((it) => it.id === id) ?? listItemsMap[id];
        if (live) return live;
        return {
          id,
          c: 0,
          q: undefined,
          candles: [],
        } as WebRealmMarketItem;
      });
    }
    // Popular items: strictly capped at POPULAR_LIMIT
    return [...items]
      .sort(
        (a, b) =>
          Number(Boolean(b.name)) - Number(Boolean(a.name)) ||
          b.candles.length - a.candles.length ||
          (b.q ?? 0) - (a.q ?? 0) ||
          b.c - a.c,
      )
      .slice(0, POPULAR_LIMIT);
  }, [isSearching, activeList, items, listItemsMap]);

  const selectedItem = useMemo(() => {
    if (selectedItemId != null) {
      const exact =
        displayedItems.find((i) => i.id === selectedItemId) ??
        items.find((i) => i.id === selectedItemId) ??
        listItemsMap[selectedItemId];
      if (exact) return exact;
    }
    return displayedItems[0] ?? null;
  }, [displayedItems, items, listItemsMap, selectedItemId]);

  // Load full Codex item detail for selected market item
  useEffect(() => {
    if (!selectedItem) {
      setSelectedCodexDetail(null);
      return;
    }
    let cancelled = false;
    setLoadingCodexDetail(true);
    void fetchCachedCodexItem(selectedItem.id, activeFlavor)
      .then((detail) => {
        if (cancelled) return;
        setSelectedCodexDetail(detail);
        if (detail) {
          setResolvedMap((prev) => ({
            ...prev,
            [detail.id]: {
              name: detail.name,
              quality: detail.quality,
              icon: detail.icon,
              itemLevel: detail.itemLevel,
              reqLevel: detail.reqLevel,
              typeLabel: detail.typeLabel,
              subtypeLabel: detail.subtypeLabel,
              equipLoc: detail.equipLoc,
              sellCopper: detail.sellCopper,
            },
          }));
        }
      })
      .finally(() => {
        if (!cancelled) setLoadingCodexDetail(false);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedItem?.id, activeFlavor]);

  const selectedCandles: OhlcCandle[] = useMemo(() => {
    if (!selectedItem) return [];
    return selectedItem.candles.map(([day, low, high, close], idx, arr) => ({
      day,
      open: idx > 0 ? arr[idx - 1][3] : close,
      high,
      low,
      close,
      qty: idx === arr.length - 1 ? (selectedItem.q ?? null) : null,
      samples: 1,
    }));
  }, [selectedItem]);

  const selectedMeta = selectedItem ? getItemMeta(selectedItem) : null;
  const low30d = useMemo(() => {
    if (!selectedItem || selectedItem.candles.length === 0) return 0;
    return Math.min(...selectedItem.candles.map((c) => c[1]));
  }, [selectedItem]);
  const high30d = useMemo(() => {
    if (!selectedItem || selectedItem.candles.length === 0) return 0;
    return Math.max(...selectedItem.candles.map((c) => c[2]));
  }, [selectedItem]);

  function openCodexEntity(
    kind: "item" | "quest" | "npc" | "object" | "spell",
    id: number,
  ) {
    if (props.onOpenCodexEntity) {
      props.onOpenCodexEntity(kind, id, activeFlavor);
    } else if (kind === "item" && props.onOpenCodexItem) {
      props.onOpenCodexItem(id, activeFlavor);
    }
  }

  function handleCreateList() {
    const clean = newListName.trim().slice(0, 48);
    if (!clean) return;
    const created: MarketList = { id: makeListId(), name: clean, itemIds: [] };
    setLists((prev) => [...prev, created]);
    setActiveListId(created.id);
    setNewListName("");
    setCreatingList(false);
    setQuery("");
    props.showToast?.(`Created list "${clean}"`);
  }

  function handleDeleteList(listId: string) {
    const target = lists.find((l) => l.id === listId);
    setLists((prev) => prev.filter((l) => l.id !== listId));
    if (activeListId === listId) {
      setActiveListId("popular");
    }
    if (target) props.showToast?.(`Deleted list "${target.name}"`);
  }

  function toggleItemInList(listId: string, itemId: number, itemName?: string) {
    setLists((prev) =>
      prev.map((l) => {
        if (l.id !== listId) return l;
        const exists = l.itemIds.includes(itemId);
        const nextIds = exists
          ? l.itemIds.filter((id) => id !== itemId)
          : [...l.itemIds, itemId];
        if (itemName) {
          props.showToast?.(
            exists
              ? `Removed ${itemName} from "${l.name}"`
              : `Added ${itemName} to "${l.name}"`,
          );
        }
        return { ...l, itemIds: nextIds };
      }),
    );
  }

  function addItemToList(listId: string, itemId: number, itemName?: string) {
    if (!itemId || itemId <= 0) return;
    setLists((prev) =>
      prev.map((l) => {
        if (l.id !== listId || l.itemIds.includes(itemId)) return l;
        if (itemName) {
          props.showToast?.(`Added ${itemName} to "${l.name}"`);
        }
        return { ...l, itemIds: [...l.itemIds, itemId] };
      }),
    );
  }

  return (
    <div className="lf-codex-wrap">
      <div className="stage-header has-tabs">
        <div className="stage-title-row">
          <div>
            <h2 style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <TrendingUpIcon />
              <span>Auction House Market</span>
            </h2>
            <p className="stage-sub">
              Your saved watchlists and popular items with {days}-day OHLC buyout
              candles ({activeRegion.toUpperCase()}).
            </p>
          </div>
          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: "10px",
              flexWrap: "wrap",
            }}
          >
            <div
              className="lf-region-toggle"
              role="group"
              aria-label="Market history timeframe"
              title="Select candle history window"
            >
              {MARKET_DAYS_OPTIONS.map((opt) => (
                <button
                  key={opt}
                  type="button"
                  aria-pressed={days === opt}
                  className={`lf-region-toggle-btn ${days === opt ? "active" : ""}`}
                  onClick={() => handleSelectDays(opt)}
                >
                  {opt}d
                </button>
              ))}
            </div>
            {scopedRealms.length > 1 ? (
              <label
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  gap: "8px",
                  minWidth: 0,
                  maxWidth: "100%",
                }}
              >
                <span className="meta" style={{ fontWeight: 600, flexShrink: 0 }}>
                  {activeFlavor === "forever" ? "Ruleset:" : "Realm:"}
                </span>
                <select
                  className="lf-select"
                  style={{ minWidth: 0, maxWidth: "100%" }}
                  value={String(selectedIdx < scopedRealms.length ? selectedIdx : 0)}
                  onChange={(e) => setSelectedIdx(Number(e.currentTarget.value))}
                >
                  {scopedRealms.map((r, idx) => {
                    const showRuleset =
                      r.ruleset &&
                      r.ruleset !== "default" &&
                      r.ruleset.toLowerCase() !== r.realm.toLowerCase();
                    return (
                      <option
                        key={`${r.region}:${r.ruleset}:${r.realm}:${idx}`}
                        value={String(idx)}
                      >
                        {r.realm}
                        {showRuleset ? ` · ${r.ruleset}` : ""}
                      </option>
                    );
                  })}
                </select>
              </label>
            ) : scopedRealms.length === 1 ? (
              <span className="meta" style={{ fontWeight: 600 }}>
                {scopedRealms[0].realm} ({activeRegion.toUpperCase()})
              </span>
            ) : !loading ? (
              <span className="meta">
                No {activeRegion.toUpperCase()} {getFlavorInfo(activeFlavor).label}{" "}
                snapshots yet
              </span>
            ) : null}
          </div>
        </div>

        {/* Lists & Popular Quick-Selection Bar + Targeted Search */}
        <div className="lf-codex-toolbar">
          <div className="lf-kind-pills" role="tablist" aria-label="Market lists">
            <button
              type="button"
              role="tab"
              aria-selected={!isSearching && activeListId === "popular"}
              className={!isSearching && activeListId === "popular" ? "active" : ""}
              onClick={() => {
                setActiveListId("popular");
                setQuery("");
              }}
            >
              Popular
            </button>
            {lists.map((l) => (
              <button
                key={l.id}
                type="button"
                role="tab"
                aria-selected={!isSearching && activeListId === l.id}
                className={!isSearching && activeListId === l.id ? "active" : ""}
                onClick={() => {
                  setActiveListId(l.id);
                  setQuery("");
                }}
              >
                {l.name}
                {l.itemIds.length > 0 ? ` (${l.itemIds.length})` : ""}
              </button>
            ))}
            {creatingList ? (
              <form
                style={{ display: "inline-flex", alignItems: "center", gap: 6 }}
                onSubmit={(e) => {
                  e.preventDefault();
                  handleCreateList();
                }}
              >
                <input
                  type="text"
                  className="lf-input"
                  autoFocus
                  placeholder="List name…"
                  aria-label="New market list name"
                  value={newListName}
                  onChange={(e) => setNewListName(e.currentTarget.value)}
                  style={{ width: 140, padding: "4px 8px", fontSize: "0.82rem" }}
                />
                <button type="submit" className="lf-mini-btn active">
                  Create
                </button>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => {
                    setCreatingList(false);
                    setNewListName("");
                  }}
                >
                  Cancel
                </button>
              </form>
            ) : (
              <button
                type="button"
                className="lf-mini-btn"
                onClick={() => setCreatingList(true)}
                title="Create a custom market watchlist"
              >
                <FolderPlusIcon />
                <span>New List</span>
              </button>
            )}
          </div>

          <div className="search-box" style={{ flex: 1, minWidth: "240px" }}>
            <SearchIcon />
            <input
              type="text"
              placeholder="Look up an item by name or #ID…"
              aria-label="Search market items"
              value={query}
              onChange={(e) => setQuery(e.currentTarget.value)}
            />
            {query && (
              <button
                type="button"
                className="clear-btn"
                aria-label="Clear search"
                onClick={() => setQuery("")}
              >
                ×
              </button>
            )}
          </div>
        </div>
      </div>

      <div className="stage-body lf-codex-body">
        {loading && displayedItems.length === 0 && !activeList ? (
          <div className="empty-state">
            <RefreshIcon />
            <p>Loading realm market prices...</p>
          </div>
        ) : scopedRealms.length === 0 ? (
          <div className="empty-state">
            <TrendingUpIcon />
            <p>
              No {activeRegion.toUpperCase()} realm market data available for{" "}
              {getFlavorInfo(activeFlavor).label} yet.
            </p>
            {fallbackOtherRegion && props.onChangeRegion && (
              <button
                type="button"
                className="lf-mini-btn active"
                style={{ marginTop: 8 }}
                onClick={() => props.onChangeRegion?.(fallbackOtherRegion)}
              >
                Switch to {fallbackOtherRegion.toUpperCase()} Market
              </button>
            )}
          </div>
        ) : (
          <div className="lf-entity-grid">
            <div className="lf-entity-main">
              {selectedItem && selectedMeta && (
                <div
                  className="lf-section-card"
                  style={{ marginBottom: "16px" }}
                >
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "flex-start",
                      flexWrap: "wrap",
                      gap: "12px",
                      marginBottom: "12px",
                    }}
                  >
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "12px",
                        minWidth: 0,
                      }}
                    >
                      <WowIcon
                        icon={selectedMeta.icon}
                        quality={selectedMeta.quality}
                        size={46}
                        alt={selectedMeta.name}
                      />
                      <div style={{ minWidth: 0 }}>
                        <h3
                          style={{
                            margin: 0,
                            fontSize: "17px",
                            color: qualityHex(selectedMeta.quality),
                          }}
                        >
                          {selectedMeta.name}{" "}
                          <span className="meta">#{selectedItem.id}</span>
                        </h3>
                        <div
                          className="meta"
                          style={{
                            display: "flex",
                            flexWrap: "wrap",
                            gap: "6px 12px",
                            marginTop: "3px",
                          }}
                        >
                          <span>
                            Buyout:{" "}
                            {selectedItem.c > 0 ? (
                              <CopperPrice copper={selectedItem.c} />
                            ) : (
                              "No active scans"
                            )}
                          </span>
                          {low30d > 0 && high30d > 0 && (
                            <span>
                              {days}d Range: <CopperPrice copper={low30d} /> –{" "}
                              <CopperPrice copper={high30d} />
                            </span>
                          )}
                          {selectedItem.q != null && (
                            <span>
                              Supply: {selectedItem.q.toLocaleString()}
                            </span>
                          )}
                          {selectedMeta.sellCopper > 0 && (
                            <span>
                              Vendor Sell:{" "}
                              <CopperPrice copper={selectedMeta.sellCopper} />
                            </span>
                          )}
                        </div>
                      </div>
                    </div>

                    <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                      {lists.map((l) => {
                        const saved = l.itemIds.includes(selectedItem.id);
                        return (
                          <button
                            key={l.id}
                            type="button"
                            className={`lf-mini-btn ${saved ? "active" : ""}`}
                            onClick={() =>
                              toggleItemInList(
                                l.id,
                                selectedItem.id,
                                selectedMeta.name,
                              )
                            }
                            title={
                              saved
                                ? `Remove from ${l.name}`
                                : `Add to ${l.name}`
                            }
                          >
                            {saved ? `✓ ${l.name}` : `+ ${l.name}`}
                          </button>
                        );
                      })}
                      {(props.onOpenCodexEntity || props.onOpenCodexItem) && (
                        <a
                          href={buildCodexPath(activeFlavor, {
                            kind: "item",
                            id: selectedItem.id,
                          })}
                          className="lf-mini-btn"
                          style={{ textDecoration: "none" }}
                          onClick={(e) => {
                            if (
                              e.metaKey ||
                              e.ctrlKey ||
                              e.shiftKey ||
                              e.altKey ||
                              e.button !== 0
                            ) {
                              return;
                            }
                            e.preventDefault();
                            openCodexEntity("item", selectedItem.id);
                          }}
                        >
                          <GlobeIcon />
                          <span>Open in Codex</span>
                        </a>
                      )}
                    </div>
                  </div>
                  {selectedCandles.length > 0 ? (
                    <CandlestickChart candles={selectedCandles} />
                  ) : (
                    <p className="meta" style={{ margin: 0 }}>
                      No recent auction history recorded for this item on{" "}
                      {activeRealm?.realm || "this realm"} yet.
                    </p>
                  )}
                </div>
              )}

              <div className="lf-section-card">
                <div
                  className="lf-results-caption"
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    flexWrap: "wrap",
                    gap: 8,
                    marginBottom: "10px",
                  }}
                >
                  <div>
                    <strong>
                      {isSearching
                        ? `Search Results (${displayedItems.length})`
                        : activeList
                          ? activeList.name
                          : "Popular Items"}
                    </strong>{" "}
                    <span className="meta">
                      {isSearching
                        ? `for "${query.trim()}"`
                        : activeList
                          ? `· ${activeList.itemIds.length} saved`
                          : `· Top ${displayedItems.length} most-tracked on ${activeRealm?.realm ?? "realm"}`}
                    </span>
                  </div>

                  {activeList && !isSearching && (
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: 8,
                        flexWrap: "wrap",
                      }}
                    >
                      <ItemPicker
                        flavor={activeFlavor}
                        value={addItemText}
                        placeholder="Add item to list…"
                        ariaLabel={`Add item to ${activeList.name}`}
                        minWidth={200}
                        onChange={(name, itemId) => {
                          if (itemId > 0) {
                            addItemToList(activeList.id, itemId, name);
                            setAddItemText("");
                            setSelectedItemId(itemId);
                          } else {
                            setAddItemText(name);
                          }
                        }}
                      />
                      <button
                        type="button"
                        className="lf-mini-btn"
                        title={`Delete list "${activeList.name}"`}
                        aria-label={`Delete list ${activeList.name}`}
                        onClick={() => handleDeleteList(activeList.id)}
                      >
                        <TrashIcon />
                        <span>Delete</span>
                      </button>
                    </div>
                  )}
                </div>

                {displayedItems.length === 0 ? (
                  <div style={{ padding: "24px 8px", textAlign: "center" }}>
                    <p className="meta" style={{ margin: "0 0 10px" }}>
                      {isSearching
                        ? `No market items matched "${query.trim()}".`
                        : activeList
                          ? `"${activeList.name}" is empty. Use the search box above to add items you want to track.`
                          : "No popular items available on this realm yet."}
                    </p>
                    {!isSearching && !activeList && lists.length === 0 && (
                      <button
                        type="button"
                        className="lf-mini-btn active"
                        onClick={() => setCreatingList(true)}
                      >
                        <FolderPlusIcon />
                        <span>Create Your First List</span>
                      </button>
                    )}
                  </div>
                ) : (
                  <table className="lf-data-table">
                    <thead>
                      <tr>
                        <th>Item</th>
                        <th>Category</th>
                        <th>30d Trend</th>
                        <th style={{ textAlign: "right" }}>Supply</th>
                        <th style={{ textAlign: "right" }}>Latest Buyout</th>
                      </tr>
                    </thead>
                    <tbody>
                      {displayedItems.map((it) => {
                        const meta = getItemMeta(it);
                        const pts = it.candles.map((c, idx) => ({
                          day: idx + 1,
                          copper: c[3],
                        }));
                        const slot = equipLocLabel(meta.equipLoc);
                        const catText =
                          meta.subtypeLabel && meta.subtypeLabel !== meta.typeLabel
                            ? `${slot || meta.typeLabel} · ${meta.subtypeLabel}`
                            : slot || meta.typeLabel || "Auction Item";
                        return (
                          <tr
                            key={it.id}
                            className={`clickable ${selectedItem?.id === it.id ? "selected-row" : ""}`}
                            onClick={() => setSelectedItemId(it.id)}
                          >
                            <td>
                              <div
                                style={{
                                  display: "flex",
                                  alignItems: "center",
                                  gap: "8px",
                                }}
                              >
                                <WowItemTrigger
                                  itemId={it.id}
                                  flavor={activeFlavor}
                                  showIcon
                                  iconSize={28}
                                  seed={{
                                    name: meta.name,
                                    quality: meta.quality,
                                    icon: meta.icon,
                                    itemLevel: meta.itemLevel,
                                    reqLevel: meta.reqLevel,
                                    typeLabel: meta.typeLabel,
                                    subtypeLabel: meta.subtypeLabel,
                                    equipLoc: meta.equipLoc,
                                    sellCopper: meta.sellCopper,
                                    marketCopper: it.c,
                                  }}
                                  onResolved={(d) => {
                                    setResolvedMap((prev) =>
                                      prev[d.id]?.icon
                                        ? prev
                                        : {
                                            ...prev,
                                            [d.id]: {
                                              name: d.name,
                                              quality: d.quality,
                                              icon: d.icon,
                                              itemLevel: d.itemLevel,
                                              reqLevel: d.reqLevel,
                                              typeLabel: d.typeLabel,
                                              subtypeLabel: d.subtypeLabel,
                                              equipLoc: d.equipLoc,
                                              sellCopper: d.sellCopper,
                                            },
                                          },
                                    );
                                  }}
                                >
                                  <div style={{ minWidth: 0 }}>
                                    <strong
                                      style={{ color: qualityHex(meta.quality) }}
                                    >
                                      {meta.name}
                                    </strong>{" "}
                                    <span className="meta">#{it.id}</span>
                                  </div>
                                </WowItemTrigger>
                              </div>
                            </td>
                            <td className="meta">
                              {catText}
                              {meta.itemLevel > 0
                                ? ` · iLvl ${meta.itemLevel}`
                                : ""}
                            </td>
                            <td>
                              {pts.length >= 2 ? (
                                <Sparkline points={pts} signal="hold" />
                              ) : (
                                <span className="meta">—</span>
                              )}
                            </td>
                            <td style={{ textAlign: "right" }} className="meta">
                              {it.q != null ? it.q.toLocaleString() : "—"}
                            </td>
                            <td style={{ textAlign: "right" }}>
                              <div
                                style={{
                                  display: "inline-flex",
                                  alignItems: "center",
                                  gap: "8px",
                                }}
                              >
                                {it.c > 0 ? (
                                  <CopperPrice copper={it.c} />
                                ) : (
                                  <span className="meta">—</span>
                                )}
                                {activeList && !isSearching && (
                                  <button
                                    type="button"
                                    className="lf-mini-btn"
                                    aria-label={`Remove ${meta.name} from ${activeList.name}`}
                                    title={`Remove from ${activeList.name}`}
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      toggleItemInList(
                                        activeList.id,
                                        it.id,
                                        meta.name,
                                      );
                                    }}
                                  >
                                    ×
                                  </button>
                                )}
                              </div>
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                )}
              </div>
            </div>

            {/* RIGHT SIDEBAR: Tooltip & Quick Codex Link */}
            {selectedItem && selectedMeta && (
              <div className="lf-entity-side">
                {selectedCodexDetail ? (
                  <WowTooltipCard
                    name={selectedCodexDetail.name}
                    quality={selectedCodexDetail.quality}
                    itemLevel={selectedCodexDetail.itemLevel}
                    reqLevel={selectedCodexDetail.reqLevel}
                    typeLabel={selectedCodexDetail.typeLabel}
                    subtypeLabel={selectedCodexDetail.subtypeLabel}
                    equipLoc={selectedCodexDetail.equipLoc}
                    icon={selectedCodexDetail.icon}
                    sellCopper={selectedCodexDetail.sellCopper}
                    tooltipLines={selectedCodexDetail.tooltipLines}
                    isCustomForever={selectedCodexDetail.isCustomForever}
                    crowdsourced={selectedCodexDetail.crowdsourced}
                  />
                ) : (
                  <div className="lf-section-card">
                    <h4>Codex Entry</h4>
                    <p className="meta">
                      {loadingCodexDetail
                        ? "Loading Codex stats & tooltip…"
                        : "No extended Codex data recorded yet for this item."}
                    </p>
                  </div>
                )}

                {(props.onOpenCodexEntity || props.onOpenCodexItem) && (
                  <div className="lf-section-card">
                    <a
                      href={buildCodexPath(activeFlavor, {
                        kind: "item",
                        id: selectedItem.id,
                      })}
                      className="lf-mini-btn"
                      style={{
                        width: "100%",
                        justifyContent: "center",
                        textDecoration: "none",
                      }}
                      onClick={(e) => {
                        if (
                          e.metaKey ||
                          e.ctrlKey ||
                          e.shiftKey ||
                          e.altKey ||
                          e.button !== 0
                        ) {
                          return;
                        }
                        e.preventDefault();
                        openCodexEntity("item", selectedItem.id);
                      }}
                    >
                      <GlobeIcon />
                      <span>
                        Open Codex Page &amp; Comments (
                        {selectedCodexDetail?.comments?.length ?? 0}) →
                      </span>
                    </a>
                  </div>
                )}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
