import { useEffect, useMemo, useState } from "react";
import { api } from "../lib/api";
import {
  BarChartIcon,
  CheckIcon,
  CopyIcon,
  ExternalLinkIcon,
  HelpCircleIcon,
  RefreshIcon,
  SearchIcon,
  TrendingUpIcon,
} from "@liteforge/ui/components/icons";
import { LogsView } from "@liteforge/ui/components/logs-view";
import type {
  AppConfig,
  WclAuthStatus,
  WclCharacterProfile,
  WclPullAnalysis,
  WclReportAnalysis,
  WowClient,
  WowFlavor,
  WtfCharacter,
} from "../lib/types";

const CALLBACK_URL = "https://www.localhost";

export function wclParseColor(pct: number | null | undefined): string {
  if (pct == null || Number.isNaN(pct)) return "#71717a";
  if (pct >= 100) return "#e5cc80";
  if (pct >= 99) return "#e268a8";
  if (pct >= 95) return "#ff8000";
  if (pct >= 75) return "#a335ee";
  if (pct >= 50) return "#0070ff";
  if (pct >= 25) return "#1eff00";
  return "#9d9d9d";
}

function classColor(cls: string): string {
  switch (cls.replace(/\s+/g, "").toUpperCase()) {
    case "WARRIOR":
      return "#C69B6D";
    case "PALADIN":
      return "#F48CBA";
    case "HUNTER":
      return "#AAD372";
    case "ROGUE":
      return "#FFF468";
    case "PRIEST":
      return "#FFFFFF";
    case "DEATHKNIGHT":
      return "#C41E3A";
    case "SHAMAN":
      return "#0070DD";
    case "MAGE":
      return "#3FC7EB";
    case "WARLOCK":
      return "#8788EE";
    case "MONK":
      return "#00FF98";
    case "DRUID":
      return "#FF7C0A";
    case "DEMONHUNTER":
      return "#A330C9";
    case "EVOKER":
      return "#33937F";
    default:
      return "#a5b4fc";
  }
}

function wclBaseUrlForFlavor(flavor: WowFlavor): string {
  switch (flavor) {
    case "forever":
      return "https://forever.warcraftlogs.com";
    case "classic_anniversary":
      return "https://fresh.warcraftlogs.com";
    case "classic_era":
      return "https://vanilla.warcraftlogs.com";
    case "classic":
    case "classic_ptr":
      return "https://classic.warcraftlogs.com";
    default:
      return "https://www.warcraftlogs.com";
  }
}

