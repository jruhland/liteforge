import { useEffect, useState } from "react";
import { FolderPlusIcon, TrashIcon, TrendingUpIcon } from "./icons";
import {
  addItemToCodexList,
  createCodexList,
  deleteCodexList,
  loadCodexLists,
  removeItemFromCodexList,
  subscribeCodexLists,
  type CodexList,
} from "../lib/codex-lists";
import { buildCodexPath, flavorToSlug, getFlavorInfo, normalizeGameFlavor } from "../lib/flavors";
import { ItemPicker } from "./item-picker";
import { qualityHex } from "./ui";
import { fetchCachedCodexItem, WowIcon, WowItemTrigger } from "./wow-tooltip";

interface ResolvedListItemMeta {
  name: string;
  quality: number;
  icon: string;
  itemLevel: number;
  typeLabel: string;
}

export interface MyListsViewProps {
  flavor: string;
  onOpenListInCodex?: (listId: string) => void;
  onOpenCodexItem?: (itemId: number, flavor: string) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

export function MyListsView({
  flavor: rawFlavor,
  onOpenListInCodex,
  onOpenCodexItem,
  showToast,
}: MyListsViewProps) {
  const flavor = normalizeGameFlavor(rawFlavor || "forever");
  const flInfo = getFlavorInfo(flavor);
  const flSlug = flavorToSlug(flavor);

  const [lists, setLists] = useState<CodexList[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  const [addingToListId, setAddingToListId] = useState<string | null>(null);
  const [pickerValue, setPickerValue] = useState("");
  const [resolvedMeta, setResolvedMeta] = useState<
    Record<number, ResolvedListItemMeta>
  >({});

  useEffect(() => {
    setLists(loadCodexLists(flavor));
    setLoaded(true);
    return subscribeCodexLists(flavor, setLists);
  }, [flavor]);

  // Resolve Codex metadata for items inside saved lists
  useEffect(() => {
    const allIds = Array.from(new Set(lists.flatMap((l) => l.itemIds)));
    const missing = allIds.filter((id) => !resolvedMeta[id]).slice(0, 60);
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
      const patch: Record<number, ResolvedListItemMeta> = {};
      for (const p of pairs) {
        if (p) patch[p[0]] = p[1];
      }
      if (Object.keys(patch).length > 0) {
        setResolvedMeta((prev) => ({ ...prev, ...patch }));
      }
    });
    return () => {
      cancelled = true;
    };
  }, [lists, flavor]);

  function handleCreateList(customName?: string) {
    const trimmed = (customName ?? newName).trim();
    if (!trimmed) return;
    const { list, lists: next } = createCodexList(flavor, trimmed);
    setLists(next);
    setNewName("");
    setCreating(false);
    setAddingToListId(list.id);
    showToast?.(`Created list "${list.name}"`);
  }

  function handleDeleteList(list: CodexList) {
    const next = deleteCodexList(flavor, list.id);
    setLists(next);
    if (addingToListId === list.id) setAddingToListId(null);
    showToast?.(`Deleted list "${list.name}"`);
  }

