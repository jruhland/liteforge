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
import type { WebRealmMarketItem, WebRealmSummary } from "./types";
import { qualityHex } from "./ui";

export interface WebMarketInitialData {
  realms: WebRealmSummary[];
  selectedIdx?: number;
  items?: WebRealmMarketItem[];
}

export interface WebMarketViewProps {
  activeFlavor?: string;
  initialQuery?: string;
  initialRealm?: string;
  initialData?: WebMarketInitialData;
  onOpenCodexItem?: (itemId: number, flavor: string) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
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
  const [nameCache, setNameCache] = useState<
    Record<number, { name: string; quality: number }>
  >({});
  const [query, setQuery] = useState(props.initialQuery ?? "");
  const [loading, setLoading] = useState(!props.initialData);
  const [selectedItemId, setSelectedItemId] = useState<number | null>(
    () => props.initialData?.items?.[0]?.id ?? null,
  );

  useEffect(() => {
    if (props.initialQuery !== undefined) {
      setQuery(props.initialQuery);
    }
  }, [props.initialQuery]);

  useEffect(() => {
    if (props.initialData) {
      setRealms(props.initialData.realms);
      if (props.initialData.selectedIdx !== undefined) {
        setSelectedIdx(props.initialData.selectedIdx);
      }
      if (props.initialData.items) {
        setItems(props.initialData.items);
        if (props.initialData.items.length > 0 && !selectedItemId) {
          setSelectedItemId(props.initialData.items[0].id);
        }
      }
      setLoading(false);
      return;
    }
    setLoading(true);
    void sharedClient
      .listRealms()
      .then((rs) => {
        setRealms(rs);
        if (props.initialRealm) {
          const matchIdx = rs.findIndex(
            (r) => r.realm.toLowerCase() === props.initialRealm!.toLowerCase(),
          );
          if (matchIdx >= 0) {
            setSelectedIdx(matchIdx);
            return;
          }
        }
        const targetFlavor = props.activeFlavor || "forever";
        const matchFlavorIdx = rs.findIndex((r) => r.flavor === targetFlavor);
        setSelectedIdx(matchFlavorIdx >= 0 ? matchFlavorIdx : 0);
      })
      .catch((err) => props.showToast?.(String(err), true))
      .finally(() => setLoading(false));
  }, [props.initialData]);

  useEffect(() => {
    if (!props.activeFlavor || realms.length === 0) return;
    const matchFlavorIdx = realms.findIndex(
      (r) => r.flavor === props.activeFlavor,
    );
    if (
      matchFlavorIdx >= 0 &&
      realms[selectedIdx]?.flavor !== props.activeFlavor
    ) {
      setSelectedIdx(matchFlavorIdx);
    }
  }, [props.activeFlavor, realms]);

  const activeRealm = realms[selectedIdx] ?? null;

  useEffect(() => {
    if (!activeRealm) return;
    setLoading(true);
    void sharedClient
      .getRealmMarket({
        flavor: activeRealm.flavor,
        region: activeRealm.region,
        ruleset: activeRealm.ruleset,
        realm: activeRealm.realm,
        days: 30,
      })
      .then((snap) => {
        const sorted = [...snap.items].sort(
          (a, b) => b.candles.length - a.candles.length || b.c - a.c,
        );
        setItems(sorted);
        if (sorted.length > 0 && !selectedItemId) {
          setSelectedItemId(sorted[0].id);
        }
      })
      .catch((err) => props.showToast?.(String(err), true))
      .finally(() => setLoading(false));
  }, [
    activeRealm?.flavor,
    activeRealm?.region,
    activeRealm?.ruleset,
    activeRealm?.realm,
  ]);

