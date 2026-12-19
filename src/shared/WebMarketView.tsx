import { useEffect, useMemo, useState } from "preact/hooks";
import { GlobeIcon, RefreshIcon, SearchIcon, TrendingUpIcon } from "../icons";
import { CandlestickChart, CopperPrice, Sparkline } from "../marketHelpers";
import type { OhlcCandle } from "../types";
import { sharedClient } from "./client";
import type { WebRealmMarketItem, WebRealmSummary } from "./types";
import { qualityHex } from "./ui";

export interface WebMarketViewProps {
  initialQuery?: string;
  onOpenCodexItem?: (itemId: number, flavor: string) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

export function WebMarketView(props: WebMarketViewProps) {
  const [realms, setRealms] = useState<WebRealmSummary[]>([]);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [items, setItems] = useState<WebRealmMarketItem[]>([]);
  const [nameCache, setNameCache] = useState<
    Record<number, { name: string; quality: number }>
  >({});
  const [query, setQuery] = useState(props.initialQuery ?? "");
  const [loading, setLoading] = useState(true);
  const [selectedItemId, setSelectedItemId] = useState<number | null>(null);

  useEffect(() => {
    if (props.initialQuery !== undefined) {
      setQuery(props.initialQuery);
    }
  }, [props.initialQuery]);

  useEffect(() => {
    setLoading(true);
    void sharedClient
      .listRealms()
      .then((rs) => {
        setRealms(rs);
        const foreverIdx = rs.findIndex((r) => r.flavor === "forever");
        setSelectedIdx(foreverIdx >= 0 ? foreverIdx : 0);
      })
      .catch((err) => props.showToast?.(String(err), true))
      .finally(() => setLoading(false));
  }, []);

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

  // Resolve names via Codex search/item lookup for visible items
  useEffect(() => {
    if (!activeRealm || items.length === 0) return;
    const flav =
      activeRealm.flavor === "forever" ? "forever" : "forever";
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
            const detail = await sharedClient.getCodexItem(id, flav);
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

  // If user searches by name, also query Codex for matching item IDs!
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
          flavor: "forever",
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
  }, [query]);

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
    <div class="lf-codex-wrap">
      <div class="stage-header has-tabs">
        <div class="stage-title-row">
          <div>
            <h2 style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <TrendingUpIcon />
              <span>Community Auction House Market</span>
            </h2>
            <p class="stage-sub">
              Crowdsourced intraday &amp; 30-day OHLC Auctionator price candles
              across WoW Forever, Classic &amp; Retail realms.
            </p>
          </div>
          {realms.length > 0 && (
            <select
              class="lf-select"
              value={String(selectedIdx)}
              onChange={(e) => setSelectedIdx(Number(e.currentTarget.value))}
            >
              {realms.map((r, idx) => (
                <option key={`${r.flavor}:${r.realm}:${idx}`} value={String(idx)}>
                  {r.realm} ({r.flavor} · {r.itemCount.toLocaleString()} items)
                </option>
              ))}
            </select>
          )}
        </div>

        <div class="lf-codex-toolbar">
          <div class="search-box" style={{ flex: 1 }}>
            <SearchIcon />
            <input
              type="text"
              placeholder="Filter market items by name or item ID (e.g. Arcanite Bar, Mongoose, #12360)..."
              value={query}
              onInput={(e) => setQuery(e.currentTarget.value)}
            />
            {query && (
              <button
                type="button"
                class="clear-btn"
                onClick={() => setQuery("")}
              >
                ×
              </button>
            )}
          </div>
        </div>
      </div>

      <div class="stage-body lf-codex-body">
        {loading && items.length === 0 ? (
          <div class="empty-state">
            <RefreshIcon />
            <p>Loading realm market snapshot...</p>
          </div>
        ) : realms.length === 0 ? (
          <div class="empty-state">
            <TrendingUpIcon />
            <p>No Auctionator scans uploaded yet.</p>
          </div>
        ) : (
          <div class="lf-entity-grid">
            <div class="lf-entity-main">
              {selectedItem && (
                <div class="lf-section-card" style={{ marginBottom: "14px" }}>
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
                        <span class="meta">#{selectedItem.id}</span>
                      </h3>
                      <div class="meta">
                        Latest Buyout: <CopperPrice copper={selectedItem.c} />
                        {selectedItem.q != null
                          ? ` • ${selectedItem.q.toLocaleString()} listed`
                          : ""}
                      </div>
                    </div>
                    {props.onOpenCodexItem && (
                      <button
                        type="button"
                        class="lf-mini-btn"
                        onClick={() =>
                          props.onOpenCodexItem?.(
                            selectedItem.id,
                            activeRealm?.flavor || "forever",
                          )
                        }
                      >
                        <GlobeIcon />
                        <span>View in Codex DB</span>
                      </button>
                    )}
                  </div>
                  <CandlestickChart candles={selectedCandles} />
                </div>
              )}

              <div class="lf-section-card">
                <table class="lf-data-table">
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
                          class={`clickable ${selectedItem?.id === it.id ? "selected-row" : ""}`}
                          onClick={() => setSelectedItemId(it.id)}
                        >
                          <td>
                            <strong style={{ color: qualityHex(meta?.quality) }}>
                              {meta?.name ?? `Item #${it.id}`}
                            </strong>{" "}
                            <span class="meta">#{it.id}</span>
                          </td>
                          <td>
                            <Sparkline points={pts} signal="hold" />
                          </td>
                          <td style={{ textAlign: "right" }} class="meta">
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
