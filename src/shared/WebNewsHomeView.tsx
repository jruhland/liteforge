import { Link } from "@tanstack/react-router";
import { useEffect, useMemo, useState } from "react";
import { ExternalLinkIcon, SearchIcon } from "../icons";
import { CopperPrice } from "../marketHelpers";
import { sharedClient } from "./client";
import { getFlavorInfo, normalizeGameFlavor } from "./flavors";
import type {
  CodexSearchHit,
  LogReportListItem,
  NewsPostSummary,
  WebCommunityPackSummary,
  WebRealmMarketItem,
} from "./types";
import { qualityHex } from "./ui";
import { WowIcon, WowItemTrigger, WowSpellTrigger } from "./WowTooltip";

export interface WebNewsHomeInitialData {
  flavor: string;
  posts: NewsPostSummary[];
  codexHighlights: CodexSearchHit[];
  recentReports: LogReportListItem[];
  topPacks: WebCommunityPackSummary[];
}

interface MarketMoverItem {
  id: number;
  name: string;
  icon: string;
  quality: number;
  priceCopper: number;
  deltaPct: number;
  typeLabel?: string;
}

const BADGE_FILTERS = [
  ["all", "All"],
  ["Developer Update", "Dev Updates"],
  ["Patch Notes", "Patch Notes"],
  ["Hotfixes", "Hotfixes"],
  ["PTR", "PTR"],
  ["Blue Post", "Forum Posts"],
] as const;

