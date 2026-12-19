import { useEffect, useState } from "preact/hooks";
import {
  BarChartIcon,
  BrandMark,
  CheckIcon,
  CopyIcon,
  DownloadIcon,
  ExternalLinkIcon,
  GlobeIcon,
  GridIcon,
  PackageIcon,
  SearchIcon,
  TrendingUpIcon,
  UploadIcon,
  UserIcon,
} from "../icons";
import { sharedClient } from "./client";
import type {
  LogReportListItem,
  SharedAuthSession,
  WebCommunityPackSummary,
  WebMarketUploadEntry,
  WebPlatformSummary,
} from "./types";

const LATEST_RELEASE_URL =
  "https://github.com/jruhland/liteforge/releases/latest";
const APT_INSTALL_CMD =
  'echo "deb [trusted=yes] https://jruhland.github.io/liteforge/apt ./" | sudo tee /etc/apt/sources.list.d/liteforge.list && sudo apt update && sudo apt install liteforge';

function fmtCompactNum(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 10_000) return `${(n / 1_000).toFixed(1)}k`;
  return n.toLocaleString();
}

function fmtAgo(unixSec: number): string {
  if (!unixSec) return "";
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSec);
  if (diff < 60) return "just now";
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}

export interface WebOverviewViewProps {
  webSession: SharedAuthSession | null;
  onNavigateSection: (
    section: "addons" | "db" | "logs" | "market" | "uploads" | "packs",
    opts?: {
      query?: string;
      reportCode?: string;
      realm?: string;
    },
  ) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

export function WebOverviewView(props: WebOverviewViewProps) {
  const [summary, setSummary] = useState<WebPlatformSummary | null>(null);
  const [recentReports, setRecentReports] = useState<LogReportListItem[]>([]);
  const [recentUploads, setRecentUploads] = useState<WebMarketUploadEntry[]>(
    [],
  );
  const [topPacks, setTopPacks] = useState<WebCommunityPackSummary[]>([]);
  const [heroSearch, setHeroSearch] = useState("");
  const [searchTarget, setSearchTarget] = useState<"db" | "addons">("db");
  const [copiedApt, setCopiedApt] = useState(false);

  useEffect(() => {
    void sharedClient
      .getPlatformSummary()
      .then(setSummary)
      .catch(() => {});
    void sharedClient
      .listLogReports({ limit: 5 })
      .then(setRecentReports)
      .catch(() => {});
    void sharedClient
      .listMarketUploads(6)
      .then(setRecentUploads)
      .catch(() => {});
    void sharedClient
      .listCommunityPacks({ sort: "popular" })
      .then((res) => setTopPacks(res.packs.slice(0, 5)))
      .catch(() => {});
  }, []);

  return (
    <div class="lf-codex-wrap">
      <div class="stage-body lf-codex-body">
        {/* UNIFIED HERO & DESKTOP APP DOWNLOAD HUB */}
        <div class="lf-section-card lf-web-hero-card">
          <div class="lf-web-hero-top">
            <div style={{ flex: 1, minWidth: "280px" }}>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: "10px",
                  marginBottom: "10px",
                  flexWrap: "wrap",
                }}
              >
                <BrandMark />
                <span class="lf-codex-chip forever">
                  Open Source • Ad-Free • ~6 MB Native Desktop + Cloud Web
                </span>
              </div>
              <h1 style={{ margin: "0 0 10px", fontSize: "26px", lineHeight: 1.2 }}>
                LiteForge — Unified WoW Addon Manager, Cloud Logs, Codex &amp;
                Market
              </h1>
              <p
                class="meta"
                style={{
                  margin: "0 0 16px",
                  fontSize: "14px",
                  lineHeight: 1.55,
                  maxWidth: "700px",
                }}
              >
                One lightweight Rust + Tauri desktop app and open cloud platform
                for <strong>WoW Forever</strong>, <strong>Classic</strong>, and{" "}
                <strong>Retail</strong>: multi-source addon management, in-game
                1–60 leveling HUD, cloud raw combat logs &amp; Raid Coach,
                crowdsourced Codex database, and live Auctionator OHLC market
                data.
              </p>

