import { useEffect, useMemo, useState } from "preact/hooks";
import {
  ExternalLinkIcon,
  GlobeIcon,
  RefreshIcon,
  SearchIcon,
  TrendingUpIcon,
  UploadIcon,
} from "../icons";
import { CandlestickChart, CopperPrice, Sparkline } from "../marketHelpers";
import type { OhlcCandle } from "../types";
import { sharedClient } from "./client";
import type {
  WebMarketUploadEntry,
  WebRealmMarketItem,
  WebRealmSummary,
} from "./types";
import { qualityHex } from "./ui";

export type WebMarketSubTab = "prices" | "uploads";

export interface WebMarketViewProps {
  activeFlavor?: string;
  initialQuery?: string;
  initialTab?: WebMarketSubTab;
  initialRealm?: string;
  onTabChange?: (tab: WebMarketSubTab) => void;
  onOpenCodexItem?: (itemId: number, flavor: string) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

function fmtUploadTime(unixSec: number): string {
  if (!unixSec) return "—";
  return new Date(unixSec * 1000).toLocaleString([], {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function WebMarketView(props: WebMarketViewProps) {
  const [subTab, setSubTab] = useState<WebMarketSubTab>(
    props.initialTab || "prices",
  );
  const [realms, setRealms] = useState<WebRealmSummary[]>([]);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [items, setItems] = useState<WebRealmMarketItem[]>([]);
  const [nameCache, setNameCache] = useState<
    Record<number, { name: string; quality: number }>
  >({});
  const [query, setQuery] = useState(props.initialQuery ?? "");
  const [loading, setLoading] = useState(true);
  const [selectedItemId, setSelectedItemId] = useState<number | null>(null);

  // Live Auction Data Uploads Feed state (`/api/v1/uploads`)
  const [uploads, setUploads] = useState<WebMarketUploadEntry[]>([]);
  const [uploadFilter, setUploadFilter] = useState("");
  const [loadingUploads, setLoadingUploads] = useState(false);

  function switchSubTab(next: WebMarketSubTab) {
    setSubTab(next);
    props.onTabChange?.(next);
  }

  useEffect(() => {
    if (props.initialTab && props.initialTab !== subTab) {
      setSubTab(props.initialTab);
    }
  }, [props.initialTab]);

  useEffect(() => {
    if (props.initialQuery !== undefined) {
      setQuery(props.initialQuery);
    }
  }, [props.initialQuery]);

  async function refreshUploadsFeed() {
    setLoadingUploads(true);
    try {
      const list = await sharedClient.listMarketUploads(160);
      setUploads(list);
    } catch (err) {
      props.showToast?.(String(err), true);
    } finally {
      setLoadingUploads(false);
    }
  }

  useEffect(() => {
    setLoading(true);
    void Promise.all([
      sharedClient.listRealms(),
      sharedClient.listMarketUploads(160).catch(() => [] as WebMarketUploadEntry[]),
    ])
      .then(([rs, up]) => {
        setRealms(rs);
        setUploads(up);
        if (props.initialRealm) {
          const matchIdx = rs.findIndex(
            (r) =>
              r.realm.toLowerCase() === props.initialRealm!.toLowerCase(),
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
  }, []);

  useEffect(() => {
    if (!props.activeFlavor || realms.length === 0) return;
    const matchFlavorIdx = realms.findIndex(
      (r) => r.flavor === props.activeFlavor,
    );
    if (matchFlavorIdx >= 0 && realms[selectedIdx]?.flavor !== props.activeFlavor) {
      setSelectedIdx(matchFlavorIdx);
    }
  }, [props.activeFlavor, realms]);

  useEffect(() => {
    if (props.initialRealm && realms.length > 0) {
      const matchIdx = realms.findIndex(
        (r) => r.realm.toLowerCase() === props.initialRealm!.toLowerCase(),
      );
      if (matchIdx >= 0) {
        setSelectedIdx(matchIdx);
      }
    }
  }, [props.initialRealm, realms.length]);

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
            const detail = await sharedClient.getCodexItem(id, "forever");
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

  const filteredUploads = useMemo(() => {
    const q = uploadFilter.trim().toLowerCase();
    if (!q) return uploads;
    return uploads.filter(
      (u) =>
        u.realm.toLowerCase().includes(q) ||
        u.uploader.toLowerCase().includes(q) ||
        u.flavor.toLowerCase().includes(q),
    );
  }, [uploads, uploadFilter]);

  function openRealmFromUpload(u: WebMarketUploadEntry) {
    const idx = realms.findIndex(
      (r) =>
        r.flavor.toLowerCase() === u.flavor.toLowerCase() &&
        r.realm.toLowerCase() === u.realm.toLowerCase(),
    );
    if (idx >= 0) {
      setSelectedIdx(idx);
    }
    switchSubTab("prices");
  }

  return (
    <div class="lf-codex-wrap">
      <div class="stage-header has-tabs">
        <div class="stage-title-row">
          <div>
            <h2 style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <TrendingUpIcon />
              <span>Community Auction House Market &amp; Uploads</span>
            </h2>
            <p class="stage-sub">
              Crowdsourced intraday &amp; 30-day OHLC Auctionator price candles
              plus real-time community scan uploads across all realms.
            </p>
          </div>
          {subTab === "prices" && realms.length > 0 && (
            <label
              style={{
                display: "inline-flex",
                alignItems: "center",
                gap: "8px",
              }}
            >
              <span class="meta" style={{ fontWeight: 600 }}>
                {(activeRealm?.flavor ?? props.activeFlavor) === "forever"
                  ? "Ruleset:"
                  : "Server:"}
              </span>
              <select
                class="lf-select"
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

        <div class="lf-codex-toolbar">
          <div class="lf-kind-pills">
            <button
              type="button"
              class={subTab === "prices" ? "active" : ""}
              onClick={() => switchSubTab("prices")}
            >
              Realm Price Explorer
            </button>
            <button
              type="button"
              class={subTab === "uploads" ? "active" : ""}
              onClick={() => switchSubTab("uploads")}
            >
              Live Scan Uploads ({uploads.length})
            </button>
          </div>

          {subTab === "prices" ? (
            <div class="search-box" style={{ flex: 1, minWidth: "220px" }}>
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
          ) : (
            <div style={{ display: "flex", gap: "8px", flex: 1 }}>
              <div class="search-box" style={{ flex: 1, minWidth: "200px" }}>
                <SearchIcon />
                <input
                  type="text"
                  placeholder="Filter uploads by realm, BattleTag uploader, or flavor..."
                  value={uploadFilter}
                  onInput={(e) => setUploadFilter(e.currentTarget.value)}
                />
              </div>
              <button
                type="button"
                class="lf-mini-btn"
                disabled={loadingUploads}
                onClick={() => void refreshUploadsFeed()}
              >
                <RefreshIcon />
                <span>Refresh Feed</span>
              </button>
            </div>
          )}
        </div>
      </div>

      <div class="stage-body lf-codex-body">
        {subTab === "uploads" ? (
          <div class="lf-section-card">
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                marginBottom: "10px",
                flexWrap: "wrap",
                gap: "8px",
              }}
            >
              <div>
                <h3 style={{ margin: 0 }}>
                  Live Community Auctionator Scan Uploads
                </h3>
                <div class="meta">
                  Uploaded automatically by LiteForge Desktop from{" "}
                  <code>WTF/.../SavedVariables/Auctionator.lua</code>. Click any
                  upload to inspect that realm’s OHLC candles.
                </div>
              </div>
            </div>

            {filteredUploads.length === 0 ? (
              <div class="empty-state">
                <UploadIcon />
                <p>No Auction House scan uploads recorded yet.</p>
              </div>
            ) : (
              <table class="lf-data-table">
                <thead>
                  <tr>
                    <th>Uploaded</th>
                    <th>Uploader</th>
                    <th>Ruleset / Server</th>
                    <th>Flavor</th>
                    <th>Region / Ruleset</th>
                    <th style={{ textAlign: "right" }}>Items Updated</th>
                    <th style={{ textAlign: "right" }}>Market</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredUploads.map((u) => (
                    <tr
                      key={u.id}
                      class="clickable"
                      onClick={() => openRealmFromUpload(u)}
                    >
                      <td class="meta">{fmtUploadTime(u.uploadedAt)}</td>
                      <td>
                        <span class="lf-codex-chip">
                          {u.uploader === "anonymous"
                            ? "Anonymous"
                            : u.uploader}
                        </span>
                      </td>
                      <td>
                        <strong>{u.realm}</strong>
                      </td>
                      <td>
                        <span class="lf-codex-chip forever">{u.flavor}</span>
                      </td>
                      <td class="meta">
                        {u.region.toUpperCase()}
                        {u.ruleset && u.ruleset !== "default"
                          ? ` / ${u.ruleset}`
                          : ""}
                      </td>
                      <td style={{ textAlign: "right" }}>
                        <strong style={{ color: "#34d399" }}>
                          {u.itemCount.toLocaleString()}
                        </strong>
                      </td>
                      <td style={{ textAlign: "right" }}>
                        <span class="lf-mini-btn">
                          <ExternalLinkIcon />
                          <span>Explore Prices</span>
                        </span>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        ) : loading && items.length === 0 ? (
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
