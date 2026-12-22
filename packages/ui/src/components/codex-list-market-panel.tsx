import { useEffect, useMemo, useState } from "react";
import {
  FolderPlusIcon,
  GridIcon,
  ListIcon,
  TrashIcon,
  TrendingUpIcon,
} from "./icons";
import { CopperPrice, Sparkline } from "./market-helpers";
import { sharedClient } from "../lib/client";
import {
  addItemToCodexList,
  createCodexList,
  deleteCodexList,
  loadCodexLists,
  removeItemFromCodexList,
  subscribeCodexLists,
  toggleItemInCodexList,
  type CodexList,
} from "../lib/codex-lists";
import { buildCodexPath, flavorToSlug, getFlavorInfo } from "../lib/flavors";
import { ItemPicker } from "./item-picker";
import {
  DEFAULT_GAME_REGION,
  DEFAULT_MARKET_DAYS,
  MARKET_DAYS_OPTIONS,
  setClientMarketDays,
  type GameRegion,
  type MarketDays,
} from "../lib/preferences";
import type { WebRealmMarketItem, WebRealmSummary } from "../lib/types";
import { qualityHex } from "./ui";
import { fetchCachedCodexItem, WowIcon, WowItemTrigger } from "./wow-tooltip";

interface ResolvedItemMeta {
  name: string;
  quality: number;
  icon: string;
  itemLevel: number;
  typeLabel: string;
}

export interface CodexLandingListsProps {
  flavor: string;
  onSelectList: (listId: string) => void;
  notify?: (msg: string, isErr?: boolean) => void;
}

/**
 * Simplified Codex landing view: shows the user's saved Lists + a "+ New List"
 * creation control (replacing the old category quick-filter cards clutter).
 */
export function CodexLandingLists({
  flavor,
  onSelectList,
  notify,
}: CodexLandingListsProps) {
  const flInfo = getFlavorInfo(flavor);
  const flSlug = flavorToSlug(flavor);
  const [lists, setLists] = useState<CodexList[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");

  useEffect(() => {
    setLists(loadCodexLists(flavor));
    setLoaded(true);
    return subscribeCodexLists(flavor, setLists);
  }, [flavor]);

  function handleCreate(customName?: string) {
    const trimmed = (customName ?? newName).trim();
    if (!trimmed) return;
    const { list, lists: next } = createCodexList(flavor, trimmed);
    setLists(next);
    setNewName("");
    setCreating(false);
    notify?.(`Created list "${list.name}"`);
    onSelectList(list.id);
  }

  return (
    <div
      className="lf-codex-results-wrap"
      style={{ display: "flex", flexDirection: "column", gap: 14 }}
    >
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 10,
          flexWrap: "wrap",
        }}
      >
        <div>
          <h3 style={{ margin: 0, fontSize: "1.05rem" }}>Your Lists</h3>
          <p className="meta" style={{ margin: "3px 0 0", fontSize: "0.84rem" }}>
            Saved {flInfo.shortLabel} item filters with live Auction House
            prices &amp; history. Use the search bar above to look up any item,
            spell, quest, NPC, or zone.
          </p>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <button
            type="button"
            className="lf-btn-primary lf-btn-xs"
            onClick={() => setCreating((v) => !v)}
          >
            <FolderPlusIcon />
            <span>New List</span>
          </button>
          <a
            href={`/${flSlug}/lists`}
            className="lf-btn-ghost lf-btn-xs"
            style={{ textDecoration: "none" }}
          >
            Manage Lists
          </a>
        </div>
      </div>

      {creating && (
        <form
          className="lf-section-card"
          style={{
            margin: 0,
            display: "flex",
            gap: 8,
            alignItems: "center",
            flexWrap: "wrap",
          }}
          onSubmit={(e) => {
            e.preventDefault();
            handleCreate();
          }}
        >
          <input
            type="text"
            className="lf-input"
            style={{ flex: "1 1 240px" }}
            placeholder="List name (e.g. Raid Consumables, Trade Mats, Pre-BiS)..."
            value={newName}
            maxLength={48}
            autoFocus
            onChange={(e) => setNewName(e.target.value)}
          />
          <button
            type="submit"
            className="lf-btn-primary lf-btn-xs"
            disabled={!newName.trim()}
          >
            Create &amp; Open
          </button>
          <button
            type="button"
            className="lf-btn-ghost lf-btn-xs"
            onClick={() => {
              setCreating(false);
              setNewName("");
            }}
          >
            Cancel
          </button>
        </form>
      )}

      {!loaded ? null : lists.length === 0 ? (
        <div
          className="lf-section-card"
          style={{
            margin: 0,
            padding: "24px 18px",
            textAlign: "center",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            gap: 10,
          }}
        >
          <strong style={{ fontSize: "0.96rem" }}>
            No {flInfo.shortLabel} lists yet
          </strong>
          <p className="meta" style={{ margin: 0, maxWidth: 480, fontSize: "0.84rem" }}>
            Create a list to track consumables, crafting mats, or gear upgrades
            with live Auction House buyouts directly inside Codex.
          </p>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", justifyContent: "center" }}>
            {["Raid Consumables", "Crafting & Trade Mats", "Pre-Raid BiS"].map(
              (preset) => (
                <button
                  key={preset}
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => handleCreate(preset)}
                >
                  + {preset}
                </button>
              ),
            )}
          </div>
        </div>
      ) : (
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fill, minmax(240px, 1fr))",
            gap: 10,
          }}
        >
          {lists.map((list) => {
            const href = `/${flSlug}/codex?list=${encodeURIComponent(list.id)}`;
            return (
              <a
                key={list.id}
                href={href}
                className="lf-section-card"
                style={{
                  margin: 0,
                  textDecoration: "none",
                  color: "inherit",
                  display: "flex",
                  flexDirection: "column",
                  gap: 6,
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
                  onSelectList(list.id);
                }}
              >
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 8,
                  }}
                >
                  <strong style={{ fontSize: "0.98rem" }}>{list.name}</strong>
                  <TrendingUpIcon />
                </div>
                <span className="meta" style={{ fontSize: "0.82rem" }}>
                  {list.itemIds.length}{" "}
                  {list.itemIds.length === 1 ? "item" : "items"} · Live AH
                  Prices
                </span>
              </a>
            );
          })}
        </div>
      )}
    </div>
  );
}

