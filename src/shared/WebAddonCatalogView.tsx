import { useEffect, useState } from "react";
import {
  DownloadIcon,
  ExternalLinkIcon,
  GridIcon,
  PackageIcon,
  RefreshIcon,
  SearchIcon,
} from "../icons";
import { sharedClient } from "./client";
import { getFlavorInfo, normalizeGameFlavor } from "./flavors";
import type { WebCatalogAddon } from "./types";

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

function providerLabel(p: string): string {
  switch (p.toLowerCase()) {
    case "curseforge":
      return "CurseForge";
    case "github":
      return "GitHub";
    case "tukui":
      return "TukUI";
    default:
      return p;
  }
}

export interface WebAddonCatalogViewProps {
  initialFlavor?: string;
  initialQuery?: string;
  initialAddons?: WebCatalogAddon[];
  onOpenAppPage?: () => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

export function WebAddonCatalogView(props: WebAddonCatalogViewProps) {
  const flavor = normalizeGameFlavor(props.initialFlavor || "forever");
  const [category, setCategory] = useState<string>("all");
  const [sort, setSort] = useState<string>("popular");
  const [query, setQuery] = useState<string>(props.initialQuery || "");
  const [addons, setAddons] = useState<WebCatalogAddon[]>(
    () => props.initialAddons ?? [],
  );
  const [loading, setLoading] = useState<boolean>(!props.initialAddons);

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
              <span>WoW Addon Catalog</span>
              <span className="lf-codex-chip forever">
                {getFlavorInfo(flavor).label}
              </span>
            </h2>
            <p className="stage-sub">
              Search CurseForge, GitHub Releases &amp; TukUI/ElvUI addons across
              WoW Forever, Classic &amp; Retail—install in 1 click with
              LiteForge Desktop.
            </p>
          </div>
          <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
            <select
              className="lf-select"
              value={sort}
              onChange={(e) => setSort(e.currentTarget.value)}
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
              placeholder="Search addons (e.g. Questie, Auctionator, Details, Plater, Bagnon, BigWigs)..."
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

        <div
          style={{
            display: "flex",
            gap: "6px",
            flexWrap: "wrap",
            marginTop: "8px",
          }}
        >
          {CATEGORIES.map((c) => (
            <button
              key={c.id}
              type="button"
              className={`lf-zone-pill ${category === c.id ? "active" : ""}`}
              onClick={() => setCategory(c.id)}
            >
              <span>{c.label}</span>
            </button>
          ))}
        </div>
      </div>

      <div className="stage-body lf-codex-body">
        {loading ? (
          <div className="empty-state">
            <RefreshIcon />
            <p>Searching multi-source addon catalog...</p>
          </div>
        ) : addons.length === 0 ? (
          <div className="empty-state">
            <PackageIcon />
            <p>No addons matched your search for this WoW flavor.</p>
          </div>
        ) : (
          <div className="lf-pack-cards-grid">
            {addons.map((a) => (
              <div key={a.id} className="lf-section-card lf-web-pack-card">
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
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "6px",
                        flexWrap: "wrap",
                      }}
                    >
                      <strong style={{ fontSize: "14px" }}>{a.name}</strong>
                      <span className="lf-codex-chip">
                        {providerLabel(a.provider)}
                      </span>
                    </div>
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
                        onClick={() => props.onOpenAppPage?.()}
                      >
                        <DownloadIcon />
                        <span>Install via Desktop App</span>
                      </button>
                    )
                  )}

                  {a.websiteUrl && (
                    <a
                      href={a.websiteUrl}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="lf-mini-btn"
                      style={{ textDecoration: "none" }}
                    >
                      <ExternalLinkIcon />
                      <span>Project Page</span>
                    </a>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
