import { Link, useNavigate } from "@tanstack/react-router";
import { useEffect, useMemo, useState, type FormEvent } from "react";
import { ExternalLinkIcon, SearchIcon } from "../icons";
import { sharedClient } from "./client";
import { flavorToSlug, getFlavorInfo, normalizeGameFlavor } from "./flavors";
import type {
  CodexSearchHit,
  LogReportListItem,
  NewsPostSummary,
  WebCommunityPackSummary,
} from "./types";
import { qualityHex } from "./ui";
import { WowItemTrigger, WowSpellTrigger } from "./WowTooltip";

export interface WebNewsHomeInitialData {
  flavor: string;
  posts: NewsPostSummary[];
  codexHighlights: CodexSearchHit[];
  recentReports: LogReportListItem[];
  topPacks: WebCommunityPackSummary[];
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

export function WebNewsHomeView(props: {
  activeFlavor: string;
  initialData: WebNewsHomeInitialData;
}) {
  const flavor = normalizeGameFlavor(
    props.activeFlavor || props.initialData.flavor,
  );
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
  const [railCodexQuery, setRailCodexQuery] = useState<string>("");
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

  const filteredPosts = useMemo(() => {
    const q = newsFilter.trim().toLowerCase();
    return posts.filter((p) => {
      if (
        activeBadge !== "all" &&
        p.badge.toLowerCase() !== activeBadge.toLowerCase()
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
  }, [posts, activeBadge, newsFilter]);

  const leadPost = filteredPosts[0] ?? null;
  const wirePosts = filteredPosts.slice(1);

  function handleRailCodexSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    void navigate({
      to: "/{-$flavor}/codex",
      params: { flavor: flavorToSlug(flavor) },
      search: railCodexQuery.trim() ? { q: railCodexQuery.trim() } : {},
    });
  }

  return (
    <div className="lf-news-page">
      {/* Edition Context Strip */}
      <div className="lf-ed-subbar">
        <div className="lf-ed-edition-title">
          <span className="lf-ed-kicker">Official Blue Tracker</span>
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
              placeholder="Filter dispatches…"
              value={newsFilter}
              onChange={(e) => setNewsFilter(e.currentTarget.value)}
            />
          </div>
        </div>
      </div>

      {/* Asymmetric 2-Column Editorial & Reference Grid */}
      <div className="lf-news-layout">
        {/* Primary Column: Lead Dispatch + Chronological Blue Wire */}
        <div className="lf-news-main">
          {loadingFlavor ? (
            <div style={{ padding: "24px 0", color: "var(--web-ink-muted)" }}>
              Loading {flInfo.label} dispatches…
            </div>
          ) : !leadPost ? (
            <div style={{ padding: "32px 0" }}>
              <h3 style={{ margin: "0 0 6px", fontSize: "16px" }}>
                No dispatches match the active filter
              </h3>
              <p className="meta" style={{ margin: 0 }}>
                Clear the search filter or switch editions in the masthead.
              </p>
            </div>
          ) : (
            <>
              {/* Lead Editorial Dispatch */}
              <article className="lf-ed-lead">
                <div className="lf-blue-meta-top">
                  <span
                    className={`lf-blue-badge ${badgeClassName(leadPost.badge)}`}
                  >
                    {leadPost.badge}
                  </span>
                  <span className="lf-blue-cat">{leadPost.categoryLabel}</span>
                  <span className="lf-blue-time">
                    {fmtWireDate(leadPost.publishedAt)}
                  </span>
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
                      Read Dispatch →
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

              {/* Chronological Rule-Separated Blue Wire */}
              <div className="lf-ed-wire">
                {wirePosts.map((post) => (
                  <article key={post.postId} className="lf-ed-wire-item">
                    <div className="lf-ed-wire-aside">
                      <span className="lf-ed-wire-date">
                        {fmtWireDate(post.publishedAt)}
                      </span>
                      <span
                        className={`lf-blue-badge ${badgeClassName(post.badge)}`}
                      >
                        {post.badge}
                      </span>
                    </div>

                    <div className="lf-ed-wire-body">
                      <h3 className="lf-ed-wire-title">
                        <Link
                          to="/{-$flavor}/news/$slug"
                          params={{ flavor: flInfo.slug, slug: post.slug }}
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
                          params={{ flavor: flInfo.slug, slug: post.slug }}
                          preload="intent"
                          className="lf-ed-wire-more"
                        >
                          Full post →
                        </Link>
                      </div>
                    </div>
                  </article>
                ))}
              </div>
            </>
          )}
        </div>

        {/* Right Architectural Reference Rail */}
        <aside className="lf-news-rail">
          {/* Module 1: Codex Encyclopedia Lookup & Section Matrix */}
          <div className="lf-rail-module">
            <div className="lf-rail-header">
              <span className="lf-rail-kicker">
                {flInfo.shortLabel} Codex Reference
              </span>
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-link"
              >
                Full Index →
              </Link>
            </div>

            <form className="lf-rail-search" onSubmit={handleRailCodexSubmit}>
              <input
                type="text"
                placeholder="Item, spell, quest, NPC, or #ID…"
                value={railCodexQuery}
                onChange={(e) => setRailCodexQuery(e.currentTarget.value)}
              />
              <button type="submit">Find</button>
            </form>

            <div className="lf-rail-index-grid">
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>Items &amp; Loot</span>
                <span className="lf-footer-meta">→</span>
              </Link>
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>Quests &amp; Chains</span>
                <span className="lf-footer-meta">→</span>
              </Link>
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>NPCs &amp; Spawns</span>
                <span className="lf-footer-meta">→</span>
              </Link>
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>Spells &amp; Ranks</span>
                <span className="lf-footer-meta">→</span>
              </Link>
              <Link
                to="/{-$flavor}/market"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>AH Market</span>
                <span className="lf-footer-meta">→</span>
              </Link>
              <Link
                to="/{-$flavor}/logs"
                params={{ flavor: flInfo.slug }}
                preload="intent"
                className="lf-rail-index-cell"
              >
                <span>Raid Logs</span>
                <span className="lf-footer-meta">→</span>
              </Link>
            </div>
          </div>

          {/* Module 2: Verified Codex Entries */}
          {codexHighlights.length > 0 && (
            <div className="lf-rail-module">
              <div className="lf-rail-header">
                <span className="lf-rail-kicker">Latest Indexed Entries</span>
                <Link
                  to="/{-$flavor}/codex"
                  params={{ flavor: flInfo.slug }}
                  preload="intent"
                  className="lf-rail-link"
                >
                  Browse
                </Link>
              </div>
              <div className="lf-rail-list">
                {codexHighlights.slice(0, 8).map((hit) => (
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
                      {hit.kind.toUpperCase()} #{hit.id}
                    </span>
                  </Link>
                ))}
              </div>
            </div>
          )}

          {/* Module 3: Public Raid Reports (Zero Uploader BattleTags) */}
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
              <p className="meta" style={{ margin: 0, lineHeight: 1.5 }}>
                Analyze boss kills, deaths, auras, and Raid Coach timelines with
                public, guild, or private log reports.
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

          {/* Module 4: Community Packs (Zero Uploader BattleTags) */}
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
                    <div>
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