  useEffect(() => {
    if (!activeRealm || items.length === 0) return;
    const missing = items
      .slice(0, 60)
      .map((i) => i.id)
      .filter((id) => !nameCache[id]);
    if (missing.length === 0) return;

    let cancelled = false;
    void (async () => {
      const updates: Record<number, { name: string; quality: number }> = {};
      await Promise.all(
        missing.slice(0, 28).map(async (id) => {
          try {
            const detail = await sharedClient.getCodexItem(
              id,
              activeRealm.flavor || "forever",
            );
            updates[id] = { name: detail.name, quality: detail.quality };
          } catch {
            updates[id] = { name: `Item #${id}`, quality: 1 };
          }
        }),
      );
      if (!cancelled && Object.keys(updates).length > 0) {
        setNameCache((prev) => ({ ...prev, ...updates }));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [items, activeRealm?.flavor]);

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
          flavor: activeRealm?.flavor || "forever",
          limit: 60,
        })
        .then((res) => {
          if (cancelled) return;
          const mapUpdates: Record<number, { name: string; quality: number }> =
            {};
          const s = new Set<number>();
          for (const h of res.results) {
            s.add(h.id);
            mapUpdates[h.id] = { name: h.name, quality: h.quality };
          }
          setNameCache((prev) => ({ ...prev, ...mapUpdates }));
          setSearchedIds(s);
        })
        .catch(() => {});
    }, 150);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [query, activeRealm?.flavor]);

  const filteredItems = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items.slice(0, 80);
    const numId = Number(q.replace(/^#/, ""));
    return items
      .filter((it) => {
        if (!Number.isNaN(numId) && numId > 0 && it.id === numId) return true;
        const cached = nameCache[it.id]?.name.toLowerCase() ?? "";
        if (cached.includes(q)) return true;
        if (searchedIds?.has(it.id)) return true;
        return false;
      })
      .slice(0, 80);
  }, [items, query, nameCache, searchedIds]);

  const selectedItem = useMemo(
    () =>
      items.find((i) => i.id === selectedItemId) ?? filteredItems[0] ?? null,
    [items, filteredItems, selectedItemId],
  );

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

  return (
    <div className="lf-codex-wrap">
      <div className="stage-header has-tabs">
        <div className="stage-title-row">
          <div>
            <h2 style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <TrendingUpIcon />
              <span>Auction House Market &amp; Price History</span>
            </h2>
            <p className="stage-sub">
              Daily OHLC candlestick charts, supply depth, and 30-day buyout
              trends across realms.
            </p>
          </div>
          {realms.length > 0 && (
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
                {(activeRealm?.flavor ?? props.activeFlavor) === "forever"
                  ? "Ruleset:"
                  : "Realm:"}
              </span>
              <select
                className="lf-select"
                style={{ minWidth: 0, maxWidth: "100%" }}
                value={String(selectedIdx)}
                onChange={(e) => setSelectedIdx(Number(e.currentTarget.value))}
              >
                {realms.map((r, idx) => (
                  <option
                    key={`${r.flavor}:${r.ruleset}:${r.realm}:${idx}`}
                    value={String(idx)}
                  >
                    {r.realm} ({r.flavor}
                    {r.ruleset && r.ruleset !== "default"
                      ? ` · ${r.ruleset}`
                      : ""}{" "}
                    · {r.itemCount.toLocaleString()} items)
                  </option>
                ))}
              </select>
            </label>
          )}
        </div>

        <div className="lf-codex-toolbar">
          <div className="search-box" style={{ flex: 1, minWidth: "240px" }}>
            <SearchIcon />
            <input
              type="text"
              placeholder="Search market items by name or ID (e.g. Arcanite Bar, Mongoose, #12360)..."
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
              {selectedItem && (
                <div className="lf-section-card" style={{ marginBottom: "14px" }}>
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      flexWrap: "wrap",
                      gap: "10px",
                      marginBottom: "10px",
                    }}
                  >
                    <div>
                      <h3
                        style={{
                          margin: 0,
                          color: qualityHex(nameCache[selectedItem.id]?.quality),
                        }}
                      >
                        {nameCache[selectedItem.id]?.name ??
                          `Item #${selectedItem.id}`}{" "}
                        <span className="meta">#{selectedItem.id}</span>
                      </h3>
                      <div className="meta">
                        Latest Buyout: <CopperPrice copper={selectedItem.c} />
                        {selectedItem.q != null
                          ? ` • ${selectedItem.q.toLocaleString()} listed`
                          : ""}
                      </div>
                    </div>
                    {props.onOpenCodexItem && (
                      <button
                        type="button"
                        className="lf-mini-btn"
                        onClick={() =>
                          props.onOpenCodexItem?.(
                            selectedItem.id,
                            activeRealm?.flavor || "forever",
                          )
                        }
                      >
                        <GlobeIcon />
                        <span>View in Codex</span>
                      </button>
                    )}
                  </div>
                  <CandlestickChart candles={selectedCandles} />
                </div>
              )}

              <div className="lf-section-card">
                <table className="lf-data-table">
                  <thead>
                    <tr>
                      <th>Item</th>
                      <th>30d Trend</th>
                      <th style={{ textAlign: "right" }}>Supply</th>
                      <th style={{ textAlign: "right" }}>Latest Price</th>
                    </tr>
                  </thead>
                  <tbody>
                    {filteredItems.map((it) => {
                      const meta = nameCache[it.id];
                      const pts = it.candles.map((c, idx) => ({
                        day: idx + 1,
                        copper: c[3],
                      }));
                      return (
                        <tr
                          key={it.id}
                          className={`clickable ${selectedItem?.id === it.id ? "selected-row" : ""}`}
                          onClick={() => setSelectedItemId(it.id)}
                        >
                          <td>
                            <strong style={{ color: qualityHex(meta?.quality) }}>
                              {meta?.name ?? `Item #${it.id}`}
                            </strong>{" "}
                            <span className="meta">#{it.id}</span>
                          </td>
                          <td>
                            <Sparkline points={pts} signal="hold" />
                          </td>
                          <td style={{ textAlign: "right" }} className="meta">
                            {it.q != null ? it.q.toLocaleString() : "—"}
                          </td>
                          <td style={{ textAlign: "right" }}>
                            <CopperPrice copper={it.c} />
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
