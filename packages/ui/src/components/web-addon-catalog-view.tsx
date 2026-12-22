import { useEffect, useState } from "react";
import {
  DownloadIcon,
  GridIcon,
  ListIcon,
  PackageIcon,
  RefreshIcon,
  SearchIcon,
} from "./icons";
import { resolveApiBase, sharedClient } from "../lib/client";
import { getFlavorInfo, normalizeGameFlavor } from "../lib/flavors";
import { safeExternalHref, sanitizeClientHtml } from "../lib/safe-url";
import type { WebCatalogAddon } from "../lib/types";

interface MirroredProjectPayload {
  descriptionHtml: string;
  screenshots: Array<{ title: string; url: string; thumbnailUrl: string }>;
  files: Array<{
    fileId: number;
    displayName: string;
    fileName: string;
    fileDate: string;
    mirrored: boolean;
  }>;
}

function extractNumericCfId(addon: WebCatalogAddon): number | null {
  if (addon.provider.toLowerCase() !== "curseforge") return null;
  const raw = addon.externalId || addon.id;
  const m = String(raw).match(/(\d+)/);
  if (!m) return null;
  const n = Number(m[1]);
  return Number.isFinite(n) && n > 0 ? n : null;
}

const CATEGORIES = [
  { id: "all", label: "All Categories" },
  { id: "quests", label: "Quests & Leveling" },
  { id: "boss", label: "Boss Encounters" },
  { id: "combat", label: "Combat" },
  { id: "bars", label: "Action Bars" },
  { id: "bags", label: "Bags & Inventory" },
  { id: "frames", label: "Unit Frames" },
  { id: "map", label: "Map & Economy" },
  { id: "ui", label: "UI Suites" },
];

function fmtDownloads(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return n > 0 ? String(n) : "Open Source";
}

const projectPromiseCache = new Map<number, Promise<MirroredProjectPayload | null>>();
const projectValueCache = new Map<number, MirroredProjectPayload>();

function fetchOrPrefetchProject(modId: number): Promise<MirroredProjectPayload | null> {
  const cached = projectValueCache.get(modId);
  if (cached) return Promise.resolve(cached);
  const existing = projectPromiseCache.get(modId);
  if (existing) return existing;
  const p = fetch(`${resolveApiBase()}/api/v1/cf/mods/${modId}/project`)
    .then((r) => (r.ok ? (r.json() as Promise<MirroredProjectPayload>) : null))
    .then((d) => {
      if (d) projectValueCache.set(modId, d);
      else projectPromiseCache.delete(modId);
      return d;
    })
    .catch(() => {
      projectPromiseCache.delete(modId);
      return null;
    });
  projectPromiseCache.set(modId, p);
  return p;
}

