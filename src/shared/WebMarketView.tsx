import { useEffect, useMemo, useState } from "react";
import {
  GlobeIcon,
  RefreshIcon,
  SearchIcon,
  TrendingUpIcon,
} from "../icons";
import { CandlestickChart, CopperPrice, Sparkline } from "../marketHelpers";
import type { OhlcCandle } from "../types";
import { sharedClient } from "./client";
import { getFlavorInfo } from "./flavors";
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
}

export interface WebMarketViewProps {
  activeFlavor?: string;
  initialQuery?: string;
  initialRealm?: string;
  initialItemId?: number;
  initialData?: WebMarketInitialData;
  onOpenCodexItem?: (itemId: number, flavor: string) => void;
  onOpenCodexEntity?: (
    kind: "item" | "quest" | "npc" | "object" | "spell",
    id: number,
    flavor: string,
  ) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

type MarketCategoryFilter =
  | "all"
  | "weapon"
  | "armor"
  | "tradegoods"
  | "consumable"
  | "recipe"
  | "vendor_flip";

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

function classifyMarketCategory(
  typeLabel: string,
  equipLoc: string,
  buyoutCopper: number,
  sellCopper: number,
): MarketCategoryFilter[] {
  const cats: MarketCategoryFilter[] = ["all"];
  const tl = typeLabel.toLowerCase();
  const eq = equipLoc.toUpperCase();
  if (
    tl.includes("weapon") ||
    eq === "INVTYPE_WEAPON" ||
    eq === "INVTYPE_2HWEAPON" ||
    eq === "INVTYPE_WEAPONMAINHAND" ||
    eq === "INVTYPE_WEAPONOFFHAND" ||
    eq === "INVTYPE_RANGED"
  ) {
    cats.push("weapon");
  } else if (
    tl.includes("armor") ||
    (eq.startsWith("INVTYPE_") && eq !== "INVTYPE_BAG")
  ) {
    cats.push("armor");
  } else if (tl.includes("trade") || tl.includes("reagent") || tl.includes("material")) {
    cats.push("tradegoods");
  } else if (tl.includes("consumable")) {
    cats.push("consumable");
  } else if (tl.includes("recipe")) {
    cats.push("recipe");
  }
  if (sellCopper > 0 && buyoutCopper > 0 && buyoutCopper < sellCopper) {
    cats.push("vendor_flip");
  }
  return cats;
}

export function WebMarketView(props: WebMarketViewProps) {
  const [realms, setRealms] = useState<WebRealmSummary[]>(
    () => props.initialData?.realms ?? [],
  );
  const [selectedIdx, setSelectedIdx] = useState(
    () => props.initialData?.selectedIdx ?? 0,
  );
  const [items, setItems] = useState<WebRealmMarketItem[]>(
    () => props.initialData?.items ?? [],
  );
  const [resolvedMap, setResolvedMap] = useState<
    Record<number, ResolvedItemMeta>
  >({});
  const [query, setQuery] = useState(props.initialQuery ?? "");
  const [categoryFilter, setCategoryFilter] =
    useState<MarketCategoryFilter>("all");
  const [pageLimit, setPageLimit] = useState(80);
  const [loading, setLoading] = useState(!props.initialData);
  const [selectedItemId, setSelectedItemId] = useState<number | null>(
    () => props.initialItemId ?? props.initialData?.items?.[0]?.id ?? null,
  );
  const [selectedCodexDetail, setSelectedCodexDetail] =
    useState<CodexItemDetail | null>(null);
  const [loadingCodexDetail, setLoadingCodexDetail] = useState(false);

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

  useEffect(() => {
    setPageLimit(80);
  }, [query, categoryFilter, selectedIdx]);

  const targetFlavor = props.activeFlavor || "forever";
  const scopedRealms = useMemo(
    () => realms.filter((r) => r.flavor === targetFlavor),
    [realms, targetFlavor],
  );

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
        const filtered = rs.filter((r) => r.flavor === targetFlavor);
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
  const activeFlavor = targetFlavor;

  useEffect(() => {
    if (!activeRealm) return;
    let cancelled = false;
    const t = setTimeout(() => {
      setLoading(true);
      void sharedClient
        .getRealmMarket({
          flavor: activeRealm.flavor,
          region: activeRealm.region,
          ruleset: activeRealm.ruleset,
          realm: activeRealm.realm,
          days: 30,
          limit: Math.min(2000, Math.max(100, pageLimit + 20)),
          q: query.trim() || undefined,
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
    }, query.trim() ? 180 : 0);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [
    activeRealm?.flavor,
    activeRealm?.region,
    activeRealm?.ruleset,
    activeRealm?.realm,
    pageLimit,
    query,
  ]);

  // Also search Codex full-text (stats, effects, tooltip lines) when user types a text query
  const [searchedIds, setSearchedIds] = useState<Set<number> | null>(null);
  useEffect(() => {
    const q = query.trim();
    if (!q || /^\d+$/.test(q.replace(/^#/, ""))) {
      setSearchedIds(null);
      return;
    }
    let cancelled = false;
    const t = setTimeout(() => {
      void sharedClient
        .searchCodex({
          q,
          kind: "item",
          flavor: activeFlavor,
          limit: 80,
        })
        .then((res) => {
          if (cancelled) return;
          const mapUpdates: Record<number, ResolvedItemMeta> = {};
          const s = new Set<number>();
          for (const h of res.results) {
            s.add(h.id);
            mapUpdates[h.id] = {
              name: h.name,
              quality: h.quality,
              icon: h.icon || "",
              itemLevel: h.level,
              reqLevel: h.reqLevel,
              typeLabel: h.subtitle,
              subtypeLabel: "",
              equipLoc: "",
              sellCopper: 0,
            };
          }
          setResolvedMap((prev) => ({ ...mapUpdates, ...prev }));
          setSearchedIds(s);
        })
        .catch(() => {});
    }, 140);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [query, activeFlavor]);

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

  const allMatchingItems = useMemo(() => {
    const q = query.trim().toLowerCase();
    const numId = q ? Number(q.replace(/^#/, "")) : NaN;
    return items.filter((it) => {
      const meta = getItemMeta(it);
      if (categoryFilter !== "all") {
        const cats = classifyMarketCategory(
          meta.typeLabel,
          meta.equipLoc,
          it.c,
          meta.sellCopper,
        );
        if (!cats.includes(categoryFilter)) return false;
      }
      if (!q) return true;
      if (!Number.isNaN(numId) && numId > 0 && it.id === numId) return true;
      if (meta.name.toLowerCase().includes(q)) return true;
      if (meta.typeLabel.toLowerCase().includes(q)) return true;
      if (meta.subtypeLabel.toLowerCase().includes(q)) return true;
      if (searchedIds?.has(it.id)) return true;
      return false;
    });
  }, [items, query, categoryFilter, resolvedMap, searchedIds]);

  const visibleItems = useMemo(
    () => allMatchingItems.slice(0, pageLimit),
    [allMatchingItems, pageLimit],
  );

  const selectedItem = useMemo(() => {
    if (selectedItemId != null) {
      const exact = items.find((i) => i.id === selectedItemId);
      if (exact) return exact;
    }
    return visibleItems[0] ?? null;
  }, [items, visibleItems, selectedItemId]);

  // Load full Codex item detail (tooltip lines, drop sources, vendors, quest rewards) for selected market item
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
              30-day OHLC buyout candles, realm pricing snapshots, and live
              Codex drop &amp; vendor intelligence.
            </p>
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
                      key={`${r.ruleset}:${r.realm}:${idx}`}
                      value={String(idx)}
                    >
                      {r.realm}
                      {showRuleset ? ` · ${r.ruleset}` : ""} (
                      {r.itemCount.toLocaleString()} items)
                    </option>
                  );
                })}
              </select>
            </label>
          ) : scopedRealms.length === 1 ? (
            <span className="meta" style={{ fontWeight: 600 }}>
              {scopedRealms[0].realm} (
              {scopedRealms[0].itemCount.toLocaleString()} items)
            </span>
          ) : !loading ? (
            <span className="meta">
              No {getFlavorInfo(activeFlavor).label} snapshots yet
            </span>
          ) : null}
        </div>

        <div className="lf-codex-toolbar">
          <div className="lf-kind-pills">
            {(
              [
                { id: "all", label: "All Items" },
                { id: "tradegoods", label: "Trade Goods" },
                { id: "consumable", label: "Consumables" },
                { id: "weapon", label: "Weapons" },
                { id: "armor", label: "Armor" },
                { id: "recipe", label: "Recipes" },
                { id: "vendor_flip", label: "Below Vendor Sell" },
              ] as const
            ).map((tab) => (
              <button
                key={tab.id}
                type="button"
                className={categoryFilter === tab.id ? "active" : ""}
                onClick={() => setCategoryFilter(tab.id)}
              >
                {tab.label}
              </button>
            ))}
          </div>

          <div className="search-box" style={{ flex: 1, minWidth: "240px" }}>
            <SearchIcon />
            <input
              type="text"
              placeholder="Search market items by name, stat, type, or ID (e.g. Arcanite Bar, Stamina, #12360)..."
              value={query}
              onChange={(e) => setQuery(e.currentTarget.value)}
            />
            {query && (
              <button
                type="button"
                className="clear-btn"
                onClick={() => setQuery("")}
              >
                ×
              </button>
            )}
          </div>
        </div>
      </div>

      <div className="stage-body lf-codex-body">
        {loading && items.length === 0 ? (
          <div className="empty-state">
            <RefreshIcon />
            <p>Loading realm market prices...</p>
          </div>
        ) : realms.length === 0 ? (
          <div className="empty-state">
            <TrendingUpIcon />
            <p>No realm market data available yet.</p>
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
                            Buyout: <CopperPrice copper={selectedItem.c} />
                          </span>
                          {low30d > 0 && high30d > 0 && (
                            <span>
                              30d Range: <CopperPrice copper={low30d} /> –{" "}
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

                    {(props.onOpenCodexEntity || props.onOpenCodexItem) && (
                      <button
                        type="button"
                        className="lf-mini-btn"
                        onClick={() => openCodexEntity("item", selectedItem.id)}
                      >
                        <GlobeIcon />
                        <span>Open in Codex</span>
                      </button>
                    )}
                  </div>
                  <CandlestickChart candles={selectedCandles} />
                </div>
              )}

              <div className="lf-section-card">
                <div
                  className="lf-results-caption"
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    marginBottom: "8px",
                  }}
                >
                  <span className="meta">
                    Showing {visibleItems.length.toLocaleString()} of{" "}
                    {allMatchingItems.length.toLocaleString()} auctioned items
                  </span>
                  <span className="meta">
                    Hover any item for in-game tooltip · Click row for OHLC chart
                  </span>
                </div>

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
                    {visibleItems.map((it) => {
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
                            <Sparkline points={pts} signal="hold" />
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
                              <CopperPrice copper={it.c} />
                              {(props.onOpenCodexEntity ||
                                props.onOpenCodexItem) && (
                                <button
                                  type="button"
                                  className="lf-row-codex-link"
                                  title="View item in LiteForge Codex"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    openCodexEntity("item", it.id);
                                  }}
                                >
                                  Codex →
                                </button>
                              )}
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>

                {visibleItems.length < allMatchingItems.length && (
                  <div style={{ marginTop: "14px", textAlign: "center" }}>
                    <button
                      type="button"
                      className="lf-mini-btn"
                      onClick={() => setPageLimit((p) => p + 100)}
                    >
                      Load More Items (
                      {(
                        allMatchingItems.length - visibleItems.length
                      ).toLocaleString()}{" "}
                      remaining)
                    </button>
                  </div>
                )}
              </div>
            </div>

            {/* RIGHT SIDEBAR: Deep Codex Integration for Selected Market Item */}
            {selectedItem && selectedMeta && (
              <div className="lf-entity-side">
                {selectedCodexDetail ? (
                  <>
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

                    {selectedCodexDetail.sellCopper > 0 &&
                      selectedItem.c > 0 &&
                      selectedItem.c < selectedCodexDetail.sellCopper && (
                        <div
                          className="lf-section-card"
                          style={{
                            borderColor: "rgba(74, 222, 128, 0.45)",
                            background: "rgba(74, 222, 128, 0.07)",
                          }}
                        >
                          <h4 style={{ color: "#4ade80", margin: "0 0 4px" }}>
                            Vendor Arbitrage Alert
                          </h4>
                          <div className="meta">
                            AH Buyout (<CopperPrice copper={selectedItem.c} />)
                            is below Vendor Sell Price (
                            <CopperPrice
                              copper={selectedCodexDetail.sellCopper}
                            />
                            ) — net instant vendor profit of{" "}
                            <CopperPrice
                              copper={
                                selectedCodexDetail.sellCopper - selectedItem.c
                              }
                            />
                            !
                          </div>
                        </div>
                      )}

                    {selectedCodexDetail.soldBy.length > 0 && (
                      <div className="lf-section-card">
                        <h4>
                          Sold By Vendors ({selectedCodexDetail.soldBy.length})
                        </h4>
                        <div className="lf-link-stack">
                          {selectedCodexDetail.soldBy.slice(0, 6).map((v) => (
                            <button
                              type="button"
                              key={v.npcId}
                              className="lf-link-row"
                              onClick={() => openCodexEntity("npc", v.npcId)}
                            >
                              <div>
                                <strong>{v.npcName}</strong>
                                {v.zoneName && (
                                  <div className="meta">{v.zoneName}</div>
                                )}
                              </div>
                              <span>
                                {v.priceCopper > 0 ? (
                                  <CopperPrice copper={v.priceCopper} />
                                ) : (
                                  <span className="meta">Vendor</span>
                                )}
                              </span>
                            </button>
                          ))}
                        </div>
                      </div>
                    )}

                    {selectedCodexDetail.droppedBy.length > 0 && (
                      <div className="lf-section-card">
                        <h4>
                          Dropped By ({selectedCodexDetail.droppedBy.length})
                        </h4>
                        <div className="lf-link-stack">
                          {selectedCodexDetail.droppedBy
                            .slice(0, 8)
                            .map((d) => (
                              <button
                                type="button"
                                key={d.npcId}
                                className="lf-link-row"
                                onClick={() => openCodexEntity("npc", d.npcId)}
                              >
                                <div>
                                  <strong>{d.npcName}</strong>
                                  {d.zoneName && (
                                    <div className="meta">{d.zoneName}</div>
                                  )}
                                </div>
                                <span className="gold-accent">
                                  {d.dropPct != null
                                    ? `${d.dropPct.toFixed(1)}%`
                                    : "Drops"}
                                </span>
                              </button>
                            ))}
                        </div>
                      </div>
                    )}

                    {selectedCodexDetail.rewardFromQuests.length > 0 && (
                      <div className="lf-section-card">
                        <h4>
                          Quest Reward (
                          {selectedCodexDetail.rewardFromQuests.length})
                        </h4>
                        <div className="lf-link-stack">
                          {selectedCodexDetail.rewardFromQuests
                            .slice(0, 6)
                            .map((rq) => (
                              <button
                                type="button"
                                key={rq.id}
                                className="lf-link-row"
                                onClick={() => openCodexEntity("quest", rq.id)}
                              >
                                <span>{rq.name}</span>
                                <span className="meta">
                                  Lv {rq.questLevel || rq.reqLevel}
                                </span>
                              </button>
                            ))}
                        </div>
                      </div>
                    )}
                  </>
                ) : (
                  <div className="lf-section-card">
                    <h4>Codex Entry</h4>
                    <p className="meta">
                      {loadingCodexDetail
                        ? "Loading Codex stats & drop sources…"
                        : "No extended Codex drop sources recorded yet for this item."}
                    </p>
                  </div>
                )}

                {(props.onOpenCodexEntity || props.onOpenCodexItem) && (
                  <div className="lf-section-card">
                    <button
                      type="button"
                      className="lf-mini-btn"
                      style={{ width: "100%", justifyContent: "center" }}
                      onClick={() => openCodexEntity("item", selectedItem.id)}
                    >
                      <GlobeIcon />
                      <span>
                        Open Codex Page &amp; Comments (
                        {selectedCodexDetail?.comments?.length ?? 0}) →
                      </span>
                    </button>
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
