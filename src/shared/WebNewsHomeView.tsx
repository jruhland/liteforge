import { Link, useNavigate } from "@tanstack/react-router";
import { useEffect, useMemo, useState, type FormEvent } from "react";
import {
  BarChartIcon,
  DownloadIcon,
  ExternalLinkIcon,
  GlobeIcon,
  PackageIcon,
  SearchIcon,
} from "../icons";
import { sharedClient } from "./client";
import { flavorToSlug, getFlavorInfo, normalizeGameFlavor } from "./flavors";
import type {
  CodexSearchHit,
  LogReportListItem,
  NewsPostSummary,
  WebCommunityPackSummary,
} from "./types";
import { qualityHex } from "./ui";

export interface WebNewsHomeInitialData {
  flavor: string;
  posts: NewsPostSummary[];
  codexHighlights: CodexSearchHit[];
  recentReports: LogReportListItem[];
  topPacks: WebCommunityPackSummary[];
}

const BADGE_FILTERS = [
  "all",
  "Developer Update",
  "Patch Notes",
  "Hotfixes",
  "PTR",
  "Blue Post",
] as const;

function fmtRelativeDate(unixSec: number): string {
  if (!unixSec) return "";
  const now = Math.floor(Date.now() / 1000);
  const diff = Math.max(0, now - unixSec);
  if (diff < 60) return "Just now";
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  if (diff < 86400 * 7) return `${Math.floor(diff / 86400)}d ago`;
  return new Date(unixSec * 1000).toLocaleDateString("en-US", {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
}

function badgeClassName(badge: string): string {
  const low = badge.toLowerCase();
  if (low.includes("hotfix")) return "hotfix";
  if (low.includes("patch")) return "patch";
  if (low.includes("ptr")) return "ptr";
  if (low.includes("developer")) return "dev";
  return "blue";
}

export function WebNewsHomeView(props: {
  activeFlavor: string;
  initialData: WebNewsHomeInitialData;
}) {
  const flavor = normalizeGameFlavor(props.activeFlavor || props.initialData.flavor);
  const flInfo = getFlavorInfo(flavor);
  const navigate = useNavigate();

  const [posts, setPosts] = useState<NewsPostSummary[]>(
    () => props.initialData.posts,
  );
  const [codexHighlights, setCodexHighlights] = useState<CodexSearchHit[]>(
    () => props.initialData.codexHighlights,
  );
  const [recentReports, setRecentReports] = useState<LogReportListItem[]>(
    () => props.initialData.recentReports,
  );
  const [topPacks, setTopPacks] = useState<WebCommunityPackSummary[]>(
    () => props.initialData.topPacks,
  );
  const [activeBadge, setActiveBadge] = useState<string>("all");
  const [newsFilter, setNewsFilter] = useState<string>("");
  const [heroCodexQuery, setHeroCodexQuery] = useState<string>("");
  const [loadingFlavor, setLoadingFlavor] = useState(false);

  useEffect(() => {
    if (normalizeGameFlavor(props.initialData.flavor) === flavor) {
      setPosts(props.initialData.posts);
      setCodexHighlights(props.initialData.codexHighlights);
      setRecentReports(props.initialData.recentReports);
      setTopPacks(props.initialData.topPacks);
      return;
    }
    let cancelled = false;
    setLoadingFlavor(true);
    void Promise.all([
      sharedClient.listNews({ flavor, limit: 28 }).catch(() => ({
        flavor,
        total: 0,
        posts: [],
      })),
      sharedClient
        .searchCodex({ q: "", kind: "all", flavor, limit: 8 })
        .catch(() => ({ flavor, query: "", kind: "all", results: [] })),
      sharedClient
        .listLogReports({ flavor, scope: "public", limit: 5 })
        .catch(() => []),
      sharedClient
        .listCommunityPacks({ flavor, scope: "public", sort: "popular" })
        .catch(() => ({ packs: [], total: 0 })),
    ])
      .then(([newsRes, codexRes, logsRes, packsRes]) => {
        if (cancelled) return;
        setPosts(newsRes.posts);
        setCodexHighlights(codexRes.results);
        setRecentReports(logsRes);
        setTopPacks(packsRes.packs.slice(0, 5));
      })
      .finally(() => {
        if (!cancelled) setLoadingFlavor(false);
      });
    return () => {
      cancelled = true;
    };
  }, [flavor, props.initialData]);

  const filteredPosts = useMemo(() => {
    const q = newsFilter.trim().toLowerCase();
    return posts.filter((p) => {
      if (activeBadge !== "all" && p.badge.toLowerCase() !== activeBadge.toLowerCase()) {
        return false;
      }
      if (
        q &&
        !p.title.toLowerCase().includes(q) &&
        !p.excerpt.toLowerCase().includes(q) &&
        !p.authorName.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  }, [posts, activeBadge, newsFilter]);

  const leadPost = filteredPosts[0] ?? null;
  const streamPosts = filteredPosts.slice(1);

  function handleCodexHeroSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    void navigate({
      to: "/{-$flavor}/codex",
      params: { flavor: flavorToSlug(flavor) },
      search: heroCodexQuery.trim() ? { q: heroCodexQuery.trim() } : {},
    });
  }

  return (
    <div className="lf-news-page">
      {/* Codex-First Hero Banner */}
      <section className="lf-news-hero">
        <div className="lf-news-hero-inner">
          <div className="lf-news-hero-copy">
            <div className="lf-news-eyebrow">
              <span className={`flavor-dot ${flInfo.id}`} />
              <span>{flInfo.label} · News, Blue Tracker &amp; Codex</span>
            </div>
            <h1>The Open {flInfo.label} Database &amp; Blue Tracker</h1>
            <p>
              Official developer Blue Posts, patch notes, hotfixes, and our
              community-verified item, quest, spell, and NPC Codex.
            </p>
          </div>

          <form className="lf-hero-search-form" onSubmit={handleCodexHeroSubmit}>
            <div className="lf-hero-search-box">
              <SearchIcon />
              <input
                type="text"
                placeholder={`Search ${flInfo.label} items, quests, spells, NPCs, zones…`}
                value={heroCodexQuery}
                onChange={(e) => setHeroCodexQuery(e.currentTarget.value)}
              />
              <button type="submit" className="lf-hero-search-btn">
                Search Codex
              </button>
            </div>
            <div className="lf-hero-quick-links">
              <span>Browse {flInfo.shortLabel}:</span>
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                preload="intent"
              >
                All Codex Entries
              </Link>
              <Link
                to="/{-$flavor}/market"
                params={{ flavor: flInfo.slug }}
                preload="intent"
              >
                Auction House Prices
              </Link>
              <Link
                to="/{-$flavor}/logs"
                params={{ flavor: flInfo.slug }}
                preload="intent"
              >
                Raid Logs &amp; Rankings
              </Link>
              <Link
                to="/{-$flavor}/packs"
                params={{ flavor: flInfo.slug }}
                preload="intent"
              >
                Leveling &amp; Addon Packs
              </Link>
            </div>
          </form>
        </div>
      </section>

      {/* Main 2-Column Editorial Content Grid */}
      <div className="lf-news-layout">
        {/* Left / Main Column: Mirrored Blue Posts Feed */}
        <div className="lf-news-main">
          <div className="lf-news-filter-bar">
            <div className="lf-news-badges-row">
              {BADGE_FILTERS.map((b) => (
                <button
                  key={b}
                  type="button"
                  className={`lf-news-filter-pill ${activeBadge === b ? "active" : ""}`}
                  onClick={() => setActiveBadge(b)}
                >
                  {b === "all" ? `All ${flInfo.shortLabel} News` : b}
                </button>
              ))}
            </div>
            <div className="lf-news-mini-search">
              <SearchIcon />
              <input
                type="text"
                placeholder="Filter posts…"
                value={newsFilter}
                onChange={(e) => setNewsFilter(e.currentTarget.value)}
              />
            </div>
          </div>

          {loadingFlavor ? (
            <div className="lf-section-card" style={{ padding: "28px", opacity: 0.75 }}>
              Loading latest {flInfo.label} Blue Posts…
            </div>
          ) : !leadPost ? (
            <div className="lf-section-card" style={{ padding: "32px", textAlign: "center" }}>
              <h3 style={{ marginTop: 0 }}>No Blue Posts Match Your Filter</h3>
              <p className="meta">
                Try clearing your filter or switching game releases in the top bar.
              </p>
            </div>
          ) : (
            <>
              {/* Lead Featured Blue Post */}
              <article className="lf-blue-lead-card">
                <div className="lf-blue-meta-top">
                  <span className={`lf-blue-badge ${badgeClassName(leadPost.badge)}`}>
                    {leadPost.badge}
                  </span>
                  <span className="lf-blue-cat">{leadPost.categoryLabel}</span>
                  <span className="lf-blue-time">
                    {fmtRelativeDate(leadPost.publishedAt)}
                  </span>
                </div>

                <h2 className="lf-blue-lead-title">
                  <Link
                    to="/{-$flavor}/news/$slug"
                    params={{ flavor: flInfo.slug, slug: leadPost.slug }}
                    preload="intent"
                  >
                    {leadPost.title}
                  </Link>
                </h2>

                <p className="lf-blue-lead-excerpt">{leadPost.excerpt}</p>

                <div className="lf-blue-footer">
                  <div className="lf-blue-author">
                    {leadPost.authorAvatar ? (
                      <img
                        src={leadPost.authorAvatar}
                        alt={leadPost.authorName}
                        className="lf-blue-avatar"
                        loading="lazy"
                      />
                    ) : (
                      <span className="lf-blue-avatar-fallback">B</span>
                    )}
                    <div>
                      <div className="lf-blue-author-name">
                        {leadPost.authorName}
                      </div>
                      <div className="lf-blue-author-role">
                        {leadPost.authorRole}
                      </div>
                    </div>
                  </div>

                  <div className="lf-blue-actions">
                    <Link
                      to="/{-$flavor}/news/$slug"
                      params={{ flavor: flInfo.slug, slug: leadPost.slug }}
                      preload="intent"
                      className="lf-blue-read-btn"
                    >
                      Read Full Post →
                    </Link>
                    <a
                      href={leadPost.sourceUrl}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="lf-blue-src-link"
                      title="View original post on Blizzard Forums"
                    >
                      <ExternalLinkIcon />
                    </a>
                  </div>
                </div>
              </article>

              {/* Chronological Blue Post Stream */}
              <div className="lf-blue-stream">
                {streamPosts.map((post) => (
                  <article key={post.postId} className="lf-blue-card">
                    <div className="lf-blue-meta-top">
                      <span className={`lf-blue-badge ${badgeClassName(post.badge)}`}>
                        {post.badge}
                      </span>
                      <span className="lf-blue-cat">{post.categoryLabel}</span>
                      <span className="lf-blue-poster-inline">
                        by <strong>{post.authorName}</strong>
                      </span>
                      <span className="lf-blue-time">
                        {fmtRelativeDate(post.publishedAt)}
                      </span>
                    </div>

                    <h3 className="lf-blue-card-title">
                      <Link
                        to="/{-$flavor}/news/$slug"
                        params={{ flavor: flInfo.slug, slug: post.slug }}
                        preload="intent"
                      >
                        {post.title}
                      </Link>
                    </h3>

                    <p className="lf-blue-card-excerpt">{post.excerpt}</p>

                    <div className="lf-blue-card-bottom">
                      <Link
                        to="/{-$flavor}/news/$slug"
                        params={{ flavor: flInfo.slug, slug: post.slug }}
                        preload="intent"
                        className="lf-blue-more-link"
                      >
                        Read Blue Post →
                      </Link>
                      {post.replyCount > 0 && (
                        <span className="meta">
                          {post.replyCount.toLocaleString()} forum replies
                        </span>
                      )}
                    </div>
                  </article>
                ))}
              </div>
            </>
          )}
        </div>

        {/* Right Editorial Sidebar Rail */}
        <aside className="lf-news-rail">
          {/* Codex Database Spotlight */}
          <div className="lf-rail-card">
            <div className="lf-rail-header">
              <div className="lf-rail-title">
                <GlobeIcon />
                <span>{flInfo.shortLabel} Codex Spotlight</span>
              </div>
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-link"
              >
                Open Codex →
              </Link>
            </div>
            {codexHighlights.length === 0 ? (
              <p className="meta" style={{ margin: 0 }}>
                Explore items, quests, NPCs, drop tables, and spawn maps in the{" "}
                {flInfo.label} Codex.
              </p>
            ) : (
              <div className="lf-rail-list">
                {codexHighlights.slice(0, 7).map((hit) => (
                  <Link
                    key={`${hit.kind}-${hit.id}`}
                    to="/{-$flavor}/codex/$kind/$id"
                    params={{
                      flavor: flInfo.slug,
                      kind: hit.kind,
                      id: String(hit.id),
                    }}
                    preload="intent"
                    className="lf-rail-row"
                  >
                    <div>
                      <div
                        className="lf-rail-row-title"
                        style={{
                          color:
                            hit.kind === "item"
                              ? qualityHex(hit.quality)
                              : "var(--text)",
                        }}
                      >
                        {hit.name}
                      </div>
                      <div className="meta">
                        {hit.subtitle || hit.kind.toUpperCase()}
                        {hit.zone ? ` · ${hit.zone}` : ""}
                      </div>
                    </div>
                    <span className="lf-codex-chip">{hit.kind}</span>
                  </Link>
                ))}
              </div>
            )}
          </div>

          {/* Public Raid Logs & Rankings */}
          <div className="lf-rail-card">
            <div className="lf-rail-header">
              <div className="lf-rail-title">
                <BarChartIcon />
                <span>Recent Raid Logs</span>
              </div>
              <Link
                to="/{-$flavor}/logs"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-link"
              >
                All Logs →
              </Link>
            </div>
            {recentReports.length === 0 ? (
              <p className="meta" style={{ margin: 0 }}>
                Upload public, guild-only, or private combat logs to analyze boss
                encounters and parses.
              </p>
            ) : (
              <div className="lf-rail-list">
                {recentReports.map((rep) => (
                  <Link
                    key={rep.code}
                    to="/{-$flavor}/logs/report/$code"
                    params={{ flavor: flInfo.slug, code: rep.code }}
                    preload="intent"
                    className="lf-rail-row"
                  >
                    <div>
                      <div className="lf-rail-row-title">{rep.title}</div>
                      <div className="meta">
                        {rep.zoneName} · {rep.realm}
                      </div>
                    </div>
                    <span className="lf-codex-chip">
                      {rep.bossKills} {rep.bossKills === 1 ? "Kill" : "Kills"}
                    </span>
                  </Link>
                ))}
              </div>
            )}
          </div>

          {/* Community Packs */}
          {topPacks.length > 0 && (
            <div className="lf-rail-card">
              <div className="lf-rail-header">
                <div className="lf-rail-title">
                  <PackageIcon />
                  <span>Popular Packs</span>
                </div>
                <Link
                  to="/{-$flavor}/packs"
                  params={{ flavor: flInfo.slug }}
                  preload="intent"
                  className="lf-rail-link"
                >
                  Browse →
                </Link>
              </div>
              <div className="lf-rail-list">
                {topPacks.slice(0, 4).map((p) => (
                  <Link
                    key={p.id}
                    to="/{-$flavor}/packs"
                    params={{ flavor: flInfo.slug }}
                    preload="intent"
                    className="lf-rail-row"
                  >
                    <div>
                      <div className="lf-rail-row-title">{p.name}</div>
                      <div className="meta">
                        {p.kind === "addon" ? "Addon Stack" : "Leveling Route"} ·{" "}
                        by {p.authorName}
                      </div>
                    </div>
                    <span className="meta">{p.downloads} dl</span>
                  </Link>
                ))}
              </div>
            </div>
          )}

          {/* Clean Companion & Desktop Callout */}
          <div className="lf-rail-card lf-rail-desktop-cta">
            <div style={{ fontWeight: 800, fontSize: "15px", marginBottom: "6px" }}>
              LiteForge Desktop &amp; Companion
            </div>
            <p className="meta" style={{ margin: "0 0 12px", lineHeight: 1.5 }}>
              Update addons across CurseForge &amp; GitHub, follow in-game 1–60
              leveling guides, and upload guild or private raid logs in one click.
            </p>
            <a
              href="https://github.com/jruhland/liteforge/releases/latest"
              target="_blank"
              rel="noopener noreferrer"
              className="lf-top-signin-btn"
              style={{
                display: "inline-flex",
                width: "100%",
                justifyContent: "center",
                textDecoration: "none",
              }}
            >
              <DownloadIcon />
              <span>Download Free for Win / Mac / Linux</span>
            </a>
          </div>
        </aside>
      </div>
    </div>
  );
}