export interface WebAddonCatalogViewProps {
  initialFlavor?: string;
  initialQuery?: string;
  initialCategory?: string;
  initialSort?: string;
  initialView?: "grid" | "list";
  initialAddons?: WebCatalogAddon[];
  onFiltersChange?: (next: {
    q?: string;
    category?: string;
    sort?: string;
    view?: "grid" | "list";
  }) => void;
  onOpenAppPage?: () => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

export function WebAddonCatalogView(props: WebAddonCatalogViewProps) {
  const flavor = normalizeGameFlavor(props.initialFlavor || "forever");
  const [category, setCategory] = useState<string>(props.initialCategory || "all");
  const [sort, setSort] = useState<string>(props.initialSort || "popular");
  const [viewMode, setViewMode] = useState<"grid" | "list">(() => {
    if (props.initialView === "list" || props.initialView === "grid") {
      return props.initialView;
    }
    if (typeof window === "undefined") return "grid";
    const saved = window.localStorage.getItem("lf_addons_view_mode");
    return saved === "list" ? "list" : "grid";
  });
  const [query, setQuery] = useState<string>(props.initialQuery || "");

  const pushFilters = (patch: Partial<{
    q: string;
    category: string;
    sort: string;
    view: "grid" | "list";
  }>) => {
    const nextQ = patch.q ?? query;
    const nextCat = patch.category ?? category;
    const nextSort = patch.sort ?? sort;
    const nextView = patch.view ?? viewMode;
    props.onFiltersChange?.({
      q: nextQ.trim() || undefined,
      category: nextCat !== "all" ? nextCat : undefined,
      sort: nextSort !== "popular" ? nextSort : undefined,
      view: nextView !== "grid" ? nextView : undefined,
    });
  };

  const updateViewMode = (mode: "grid" | "list") => {
    setViewMode(mode);
    pushFilters({ view: mode });
    try {
      window.localStorage.setItem("lf_addons_view_mode", mode);
    } catch {
      // Ignore storage errors
    }
  };
  const [addons, setAddons] = useState<WebCatalogAddon[]>(
    () => props.initialAddons ?? [],
  );
  const [loading, setLoading] = useState<boolean>(!props.initialAddons);
  const [selectedAddon, setSelectedAddon] = useState<WebCatalogAddon | null>(null);
  const [projectLoading, setProjectLoading] = useState(false);
  const [projectData, setProjectData] = useState<MirroredProjectPayload | null>(null);
  const [stackIds, setStackIds] = useState<Array<{ id: number; name: string }>>([]);

  const toggleStackAddon = (addon: WebCatalogAddon) => {
    const modId = extractNumericCfId(addon);
    if (!modId) return;
    setStackIds((prev) =>
      prev.some((x) => x.id === modId)
        ? prev.filter((x) => x.id !== modId)
        : [...prev, { id: modId, name: addon.name }],
    );
  };

  const stackDeeplink =
    stackIds.length > 0
      ? `liteforge://pack?ids=${stackIds.map((x) => x.id).join(",")}`
      : "";

  const prefetchMirroredProject = (addon: WebCatalogAddon) => {
    const modId = extractNumericCfId(addon);
    if (!modId) return;
    void fetchOrPrefetchProject(modId);
  };

  const openMirroredProject = (addon: WebCatalogAddon) => {
    setSelectedAddon(addon);
    const modId = extractNumericCfId(addon);
    if (!modId) {
      setProjectData(null);
      setProjectLoading(false);
      return;
    }
    const cached = projectValueCache.get(modId);
    if (cached) {
      setProjectData(cached);
      setProjectLoading(false);
      return;
    }
    setProjectData(null);
    setProjectLoading(true);
    void fetchOrPrefetchProject(modId)
      .then((d) => {
        if (d) setProjectData(d);
      })
      .finally(() => setProjectLoading(false));
  };

  // Warm the top visible addons in the background so opening them is instant
  useEffect(() => {
    if (addons.length === 0 || selectedAddon) return;
    const t = window.setTimeout(() => {
      for (const a of addons.slice(0, 6)) {
        prefetchMirroredProject(a);
      }
    }, 150);
    return () => window.clearTimeout(t);
  }, [addons, selectedAddon]);

  useEffect(() => {
    if (props.initialQuery !== undefined && props.initialQuery !== "") {
      setQuery(props.initialQuery);
    }
  }, [props.initialQuery]);

  useEffect(() => {
    if (
      props.initialAddons &&
      category === "all" &&
      sort === "popular" &&
      query === (props.initialQuery || "")
    ) {
      setAddons(props.initialAddons);
      setLoading(false);
      return;
    }
    let cancelled = false;
    setLoading(true);
    const t = setTimeout(() => {
      void sharedClient
        .searchAddonCatalog({
          flavor,
          q: query,
          category,
          sort,
        })
        .then((res) => {
          if (!cancelled) setAddons(res.addons);
        })
        .catch((err) => {
          if (!cancelled) props.showToast?.(String(err), true);
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 180);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [flavor, category, sort, query]);

  return (
    <div className="lf-codex-wrap">
      <div className="stage-header has-tabs">
        <div className="stage-title-row">
          <div>
            <h2 style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <GridIcon />
              <span>Addon Directory</span>
              <span className="lf-codex-chip forever">
                {getFlavorInfo(flavor).label}
              </span>
            </h2>
            <p className="stage-sub">
              Indexed addons and cached releases for{" "}
              {getFlavorInfo(flavor).label}.
            </p>
          </div>
          <div style={{ display: "flex", gap: "8px", alignItems: "center", flexWrap: "wrap" }}>
            <div className="lf-view-toggle" role="group" aria-label="View mode">
              <button
                type="button"
                className={`lf-view-toggle-btn ${viewMode === "grid" ? "active" : ""}`}
                onClick={() => updateViewMode("grid")}
                title="Grid view"
                aria-label="Grid view"
                aria-pressed={viewMode === "grid"}
              >
                <GridIcon />
              </button>
              <button
                type="button"
                className={`lf-view-toggle-btn ${viewMode === "list" ? "active" : ""}`}
                onClick={() => updateViewMode("list")}
                title="List view"
                aria-label="List view"
                aria-pressed={viewMode === "list"}
              >
                <ListIcon />
              </button>
            </div>
            <select
              className="lf-select"
              value={sort}
              onChange={(e) => {
                const next = e.currentTarget.value;
                setSort(next);
                pushFilters({ sort: next });
              }}
            >
              <option value="popular">Most Popular</option>
              <option value="updated">Recently Updated</option>
            </select>
          </div>
        </div>

        <div className="lf-codex-toolbar">
          <div className="search-box" style={{ flex: 1, minWidth: "240px" }}>
            <SearchIcon />
            <input
              type="text"
              placeholder="Ask naturally (e.g. improve my bags, boss timers, clean action bars) or search Questie, Plater..."
              value={query}
              onChange={(e) => {
                const next = e.currentTarget.value;
                setQuery(next);
                pushFilters({ q: next });
              }}
            />
            {query && (
              <button
                type="button"
                className="clear-btn"
                onClick={() => {
                  setQuery("");
                  pushFilters({ q: "" });
                }}
              >
                ×
              </button>
            )}
          </div>
        </div>

        <div
          style={{
            display: "flex",
            gap: "8px",
            flexWrap: "wrap",
            marginTop: "12px",
          }}
        >
          {CATEGORIES.map((c) => (
            <button
              key={c.id}
              type="button"
              className={`lf-zone-pill ${category === c.id ? "active" : ""}`}
              onClick={() => {
                setCategory(c.id);
                pushFilters({ category: c.id });
              }}
            >
              <span>{c.label}</span>
            </button>
          ))}
        </div>
      </div>

      <div className="stage-body lf-codex-body">
        {selectedAddon ? (
          <div className="lf-section-card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
            <div className="lf-guides-row-head" style={{ flexWrap: "wrap", gap: 8 }}>
              <button
                type="button"
                className="lf-mini-btn"
                onClick={() => {
                  setSelectedAddon(null);
                  setProjectData(null);
                }}
              >
                ← Back to Catalog
              </button>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                {selectedAddon.installDeeplink ? (
                  <a
                    href={selectedAddon.installDeeplink}
                    className="lf-mini-btn active"
                    style={{ textDecoration: "none" }}
                  >
                    <DownloadIcon />
                    <span>Install in LiteForge</span>
                  </a>
                ) : (
                  props.onOpenAppPage && (
                    <button
                      type="button"
                      className="lf-mini-btn active"
                      onClick={() => props.onOpenAppPage?.()}
                    >
                      <DownloadIcon />
                      <span>Install in LiteForge</span>
                    </button>
                  )
                )}
              </div>
            </div>

            <div style={{ display: "flex", gap: 14, alignItems: "center" }}>
              {selectedAddon.thumbnailUrl ? (
                <img
                  src={selectedAddon.thumbnailUrl}
                  alt=""
                  style={{ width: 56, height: 56, borderRadius: 10, objectFit: "cover", background: "#181b28" }}
                />
              ) : (
                <div
                  style={{
                    width: 56,
                    height: 56,
                    borderRadius: 10,
                    background: "rgba(129, 140, 248, 0.14)",
                    border: "1px solid rgba(129, 140, 248, 0.3)",
                    display: "grid",
                    placeItems: "center",
                    color: "#c7d2fe",
                  }}
                >
                  <PackageIcon />
                </div>
              )}
              <div>
                <h3 style={{ margin: 0 }}>{selectedAddon.name}</h3>
                <div className="meta" style={{ marginTop: 2 }}>
                  by <strong>{selectedAddon.author}</strong> ·{" "}
                  {fmtDownloads(selectedAddon.downloadCount)}
                  {selectedAddon.downloadCount > 0 ? " installs" : ""}
                </div>
              </div>
            </div>

            <p style={{ margin: 0, color: "var(--text-secondary)", fontSize: "0.94rem" }}>
              {selectedAddon.summary || "World of Warcraft addon."}
            </p>

            {selectedAddon.categories.length > 0 && (
              <div className="lf-badge-wrap">
                {selectedAddon.categories.map((cat) => (
                  <span key={cat} className="meta" style={{ fontSize: 11 }}>
                    #{cat}
                  </span>
                ))}
              </div>
            )}

            {projectLoading ? (
              <div className="empty-state" style={{ padding: "24px 0" }}>
                <RefreshIcon />
                <p>Pulling project page into LiteForge mirror…</p>
              </div>
            ) : (
              <>
                {projectData?.screenshots && projectData.screenshots.length > 0 && (
                  <div style={{ display: "flex", gap: 8, overflowX: "auto", paddingBottom: 4 }}>
                    {projectData.screenshots.map((sc, i) => {
                      const href = safeExternalHref(sc.url || sc.thumbnailUrl);
                      const imgSrc = safeExternalHref(sc.thumbnailUrl || sc.url);
                      if (!href || !imgSrc) return null;
                      return (
                        <a
                          key={`${sc.url}:${i}`}
                          href={href}
                          target="_blank"
                          rel="noopener noreferrer"
                          style={{ flexShrink: 0 }}
                        >
                          <img
                            src={imgSrc}
                            alt={sc.title || selectedAddon.name}
                            loading="lazy"
                            style={{ height: 110, borderRadius: 8, border: "1px solid var(--border)" }}
                          />
                        </a>
                      );
                    })}
                  </div>
                )}

                {projectData?.descriptionHtml ? (
                  <div
                    style={{
                      padding: "14px 16px",
                      borderRadius: 10,
                      background: "rgba(15, 23, 42, 0.45)",
                      border: "1px solid var(--border)",
                      fontSize: "0.9rem",
                      lineHeight: 1.6,
                      overflowX: "auto",
                    }}
                    dangerouslySetInnerHTML={{
                      __html: sanitizeClientHtml(projectData.descriptionHtml),
                    }}
                  />
                ) : null}

                {projectData?.files && projectData.files.length > 0 && (
                  <div>
                    <h4 style={{ margin: "4px 0 8px" }}>Mirrored Files</h4>
                    <table className="lf-data-table">
                      <thead>
                        <tr>
                          <th>File</th>
                          <th>Date</th>
                          <th>Status</th>
                        </tr>
                      </thead>
                      <tbody>
                        {projectData.files.map((f) => {
                          const modId = extractNumericCfId(selectedAddon);
                          return (
                            <tr key={f.fileId}>
                              <td>
                                {modId ? (
                                  <a
                                    href={`${resolveApiBase()}/api/v1/cf/mods/${modId}/files/${f.fileId}/download`}
                                    className="lf-text-link"
                                  >
                                    {f.displayName || f.fileName}
                                  </a>
                                ) : (
                                  f.displayName || f.fileName
                                )}
                              </td>
                              <td className="meta">{f.fileDate || "—"}</td>
                              <td className="meta">{f.mirrored ? "Cached" : "Proxy on demand"}</td>
                            </tr>
                          );
                        })}
                      </tbody>
                    </table>
                  </div>
                )}
              </>
            )}
          </div>
        ) : loading ? (
          <div className="empty-state">
            <RefreshIcon />
            <p>Searching multi-source addon catalog...</p>
          </div>
        ) : addons.length === 0 ? (
          <div className="empty-state">
            <PackageIcon />
            <p>No addons matched your search for this WoW flavor.</p>
          </div>
        ) : viewMode === "list" ? (
          <div className="lf-addon-list">
            {addons.map((a) => (
              <div
                key={a.id}
                role="button"
                tabIndex={0}
                className="lf-section-card lf-addon-card-clickable lf-addon-list-row"
                onMouseEnter={() => prefetchMirroredProject(a)}
                onFocus={() => prefetchMirroredProject(a)}
                onTouchStart={() => prefetchMirroredProject(a)}
                onClick={() => openMirroredProject(a)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    openMirroredProject(a);
                  }
                }}
              >
                {a.thumbnailUrl ? (
                  <img
                    src={a.thumbnailUrl}
                    alt=""
                    loading="lazy"
                    style={{
                      width: "40px",
                      height: "40px",
                      borderRadius: "8px",
                      objectFit: "cover",
                      flexShrink: 0,
                      background: "#181b28",
                    }}
                  />
                ) : (
                  <div
                    style={{
                      width: "40px",
                      height: "40px",
                      borderRadius: "8px",
                      background: "rgba(129, 140, 248, 0.14)",
                      border: "1px solid rgba(129, 140, 248, 0.3)",
                      display: "grid",
                      placeItems: "center",
                      flexShrink: 0,
                      color: "#c7d2fe",
                    }}
                  >
                    <PackageIcon />
                  </div>
                )}

                <div style={{ minWidth: 0, flex: 1 }}>
                  <div style={{ display: "flex", alignItems: "baseline", gap: "8px", flexWrap: "wrap" }}>
                    <strong style={{ fontSize: "14px", color: "var(--text)" }}>{a.name}</strong>
                    <span className="meta">
                      by <strong>{a.author}</strong> · {fmtDownloads(a.downloadCount)}
                      {a.downloadCount > 0 ? " installs" : ""}
                    </span>
                  </div>
                  <p
                    style={{
                      margin: "3px 0 0",
                      fontSize: "12.5px",
                      lineHeight: 1.4,
                      color: "var(--text-secondary)",
                      whiteSpace: "nowrap",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                    }}
                  >
                    {a.summary || "World of Warcraft addon."}
                  </p>
                </div>

                <div
                  style={{ flexShrink: 0 }}
                  onClick={(e) => e.stopPropagation()}
                  onKeyDown={(e) => e.stopPropagation()}
                >
                  {a.installDeeplink ? (
                    <a
                      href={a.installDeeplink}
                      className="lf-mini-btn"
                      style={{
                        textDecoration: "none",
                        background: "rgba(245, 158, 11, 0.16)",
                        borderColor: "rgba(245, 158, 11, 0.4)",
                        color: "#fde68a",
                      }}
                      title="Opens in LiteForge Desktop to install directly into your WoW AddOns folder"
                    >
                      <DownloadIcon />
                      <span>Install in LiteForge</span>
                    </a>
                  ) : (
                    props.onOpenAppPage && (
                      <button
                        type="button"
                        className="lf-mini-btn"
                        style={{
                          background: "rgba(245, 158, 11, 0.16)",
                          borderColor: "rgba(245, 158, 11, 0.4)",
                          color: "#fde68a",
                        }}
                        onClick={() => props.onOpenAppPage?.()}
                      >
                        <DownloadIcon />
                        <span>Install in LiteForge</span>
                      </button>
                    )
                  )}
                </div>
              </div>
            ))}
          </div>
        ) : (
          <div className="lf-pack-cards-grid">
            {addons.map((a) => {
              const cfId = extractNumericCfId(a);
              const inStack = cfId !== null && stackIds.some((x) => x.id === cfId);
              return (
              <div
                key={a.id}
                role="button"
                tabIndex={0}
                className="lf-section-card lf-web-pack-card lf-addon-card-clickable"
                onMouseEnter={() => prefetchMirroredProject(a)}
                onFocus={() => prefetchMirroredProject(a)}
                onTouchStart={() => prefetchMirroredProject(a)}
                onClick={() => openMirroredProject(a)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    openMirroredProject(a);
                  }
                }}
              >
                <div
                  style={{
                    display: "flex",
                    gap: "12px",
                    alignItems: "flex-start",
                  }}
                >
                  {a.thumbnailUrl ? (
                    <img
                      src={a.thumbnailUrl}
                      alt=""
                      loading="lazy"
                      style={{
                        width: "44px",
                        height: "44px",
                        borderRadius: "9px",
                        objectFit: "cover",
                        flexShrink: 0,
                        background: "#181b28",
                      }}
                    />
                  ) : (
                    <div
                      style={{
                        width: "44px",
                        height: "44px",
                        borderRadius: "9px",
                        background: "rgba(129, 140, 248, 0.14)",
                        border: "1px solid rgba(129, 140, 248, 0.3)",
                        display: "grid",
                        placeItems: "center",
                        flexShrink: 0,
                        color: "#c7d2fe",
                      }}
                    >
                      <PackageIcon />
                    </div>
                  )}
                  <div style={{ minWidth: 0, flex: 1 }}>
                    <strong style={{ fontSize: "14px", color: "var(--text)" }}>
                      {a.name}
                    </strong>
                    <div className="meta" style={{ marginTop: "2px" }}>
                      by <strong>{a.author}</strong> •{" "}
                      {fmtDownloads(a.downloadCount)}
                      {a.downloadCount > 0 ? " installs" : ""}
                    </div>
                  </div>
                </div>

                <p
                  style={{
                    margin: "10px 0",
                    fontSize: "12.5px",
                    lineHeight: 1.48,
                    color: "var(--text-secondary)",
                  }}
                >
                  {a.summary || "World of Warcraft addon."}
                </p>

                {a.categories.length > 0 && (
                  <div
                    className="lf-badge-wrap"
                    style={{ marginBottom: "10px" }}
                  >
                    {a.categories.map((cat) => (
                      <span key={cat} className="meta" style={{ fontSize: "11px" }}>
                        #{cat}
                      </span>
                    ))}
                  </div>
                )}

                <div
                  style={{
                    display: "flex",
                    gap: "8px",
                    marginTop: "auto",
                    flexWrap: "wrap",
                  }}
                  onClick={(e) => e.stopPropagation()}
                  onKeyDown={(e) => e.stopPropagation()}
                >
                  {a.installDeeplink ? (
                    <a
                      href={a.installDeeplink}
                      className="lf-mini-btn"
                      style={{
                        textDecoration: "none",
                        background: "rgba(245, 158, 11, 0.16)",
                        borderColor: "rgba(245, 158, 11, 0.4)",
                        color: "#fde68a",
                      }}
                      title="Opens in LiteForge Desktop to install directly into your WoW AddOns folder"
                    >
                      <DownloadIcon />
                      <span>Install in LiteForge</span>
                    </a>
                  ) : (
                    props.onOpenAppPage && (
                      <button
                        type="button"
                        className="lf-mini-btn"
                        style={{
                          background: "rgba(245, 158, 11, 0.16)",
                          borderColor: "rgba(245, 158, 11, 0.4)",
                          color: "#fde68a",
                        }}
                        onClick={() => props.onOpenAppPage?.()}
                      >
                        <DownloadIcon />
                        <span>Install in LiteForge</span>
                      </button>
                    )
                  )}
                  {cfId !== null && (
                    <button
                      type="button"
                      className={`lf-mini-btn ${inStack ? "active" : ""}`}
                      onClick={() => toggleStackAddon(a)}
                      title="Bundle into a 1-click install stack"
                    >
                      {inStack ? "✓ In Stack" : "+ Stack"}
                    </button>
                  )}
                </div>
              </div>
              );
            })}
          </div>
        )}
      </div>
      {stackIds.length > 0 && (
        <div
          className="lf-section-card"
          style={{
            position: "sticky",
            bottom: 16,
            marginTop: 14,
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 12,
            flexWrap: "wrap",
            borderColor: "rgba(212, 168, 83, 0.55)",
            background: "rgba(15, 18, 28, 0.96)",
            boxShadow: "0 10px 30px rgba(0, 0, 0, 0.45)",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <strong style={{ color: "#fde68a", fontSize: 13 }}>
              Addon Stack ({stackIds.length})
            </strong>
            <span className="meta" style={{ fontSize: 12 }}>
              {stackIds.map((x) => x.name).join(", ")}
            </span>
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <button
              type="button"
              className="lf-mini-btn"
              onClick={() => {
                void navigator.clipboard?.writeText(stackDeeplink);
                props.showToast?.("Copied 1-click Addon Stack link!");
              }}
            >
              Copy Stack Link
            </button>
            <a
              href={stackDeeplink}
              className="lf-mini-btn active"
              style={{ textDecoration: "none" }}
            >
              <DownloadIcon />
              <span>Install Stack ({stackIds.length})</span>
            </a>
            <button
              type="button"
              className="lf-mini-btn"
              onClick={() => setStackIds([])}
            >
              Clear
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