  return (
    <div className="lf-armory-wrap">
      <section className="lf-armory-hero">
        <div className="lf-armory-hero-copy">
          <span className="lf-armory-kicker">
            SAVED CODEX &amp; MARKET LISTS · {flInfo.shortLabel.toUpperCase()}
          </span>
          <h1>My Lists</h1>
          <p>
            Save custom item lists for consumables, raid mats, BiS pieces, or AH
            flips. Open any list directly in the{" "}
            <strong>{flInfo.shortLabel} Codex</strong> as a saved filter with
            live Auction House prices and 7d / 14d / 30d history.
          </p>
        </div>

        <div className="lf-armory-hero-actions">
          <button
            type="button"
            className="lf-btn-primary"
            onClick={() => setCreating((v) => !v)}
          >
            <FolderPlusIcon />
            <span>New List</span>
          </button>
          <a
            href={`/${flSlug}/codex`}
            className="lf-btn-ghost"
            style={{ textDecoration: "none" }}
          >
            Browse Codex
          </a>
        </div>
      </section>

      {creating && (
        <form
          className="lf-section-card"
          style={{
            display: "flex",
            gap: 10,
            alignItems: "center",
            flexWrap: "wrap",
          }}
          onSubmit={(e) => {
            e.preventDefault();
            handleCreateList();
          }}
        >
          <input
            type="text"
            className="lf-input"
            style={{ flex: "1 1 260px" }}
            placeholder="List name (e.g. Raid Consumables, Enchanting Mats, Pre-BiS)..."
            value={newName}
            maxLength={48}
            autoFocus
            onChange={(e) => setNewName(e.target.value)}
          />
          <button type="submit" className="lf-btn-primary" disabled={!newName.trim()}>
            Create List
          </button>
          <button
            type="button"
            className="lf-btn-ghost"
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
        <section className="lf-armory-block">
          <div className="lf-armory-empty-box" style={{ padding: "28px 20px" }}>
            <p style={{ margin: "0 0 8px", fontWeight: 600 }}>
              You haven&apos;t created any {flInfo.shortLabel} lists yet.
            </p>
            <p className="meta" style={{ margin: "0 0 16px" }}>
              Lists act as saved filters in Codex with live Auction House buyout
              prices, supply counts, and sparklines.
            </p>
            <div style={{ display: "flex", gap: 8, justifyContent: "center", flexWrap: "wrap" }}>
              {["Raid Consumables", "Crafting & Trade Mats", "Pre-Raid BiS"].map(
                (preset) => (
                  <button
                    key={preset}
                    type="button"
                    className="lf-mini-btn"
                    onClick={() => handleCreateList(preset)}
                  >
                    + {preset}
                  </button>
                ),
              )}
            </div>
          </div>
        </section>
      ) : (
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fill, minmax(340px, 1fr))",
            gap: 14,
          }}
        >
          {lists.map((list) => {
            const listHref = `/${flSlug}/codex?list=${encodeURIComponent(list.id)}`;
            const isAdding = addingToListId === list.id;
            return (
              <section
                key={list.id}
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
                    alignItems: "flex-start",
                    justifyContent: "space-between",
                    gap: 10,
                  }}
                >
                  <div style={{ minWidth: 0 }}>
                    <a
                      href={listHref}
                      onClick={(e) => {
                        if (
                          !onOpenListInCodex ||
                          e.metaKey ||
                          e.ctrlKey ||
                          e.shiftKey ||
                          e.altKey ||
                          e.button !== 0
                        ) {
                          return;
                        }
                        e.preventDefault();
                        onOpenListInCodex(list.id);
                      }}
                      style={{
                        color: "var(--lf-ink, #f8fafc)",
                        fontWeight: 700,
                        fontSize: "1.05rem",
                        textDecoration: "none",
                      }}
                    >
                      {list.name}
                    </a>
                    <div className="meta" style={{ fontSize: "0.8rem", marginTop: 2 }}>
                      {list.itemIds.length}{" "}
                      {list.itemIds.length === 1 ? "item" : "items"} ·{" "}
                      {flInfo.shortLabel}
                    </div>
                  </div>
                  <div style={{ display: "flex", gap: 6, flexShrink: 0 }}>
                    <button
                      type="button"
                      className="lf-btn-ghost lf-btn-xs"
                      onClick={() =>
                        setAddingToListId(isAdding ? null : list.id)
                      }
                    >
                      {isAdding ? "Done" : "+ Add Item"}
                    </button>
                    <button
                      type="button"
                      className="lf-btn-ghost lf-btn-xs"
                      aria-label={`Delete list ${list.name}`}
                      title="Delete list"
                      onClick={() => handleDeleteList(list)}
                    >
                      <TrashIcon />
                    </button>
                  </div>
                </div>

                {isAdding && (
                  <ItemPicker
                    flavor={flavor}
                    value={pickerValue}
                    placeholder={`Add item to "${list.name}"...`}
                    onChange={(name, itemId, hit) => {
                      if (!itemId) {
                        setPickerValue(name);
                        return;
                      }
                      const next = addItemToCodexList(flavor, list.id, itemId);
                      setLists(next);
                      setPickerValue("");
                      if (hit) {
                        setResolvedMeta((prev) => ({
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
                      showToast?.(`Added ${hit?.name || name} to "${list.name}"`);
                    }}
                  />
                )}

                {list.itemIds.length === 0 ? (
                  <div className="meta" style={{ fontSize: "0.84rem", padding: "8px 0" }}>
                    No items in this list yet. Click <strong>+ Add Item</strong>{" "}
                    or save items from any Codex page.
                  </div>
                ) : (
                  <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    {list.itemIds.slice(0, 8).map((itemId) => {
                      const meta = resolvedMeta[itemId];
                      const itemHref = buildCodexPath(flavor, {
                        kind: "item",
                        id: itemId,
                      });
                      return (
                        <div
                          key={itemId}
                          style={{
                            display: "flex",
                            alignItems: "center",
                            justifyContent: "space-between",
                            gap: 8,
                            padding: "5px 8px",
                            borderRadius: 6,
                            background: "rgba(255,255,255,0.03)",
                            border: "1px solid rgba(255,255,255,0.06)",
                          }}
                        >
                          <WowItemTrigger
                            itemId={itemId}
                            flavor={flavor}
                            seed={
                              meta
                                ? {
                                    name: meta.name,
                                    quality: meta.quality,
                                    icon: meta.icon,
                                    itemLevel: meta.itemLevel,
                                    typeLabel: meta.typeLabel,
                                  }
                                : undefined
                            }
                          >
                            <a
                              href={itemHref}
                              onClick={(e) => {
                                if (
                                  !onOpenCodexItem ||
                                  e.metaKey ||
                                  e.ctrlKey ||
                                  e.shiftKey ||
                                  e.altKey ||
                                  e.button !== 0
                                ) {
                                  return;
                                }
                                e.preventDefault();
                                onOpenCodexItem(itemId, flavor);
                              }}
                              style={{
                                display: "inline-flex",
                                alignItems: "center",
                                gap: 8,
                                textDecoration: "none",
                                color: meta ? qualityHex(meta.quality) : "#e2e8f0",
                                fontWeight: 600,
                                fontSize: "0.88rem",
                              }}
                            >
                              <WowIcon
                                icon={meta?.icon || ""}
                                quality={meta?.quality ?? 1}
                                size={22}
                                alt={meta?.name || `Item #${itemId}`}
                              />
                              <span>{meta?.name || `Item #${itemId}`}</span>
                            </a>
                          </WowItemTrigger>
                          <button
                            type="button"
                            className="lf-btn-ghost lf-btn-xs"
                            aria-label={`Remove item ${meta?.name || itemId} from ${list.name}`}
                            title="Remove from list"
                            onClick={() => {
                              const next = removeItemFromCodexList(
                                flavor,
                                list.id,
                                itemId,
                              );
                              setLists(next);
                            }}
                          >
                            ×
                          </button>
                        </div>
                      );
                    })}
                    {list.itemIds.length > 8 && (
                      <span className="meta" style={{ fontSize: "0.78rem" }}>
                        + {list.itemIds.length - 8} more items
                      </span>
                    )}
                  </div>
                )}

                <div style={{ marginTop: "auto", paddingTop: 4 }}>
                  <a
                    href={listHref}
                    className="lf-mini-btn"
                    style={{
                      width: "100%",
                      justifyContent: "center",
                      textDecoration: "none",
                    }}
                    onClick={(e) => {
                      if (
                        !onOpenListInCodex ||
                        e.metaKey ||
                        e.ctrlKey ||
                        e.shiftKey ||
                        e.altKey ||
                        e.button !== 0
                      ) {
                        return;
                      }
                      e.preventDefault();
                      onOpenListInCodex(list.id);
                    }}
                  >
                    <TrendingUpIcon />
                    <span>Open in Codex &amp; Live AH Prices →</span>
                  </a>
                </div>
              </section>
            );
          })}
        </div>
      )}
    </div>
  );
}