              {/* Unified Search Bar */}
              <form
                class="lf-hero-search-row"
                onSubmit={(e) => {
                  e.preventDefault();
                  props.onNavigateSection(searchTarget, {
                    query: heroSearch.trim(),
                  });
                }}
              >
                <div class="lf-kind-pills">
                  <button
                    type="button"
                    class={searchTarget === "db" ? "active" : ""}
                    onClick={() => setSearchTarget("db")}
                  >
                    Codex DB
                  </button>
                  <button
                    type="button"
                    class={searchTarget === "addons" ? "active" : ""}
                    onClick={() => setSearchTarget("addons")}
                  >
                    Addons
                  </button>
                </div>
                <div class="search-box" style={{ flex: 1, minWidth: "220px" }}>
                  <SearchIcon />
                  <input
                    type="text"
                    placeholder={
                      searchTarget === "db"
                        ? "Search items, tooltip stats, spells, quests, NPCs & nodes (e.g. Spell Hit, Frostbolt, Hyjal)..."
                        : "Search WoW Forever, Classic & Retail addons (e.g. Questie, Plater, BigWigs)..."
                    }
                    value={heroSearch}
                    onInput={(e) => setHeroSearch(e.currentTarget.value)}
                  />
                </div>
                <button type="submit" class="primary">
                  <span>Explore</span>
                </button>
              </form>
            </div>