export interface CodexListFilterPanelProps {
  flavor: string;
  listId: string;
  region?: GameRegion;
  days?: MarketDays;
  initialRealm?: string;
  viewMode: "cards" | "list";
  onChangeViewMode: (next: "cards" | "list") => void;
  onChangeDays?: (next: MarketDays) => void;
  onChangeRealm?: (next: string) => void;
  onExitList: () => void;
  onSelectItem: (itemId: number) => void;
  notify?: (msg: string, isErr?: boolean) => void;
}

/**
 * Renders an active saved List as a filtered Codex + live Auction House view
 * (supporting 7d / 14d / 30d timeframe, US / EU region realms, and Rich Cards / Simple List).
 */
export function CodexListFilterPanel({
  flavor,
  listId,
  region = DEFAULT_GAME_REGION,
  days: controlledDays,
  initialRealm,
  viewMode,
  onChangeViewMode,
  onChangeDays,
  onChangeRealm,
  onExitList,
  onSelectItem,
  notify,
}: CodexListFilterPanelProps) {
  const flInfo = getFlavorInfo(flavor);
  const [lists, setLists] = useState<CodexList[]>(() => loadCodexLists(flavor));
  const [internalDays, setInternalDays] = useState<MarketDays>(
    controlledDays ?? DEFAULT_MARKET_DAYS,
  );
  const days = controlledDays ?? internalDays;

  useEffect(() => {
    if (controlledDays) setInternalDays(controlledDays);
  }, [controlledDays]);

  useEffect(() => {
    setLists(loadCodexLists(flavor));
    return subscribeCodexLists(flavor, setLists);
  }, [flavor]);

  const activeList = useMemo(
    () => lists.find((l) => l.id === listId) ?? null,
    [lists, listId],
  );

  const [realms, setRealms] = useState<WebRealmSummary[]>([]);
  const [selectedRealmKey, setSelectedRealmKey] = useState<string>(
    initialRealm || "",
  );
  const [pickerValue, setPickerValue] = useState("");
  const [marketById, setMarketById] = useState<
    Record<number, WebRealmMarketItem>
  >({});
  const [metaById, setMetaById] = useState<Record<number, ResolvedItemMeta>>(
    {},
  );
  const [loadingMarket, setLoadingMarket] = useState(false);

  // Load available realms for flavor + region
  useEffect(() => {
    let cancelled = false;
    sharedClient
      .listRealms()
      .then((allRealms) => {
        if (cancelled) return;
        const flavorRealms = allRealms.filter((r) => r.flavor === flavor);
        const scoped = flavorRealms.filter(
          (r) => (r.region || "us").toLowerCase() === region,
        );
        const nextRealms = scoped.length > 0 ? scoped : flavorRealms;
        setRealms(nextRealms);
        if (nextRealms.length > 0) {
          const matched = initialRealm
            ? nextRealms.find(
                (r) =>
                  r.realm.toLowerCase() === initialRealm.toLowerCase() ||
                  `${r.realm}|${r.ruleset}` === initialRealm,
              )
            : null;
          setSelectedRealmKey(
            matched
              ? `${matched.realm}|${matched.ruleset}`
              : `${nextRealms[0].realm}|${nextRealms[0].ruleset}`,
          );
        } else {
          setSelectedRealmKey("");
        }
      })
      .catch(() => {
        if (!cancelled) {
          setRealms([]);
          setSelectedRealmKey("");
        }
      });
    return () => {
      cancelled = true;
    };
  }, [flavor, region, initialRealm]);

  const activeRealmObj = useMemo(() => {
    if (!selectedRealmKey) return realms[0] ?? null;
    const [rName, rRuleset] = selectedRealmKey.split("|");
    return (
      realms.find(
        (r) =>
          r.realm === rName && (!rRuleset || r.ruleset === rRuleset),
      ) ?? realms[0] ?? null
    );
  }, [realms, selectedRealmKey]);

  // Fetch live AH market data for the saved list's items (by exact #ID)
  const idsKey = activeList ? activeList.itemIds.join(",") : "";
  useEffect(() => {
    if (!activeList || activeList.itemIds.length === 0 || !activeRealmObj) {
      setMarketById({});
      setLoadingMarket(false);
      return;
    }
    let cancelled = false;
    setLoadingMarket(true);
    void Promise.all(
      activeList.itemIds.slice(0, 40).map((id) =>
        sharedClient
          .getRealmMarket({
            flavor: activeRealmObj.flavor,
            region: activeRealmObj.region,
            ruleset: activeRealmObj.ruleset,
            realm: activeRealmObj.realm,
            days,
            limit: 1,
            q: `#${id}`,
          })
          .then((res) => res.items.find((it) => it.id === id) ?? null)
          .catch(() => null),
      ),
    ).then((found) => {
      if (cancelled) return;
      const map: Record<number, WebRealmMarketItem> = {};
      for (const it of found) {
        if (it) map[it.id] = it;
      }
      setMarketById(map);
      setLoadingMarket(false);
    });
    return () => {
      cancelled = true;
    };
  }, [flavor, region, activeRealmObj?.realm, activeRealmObj?.ruleset, days, idsKey]);

  // Resolve Codex metadata for list items
  useEffect(() => {
    if (!activeList || activeList.itemIds.length === 0) return;
    const missing = activeList.itemIds.filter((id) => !metaById[id]);
    if (missing.length === 0) return;
    let cancelled = false;
    void Promise.all(
      missing.map(async (id) => {
        const d = await fetchCachedCodexItem(id, flavor);
        if (!d) return null;
        return [
          id,
          {
            name: d.name,
            quality: d.quality,
            icon: d.icon,
            itemLevel: d.itemLevel,
            typeLabel: d.subtypeLabel || d.typeLabel || "",
          },
        ] as const;
      }),
    ).then((pairs) => {
      if (cancelled) return;
      const patch: Record<number, ResolvedItemMeta> = {};
      for (const p of pairs) {
        if (p) patch[p[0]] = p[1];
      }
      if (Object.keys(patch).length > 0) {
        setMetaById((prev) => ({ ...prev, ...patch }));
      }
    });
    return () => {
      cancelled = true;
    };
  }, [flavor, idsKey]);

  function handleSelectDays(next: MarketDays) {
    setInternalDays(next);
    setClientMarketDays(next);
    onChangeDays?.(next);
  }

  if (!activeList) {
    return (
      <div className="lf-section-card" style={{ padding: "24px 18px", textAlign: "center" }}>
        <p style={{ margin: "0 0 10px" }}>
          This saved list was not found in your browser for{" "}
          <strong>{flInfo.shortLabel}</strong>.
        </p>
        <button type="button" className="lf-mini-btn" onClick={onExitList}>
          ← Back to Codex Lists
        </button>
      </div>
    );
  }

  const rows = activeList.itemIds.map((itemId) => {
    const mkt = marketById[itemId];
    const meta = metaById[itemId];
    const candles = mkt?.candles ?? [];
    const sparkPoints = candles
      .map((c, idx) => ({ day: idx, copper: c[3] }))
      .filter((p) => p.copper > 0);
    const lowCopper =
      candles.length > 0 ? Math.min(...candles.map((c) => c[1])) : 0;
    const highCopper =
      candles.length > 0 ? Math.max(...candles.map((c) => c[2])) : 0;
    return {
      id: itemId,
      name: meta?.name || mkt?.name || `Item #${itemId}`,
      quality: meta?.quality ?? mkt?.quality ?? 1,
      icon: meta?.icon || mkt?.icon || "",
      itemLevel: meta?.itemLevel ?? mkt?.itemLevel ?? 0,
      typeLabel: meta?.typeLabel || mkt?.subtypeLabel || mkt?.typeLabel || "",
      latestCopper: mkt?.c ?? 0,
      qty: mkt?.q ?? null,
      sparkPoints,
      lowCopper,
      highCopper,
    };
  });

  return (
    <div
      className="lf-codex-results-wrap"
      style={{ display: "flex", flexDirection: "column", gap: 14 }}
    >
      {/* Active List Header & Market Controls */}
      <div
        className="lf-section-card"
        style={{
          margin: 0,
          display: "flex",
          flexDirection: "column",
          gap: 12,
        }}
      >
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
            flexWrap: "wrap",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
            <button
              type="button"
              className="lf-btn-ghost lf-btn-xs"
              onClick={onExitList}
            >
              ← All Lists
            </button>
            <strong style={{ fontSize: "1.08rem" }}>{activeList.name}</strong>
            <span className="meta" style={{ fontSize: "0.82rem" }}>
              ({activeList.itemIds.length}{" "}
              {activeList.itemIds.length === 1 ? "item" : "items"} ·{" "}
              {region.toUpperCase()})
            </span>
          </div>

          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: 8,
              flexWrap: "wrap",
            }}
          >
            {/* 7d / 14d / 30d selector */}
            <div
              className="lf-kind-pills"
              role="group"
              aria-label="Market timeframe"
            >
              {MARKET_DAYS_OPTIONS.map((d) => (
                <button
                  key={d}
                  type="button"
                  className={days === d ? "active" : ""}
                  onClick={() => handleSelectDays(d)}
                >
                  {d}d
                </button>
              ))}
            </div>

            {/* Realm / Ruleset selector */}
            {realms.length > 0 && (
              <select
                className="lf-input"
                style={{ height: 32, fontSize: "0.82rem", padding: "0 10px" }}
                aria-label="Auction House Realm"
                value={selectedRealmKey}
                onChange={(e) => {
                  const val = e.target.value;
                  setSelectedRealmKey(val);
                  const realmName = val.split("|")[0];
                  onChangeRealm?.(realmName);
                }}
              >
                {realms.map((r) => (
                  <option
                    key={`${r.realm}|${r.ruleset}`}
                    value={`${r.realm}|${r.ruleset}`}
                  >
                    {r.realm}
                    {r.ruleset && r.ruleset !== "normal"
                      ? ` (${r.ruleset})`
                      : ""}
                  </option>
                ))}
              </select>
            )}

            {/* Rich Cards / Simple List toggle */}
            <div className="lf-view-toggle" role="group" aria-label="View mode">
              <button
                type="button"
                className={`lf-view-toggle-btn ${viewMode === "cards" ? "active" : ""}`}
                aria-label="Rich card view"
                title="Rich card view"
                onClick={() => onChangeViewMode("cards")}
              >
                <GridIcon />
              </button>
              <button
                type="button"
                className={`lf-view-toggle-btn ${viewMode === "list" ? "active" : ""}`}
                aria-label="Simple list view"
                title="Simple list view"
                onClick={() => onChangeViewMode("list")}
              >
                <ListIcon />
              </button>
            </div>

            <button
              type="button"
              className="lf-btn-ghost lf-btn-xs"
              aria-label={`Delete list ${activeList.name}`}
              title="Delete list"
              onClick={() => {
                deleteCodexList(flavor, activeList.id);
                notify?.(`Deleted list "${activeList.name}"`);
                onExitList();
              }}
            >
              <TrashIcon />
            </button>
          </div>
        </div>

        <ItemPicker
          flavor={flavor}
          value={pickerValue}
          placeholder={`Add an item to "${activeList.name}"...`}
          onChange={(name, itemId, hit) => {
            if (!itemId) {
              setPickerValue(name);
              return;
            }
            const next = addItemToCodexList(flavor, activeList.id, itemId);
            setLists(next);
            setPickerValue("");
            if (hit) {
              setMetaById((prev) => ({
                ...prev,
                [itemId]: {
                  name: hit.name,
                  quality: hit.quality,
                  icon: hit.icon || "",
                  itemLevel: hit.level,
                  typeLabel: hit.subtitle,
                },
              }));
            }
            notify?.(`Added ${hit?.name || name} to "${activeList.name}"`);
          }}
        />
      </div>

      {rows.length === 0 ? (
        <div className="lf-armory-empty-box" style={{ padding: "26px 18px" }}>
          This list has no items yet. Use the picker above to add items and track
          their {days}d Auction House prices.
        </div>
      ) : viewMode === "cards" ? (
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fill, minmax(290px, 1fr))",
            gap: 10,
          }}
        >
          {rows.map((row) => {
            const href = buildCodexPath(flavor, { kind: "item", id: row.id });
            return (
              <div
                key={row.id}
                className="lf-section-card"
                style={{
                  margin: 0,
                  display: "flex",
                  flexDirection: "column",
                  gap: 8,
                }}
              >
                <div
                  style={{
                    display: "flex",
                    alignItems: "flex-start",
                    justifyContent: "space-between",
                    gap: 8,
                  }}
                >
                  <WowItemTrigger
                    itemId={row.id}
                    flavor={flavor}
                    seed={{
                      name: row.name,
                      quality: row.quality,
                      icon: row.icon,
                      itemLevel: row.itemLevel,
                      typeLabel: row.typeLabel,
                      marketCopper: row.latestCopper || undefined,
                    }}
                  >
                    <a
                      href={href}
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
                        onSelectItem(row.id);
                      }}
                      style={{
                        display: "inline-flex",
                        alignItems: "center",
                        gap: 10,
                        textDecoration: "none",
                        color: qualityHex(row.quality),
                        fontWeight: 700,
                      }}
                    >
                      <WowIcon
                        icon={row.icon}
                        quality={row.quality}
                        size={34}
                        alt={row.name}
                      />
                      <div style={{ minWidth: 0 }}>
                        <div>{row.name}</div>
                        <div className="meta" style={{ fontSize: "0.78rem", fontWeight: 400 }}>
                          {row.typeLabel || `Item #${row.id}`}
                          {row.itemLevel > 0 ? ` · iLvl ${row.itemLevel}` : ""}
                        </div>
                      </div>
                    </a>
                  </WowItemTrigger>
                  <button
                    type="button"
                    className="lf-btn-ghost lf-btn-xs"
                    aria-label={`Remove ${row.name}`}
                    onClick={() =>
                      setLists(removeItemFromCodexList(flavor, activeList.id, row.id))
                    }
                  >
                    ×
                  </button>
                </div>

                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 8,
                    paddingTop: 6,
                    borderTop: "1px solid rgba(255,255,255,0.07)",
                  }}
                >
                  <div>
                    <div style={{ fontSize: "0.95rem", fontWeight: 700 }}>
                      {loadingMarket && !row.latestCopper ? (
                        <span className="meta">Loading...</span>
                      ) : row.latestCopper > 0 ? (
                        <CopperPrice copper={row.latestCopper} />
                      ) : (
                        <span className="meta">No recent AH data</span>
                      )}
                    </div>
                    {row.qty != null && (
                      <div className="meta" style={{ fontSize: "0.76rem" }}>
                        {row.qty.toLocaleString()} listed
                      </div>
                    )}
                  </div>
                  {row.sparkPoints.length >= 2 && (
                    <Sparkline points={row.sparkPoints} signal="hold" />
                  )}
                </div>
              </div>
            );
          })}
        </div>
      ) : (
        <table className="lf-data-table">
          <thead>
            <tr>
              <th>Item</th>
              <th>Type</th>
              <th style={{ textAlign: "right" }}>Buyout</th>
              <th style={{ textAlign: "right" }}>{days}d Trend</th>
              <th style={{ textAlign: "right" }}>Supply</th>
              <th style={{ width: 44 }} />
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => {
              const href = buildCodexPath(flavor, { kind: "item", id: row.id });
              return (
                <tr
                  key={row.id}
                  className="clickable"
                  onClick={(e) => {
                    if ((e.target as HTMLElement)?.closest("a, button")) return;
                    onSelectItem(row.id);
                  }}
                >
                  <td>
                    <WowItemTrigger
                      itemId={row.id}
                      flavor={flavor}
                      showIcon
                      iconSize={26}
                      seed={{
                        name: row.name,
                        quality: row.quality,
                        icon: row.icon,
                        itemLevel: row.itemLevel,
                        typeLabel: row.typeLabel,
                        marketCopper: row.latestCopper || undefined,
                      }}
                    >
                      <a
                        href={href}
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
                          onSelectItem(row.id);
                        }}
                        style={{
                          color: qualityHex(row.quality),
                          fontWeight: 700,
                          textDecoration: "none",
                        }}
                      >
                        {row.name}
                      </a>
                    </WowItemTrigger>
                  </td>
                  <td className="meta">{row.typeLabel || "Item"}</td>
                  <td style={{ textAlign: "right" }}>
                    {row.latestCopper > 0 ? (
                      <CopperPrice copper={row.latestCopper} />
                    ) : (
                      <span className="meta">—</span>
                    )}
                  </td>
                  <td style={{ textAlign: "right" }}>
                    {row.sparkPoints.length >= 2 ? (
                      <Sparkline points={row.sparkPoints} signal="hold" />
                    ) : (
                      <span className="meta">—</span>
                    )}
                  </td>
                  <td style={{ textAlign: "right" }} className="meta">
                    {row.qty != null ? row.qty.toLocaleString() : "—"}
                  </td>
                  <td style={{ textAlign: "right" }}>
                    <button
                      type="button"
                      className="lf-btn-ghost lf-btn-xs"
                      aria-label={`Remove ${row.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        setLists(
                          removeItemFromCodexList(flavor, activeList.id, row.id),
                        );
                      }}
                    >
                      ×
                    </button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );
}

/**
 * Compact "Save to List" card for the Codex Item Detail sidebar.
 */
export function CodexItemListSaveCard({
  flavor,
  itemId,
  itemName,
  notify,
}: {
  flavor: string;
  itemId: number;
  itemName: string;
  notify?: (msg: string, isErr?: boolean) => void;
}) {
  const [lists, setLists] = useState<CodexList[]>(() => loadCodexLists(flavor));
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");

  useEffect(() => {
    setLists(loadCodexLists(flavor));
    return subscribeCodexLists(flavor, setLists);
  }, [flavor]);

  return (
    <div className="lf-section-card">
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 8,
          marginBottom: 8,
        }}
      >
        <h4 style={{ margin: 0 }}>My Lists</h4>
        <button
          type="button"
          className="lf-btn-ghost lf-btn-xs"
          onClick={() => setCreating((v) => !v)}
        >
          + New
        </button>
      </div>

      {creating && (
        <form
          style={{ display: "flex", gap: 6, marginBottom: 8 }}
          onSubmit={(e) => {
            e.preventDefault();
            if (!newName.trim()) return;
            const { list, lists: next } = createCodexList(flavor, newName, [
              itemId,
            ]);
            setLists(next);
            setNewName("");
            setCreating(false);
            notify?.(`Added ${itemName} to "${list.name}"`);
          }}
        >
          <input
            type="text"
            className="lf-input"
            style={{ flex: 1, height: 30, fontSize: "0.82rem" }}
            placeholder="List name..."
            value={newName}
            maxLength={48}
            autoFocus
            onChange={(e) => setNewName(e.target.value)}
          />
          <button
            type="submit"
            className="lf-btn-primary lf-btn-xs"
            disabled={!newName.trim()}
          >
            Save
          </button>
        </form>
      )}

      {lists.length === 0 ? (
        <p className="meta" style={{ margin: 0, fontSize: "0.82rem" }}>
          Save this item to a custom list to track its Auction House prices in
          Codex.
        </p>
      ) : (
        <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
          {lists.map((l) => {
            const has = l.itemIds.includes(itemId);
            return (
              <button
                key={l.id}
                type="button"
                className={`lf-mini-btn ${has ? "active" : ""}`}
                onClick={() => {
                  const res = toggleItemInCodexList(flavor, l.id, itemId);
                  setLists(res.lists);
                  notify?.(
                    res.added
                      ? `Added ${itemName} to "${l.name}"`
                      : `Removed ${itemName} from "${l.name}"`,
                  );
                }}
              >
                <span>{has ? `✓ ${l.name}` : `+ ${l.name}`}</span>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