function fmtWireDate(unixSec: number): string {
  if (!unixSec) return "";
  const now = Math.floor(Date.now() / 1000);
  const diff = Math.max(0, now - unixSec);
  if (diff < 60) return "Just now";
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return new Date(unixSec * 1000).toLocaleDateString("en-US", {
    month: "short",
    day: "numeric",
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

function computeTopMarketMovers(
  items: WebRealmMarketItem[],
  limit = 6,
): MarketMoverItem[] {
  const scored: MarketMoverItem[] = [];
  for (const it of items) {
    if (!it.name || it.name.startsWith("Item #") || !it.c || it.c <= 0) {
      continue;
    }
    const candles = it.candles ?? [];
    if (candles.length < 2) continue;
    const prev = candles[candles.length - 2]?.[3] || candles[0]?.[3] || 0;
    const curr = it.c;
    if (prev <= 0 || curr === prev) continue;
    const pct = ((curr - prev) / prev) * 100;
    if (!Number.isFinite(pct) || Math.abs(pct) < 2 || Math.abs(pct) > 600) {
      continue;
    }
    scored.push({
      id: it.id,
      name: it.name,
      icon: it.icon || "",
      quality: it.quality ?? 1,
      priceCopper: curr,
      deltaPct: pct,
      typeLabel: it.typeLabel,
    });
  }
  scored.sort((a, b) => Math.abs(b.deltaPct) - Math.abs(a.deltaPct));
  return scored.slice(0, limit);
}

export function WebNewsHomeView(props: {
  activeFlavor: string;
  initialData: WebNewsHomeInitialData;
}) {
  const flavor = normalizeGameFlavor(
    props.activeFlavor || props.initialData.flavor,
  );
  const flInfo = getFlavorInfo(flavor);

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
  const [marketMovers, setMarketMovers] = useState<MarketMoverItem[]>([]);
  const [activeBadge, setActiveBadge] = useState<string>("all");
  const [activeTopic, setActiveTopic] = useState<string>("all");
  const [newsFilter, setNewsFilter] = useState<string>("");
  const [loadingFlavor, setLoadingFlavor] = useState(false);

  const TOPIC_FILTERS: Array<[string, string, RegExp | null]> = useMemo(
    () => [
      ["all", "All Topics", null],
      ["hotfix", "Hotfixes", /hotfix|fixed|issue|bug|resolved/i],
      ["class", "Classes", /warrior|paladin|hunter|rogue|priest|shaman|mage|warlock|druid|talent|spell|class/i],
      ["raid", "Raids & Dungeons", /raid|dungeon|boss|encounter|naxx|bwl|zg|onyxia|hyjal|loot/i],
      ["pvp", "PvP", /pvp|battleground|honor|arena|warsong|arathi|alterac/i],
      ["items", "Items & Tuning", /item|drop|tuning|balance|buff|nerf|change/i],
    ],
    [],
  );

  const weeklyPostCount = useMemo(() => {
    const cutoff = Math.floor(Date.now() / 1000) - 7 * 86400;
    return posts.filter((p) => (p.publishedAt || 0) >= cutoff).length;
  }, [posts]);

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
        .searchCodex({ q: "", kind: "all", flavor, limit: 10 })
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

  // Client-side lightweight Market Movers fetch (keeps SSR TTFB ultra fast)
  useEffect(() => {
    let cancelled = false;
    setMarketMovers([]);
    void sharedClient
      .listRealms()
      .then((realms) => {
        if (cancelled || realms.length === 0) return null;
        const target = realms.find((r) => r.flavor === flavor) ?? realms[0];
        if (!target) return null;
        return sharedClient.getRealmMarket({
          flavor: target.flavor,
          region: target.region,
          ruleset: target.ruleset,
          realm: target.realm,
          days: 7,
        });
      })
      .then((snap) => {
        if (cancelled || !snap?.items) return;
        setMarketMovers(computeTopMarketMovers(snap.items, 6));
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [flavor]);

  const filteredPosts = useMemo(() => {
    const q = newsFilter.trim().toLowerCase();
    const topicRe = TOPIC_FILTERS.find(([id]) => id === activeTopic)?.[2] ?? null;
    return posts.filter((p) => {
      if (
        activeBadge !== "all" &&
        p.badge.toLowerCase() !== activeBadge.toLowerCase()
      ) {
        return false;
      }
      if (
        topicRe &&
        !topicRe.test(`${p.title} ${p.excerpt} ${p.categoryLabel}`)
      ) {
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
  }, [posts, activeBadge, activeTopic, newsFilter, TOPIC_FILTERS]);

  const leadPost = filteredPosts[0] ?? null;
  const spotlightPosts = filteredPosts.slice(1, 3);
  const feedPosts = filteredPosts.slice(3);

  return (
    <div className="lf-news-page">
      {/* Edition Context Header */}
      <div className="lf-ed-subbar">
        <div className="lf-ed-edition-title">
          <span className="lf-ed-kicker">Blue Posts &amp; Patch Notes</span>
          <h1>{flInfo.label}</h1>
          <span className="lf-ed-patch-label">Patch {flInfo.patchTag}</span>
        </div>

        <div className="lf-ed-controls">
          <div className="lf-ed-tabs" role="tablist">
            {BADGE_FILTERS.map(([id, label]) => (
              <button
                key={id}
                type="button"
                className={`lf-ed-tab ${activeBadge === id ? "active" : ""}`}
                onClick={() => setActiveBadge(id)}
              >
                {label}
              </button>
            ))}
          </div>

          <div className="lf-news-mini-search">
            <SearchIcon />
            <input
              type="text"
              placeholder="Search news…"
              value={newsFilter}
              onChange={(e) => setNewsFilter(e.currentTarget.value)}
            />
          </div>
        </div>
      </div>

      {/* Topic / Class Quick-Filter Strip */}
      <div className="lf-news-topic-strip" role="tablist" aria-label="Blue post topics">
        {TOPIC_FILTERS.map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={activeTopic === id}
            className={`lf-guides-class-pill ${activeTopic === id ? "active" : ""}`}
            onClick={() => setActiveTopic(id)}
          >
            {label}
          </button>
        ))}
        {weeklyPostCount > 0 && (
          <span className="lf-news-digest-pill">
            {weeklyPostCount} blue {weeklyPostCount === 1 ? "post" : "posts"} this week
          </span>
        )}
      </div>

      {/* Live Market Movers Pulse Strip */}
      {marketMovers.length > 0 && (
        <div className="lf-pulse-strip" aria-label="Live market movers">
          <span className="lf-pulse-label">
            <span className="lf-pulse-dot" aria-hidden="true" />
            AH Movers
          </span>
          {marketMovers.map((mv) => {
            const up = mv.deltaPct >= 0;
            return (
              <Link
                key={mv.id}
                to="/{-$flavor}/market"
                params={{ flavor: flInfo.slug }}
                search={{ q: mv.name, item: mv.id }}
                preload="intent"
                className="lf-pulse-chip"
              >
                <WowItemTrigger
                  itemId={mv.id}
                  flavor={flavor}
                  showIcon
                  iconSize={20}
                  seed={{
                    name: mv.name,
                    quality: mv.quality,
                    icon: mv.icon,
                    typeLabel: mv.typeLabel,
                    marketCopper: mv.priceCopper,
                  }}
                >
                  <span style={{ color: qualityHex(mv.quality) }}>
                    {mv.name}
                  </span>
                </WowItemTrigger>
                <span className={`lf-mover-delta ${up ? "up" : "down"}`}>
                  {up ? "+" : ""}
                  {mv.deltaPct.toFixed(0)}%
                </span>
              </Link>
            );
          })}
        </div>
      )}

      {/* Asymmetric 2-Column Consumer News & Reference Grid */}
      <div className="lf-news-layout">
        <div className="lf-news-main">
          {loadingFlavor ? (
            <div style={{ padding: "36px 0", color: "var(--web-ink-muted)" }}>
              Loading {flInfo.label} news…
            </div>
          ) : !leadPost ? (
            <div className="lf-rail-module" style={{ padding: "32px 24px" }}>
              <h3 style={{ margin: "0 0 6px", fontSize: "17px" }}>
                No posts match your filter
              </h3>
              <p className="meta" style={{ margin: "0 0 12px" }}>
                Try clearing the search box or switching editions at the top.
              </p>
              <button
                type="button"
                className="lf-rail-empty-cta"
                style={{ width: "fit-content", cursor: "pointer" }}
                onClick={() => {
                  setActiveBadge("all");
                  setNewsFilter("");
                }}
              >
                Show all {flInfo.shortLabel} news
              </button>
            </div>
          ) : (
            <>
              {/* Featured Lead Story Hero Card */}
              <article
                className={`lf-ed-lead ${badgeClassName(leadPost.badge)}`}
              >
                <div className="lf-blue-meta-top">
                  {leadPost.isPinned && (
                    <span className="lf-pinned-pill">Pinned</span>
                  )}
                  <span
                    className={`lf-blue-badge ${badgeClassName(leadPost.badge)}`}
                  >
                    {leadPost.badge}
                  </span>
                  <span className="lf-blue-cat">{leadPost.categoryLabel}</span>
                  <span className="lf-blue-time">
                    · {fmtWireDate(leadPost.publishedAt)}
                  </span>
                  {leadPost.replyCount > 0 && (
                    <span className="lf-blue-time">
                      · {leadPost.replyCount.toLocaleString()} replies
                    </span>
                  )}
                </div>

                <h2 className="lf-ed-lead-title">
                  <Link
                    to="/{-$flavor}/news/$slug"
                    params={{ flavor: flInfo.slug, slug: leadPost.slug }}
                    preload="intent"
                  >
                    {leadPost.title}
                  </Link>
                </h2>

                <p className="lf-ed-lead-deck">{leadPost.excerpt}</p>

                <div className="lf-ed-lead-byline">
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
                      Read post →
                    </Link>
                    <a
                      href={leadPost.sourceUrl}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="lf-blue-src-link"
                      title="Original Blizzard Forum Post"
                    >
                      <span>Source</span>
                      <ExternalLinkIcon />
                    </a>
                  </div>
                </div>
              </article>

              {/* 2-Card Secondary Spotlight Row */}
              {spotlightPosts.length > 0 && (
                <div className="lf-news-spotlight-grid">
                  {spotlightPosts.map((post) => {
                    const bCls = badgeClassName(post.badge);
                    return (
                      <article
                        key={post.postId}
                        className={`lf-news-spot-card ${bCls}`}
                      >
                        <div>
                          <div className="lf-blue-meta-top">
                            {post.isPinned && (
                              <span className="lf-pinned-pill">Pinned</span>
                            )}
                            <span className={`lf-blue-badge ${bCls}`}>
                              {post.badge}
                            </span>
                            <span className="lf-blue-time">
                              {fmtWireDate(post.publishedAt)}
                            </span>
                          </div>
                          <h3 className="lf-news-spot-title">
                            <Link
                              to="/{-$flavor}/news/$slug"
                              params={{ flavor: flInfo.slug, slug: post.slug }}
                              preload="intent"
                            >
                              {post.title}
                            </Link>
                          </h3>
                          <p className="lf-news-spot-excerpt">{post.excerpt}</p>
                        </div>

                        <div className="lf-news-spot-foot">
                          <span className="lf-ed-wire-author">
                            {post.authorName}
                          </span>
                          <Link
                            to="/{-$flavor}/news/$slug"
                            params={{ flavor: flInfo.slug, slug: post.slug }}
                            preload="intent"
                            className="lf-ed-wire-more"
                          >
                            Read →
                          </Link>
                        </div>
                      </article>
                    );
                  })}
                </div>
              )}

              {/* Scannable Blue Feed */}
              {feedPosts.length > 0 && (
                <>
                  <div className="lf-news-feed-head">
                    <span>More Updates</span>
                    <span>{feedPosts.length} posts</span>
                  </div>
                  <div className="lf-ed-wire">
                    {feedPosts.map((post) => {
                      const bCls = badgeClassName(post.badge);
                      return (
                        <article
                          key={post.postId}
                          className={`lf-ed-wire-item ${bCls} ${post.isPinned ? "pinned" : ""}`}
                        >
                          <div className="lf-ed-wire-aside">
                            <span className="lf-ed-wire-date">
                              {fmtWireDate(post.publishedAt)}
                            </span>
                            <span className={`lf-blue-badge ${bCls}`}>
                              {post.badge}
                            </span>
                          </div>

                          <div className="lf-ed-wire-body">
                            <h3 className="lf-ed-wire-title">
                              <Link
                                to="/{-$flavor}/news/$slug"
                                params={{
                                  flavor: flInfo.slug,
                                  slug: post.slug,
                                }}
                                preload="intent"
                              >
                                {post.title}
                              </Link>
                            </h3>

                            <p className="lf-ed-wire-excerpt">{post.excerpt}</p>

                            <div className="lf-ed-wire-foot">
                              <span className="lf-ed-wire-author">
                                {post.authorName}
                              </span>
                              <span>·</span>
                              <span>{post.categoryLabel}</span>
                              {post.replyCount > 0 && (
                                <>
                                  <span>·</span>
                                  <span>
                                    {post.replyCount.toLocaleString()} replies
                                  </span>
                                </>
                              )}
                              <Link
                                to="/{-$flavor}/news/$slug"
                                params={{
                                  flavor: flInfo.slug,
                                  slug: post.slug,
                                }}
                                preload="intent"
                                className="lf-ed-wire-more"
                              >
                                Read post →
                              </Link>
                            </div>
                          </div>
                        </article>
                      );
                    })}
                  </div>
                </>
              )}
            </>
          )}
        </div>

        {/* Right Reference Rail (Elevated Cards, Zero Duplicate Search) */}
        <aside className="lf-news-rail">
          {/* Module 1: Explore Codex Shortcuts (Working ?kind= filters!) */}
          <div className="lf-rail-module">
            <div className="lf-rail-header">
              <span className="lf-rail-kicker">
                Explore {flInfo.shortLabel}
              </span>
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-link"
              >
                All →
              </Link>
            </div>

            <div className="lf-rail-index-grid">
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                search={{ kind: "item" }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>⚔ Items</span>
                <span className="lf-footer-meta">→</span>
              </Link>
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                search={{ kind: "quest" }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>! Quests</span>
                <span className="lf-footer-meta">→</span>
              </Link>
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                search={{ kind: "npc" }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>☠ NPCs</span>
                <span className="lf-footer-meta">→</span>
              </Link>
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                search={{ kind: "spell" }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>✦ Spells</span>
                <span className="lf-footer-meta">→</span>
              </Link>
              <Link
                to="/{-$flavor}/market"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>$ Market</span>
                <span className="lf-footer-meta">→</span>
              </Link>
              <Link
                to="/{-$flavor}/armory"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>⛨ Armory</span>
                <span className="lf-footer-meta">→</span>
              </Link>
            </div>
          </div>

          {/* Module 2: Top Market Movers */}
          {marketMovers.length > 0 && (
            <div className="lf-rail-module">
              <div className="lf-rail-header">
                <span className="lf-rail-kicker">Top Market Movers</span>
                <Link
                  to="/{-$flavor}/market"
                  params={{ flavor: flInfo.slug }}
                  preload="intent"
                  className="lf-rail-link"
                >
                  Market →
                </Link>
              </div>
              <div className="lf-rail-list">
                {marketMovers.slice(0, 5).map((mv) => {
                  const up = mv.deltaPct >= 0;
                  return (
                    <Link
                      key={mv.id}
                      to="/{-$flavor}/market"
                      params={{ flavor: flInfo.slug }}
                      search={{ q: mv.name, item: mv.id }}
                      preload="intent"
                      className="lf-rail-row"
                    >
                      <div
                        style={{
                          display: "flex",
                          alignItems: "center",
                          gap: 8,
                          minWidth: 0,
                        }}
                      >
                        <WowIcon
                          icon={mv.icon}
                          quality={mv.quality}
                          size={26}
                          alt={mv.name}
                        />
                        <div style={{ minWidth: 0 }}>
                          <div
                            className="lf-rail-row-title"
                            style={{ color: qualityHex(mv.quality) }}
                          >
                            {mv.name}
                          </div>
                          <div className="lf-rail-row-meta">
                            <CopperPrice copper={mv.priceCopper} />
                          </div>
                        </div>
                      </div>
                      <span
                        className={`lf-mover-delta ${up ? "up" : "down"}`}
                      >
                        {up ? "+" : ""}
                        {mv.deltaPct.toFixed(0)}%
                      </span>
                    </Link>
                  );
                })}
              </div>
            </div>
          )}

          {/* Module 3: Trending in Codex */}
          {codexHighlights.length > 0 && (
            <div className="lf-rail-module">
              <div className="lf-rail-header">
                <span className="lf-rail-kicker">Trending in Codex</span>
                <Link
                  to="/{-$flavor}/codex"
                  params={{ flavor: flInfo.slug }}
                  preload="intent"
                  className="lf-rail-link"
                >
                  Browse →
                </Link>
              </div>
              <div className="lf-rail-list">
                {codexHighlights.slice(0, 6).map((hit) => (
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
                    <div
                      className="lf-rail-row-title"
                      style={{
                        color:
                          hit.kind === "item"
                            ? qualityHex(hit.quality)
                            : "var(--web-ink)",
                      }}
                    >
                      {hit.kind === "item" ? (
                        <WowItemTrigger
                          itemId={hit.id}
                          flavor={hit.flavor || flavor}
                          showIcon
                          iconSize={22}
                          seed={{
                            name: hit.name,
                            quality: hit.quality,
                            icon: hit.icon,
                            itemLevel: hit.level,
                            reqLevel: hit.reqLevel,
                            typeLabel: hit.subtitle,
                            marketCopper: hit.marketCopper,
                          }}
                        >
                          <span style={{ color: qualityHex(hit.quality) }}>
                            {hit.name}
                          </span>
                        </WowItemTrigger>
                      ) : hit.kind === "spell" ? (
                        <WowSpellTrigger
                          spellId={hit.id}
                          flavor={hit.flavor || flavor}
                          showIcon
                          iconSize={22}
                          seedName={hit.name}
                          seedIcon={hit.icon}
                        >
                          <span>{hit.name}</span>
                        </WowSpellTrigger>
                      ) : (
                        hit.name
                      )}
                    </div>
                    <span className="lf-rail-row-meta">
                      {hit.kind.toUpperCase()}
                    </span>
                  </Link>
                ))}
              </div>
            </div>
          )}

          {/* Module 4: Recent Raid Logs (Zero Uploader BattleTags) */}
          <div className="lf-rail-module">
            <div className="lf-rail-header">
              <span className="lf-rail-kicker">Recent Raid Logs</span>
              <Link
                to="/{-$flavor}/logs"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-link"
              >
                Rankings →
              </Link>
            </div>
            {recentReports.length === 0 ? (
              <div>
                <p className="meta" style={{ margin: 0, lineHeight: 1.5 }}>
                  Track boss kills, deaths, and parses with public, guild, or
                  private combat logs.
                </p>
                <Link
                  to="/{-$flavor}/logs"
                  params={{ flavor: flInfo.slug }}
                  preload="intent"
                  className="lf-rail-empty-cta"
                >
                  Open Raid Logs →
                </Link>
              </div>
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
                    <div style={{ minWidth: 0 }}>
                      <div className="lf-rail-row-title">{rep.title}</div>
                      <div className="lf-rail-row-meta">
                        {rep.zoneName} · {rep.realm}
                      </div>
                    </div>
                    <span className="lf-rail-row-meta">
                      {rep.bossKills} {rep.bossKills === 1 ? "kill" : "kills"}
                    </span>
                  </Link>
                ))}
              </div>
            )}
          </div>

          {/* Module 5: Popular Packs (Zero Uploader BattleTags) */}
          {topPacks.length > 0 && (
            <div className="lf-rail-module">
              <div className="lf-rail-header">
                <span className="lf-rail-kicker">Popular Packs</span>
                <Link
                  to="/{-$flavor}/packs"
                  params={{ flavor: flInfo.slug }}
                  preload="intent"
                  className="lf-rail-link"
                >
                  All Packs →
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
                    <div style={{ minWidth: 0 }}>
                      <div className="lf-rail-row-title">{p.name}</div>
                      <div className="lf-rail-row-meta">
                        {p.kind === "addon" ? "Addon Stack" : "Leveling Route"} ·
                        v{p.version}
                      </div>
                    </div>
                    <span className="lf-rail-row-meta">{p.downloads} dl</span>
                  </Link>
                ))}
              </div>
            </div>
          )}
        </aside>
      </div>
    </div>
  );
}