            {/* Desktop App Download Box */}
            <div class="lf-desktop-download-card">
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  gap: "8px",
                  marginBottom: "8px",
                }}
              >
                <strong>LiteForge Desktop App</strong>
                <span class="lf-codex-chip live">Tauri v2</span>
              </div>
              <p class="meta" style={{ margin: "0 0 12px", fontSize: "12.5px" }}>
                Auto-detects <code>__forever__</code>, <code>_classic_</code>{" "}
                &amp; <code>_retail_</code>, installs{" "}
                <code>LiteForgeCompanion</code>, syncs Auctionator &amp; Codex
                passively, and uploads &amp; archives{" "}
                <code>WoWCombatLog.txt</code>.
              </p>
              <div
                style={{
                  display: "flex",
                  flexDirection: "column",
                  gap: "7px",
                }}
              >
                <a
                  href={LATEST_RELEASE_URL}
                  target="_blank"
                  rel="noopener noreferrer"
                  class="lf-file-upload-btn primary"
                  style={{ justifyContent: "center", textDecoration: "none" }}
                >
                  <DownloadIcon />
                  <span>Download for macOS / Windows / Linux</span>
                  <ExternalLinkIcon />
                </a>

                <a
                  href="https://github.com/jruhland/liteforge/releases/latest/download/LiteForgeCompanion.zip"
                  target="_blank"
                  rel="noopener noreferrer"
                  class="lf-mini-btn"
                  style={{ justifyContent: "center", textDecoration: "none" }}
                  title="Direct download of the modular LiteForge Companion WoW addon suite (Core + Codex Collector + Leveling Guide HUD + Tradeskill Cooldowns)"
                >
                  <PackageIcon />
                  <span>Download Companion Addon Suite (.zip)</span>
                </a>

                <button
                  type="button"
                  class="lf-mini-btn"
                  style={{ justifyContent: "center" }}
                  onClick={() => {
                    if (typeof navigator !== "undefined" && navigator.clipboard) {
                      void navigator.clipboard.writeText(APT_INSTALL_CMD);
                    }
                    setCopiedApt(true);
                    setTimeout(() => setCopiedApt(false), 2200);
                    props.showToast?.("Copied Debian/Ubuntu APT install command!");
                  }}
                >
                  {copiedApt ? <CheckIcon /> : <CopyIcon />}
                  <span>
                    {copiedApt
                      ? "Copied Ubuntu/Debian APT Command"
                      : "Copy Debian / Ubuntu APT Install"}
                  </span>
                </button>

                {!props.webSession && (
                  <a
                    href={sharedClient.getWebServerLoginUrl("/")}
                    class="lf-mini-btn"
                    style={{ justifyContent: "center", textDecoration: "none" }}
                  >
                    <UserIcon />
                    <span>Sign in with Blizzard Battle.net</span>
                  </a>
                )}
              </div>
            </div>
          </div>

          {/* Live Platform Telemetry Strip */}
          {summary && (
            <div class="lf-kpi-row" style={{ marginTop: "16px" }}>
              <div
                class="lf-kpi-box clickable"
                onClick={() => props.onNavigateSection("db")}
              >
                <span class="meta">Codex Entities</span>
                <strong>
                  {fmtCompactNum(
                    summary.codexItems +
                      summary.codexQuests +
                      summary.codexNpcs +
                      (summary.codexObjects ?? 0) +
                      (summary.codexSpells ?? 0),
                  )}
                </strong>
              </div>
              <div
                class="lf-kpi-box clickable"
                onClick={() => props.onNavigateSection("addons")}
              >
                <span class="meta">Addon Providers</span>
                <strong>CF · GH · WoWI · TukUI</strong>
              </div>
              <div
                class="lf-kpi-box clickable"
                onClick={() => props.onNavigateSection("logs")}
              >
                <span class="meta">Cloud Raid Reports</span>
                <strong>
                  {summary.reports.toLocaleString()} ({summary.bossKills} Kills)
                </strong>
              </div>
              <div
                class="lf-kpi-box clickable"
                onClick={() => props.onNavigateSection("market")}
              >
                <span class="meta">AH OHLC Candles</span>
                <strong>
                  {fmtCompactNum(summary.candles)} ({summary.realms} Realms)
                </strong>
              </div>
              <div
                class="lf-kpi-box clickable"
                onClick={() => props.onNavigateSection("uploads")}
              >
                <span class="meta">AH Scan Uploads</span>
                <strong>{summary.uploads.toLocaleString()}</strong>
              </div>
              <div
                class="lf-kpi-box clickable"
                onClick={() => props.onNavigateSection("packs")}
              >
                <span class="meta">Community Packs</span>
                <strong>{summary.packs.toLocaleString()}</strong>
              </div>
            </div>
          )}
        </div>

        {/* PILLAR NAVIGATION CARDS */}
        <div class="lf-overview-pillars">
          <div
            class="lf-section-card clickable"
            onClick={() => props.onNavigateSection("addons")}
          >
            <div class="lf-coach-title">
              <GridIcon />
              <strong>Multi-Source Addon Catalog</strong>
            </div>
            <p class="meta" style={{ margin: "6px 0 0", lineHeight: 1.45 }}>
              Browse CurseForge, GitHub &amp; TukUI/ElvUI addons for Forever,
              Classic &amp; Retail with 1-click <code>liteforge://</code>{" "}
              desktop install.
            </p>
          </div>

          <div
            class="lf-section-card clickable"
            onClick={() => props.onNavigateSection("db")}
          >
            <div class="lf-coach-title">
              <GlobeIcon />
              <strong>Crowdsourced Codex DB</strong>
            </div>
            <p class="meta" style={{ margin: "6px 0 0", lineHeight: 1.45 }}>
              Live server-stored items, tooltip stats, spells, quests, multi-pin
              NPC &amp; node spawn maps, real drop rates, live AH prices &amp;
              Battle.net comments.
            </p>
          </div>

          <div
            class="lf-section-card clickable"
            onClick={() => props.onNavigateSection("logs")}
          >
            <div class="lf-coach-title">
              <BarChartIcon />
              <strong>Cloud Combat Logs &amp; Coach</strong>
            </div>
            <p class="meta" style={{ margin: "6px 0 0", lineHeight: 1.45 }}>
              Upload raw <code>WoWCombatLog.txt</code> for boss parses, 12s
              death recaps, Raw CLEU Events Explorer &amp; automated Raid Coach.
            </p>
          </div>

          <div
            class="lf-section-card clickable"
            onClick={() => props.onNavigateSection("market")}
          >
            <div class="lf-coach-title">
              <TrendingUpIcon />
              <strong>AH Market &amp; Live Uploads</strong>
            </div>
            <p class="meta" style={{ margin: "6px 0 0", lineHeight: 1.45 }}>
              30-day OHLC candlestick charts and real-time community Auctionator
              scan upload feed across every active realm.
            </p>
          </div>
        </div>

        {/* LIVE ACTIVITY FEEDS (LOGS + AH UPLOADS + COMMUNITY PACKS) */}
        <div class="lf-summary-columns" style={{ marginTop: "14px" }}>
          {/* Feed 1: Recent Cloud Raid Reports */}
          <div class="lf-section-card">
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                marginBottom: "10px",
              }}
            >
              <h3
                style={{
                  margin: 0,
                  display: "flex",
                  alignItems: "center",
                  gap: "7px",
                }}
              >
                <BarChartIcon />
                <span>Recent Combat Logs</span>
              </h3>
              <button
                type="button"
                class="lf-mini-btn"
                onClick={() => props.onNavigateSection("logs")}
              >
                <span>Upload / View All →</span>
              </button>
            </div>
            {recentReports.length === 0 ? (
              <div class="meta" style={{ padding: "12px 0" }}>
                No raid reports uploaded yet—upload your first{" "}
                <code>WoWCombatLog.txt</code> in Combat Logs!
              </div>
            ) : (
              <div class="lf-mini-bars">
                {recentReports.map((r) => (
                  <div
                    key={r.code}
                    class="lf-mini-bar-row clickable"
                    onClick={() =>
                      props.onNavigateSection("logs", { reportCode: r.code })
                    }
                  >
                    <div>
                      <strong>{r.title}</strong>{" "}
                      <span class="lf-codex-chip forever">{r.zoneName}</span>
                      <div class="meta">
                        {r.bossKills} Kills • {r.playerCount} Raiders • by{" "}
                        {r.authorName}
                      </div>
                    </div>
                    <span class="meta">{fmtAgo(r.createdAt)}</span>
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Feed 2: Live Auction House Scan Uploads */}
          <div class="lf-section-card">
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                marginBottom: "10px",
              }}
            >
              <h3
                style={{
                  margin: 0,
                  display: "flex",
                  alignItems: "center",
                  gap: "7px",
                }}
              >
                <UploadIcon />
                <span>Live AH Scan Uploads</span>
              </h3>
              <button
                type="button"
                class="lf-mini-btn"
                onClick={() => props.onNavigateSection("uploads")}
              >
                <span>All Uploads →</span>
              </button>
            </div>
            {recentUploads.length === 0 ? (
              <div class="meta" style={{ padding: "12px 0" }}>
                No Auctionator scans uploaded yet.
              </div>
            ) : (
              <div class="lf-mini-bars">
                {recentUploads.map((u) => (
                  <div
                    key={u.id}
                    class="lf-mini-bar-row clickable"
                    onClick={() =>
                      props.onNavigateSection("market", { realm: u.realm })
                    }
                  >
                    <div>
                      <strong>{u.realm}</strong>{" "}
                      <span class="lf-codex-chip">{u.flavor}</span>
                      <div class="meta">
                        by <strong>{u.uploader}</strong> •{" "}
                        <span style={{ color: "#34d399" }}>
                          {u.itemCount.toLocaleString()} items
                        </span>
                      </div>
                    </div>
                    <span class="meta">{fmtAgo(u.uploadedAt)}</span>
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Feed 3: Community Leveling & Addon Packs */}
          <div class="lf-section-card">
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                marginBottom: "10px",
              }}
            >
              <h3
                style={{
                  margin: 0,
                  display: "flex",
                  alignItems: "center",
                  gap: "7px",
                }}
              >
                <PackageIcon />
                <span>Community Packs</span>
              </h3>
              <button
                type="button"
                class="lf-mini-btn"
                onClick={() => props.onNavigateSection("packs")}
              >
                <span>Browse Packs →</span>
              </button>
            </div>
            {topPacks.length === 0 ? (
              <div class="meta" style={{ padding: "12px 0" }}>
                Sign in with Battle.net in LiteForge Desktop to publish custom
                1–60 Leveling Guides &amp; Addon Packs!
              </div>
            ) : (
              <div class="lf-mini-bars">
                {topPacks.map((p) => (
                  <div
                    key={p.id}
                    class="lf-mini-bar-row clickable"
                    onClick={() => props.onNavigateSection("packs")}
                  >
                    <div>
                      <span
                        class={`lf-kind-tag ${p.kind === "leveling" ? "quest" : "item"}`}
                        style={{ marginRight: "6px" }}
                      >
                        {p.kind === "leveling" ? "GUIDE" : "ADDONS"}
                      </span>
                      <strong>{p.name}</strong>
                      <div class="meta">
                        by {p.authorName} • {p.downloads} pulls
                      </div>
                    </div>
                    <span class="meta">v{p.version}</span>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