function formatDuration(sec: number): string {
  const s = Math.max(0, Math.round(sec));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${rem < 10 ? "0" : ""}${rem}`;
}

function formatShortDate(ms: number): string {
  if (!ms) return "";
  return new Date(ms).toLocaleDateString([], {
    month: "short",
    day: "numeric",
  });
}

export type HelpTab = "api" | "logging" | "claim" | "coaching";

interface ParsesViewProps {
  activeClient: WowClient;
  config: AppConfig | null;
  liteforgeUserId?: number | null;
  onRequestLogin?: (afterLogin?: () => void) => void;
  onConfigUpdated: () => Promise<void>;
  onJumpToMarket: (searchQuery: string) => void;
  showToast: (msg: string, isError?: boolean) => void;
  externalHelpOpen?: boolean;
  onExternalHelpHandled?: () => void;
}

export function ParsesView({
  activeClient,
  config,
  liteforgeUserId,
  onRequestLogin,
  onConfigUpdated,
  onJumpToMarket,
  showToast,
  externalHelpOpen,
  onExternalHelpHandled,
}: ParsesViewProps) {
  const [providerTab, setProviderTab] = useState<"native" | "wcl">("native");
  const [mode, setMode] = useState<"report" | "character">("report");
  const [authStatus, setAuthStatus] = useState<WclAuthStatus | null>(null);
  const [verifyingAuth, setVerifyingAuth] = useState(false);
  const [clientIdInput, setClientIdInput] = useState(
    config?.wclClientId ?? "",
  );
  const [clientSecretInput, setClientSecretInput] = useState(
    config?.wclClientSecret ?? "",
  );
  const [copiedCallback, setCopiedCallback] = useState(false);

  const [showHelpModal, setShowHelpModal] = useState(false);
  const [helpTab, setHelpTab] = useState<HelpTab>("api");

  const [wtfChars, setWtfChars] = useState<WtfCharacter[]>([]);
  const [preferredPlayer, setPreferredPlayer] = useState<string>("");

  // Report Coach state
  const [reportInput, setReportInput] = useState("");
  const [loadingReport, setLoadingReport] = useState(false);
  const [reportError, setReportError] = useState<string | null>(null);
  const [reportData, setReportData] = useState<WclReportAnalysis | null>(null);
  const [pullFilter, setPullFilter] = useState<"all" | "kills" | "wipes">(
    "all",
  );
  const [expandedFightId, setExpandedFightId] = useState<number | null>(null);

  // Character Scorecard state
  const [charNameInput, setCharNameInput] = useState("");
  const [charRealmInput, setCharRealmInput] = useState("");
  const [charRegionInput, setCharRegionInput] = useState("us");
  const [selectedCharId, setSelectedCharId] = useState<number | null>(null);
  const [selectedZoneId, setSelectedZoneId] = useState<number | null>(null);
  const [loadingProfile, setLoadingProfile] = useState(false);
  const [profileError, setProfileError] = useState<string | null>(null);
  const [profile, setProfile] = useState<WclCharacterProfile | null>(null);

  useEffect(() => {
    setClientIdInput(config?.wclClientId ?? "");
    setClientSecretInput(config?.wclClientSecret ?? "");
  }, [config?.wclClientId, config?.wclClientSecret]);

  useEffect(() => {
    if (externalHelpOpen) {
      setProviderTab("wcl");
      setHelpTab("api");
      setShowHelpModal(true);
      onExternalHelpHandled?.();
    }
  }, [externalHelpOpen]);

  // Close help modal on Escape
  useEffect(() => {
    if (!showHelpModal) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        setShowHelpModal(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [showHelpModal]);

  // Load auth status & discover local WTF characters when client changes
  useEffect(() => {
    let cancelled = false;
    setProfile(null);
    setProfileError(null);
    setSelectedZoneId(null);

    void (async () => {
      try {
        const [status, chars] = await Promise.all([
          api.getWclAuthStatus(activeClient.flavor, true),
          api.discoverWtfCharacters(activeClient),
        ]);
        if (cancelled) return;
        setAuthStatus(status);
        setWtfChars(chars);
        if (chars.length > 0) {
          const first = chars[0];
          setPreferredPlayer((prev) => prev || first.name);
          setCharNameInput((prev) => prev || first.name);
          setCharRealmInput((prev) => prev || first.realm);
          setSelectedCharId(first.wclCharacterId ?? null);
        }
      } catch (err) {
        if (!cancelled) {
          setAuthStatus({
            configured: false,
            source: "none",
            clientIdPreview: null,
            verified: false,
            limitPerHour: null,
            pointsSpentThisHour: null,
            pointsResetInSec: null,
            error: String(err),
          });
        }
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [activeClient.id]);

  // Auto-load Character Scorecard when switching to "character" tab if we have a linked character ID
  useEffect(() => {
    if (
      mode === "character" &&
      authStatus?.configured &&
      !profile &&
      !loadingProfile &&
      !profileError
    ) {
      const linked = wtfChars.find((c) => c.wclCharacterId != null);
      if (linked) {
        void handleLoadCharacter({
          characterId: linked.wclCharacterId,
          name: linked.name,
          realm: linked.realm,
        });
      }
    }
  }, [mode, authStatus?.configured, wtfChars]);

  async function handleCopyCallback() {
    try {
      await navigator.clipboard.writeText(CALLBACK_URL);
      setCopiedCallback(true);
      setTimeout(() => setCopiedCallback(false), 2000);
    } catch {
      showToast(`Copy manually: ${CALLBACK_URL}`);
    }
  }

  async function handleSaveCredentials() {
    if (!clientIdInput.trim() || !clientSecretInput.trim()) {
      showToast("Paste both your Client ID and Client Secret first.", true);
      return;
    }
    setVerifyingAuth(true);
    try {
      const status = await api.saveWclCredentials(
        clientIdInput.trim(),
        clientSecretInput.trim(),
        activeClient.flavor,
      );
      setAuthStatus(status);
      await onConfigUpdated();
      if (status.verified) {
        showToast("Connected to Warcraft Logs v2 API!");
      } else if (status.error) {
        showToast(status.error, true);
      }
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setVerifyingAuth(false);
    }
  }

  async function handleClearCredentials() {
    setVerifyingAuth(true);
    try {
      const status = await api.saveWclCredentials(
        null,
        null,
        activeClient.flavor,
      );
      setClientIdInput("");
      setClientSecretInput("");
      setAuthStatus(status);
      await onConfigUpdated();
      showToast("Cleared saved Warcraft Logs credentials.");
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setVerifyingAuth(false);
    }
  }

  async function handleAnalyzeReport(
    overrideInput?: string,
    overridePlayer?: string | null,
  ) {
    const targetUrl = (overrideInput ?? reportInput).trim();
    if (!targetUrl) {
      setReportError(
        "Paste a Warcraft Logs report URL or 16-character report code.",
      );
      return;
    }
    setLoadingReport(true);
    setReportError(null);
    try {
      const playerHint =
        overridePlayer !== undefined
          ? overridePlayer
          : preferredPlayer || null;
      const res = await api.analyzeWclReport(activeClient, targetUrl, playerHint);
      setReportData(res);
      setReportInput(targetUrl);
      setPreferredPlayer(res.selectedPlayer.name);
      // Default expand first kill (or first pull)
      const firstKill = res.pulls.find((p) => p.kill) ?? res.pulls[0];
      setExpandedFightId(firstKill ? firstKill.fightId : null);
      await onConfigUpdated();
      // Refresh WTF character links in case a new WCL character ID was auto-discovered!
      const updatedChars = await api.discoverWtfCharacters(activeClient);
      setWtfChars(updatedChars);
    } catch (err) {
      setReportError(String(err).replace(/^Error:\s*/i, ""));
    } finally {
      setLoadingReport(false);
    }
  }

  async function handleLoadCharacter(opts?: {
    characterId?: number | null;
    name?: string;
    realm?: string;
    region?: string;
    zoneId?: number | null;
  }) {
    const cid =
      opts?.characterId !== undefined ? opts.characterId : selectedCharId;
    const nm = (opts?.name ?? charNameInput).trim();
    const rm = (opts?.realm ?? charRealmInput).trim();
    const rg = (opts?.region ?? charRegionInput).trim() || "us";
    const zid = opts?.zoneId !== undefined ? opts.zoneId : selectedZoneId;

    if (!cid && !nm) {
      setProfileError(
        "Select a detected character or enter your character name / WCL character URL.",
      );
      return;
    }

    setLoadingProfile(true);
    setProfileError(null);
    try {
      const res = await api.fetchWclCharacterProfile(activeClient, {
        characterId: cid,
        name: nm || null,
        realm: rm || null,
        region: rg,
        zoneId: zid,
      });
      setProfile(res);
      setSelectedCharId(res.id);
      setCharNameInput(res.name);
      setCharRealmInput(res.serverName);
      setSelectedZoneId(res.zoneId);
      await onConfigUpdated();
      const updatedChars = await api.discoverWtfCharacters(activeClient);
      setWtfChars(updatedChars);
    } catch (err) {
      setProfileError(String(err).replace(/^Error:\s*/i, ""));
    } finally {
      setLoadingProfile(false);
    }
  }

  const filteredPulls = useMemo(() => {
    if (!reportData) return [];
    if (pullFilter === "kills") return reportData.pulls.filter((p) => p.kill);
    if (pullFilter === "wipes") return reportData.pulls.filter((p) => !p.kill);
    return reportData.pulls;
  }, [reportData, pullFilter]);

  const savedReports = config?.wclRecentReports ?? [];
  const webBase = wclBaseUrlForFlavor(activeClient.flavor);
  const needsSetup = !authStatus?.configured || Boolean(authStatus?.error);

  const providerSwitcher = (
    <div className="lf-kind-pills">
      <button
        type="button"
        className={providerTab === "native" ? "active" : ""}
        onClick={() => setProviderTab("native")}
      >
        LiteForge Logs
      </button>
      <button
        type="button"
        className={providerTab === "wcl" ? "active" : ""}
        onClick={() => setProviderTab("wcl")}
      >
        External WCL Import
      </button>
    </div>
  );

  if (providerTab === "native") {
    return (
      <LogsView
        defaultFlavor={activeClient.flavor}
        activeDesktopClient={activeClient}
        knownCharacters={wtfChars.map((c) => ({
          name: c.name,
          realm: c.realm,
        }))}
        loggedInUserId={liteforgeUserId ?? null}
        onRequestLogin={onRequestLogin}
        onJumpToMarket={onJumpToMarket}
        headerRightExtra={providerSwitcher}
        showToast={showToast}
      />
    );
  }

  return (
    <>
      <div className="stage-header">
        <div className="stage-title-group">
          <div className="title-line">
            <h1 className="stage-title">External Warcraft Logs Import</h1>
            {authStatus?.configured && !authStatus.error ? (
              <span
                className="pill ok"
                title={
                  authStatus.limitPerHour
                    ? `Using ${authStatus.source === "env" ? "WCL_CLIENT_ID env var" : "saved credentials"} (${Math.round(authStatus.pointsSpentThisHour ?? 0)} / ${authStatus.limitPerHour} pts used this hour)`
                    : "Warcraft Logs v2 API connected"
                }
              >
                WCL Connected
                {authStatus.limitPerHour
                  ? ` • ${Math.max(0, authStatus.limitPerHour - Math.round(authStatus.pointsSpentThisHour ?? 0)).toLocaleString()} pts left`
                  : ""}
              </span>
            ) : (
              <span className="pill gold">Setup Required</span>
            )}
          </div>
          <div className="stage-subtitle">
            Import external Warcraft Logs v2 reports &amp; character profiles for{" "}
            <strong>{activeClient.name}</strong>
          </div>
        </div>

        <div className="header-actions">
          {providerSwitcher}
          {!needsSetup && (
            <div className="wcl-mode-tabs">
              <button
                className={mode === "report" ? "active" : ""}
                onClick={() => setMode("report")}
              >
                Report Coach
              </button>
              <button
                className={mode === "character" ? "active" : ""}
                onClick={() => setMode("character")}
              >
                Character Scorecard
              </button>
            </div>
          )}
          <button
            onClick={() => {
              setHelpTab(needsSetup ? "api" : "coaching");
              setShowHelpModal(true);
            }}
            title="Setup Guide, In-Game Logging & Character Claiming Help"
          >
            <HelpCircleIcon />
            <span>(?) Setup &amp; Guide</span>
          </button>
        </div>
      </div>

      <div className="stage-content">
        {needsSetup ? (
          <div className="wcl-ftux-card">
            <div className="wcl-ftux-head">
              <div className="wcl-ftux-icon">
                <BarChartIcon />
              </div>
              <div>
                <h3>Connect Warcraft Logs in 30 Seconds</h3>
                <p className="meta">
                  LiteForge queries Warcraft Logs’ official v2 GraphQL API
                  directly from your machine—giving you a private 3,600 pt/hr
                  quota, boss-by-boss 90%+ DPS targets, and live Top-10
                  benchmark comparisons.
                </p>
              </div>
            </div>

            {authStatus?.error && (
              <div className="wcl-alert danger">{authStatus.error}</div>
            )}

            <div className="wcl-steps-grid">
              <div className="wcl-step-box">
                <div className="wcl-step-num">Step 1</div>
                <h4>Create a Free WCL API Client</h4>
                <p className="meta">
                  Open Warcraft Logs’ API Clients page, click{" "}
                  <strong>Create Client</strong>, name it{" "}
                  <code>LiteForge</code>, and paste this required Redirect URL:
                </p>
                <div className="wcl-copy-box">
                  <code>{CALLBACK_URL}</code>
                  <button onClick={() => void handleCopyCallback()}>
                    {copiedCallback ? <CheckIcon /> : <CopyIcon />}
                    <span>{copiedCallback ? "Copied" : "Copy"}</span>
                  </button>
                </div>
                <div className="wcl-important-note">
                  Leave <strong>Public Client</strong> <u>unchecked</u> so WCL
                  gives you both a Client ID and Client Secret.
                </div>
                <button
                  onClick={() =>
                    void api.openExternal(
                      "https://www.warcraftlogs.com/api/clients",
                    )
                  }
                >
                  <ExternalLinkIcon />
                  <span>Open WCL API Clients</span>
                </button>
              </div>

              <div className="wcl-step-box">
                <div className="wcl-step-num">Step 2</div>
                <h4>Paste Client ID &amp; Secret</h4>
                <div className="field">
                  <label>Client ID</label>
                  <input
                    type="text"
                    placeholder="e.g. a1b2c3d4-e5f6-..."
                    value={clientIdInput}
                    onChange={(e) => setClientIdInput(e.currentTarget.value)}
                  />
                </div>
                <div className="field">
                  <label>Client Secret</label>
                  <input
                    type="password"
                    placeholder="Paste Client Secret"
                    value={clientSecretInput}
                    onChange={(e) => setClientSecretInput(e.currentTarget.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void handleSaveCredentials();
                    }}
                  />
                </div>
                <button
                  className="primary"
                  disabled={verifyingAuth}
                  onClick={() => void handleSaveCredentials()}
                >
                  <span>
                    {verifyingAuth ? "Verifying..." : "Verify & Connect"}
                  </span>
                </button>
              </div>

              <div className="wcl-step-box">
                <div className="wcl-step-num">Step 3</div>
                <h4>Log Raids &amp; Get Coached</h4>
                <ul className="wcl-checklist">
                  <li>
                    In WoW, enable{" "}
                    <strong>
                      System → Network → Advanced Combat Logging
                    </strong>{" "}
                    and type <code>/combatlog</code> in raids.
                  </li>
                  <li>
                    Paste <strong>any raid report link</strong> (even uploaded
                    by a guildmate!) to get your pull-by-pull diagnosis and
                    auto-link your character.
                  </li>
                  <li>
                    Jump straight from missing consumables to live{" "}
                    <strong>Market</strong> AH prices in 1 click.
                  </li>
                </ul>
                <button
                  onClick={() => {
                    setHelpTab("logging");
                    setShowHelpModal(true);
                  }}
                >
                  <HelpCircleIcon />
                  <span>Read Full Logging &amp; Claim Guide</span>
                </button>
              </div>
            </div>
          </div>
        ) : mode === "report" ? (
          <>
            {/* Report URL Analyzer Bar */}
            <div className="wcl-toolbar-card">
              <div className="wcl-search-row">
                <div className="wcl-url-input-wrap">
                  <SearchIcon />
                  <input
                    type="text"
                    placeholder={`Paste any WCL report URL or code (e.g. ${webBase}/reports/mRpPBynhgdXG84fk)`}
                    value={reportInput}
                    onChange={(e) => setReportInput(e.currentTarget.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void handleAnalyzeReport();
                    }}
                  />
                </div>
                <button
                  className="primary"
                  disabled={loadingReport}
                  onClick={() => void handleAnalyzeReport()}
                >
                  <TrendingUpIcon />
                  <span>
                    {loadingReport ? "Analyzing Pulls..." : "Analyze Raid"}
                  </span>
                </button>
              </div>

              {(wtfChars.length > 0 || savedReports.length > 0) && (
                <div className="wcl-chips-section">
                  {wtfChars.length > 0 && (
                    <div className="wcl-chip-row">
                      <span className="meta">Your Characters:</span>
                      {wtfChars.slice(0, 8).map((ch) => {
                        const active =
                          preferredPlayer.toLowerCase() ===
                          ch.name.toLowerCase();
                        return (
                          <button
                            key={`${ch.realm}:${ch.name}`}
                            className={`wcl-char-pill ${active ? "active" : ""}`}
                            onClick={() => {
                              setPreferredPlayer(ch.name);
                              if (
                                reportData &&
                                reportData.players.some(
                                  (p) =>
                                    p.name.toLowerCase() ===
                                    ch.name.toLowerCase(),
                                )
                              ) {
                                void handleAnalyzeReport(
                                  reportData.code,
                                  ch.name,
                                );
                              } else if (ch.wclCharacterId) {
                                setSelectedCharId(ch.wclCharacterId);
                                setCharNameInput(ch.name);
                                setCharRealmInput(ch.realm);
                                setMode("character");
                                void handleLoadCharacter({
                                  characterId: ch.wclCharacterId,
                                  name: ch.name,
                                  realm: ch.realm,
                                });
                              }
                            }}
                            title={
                              ch.wclCharacterId
                                ? `${ch.name} (${ch.realm}) — Linked to WCL #${ch.wclCharacterId}`
                                : `Detected in WTF/ (${ch.realm})`
                            }
                          >
                            <span
                              className="wcl-class-dot"
                              style={{ background: classColor(ch.classFile) }}
                            />
                            <span style={{ color: classColor(ch.classFile) }}>
                              {ch.name}
                            </span>
                            <span className="meta">{ch.realm}</span>
                          </button>
                        );
                      })}
                    </div>
                  )}

                  {savedReports.length > 0 && (
                    <div className="wcl-chip-row">
                      <span className="meta">Recent Reports:</span>
                      {savedReports.slice(0, 6).map((sr) => (
                        <button
                          key={sr.code}
                          className={`wcl-report-chip ${reportData?.code === sr.code ? "active" : ""}`}
                          onClick={() =>
                            void handleAnalyzeReport(
                              sr.webUrl || sr.code,
                              sr.playerName ?? undefined,
                            )
                          }
                        >
                          <strong>{sr.zoneName}</strong>
                          <span className="meta">
                            {sr.title !== sr.zoneName ? `${sr.title} • ` : ""}
                            {formatShortDate(sr.startTime)}
                          </span>
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>

            {reportError && <div className="wcl-alert danger">{reportError}</div>}

            {!reportData && !loadingReport && !reportError && (
              <div className="empty-card">
                <BarChartIcon />
                <h4>Paste a Raid Report to Diagnose Every Boss Pull</h4>
                <p>
                  LiteForge analyzes every boss kill and wipe (ignoring trash),
                  benchmarks you against <strong>Top-10 Same-Spec</strong> logs
                  at realistic kill times, calculates exact{" "}
                  <strong>90% / 95% / 99% DPS cutoffs</strong>, and gives you a
                  prioritized action plan.
                </p>
                <div className="title-line" style={{ justifyContent: "center" }}>
                  <button
                    onClick={() => {
                      setHelpTab("logging");
                      setShowHelpModal(true);
                    }}
                  >
                    <HelpCircleIcon />
                    <span>How to Record &amp; Upload Logs</span>
                  </button>
                  {wtfChars.some((c) => c.wclCharacterId != null) && (
                    <button
                      className="primary"
                      onClick={() => setMode("character")}
                    >
                      <span>View Character Scorecard</span>
                    </button>
                  )}
                </div>
              </div>
            )}

            {reportData && (
              <>
                {/* Report Summary Banner & Raid Player Switcher */}
                <div className="wcl-report-banner">
                  <div className="wcl-banner-top">
                    <div>
                      <div className="title-line">
                        <h3 style={{ margin: 0 }}>{reportData.zoneName}</h3>
                        <span className="pill">{reportData.title}</span>
                        <span className="meta">
                          {formatShortDate(reportData.startTime)} • Code{" "}
                          <code>{reportData.code}</code>
                        </span>
                      </div>
                      <div className="wcl-player-switcher">
                        <span className="meta">Analyzing Player:</span>
                        {reportData.players.map((pl) => {
                          const isSel = pl.id === reportData.selectedPlayer.id;
                          return (
                            <button
                              key={pl.id}
                              className={`wcl-char-pill ${isSel ? "active" : ""}`}
                              disabled={loadingReport}
                              onClick={() =>
                                void handleAnalyzeReport(
                                  reportData.webUrl,
                                  pl.name,
                                )
                              }
                            >
                              <span
                                style={{
                                  color: classColor(pl.className),
                                  fontWeight: isSel ? 700 : 500,
                                }}
                              >
                                {pl.name}
                              </span>
                              {pl.spec && <span className="meta">{pl.spec}</span>}
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    <div className="title-line">
                      {reportData.selectedPlayer.wclCharacterId && (
                        <button
                          onClick={() => {
                            setSelectedCharId(
                              reportData.selectedPlayer.wclCharacterId,
                            );
                            setCharNameInput(reportData.selectedPlayer.name);
                            setMode("character");
                            void handleLoadCharacter({
                              characterId:
                                reportData.selectedPlayer.wclCharacterId,
                              name: reportData.selectedPlayer.name,
                            });
                          }}
                        >
                          <span>Character Scorecard →</span>
                        </button>
                      )}
                      <button
                        onClick={() =>
                          void api.openExternal(reportData.webUrl)
                        }
                      >
                        <ExternalLinkIcon />
                        <span>Open on WCL</span>
                      </button>
                    </div>
                  </div>

                  <div className="wcl-kpi-grid">
                    <div className="wcl-kpi-box">
                      <span className="meta">Best Kill Parse</span>
                      <strong
                        style={{
                          color: wclParseColor(reportData.bestKillParse),
                          fontSize: "20px",
                        }}
                      >
                        {reportData.bestKillParse != null
                          ? `${Math.round(reportData.bestKillParse)}%`
                          : "—"}
                      </strong>
                    </div>
                    <div className="wcl-kpi-box">
                      <span className="meta">Avg Kill Parse</span>
                      <strong
                        style={{
                          color: wclParseColor(reportData.avgKillParse),
                          fontSize: "20px",
                        }}
                      >
                        {reportData.avgKillParse != null
                          ? `${reportData.avgKillParse.toFixed(1)}%`
                          : "—"}
                      </strong>
                    </div>
                    <div className="wcl-kpi-box">
                      <span className="meta">Boss Pulls (No Trash)</span>
                      <strong>
                        {reportData.killsCount} Kill
                        {reportData.killsCount === 1 ? "" : "s"} •{" "}
                        {reportData.wipesCount} Wipe
                        {reportData.wipesCount === 1 ? "" : "s"}
                      </strong>
                    </div>
                    <div className="wcl-kpi-box">
                      <span className="meta">Full Misses</span>
                      <strong
                        style={{
                          color:
                            reportData.totalMisses >= 6
                              ? "var(--warn)"
                              : "var(--text)",
                        }}
                      >
                        {reportData.totalMisses}
                      </strong>
                    </div>
                    <div className="wcl-kpi-box">
                      <span className="meta">Player Deaths</span>
                      <strong
                        style={{
                          color:
                            reportData.totalDeaths > 0
                              ? "var(--danger)"
                              : "var(--ok)",
                        }}
                      >
                        {reportData.totalDeaths}
                      </strong>
                    </div>
                  </div>
                </div>

                {/* Prioritized Action Plan to 90%+ */}
                <div className="wcl-section-header">
                  <h3>
                    Action Plan to 90%+ for{" "}
                    <span
                      style={{
                        color: classColor(reportData.selectedPlayer.className),
                      }}
                    >
                      {reportData.selectedPlayer.name}
                    </span>
                  </h3>
                  <span className="meta">
                    Benchmarked against live #1–#10{" "}
                    {reportData.selectedPlayer.spec ?? ""}{" "}
                    {reportData.selectedPlayer.className} logs
                  </span>
                </div>

                <div className="wcl-findings-list">
                  {reportData.findings.map((fd, idx) => (
                    <div
                      key={idx}
                      className={`wcl-finding-card sev-${fd.severity}`}
                    >
                      <div className="wcl-finding-head">
                        <div className="title-line">
                          <span className={`wcl-sev-pill ${fd.severity}`}>
                            {fd.severity === "high"
                              ? "High Impact"
                              : fd.severity === "medium"
                                ? "Medium Impact"
                                : "Strength"}
                          </span>
                          <span className="pill">{fd.category}</span>
                          <strong>{fd.title}</strong>
                        </div>
                        {fd.estimatedDpsGain && (
                          <span className="profit-pill pos">
                            {fd.estimatedDpsGain}
                          </span>
                        )}
                      </div>
                      <p className="wcl-finding-detail">{fd.detail}</p>
                      <div className="wcl-finding-action">
                        <strong>Fix:</strong> {fd.action}
                      </div>
                      {fd.marketSearchTerms.length > 0 && (
                        <div className="wcl-market-links">
                          <span className="meta">Check AH Prices in Market:</span>
                          {fd.marketSearchTerms.map((term) => (
                            <button
                              key={term}
                              className="wcl-market-btn"
                              onClick={() => onJumpToMarket(term)}
                            >
                              <TrendingUpIcon />
                              <span>{term} →</span>
                            </button>
                          ))}
                        </div>
                      )}
                    </div>
                  ))}
                </div>

                {/* Boss-by-Boss Pull Scorecard */}
                <div className="wcl-section-header" style={{ marginTop: "18px" }}>
                  <h3>Boss-by-Boss Pull Breakdown</h3>
                  <div className="wcl-mode-tabs">
                    <button
                      className={pullFilter === "all" ? "active" : ""}
                      onClick={() => setPullFilter("all")}
                    >
                      All ({reportData.pulls.length})
                    </button>
                    <button
                      className={pullFilter === "kills" ? "active" : ""}
                      onClick={() => setPullFilter("kills")}
                    >
                      Kills ({reportData.killsCount})
                    </button>
                    <button
                      className={pullFilter === "wipes" ? "active" : ""}
                      onClick={() => setPullFilter("wipes")}
                    >
                      Wipes ({reportData.wipesCount})
                    </button>
                  </div>
                </div>

                <div className="wcl-pulls-list">
                  {filteredPulls.map((pull) => (
                    <PullRowCard
                      key={pull.fightId}
                      pull={pull}
                      expanded={expandedFightId === pull.fightId}
                      onToggle={() =>
                        setExpandedFightId((prev) =>
                          prev === pull.fightId ? null : pull.fightId,
                        )
                      }
                      onJumpToMarket={onJumpToMarket}
                    />
                  ))}
                </div>
              </>
            )}
          </>
        ) : (
          /* CHARACTER SCORECARD MODE */
          <>
            <div className="wcl-toolbar-card">
              <div className="wcl-char-form-row">
                <input
                  type="text"
                  placeholder="Character Name or WCL Character URL / ID"
                  value={charNameInput}
                  onChange={(e) => {
                    setCharNameInput(e.currentTarget.value);
                    setSelectedCharId(null);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter")
                      void handleLoadCharacter({ characterId: null });
                  }}
                />
                <input
                  type="text"
                  placeholder="Realm (e.g. PvP)"
                  style={{ maxWidth: "160px" }}
                  value={charRealmInput}
                  onChange={(e) => {
                    setCharRealmInput(e.currentTarget.value);
                    setSelectedCharId(null);
                  }}
                />
                <select
                  style={{ maxWidth: "90px" }}
                  value={charRegionInput}
                  onChange={(e) => {
                    setCharRegionInput(e.currentTarget.value);
                    setSelectedCharId(null);
                  }}
                >
                  <option value="us">US</option>
                  <option value="eu">EU</option>
                  <option value="kr">KR</option>
                  <option value="tw">TW</option>
                </select>
                {profile && profile.availableZones.length > 0 && (
                  <select
                    style={{ maxWidth: "200px" }}
                    value={String(selectedZoneId ?? profile.zoneId)}
                    onChange={(e) => {
                      const nz = Number(e.currentTarget.value);
                      setSelectedZoneId(nz);
                      void handleLoadCharacter({ zoneId: nz });
                    }}
                  >
                    {profile.availableZones.map((z) => (
                      <option key={z.id} value={String(z.id)}>
                        {z.name} ({z.encounterCount})
                      </option>
                    ))}
                  </select>
                )}
                <button
                  className="primary"
                  disabled={loadingProfile}
                  onClick={() => void handleLoadCharacter()}
                >
                  <RefreshIcon />
                  <span>{loadingProfile ? "Loading..." : "Load Parses"}</span>
                </button>
              </div>

              {wtfChars.length > 0 && (
                <div className="wcl-chip-row" style={{ marginTop: "8px" }}>
                  <span className="meta">Detected Characters:</span>
                  {wtfChars.slice(0, 8).map((ch) => (
                    <button
                      key={`${ch.realm}:${ch.name}`}
                      className={`wcl-char-pill ${
                        profile?.name.toLowerCase() === ch.name.toLowerCase()
                          ? "active"
                          : ""
                      }`}
                      onClick={() => {
                        setCharNameInput(ch.name);
                        setCharRealmInput(ch.realm);
                        setSelectedCharId(ch.wclCharacterId);
                        void handleLoadCharacter({
                          characterId: ch.wclCharacterId,
                          name: ch.name,
                          realm: ch.realm,
                          zoneId: null,
                        });
                      }}
                    >
                      <span
                        className="wcl-class-dot"
                        style={{ background: classColor(ch.classFile) }}
                      />
                      <span style={{ color: classColor(ch.classFile) }}>
                        {ch.name}
                      </span>
                      <span className="meta">
                        {ch.realm}
                        {ch.wclCharacterId ? " ✓" : ""}
                      </span>
                    </button>
                  ))}
                </div>
              )}
            </div>

            {profileError && (
              <div className="wcl-alert danger">
                <div>{profileError}</div>
                <div style={{ marginTop: "8px" }}>
                  <button
                    onClick={() => {
                      setMode("report");
                    }}
                  >
                    <span>Paste a Raid Report to Auto-Link Character →</span>
                  </button>
                </div>
              </div>
            )}

            {profile && (
              <>
                <div className="wcl-report-banner">
                  <div className="wcl-banner-top">
                    <div>
                      <div className="title-line">
                        <h2
                          style={{
                            margin: 0,
                            color: classColor(profile.className),
                          }}
                        >
                          {profile.name}
                        </h2>
                        <span className="pill">
                          {profile.serverName} ({profile.region})
                        </span>
                        <span className="pill gold">{profile.zoneName}</span>
                      </div>
                      <div className="meta" style={{ marginTop: "4px" }}>
                        Level {profile.level} {profile.className} • WCL ID #
                        {profile.id}
                      </div>
                    </div>

                    <div className="title-line">
                      <button
                        onClick={() => void api.openExternal(profile.claimUrl)}
                        title="Link this character to your Warcraft Logs account via Battle.net sync"
                      >
                        <ExternalLinkIcon />
                        <span>Claim on WCL</span>
                      </button>
                      <button
                        onClick={() => void api.openExternal(profile.webUrl)}
                      >
                        <ExternalLinkIcon />
                        <span>WCL Profile</span>
                      </button>
                    </div>
                  </div>

                  <div className="wcl-kpi-grid">
                    <div className="wcl-kpi-box">
                      <span className="meta">Best Perf. Avg</span>
                      <strong
                        style={{
                          color: wclParseColor(profile.bestAvg),
                          fontSize: "20px",
                        }}
                      >
                        {profile.bestAvg != null
                          ? profile.bestAvg.toFixed(1)
                          : "—"}
                      </strong>
                    </div>
                    <div className="wcl-kpi-box">
                      <span className="meta">Median Perf. Avg</span>
                      <strong
                        style={{
                          color: wclParseColor(profile.medianAvg),
                          fontSize: "20px",
                        }}
                      >
                        {profile.medianAvg != null
                          ? profile.medianAvg.toFixed(1)
                          : "—"}
                      </strong>
                    </div>
                    <div className="wcl-kpi-box">
                      <span className="meta">All-Stars</span>
                      <strong
                        style={{
                          color: wclParseColor(profile.allStarsPercent),
                        }}
                      >
                        {profile.allStarsRank != null
                          ? `Rank #${profile.allStarsRank.toLocaleString()} (${(profile.allStarsPercent ?? 0).toFixed(1)}%)`
                          : "—"}
                      </strong>
                    </div>
                    <div className="wcl-kpi-box">
                      <span className="meta">Bosses Ranked</span>
                      <strong>
                        {profile.bosses.filter((b) => b.totalKills > 0).length}{" "}
                        / {profile.bosses.length}
                      </strong>
                    </div>
                  </div>
                </div>

                {/* Boss Scorecard Grid */}
                <div className="wcl-section-header">
                  <h3>{profile.zoneName} — Boss Scorecard &amp; 90%+ Targets</h3>
                  <span className="meta">
                    Exact DPS gap to your next percentile tier
                  </span>
                </div>

                <div className="wcl-boss-grid">
                  {profile.bosses.map((b) => (
                    <div key={b.encounterId} className="wcl-boss-card">
                      <div className="wcl-boss-head">
                        <div>
                          <strong>{b.encounterName}</strong>
                          <div className="meta">
                            {b.totalKills > 0
                              ? `${b.totalKills} kill${b.totalKills === 1 ? "" : "s"}${b.fastestKillMs ? ` • Best ${formatDuration(b.fastestKillMs / 1000)}` : ""}${b.spec ? ` • ${b.spec}` : ""}`
                              : "No ranked kills yet"}
                          </div>
                        </div>
                        <span
                          className="wcl-parse-badge"
                          style={{
                            color: wclParseColor(b.rankPercent),
                            borderColor: `${wclParseColor(b.rankPercent)}55`,
                          }}
                        >
                          {b.rankPercent != null
                            ? `${Math.floor(b.rankPercent)}%`
                            : "—"}
                        </span>
                      </div>

                      <div className="wcl-boss-stats">
                        <div>
                          <span className="meta">Best DPS</span>
                          <strong>
                            {b.bestDps > 0 ? b.bestDps.toFixed(1) : "—"}
                          </strong>
                        </div>
                        <div>
                          <span className="meta">Median</span>
                          <strong
                            style={{ color: wclParseColor(b.medianPercent) }}
                          >
                            {b.medianPercent != null
                              ? `${Math.floor(b.medianPercent)}%`
                              : "—"}
                          </strong>
                        </div>
                        <div>
                          <span className="meta">90% Cutoff</span>
                          <strong>
                            {b.target90Dps != null
                              ? `${b.target90Dps.toFixed(0)} DPS`
                              : "—"}
                          </strong>
                        </div>
                      </div>

                      {b.dpsToNextTier != null && b.nextTierLabel ? (
                        <div className="wcl-gap-bar">
                          <span>
                            <strong>+{b.dpsToNextTier.toFixed(1)} DPS</strong>{" "}
                            needed for <strong>{b.nextTierLabel}</strong>
                          </span>
                        </div>
                      ) : b.rankPercent != null && b.rankPercent >= 99 ? (
                        <div className="wcl-gap-bar achieved">
                          <span>99%+ Top Bracket Achieved</span>
                        </div>
                      ) : null}
                    </div>
                  ))}
                </div>

                {/* Auto-Synced Recent Reports from WCL */}
                {profile.recentReports.length > 0 && (
                  <>
                    <div
                      className="wcl-section-header"
                      style={{ marginTop: "18px" }}
                    >
                      <h3>Recent Raid Logs Featuring {profile.name}</h3>
                      <span className="meta">
                        Click any report to run full pull-by-pull coaching
                      </span>
                    </div>
                    <div className="wcl-recent-list">
                      {profile.recentReports.map((rr) => (
                        <div key={rr.code} className="wcl-recent-row">
                          <div>
                            <div className="title-line">
                              <strong>{rr.zoneName}</strong>
                              <span className="pill">{rr.title}</span>
                              <span className="meta">
                                {formatShortDate(rr.startTime)} •{" "}
                                <code>{rr.code}</code>
                              </span>
                            </div>
                          </div>
                          <div className="title-line">
                            <button
                              onClick={() => void api.openExternal(rr.webUrl)}
                            >
                              <ExternalLinkIcon />
                              <span>WCL</span>
                            </button>
                            <button
                              className="primary"
                              onClick={() => {
                                setPreferredPlayer(profile.name);
                                setMode("report");
                                void handleAnalyzeReport(
                                  rr.webUrl,
                                  profile.name,
                                );
                              }}
                            >
                              <TrendingUpIcon />
                              <span>Coach This Raid →</span>
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  </>
                )}
              </>
            )}
          </>
        )}
      </div>

      {/* (?) Setup & Coaching Help Modal */}
      {showHelpModal && (
        <div
          className="modal-backdrop"
          onClick={(e) => {
            if (e.target === e.currentTarget) setShowHelpModal(false);
          }}
        >
          <div className="detail-modal wcl-help-modal">
            <button
              className="modal-close-btn"
              onClick={() => setShowHelpModal(false)}
              title="Close (Esc)"
            >
              ✕
            </button>

            <div>
              <h3 style={{ margin: "0 0 4px" }}>
                Warcraft Logs Setup &amp; Raid Coaching Guide
              </h3>
              <div className="meta">
                Everything you need to connect your API key, log raids cleanly,
                claim your character, and hit 90%+ parses.
              </div>
            </div>

            <div className="wcl-mode-tabs">
              <button
                className={helpTab === "api" ? "active" : ""}
                onClick={() => setHelpTab("api")}
              >
                1. API Client Setup
              </button>
              <button
                className={helpTab === "logging" ? "active" : ""}
                onClick={() => setHelpTab("logging")}
              >
                2. In-Game Logging
              </button>
              <button
                className={helpTab === "claim" ? "active" : ""}
                onClick={() => setHelpTab("claim")}
              >
                3. Claim Character
              </button>
              <button
                className={helpTab === "coaching" ? "active" : ""}
                onClick={() => setHelpTab("coaching")}
              >
                4. Reading Your Coach
              </button>
            </div>

            <div className="wcl-help-body">
              {helpTab === "api" && (
                <div className="wcl-help-section">
                  <h4>30-Second Warcraft Logs API Client Setup</h4>
                  <ol className="wcl-ordered-steps">
                    <li>
                      Open{" "}
                      <a
                        href="#"
                        onClick={(e) => {
                          e.preventDefault();
                          void api.openExternal(
                            "https://www.warcraftlogs.com/api/clients",
                          );
                        }}
                      >
                        warcraftlogs.com/api/clients ↗
                      </a>{" "}
                      and click <strong>Create Client</strong>.
                    </li>
                    <li>
                      Enter any Name (e.g. <code>LiteForge</code>) and paste{" "}
                      <strong>Redirect URL</strong>:
                      <div
                        className="wcl-copy-box"
                        style={{ marginTop: "6px", maxWidth: "340px" }}
                      >
                        <code>{CALLBACK_URL}</code>
                        <button onClick={() => void handleCopyCallback()}>
                          {copiedCallback ? <CheckIcon /> : <CopyIcon />}
                          <span>{copiedCallback ? "Copied" : "Copy"}</span>
                        </button>
                      </div>
                    </li>
                    <li>
                      Make sure <strong>Public Client (PKCE)</strong> is left{" "}
                      <strong>unchecked</strong>, then click{" "}
                      <strong>Create</strong>.
                    </li>
                    <li>
                      Copy your <strong>Client ID</strong> and{" "}
                      <strong>Client Secret</strong> below:
                    </li>
                  </ol>

                  <div className="wcl-inline-creds">
                    <div className="field">
                      <label>
                        Client ID{" "}
                        {authStatus?.clientIdPreview
                          ? `(Active: ${authStatus.clientIdPreview} via ${authStatus.source})`
                          : ""}
                      </label>
                      <input
                        type="text"
                        placeholder="Paste Client ID"
                        value={clientIdInput}
                        onChange={(e) =>
                          setClientIdInput(e.currentTarget.value)
                        }
                      />
                    </div>
                    <div className="field">
                      <label>Client Secret</label>
                      <input
                        type="password"
                        placeholder="Paste Client Secret"
                        value={clientSecretInput}
                        onChange={(e) =>
                          setClientSecretInput(e.currentTarget.value)
                        }
                      />
                    </div>
                    <div className="title-line">
                      <button
                        className="primary"
                        disabled={verifyingAuth}
                        onClick={() => void handleSaveCredentials()}
                      >
                        <span>
                          {verifyingAuth
                            ? "Verifying..."
                            : "Verify & Save Credentials"}
                        </span>
                      </button>
                      {config?.wclClientId && (
                        <button
                          disabled={verifyingAuth}
                          onClick={() => void handleClearCredentials()}
                        >
                          <span>Clear Saved Key</span>
                        </button>
                      )}
                    </div>
                  </div>
                </div>
              )}

              {helpTab === "logging" && (
                <div className="wcl-help-section">
                  <h4>How to Record Valid Raid Logs in World of Warcraft</h4>
                  <ol className="wcl-ordered-steps">
                    <li>
                      <strong>
                        Enable Advanced Combat Logging (Required by WCL):
                      </strong>{" "}
                      In-game, open{" "}
                      <code>Options → System → Network</code> and check{" "}
                      <strong>Advanced Combat Logging</strong>. Without this,
                      WoW omits gear, talent, and aura snapshots
                      (<code>COMBATANT_INFO</code>) and Warcraft Logs may
                      exclude your parse from rankings.
                    </li>
                    <li>
                      <strong>Start Combat Logging Inside the Raid:</strong>{" "}
                      Type <code>/combatlog</code> when you zone into your raid
                      (or enable automatic raid combat logging inside{" "}
                      <strong>DBM / BigWigs / MRT</strong>).
                    </li>
                    <li>
                      <strong>Only 1 Raider Needs to Upload:</strong> Whoever in
                      your raid uploads{" "}
                      <code>&lt;WoW Folder&gt;/Logs/WoWCombatLog.txt</code> to
                      Warcraft Logs automatically generates parses for{" "}
                      <strong>every player in the raid</strong>. Once uploaded,
                      your raid appears automatically under{" "}
                      <strong>Character Scorecard → Recent Raid Logs</strong>!
                    </li>
                  </ol>
                </div>
              )}

              {helpTab === "claim" && (
                <div className="wcl-help-section">
                  <h4>How to Claim Your Character on Warcraft Logs</h4>
                  <p className="meta">
                    Note: You <strong>do not</strong> need to claim your
                    character to view your parses or get coached in LiteForge!
                    Claiming simply links your character badge to your WCL web
                    profile.
                  </p>
                  <ol className="wcl-ordered-steps">
                    <li>
                      Open{" "}
                      <a
                        href="#"
                        onClick={(e) => {
                          e.preventDefault();
                          void api.openExternal(`${webBase}/profile`);
                        }}
                      >
                        {webBase.replace("https://", "")}/profile ↗
                      </a>{" "}
                      in your browser while signed into Warcraft Logs.
                    </li>
                    <li>
                      Under <strong>Battle.net Integration</strong>, connect or
                      click <strong>Update</strong> for your region so WCL
                      imports your characters.
                    </li>
                    <li>
                      <strong>Classic / WoW Forever Forum Sync Tip:</strong> If
                      a Classic or Forever character doesn’t appear on first
                      sync, log into the official WoW Forums, select that
                      character as your active posting avatar in the top-right
                      menu (liking any forum post forces an immediate refresh),
                      then click <strong>Update</strong> on WCL’s profile page.
                    </li>
                  </ol>
                </div>
              )}

              {helpTab === "coaching" && (
                <div className="wcl-help-section">
                  <h4>How LiteForge Calculates Your 90%+ Action Plan</h4>
                  <ul className="wcl-ordered-steps">
                    <li>
                      <strong>True Percentile DPS Cutoffs:</strong> LiteForge
                      queries live same-spec rankings for each boss to show the
                      exact DPS required for <strong>90%</strong>,{" "}
                      <strong>95%</strong>, and <strong>99%</strong>—so you know
                      whether you’re 30 DPS away (one missing elixir) or 200 DPS
                      away (a cleave/target-priority issue).
                    </li>
                    <li>
                      <strong>Live Top-10 Same-Spec Benchmarking:</strong> For
                      every boss in your report, LiteForge inspects a top public
                      log of your exact class &amp; spec with a comparable kill
                      duration to avoid speed-kill cheese distortion.
                    </li>
                    <li>
                      <strong>5 Root-Cause Audits:</strong>
                      <br />• <em>Consumables &amp; Post-Wipe Buffs</em>{" "}
                      (cross-linked directly to LiteForge’s Market AH prices)
                      <br />• <em>Hit-Cap Full Misses &amp; Missing Enchants</em>
                      <br />• <em>Multi-Target / Add Cleave Share</em> (detects
                      missed secondary-boss/add damage)
                      <br />• <em>Channel Ticks/Cast, Procs &amp; Cooldowns</em>
                      <br />• <em>Early Deaths &amp; Zero-Credit Mind-Control Swaps</em>
                    </li>
                  </ul>
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </>
  );
}

function PullRowCard({
  pull,
  expanded,
  onToggle,
  onJumpToMarket,
}: {
  pull: WclPullAnalysis;
  expanded: boolean;
  onToggle: () => void;
  onJumpToMarket: (q: string) => void;
}) {
  const pColor = wclParseColor(pull.parsePercent);

  return (
    <div className={`wcl-pull-card ${expanded ? "expanded" : ""}`}>
      <div className="wcl-pull-summary" onClick={onToggle}>
        <div className="wcl-pull-boss">
          <span className="meta">#{pull.fightId}</span>
          <strong>{pull.bossName}</strong>
          {pull.kill ? (
            <span className="pill ok">Kill • {formatDuration(pull.durationSec)}</span>
          ) : (
            <span className="pill">
              Wipe{pull.bossPct != null ? ` (${pull.bossPct.toFixed(1)}%)` : ""} •{" "}
              {formatDuration(pull.durationSec)}
            </span>
          )}
        </div>

        <div className="wcl-pull-metrics">
          <div className="wcl-pull-stat">
            <span className="meta">DPS (Raid)</span>
            <strong>
              {pull.dps.toFixed(1)}{" "}
              <span className="meta">
                (#{pull.raidRank}/{pull.raidDpsCount})
              </span>
            </strong>
          </div>

          <div className="wcl-pull-stat">
            <span className="meta">Parse</span>
            <span
              className="wcl-parse-badge"
              style={{ color: pColor, borderColor: `${pColor}55` }}
            >
              {pull.parsePercent != null
                ? `${Math.round(pull.parsePercent)}%`
                : "—"}
            </span>
          </div>

          <div className="wcl-pull-stat">
            <span className="meta">90% Target</span>
            {pull.target90Dps != null ? (
              pull.dps >= pull.target90Dps ? (
                <strong style={{ color: "var(--ok)" }}>
                  ✓ {pull.target90Dps.toFixed(0)}+
                </strong>
              ) : (
                <strong>
                  {pull.target90Dps.toFixed(0)}{" "}
                  <span style={{ color: "var(--warn)", fontSize: "11px" }}>
                    (+{(pull.target90Dps - pull.dps).toFixed(0)})
                  </span>
                </strong>
              )
            ) : (
              <span className="meta">—</span>
            )}
          </div>

          <div className="wcl-pull-stat">
            <span className="meta">Active</span>
            <strong
              style={{
                color:
                  pull.activePct < 90
                    ? "var(--warn)"
                    : "var(--text-secondary)",
              }}
            >
              {pull.activePct.toFixed(1)}%
            </strong>
          </div>

          <div className="wcl-pull-stat">
            <span className="meta">Misses</span>
            <strong
              style={{
                color: pull.missCount > 0 ? "var(--warn)" : "var(--muted)",
              }}
            >
              {pull.missCount}
            </strong>
          </div>
        </div>
      </div>

      {(pull.pullNotes.length > 0 || pull.missingConsumables.length > 0) && (
        <div className="wcl-pull-tags" onClick={onToggle}>
          {pull.died && (
            <span className="wcl-tag danger">
              Died{pull.deathTimeSec != null ? ` @ ${formatDuration(pull.deathTimeSec)}` : ""}
              {pull.deathAbility ? ` (${pull.deathAbility})` : ""}
            </span>
          )}
          {pull.missingConsumables.slice(0, 3).map((mc) => (
            <span key={mc} className="wcl-tag warn">
              Missing: {mc}
            </span>
          ))}
          {pull.missingConsumables.length > 3 && (
            <span className="wcl-tag warn">
              +{pull.missingConsumables.length - 3} more missing
            </span>
          )}
          {pull.pullNotes
            .filter((n) => !n.startsWith("Died "))
            .slice(0, 3)
            .map((nt, i) => (
              <span key={i} className="wcl-tag">
                {nt}
              </span>
            ))}
        </div>
      )}

      {expanded && (
        <div className="wcl-pull-detail">
          <div className="wcl-detail-topbar">
            <div className="meta">
              {pull.top1Dps != null && (
                <span>
                  #1 Benchmark:{" "}
                  <strong>
                    {pull.top1Dps.toFixed(1)} DPS
                    {pull.top1Player ? ` (${pull.top1Player})` : ""}
                  </strong>{" "}
                  •{" "}
                </span>
              )}
              {pull.target95Dps != null && (
                <span>
                  95%: <strong>{pull.target95Dps.toFixed(0)} DPS</strong> •{" "}
                </span>
              )}
              {pull.target99Dps != null && (
                <span>
                  99%: <strong>{pull.target99Dps.toFixed(0)} DPS</strong> •{" "}
                </span>
              )}
              <span>
                Off-Target / Cleave:{" "}
                <strong>{pull.offTargetDamagePct.toFixed(0)}%</strong>
                {pull.topBenchmarkOffTargetPct != null
                  ? ` (Top Benchmark: ${pull.topBenchmarkOffTargetPct.toFixed(0)}%)`
                  : ""}
              </span>
            </div>
            <button
              onClick={() => void api.openExternal(pull.fightWebUrl)}
            >
              <ExternalLinkIcon />
              <span>Inspect Pull on WCL</span>
            </button>
          </div>

          <div className="wcl-ability-table-wrap">
            <table className="wcl-ability-table">
              <thead>
                <tr>
                  <th>Ability</th>
                  <th>Damage</th>
                  <th>Share (vs #1)</th>
                  <th>Casts / CPM (vs #1)</th>
                  <th>Hits / Ticks</th>
                  <th>Crit %</th>
                  <th>Misses</th>
                  <th>Targets</th>
                </tr>
              </thead>
              <tbody>
                {pull.abilities.slice(0, 10).map((ab) => (
                  <tr key={ab.abilityId}>
                    <td>
                      <strong>{ab.name}</strong>
                    </td>
                    <td>{ab.total.toLocaleString()}</td>
                    <td>
                      {ab.sharePct.toFixed(1)}%
                      {ab.topBenchmarkSharePct != null && (
                        <span className="meta">
                          {" "}
                          ({ab.topBenchmarkSharePct.toFixed(0)}%)
                        </span>
                      )}
                    </td>
                    <td>
                      {ab.casts} ({ab.cpm.toFixed(1)})
                      {ab.topBenchmarkCpm != null && (
                        <span className="meta">
                          {" "}
                          ({ab.topBenchmarkCpm.toFixed(1)})
                        </span>
                      )}
                    </td>
                    <td>
                      {ab.ticks > 0
                        ? `${ab.ticks} ticks${ab.ticksPerCast != null ? ` (${ab.ticksPerCast.toFixed(2)}/cast)` : ""}`
                        : `${ab.hits} hits`}
                    </td>
                    <td>{ab.critPct > 0 ? `${ab.critPct.toFixed(1)}%` : "—"}</td>
                    <td
                      style={{
                        color:
                          ab.misses > 0 ? "var(--warn)" : "var(--muted)",
                        fontWeight: ab.misses > 0 ? 700 : 400,
                      }}
                    >
                      {ab.misses}
                    </td>
                    <td className="meta">{ab.targetsSummary || "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          {pull.missingConsumables.length > 0 && (
            <div className="wcl-market-links" style={{ marginTop: "10px" }}>
              <span className="meta">Missing vs. #1 Benchmark on This Pull:</span>
              {pull.missingConsumables.map((mc) => (
                <button
                  key={mc}
                  className="wcl-market-btn"
                  onClick={() => onJumpToMarket(mc)}
                >
                  <TrendingUpIcon />
                  <span>Price {mc} →</span>
                </button>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
