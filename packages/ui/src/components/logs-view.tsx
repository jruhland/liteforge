import type { ChangeEvent, ReactNode } from "react";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  BarChartIcon,
  CheckIcon,
  DownloadIcon,
  ExternalLinkIcon,
  FlameIcon,
  FolderIcon,
  RefreshIcon,
  SearchIcon,
  ShareIcon,
  ShieldIcon,
  TrashIcon,
  TrendingUpIcon,
  UploadIcon,
  UserIcon,
} from "./icons";
import { isTauriDesktop, sharedClient } from "../lib/client";
import { FightReplayViewer } from "./fight-replay-viewer";
import {
  PullComparePanel,
  SpeedrunsLeaderboardPanel,
} from "./log-compare-and-speedruns";
import {
  EncounterSelectorMenu,
  PlayerSelectorMenu,
} from "./logs-encounter-menu";
import {
  AbilityBreakdownTable,
  buildArmoryCharacterHref,
  buildCodexAreaHref,
  buildCodexItemSearchHref,
  buildCodexNpcHref,
  buildPlayerParseHref,
  CastsBreakdownTable,
  CodexAuraChip,
  CodexSpellLink,
  EquippedGearGrid,
  PlayerDrilldownPanel,
} from "./logs-player-drilldown";
import type {
  ArmoryCharacterDetail,
  DesktopClientLoggingStatus,
  DesktopLocalCombatLogPreview,
  LiteForgeGuild,
  LogCharacterProfile,
  LogFightDetailPayload,
  LogFightPlayerStats,
  LogRankingsResponse,
  LogRawEventsPage,
  LogReportListItem,
  LogReportOverview,
  ShareVisibility,
  WebRealmMarketItem,
} from "../lib/types";
import {
  parseBracketColor,
  ParsePercentileBadge,
  wowClassColor,
} from "./ui";

export type LogsMainMode = "reports" | "rankings" | "character";
export type FightAnalysisTab =
  | "summary"
  | "damage"
  | "healing"
  | "taken"
  | "deaths"
  | "replay"
  | "compare"
  | "buffs"
  | "casts"
  | "events"
  | "coach";

export interface LogsRouteState {
  mode: LogsMainMode;
  reportCode?: string | null;
  fightId?: number | null;
  player?: string | null;
  tab?: FightAnalysisTab | null;
  charName?: string | null;
  charRealm?: string | null;
}

function fmtGoldCopper(copper: number): string {
  if (!copper || copper <= 0) return "—";
  const g = Math.floor(copper / 10000);
  const s = Math.floor((copper % 10000) / 100);
  const c = Math.floor(copper % 100);
  if (g >= 10) return `${g.toLocaleString()}g`;
  if (g > 0) return `${g}g ${s}s`;
  if (s > 0) return `${s}s ${c}c`;
  return `${c}c`;
}

function RaidPrepCostChecker({
  flavor,
  realm,
  players,
  onNotify,
}: {
  flavor: string;
  realm: string;
  players: LogFightDetailPayload["players"];
  onNotify: (msg: string, isErr?: boolean) => void;
}) {
  const [marketItems, setMarketItems] = useState<WebRealmMarketItem[]>([]);
  const [marketLabel, setMarketLabel] = useState<string>("");
  const [loadingMarket, setLoadingMarket] = useState(false);

  useEffect(() => {
    let cancelled = false;
    setLoadingMarket(true);
    sharedClient
      .listRealms(flavor)
      .then(async (realms) => {
        if (cancelled || !realms || realms.length === 0) {
          setMarketItems([]);
          setLoadingMarket(false);
          return;
        }
        const realmLower = (realm || "").trim().toLowerCase();
        const best =
          realms.find(
            (r) =>
              r.realm.toLowerCase() === realmLower ||
              r.ruleset.toLowerCase() === realmLower,
          ) || realms[0];
        const res = await sharedClient.getRealmMarket({
          flavor: best.flavor,
          region: best.region,
          ruleset: best.ruleset,
          realm: best.realm,
          days: 7,
        });
        if (!cancelled) {
          setMarketItems(res.items || []);
          setMarketLabel(`${res.ruleset || res.realm} (${res.region.toUpperCase()})`);
          setLoadingMarket(false);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setMarketItems([]);
          setLoadingMarket(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [flavor, realm]);

  const marketByName = useMemo(() => {
    const m = new Map<string, WebRealmMarketItem>();
    for (const it of marketItems) {
      if (it.name && it.c > 0) {
        m.set(it.name.trim().toLowerCase(), it);
      }
    }
    return m;
  }, [marketItems]);

  const prepSummary = useMemo(() => {
    const totalPlayers = players.length;
    const noConsumePlayers = players.filter((p) => p.consumables.length === 0);
    const noWorldBuffPlayers = players.filter((p) => p.worldBuffs.length === 0);
    const consumeCounts = new Map<string, number>();
    for (const p of players) {
      for (const c of p.consumables) {
        const clean = c.trim();
        if (clean) consumeCounts.set(clean, (consumeCounts.get(clean) || 0) + 1);
      }
    }
    const items = Array.from(consumeCounts.entries())
      .map(([name, usedCount]) => {
        const matched = marketByName.get(name.toLowerCase());
        const unitCopper = matched?.c || 0;
        const missingCount = Math.max(0, totalPlayers - usedCount);
        return {
          name,
          usedCount,
          missingCount,
          unitCopper,
          restockCopper: unitCopper * missingCount,
        };
      })
      .sort((a, b) => b.usedCount - a.usedCount || a.name.localeCompare(b.name));

    const totalRestockCopper = items.reduce(
      (sum, it) => sum + it.restockCopper,
      0,
    );
    return {
      totalPlayers,
      noConsumePlayers,
      noWorldBuffPlayers,
      items,
      totalRestockCopper,
    };
  }, [players, marketByName]);

  function copyShoppingList() {
    const lines = prepSummary.items
      .filter((it) => it.missingCount > 0)
      .map(
        (it) =>
          `${it.missingCount}x ${it.name}${it.unitCopper > 0 ? ` (~${fmtGoldCopper(it.unitCopper)} ea)` : ""}`,
      );
    const text =
      lines.length > 0
        ? `LiteForge Raid Prep Shopping List (${marketLabel || flavor}):\n${lines.join("\n")}`
        : "Everyone in this pull has full recorded consumables!";
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(text);
    }
    onNotify("Copied Raid Prep shopping list to clipboard!");
  }

  return (
    <div
      style={{
        padding: "12px 14px",
        marginBottom: "14px",
        borderRadius: "10px",
        background: "rgba(255, 255, 255, 0.025)",
        border: "1px solid var(--border)",
      }}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          gap: "10px",
          flexWrap: "wrap",
          marginBottom: "10px",
        }}
      >
        <div>
          <strong style={{ fontSize: "13.5px" }}>
            Raid Prep &amp; AH Consumable Restock Checker
          </strong>
          <div className="meta">
            {loadingMarket
              ? "Loading live Auction House prices..."
              : marketLabel
                ? `Live AH prices from ${marketLabel}`
                : "No Market AH scan indexed for this flavor yet"}
          </div>
        </div>
        {prepSummary.items.length > 0 && (
          <button
            type="button"
            className="lf-mini-btn"
            onClick={copyShoppingList}
          >
            Copy Shopping List
          </button>
        )}
      </div>

      <div
        style={{
          display: "flex",
          gap: "8px",
          flexWrap: "wrap",
          marginBottom: "10px",
        }}
      >
        <span
          className={`lf-codex-chip ${prepSummary.noConsumePlayers.length === 0 ? "live" : ""}`}
          style={
            prepSummary.noConsumePlayers.length > 0
              ? {
                  color: "#fbbf24",
                  borderColor: "rgba(251,191,36,0.4)",
                }
              : undefined
          }
          title={prepSummary.noConsumePlayers.map((p) => p.name).join(", ")}
        >
          {prepSummary.noConsumePlayers.length === 0
            ? "✓ All raiders had consumables"
            : `⚠ ${prepSummary.noConsumePlayers.length} / ${prepSummary.totalPlayers} missing consumables`}
        </span>
        <span
          className={`lf-codex-chip ${prepSummary.noWorldBuffPlayers.length === 0 ? "forever" : ""}`}
          title={prepSummary.noWorldBuffPlayers.map((p) => p.name).join(", ")}
        >
          {prepSummary.noWorldBuffPlayers.length === 0
            ? "✓ All raiders had world buffs"
            : `${prepSummary.noWorldBuffPlayers.length} / ${prepSummary.totalPlayers} without world buffs`}
        </span>
        {prepSummary.totalRestockCopper > 0 && (
          <span className="lf-codex-chip">
            Est. Restock: <strong>{fmtGoldCopper(prepSummary.totalRestockCopper)}</strong>
          </span>
        )}
      </div>

      {prepSummary.items.length > 0 && (
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fill, minmax(220px, 1fr))",
            gap: "6px",
          }}
        >
          {prepSummary.items.slice(0, 12).map((it) => (
            <div
              key={it.name}
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                gap: "8px",
                padding: "6px 9px",
                borderRadius: "7px",
                background: "rgba(0,0,0,0.22)",
                border: "1px solid var(--border)",
                fontSize: "12px",
              }}
            >
              <div style={{ minWidth: 0 }}>
                <a
                  href={buildCodexItemSearchHref(flavor, it.name)}
                  className="lf-log-codex-link"
                  style={{
                    fontWeight: 600,
                    whiteSpace: "nowrap",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    display: "block",
                  }}
                >
                  {it.name}
                </a>
                <div className="meta" style={{ fontSize: "11px" }}>
                  {it.usedCount}/{prepSummary.totalPlayers} used
                  {it.missingCount > 0 ? ` · ${it.missingCount} missing` : ""}
                </div>
              </div>
              <div style={{ textAlign: "right", whiteSpace: "nowrap" }}>
                <div style={{ fontWeight: 700, color: "#fde68a" }}>
                  {fmtGoldCopper(it.unitCopper)}
                </div>
                {it.restockCopper > 0 && (
                  <div className="meta" style={{ fontSize: "10.5px" }}>
                    +{fmtGoldCopper(it.restockCopper)}
                  </div>
                )}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export interface LogsViewProps {
  defaultFlavor?: string;
  initialReports?: LogReportListItem[];
  initialOverview?: LogReportOverview | null;
  initialFightDetail?: LogFightDetailPayload | null;
  activeDesktopClient?: unknown | null;
  knownCharacters?: { name: string; realm: string; className?: string }[];
  loggedInUserId?: number | null;
  onRequestLogin?: (afterLogin?: () => void) => void;
  routeState?: LogsRouteState;
  onRouteChange?: (next: LogsRouteState) => void;
  onJumpToMarket?: (searchQuery: string) => void;
  /** Optional header slot so Desktop `ParsesView` can render its `[LiteForge Logs | External WCL Import]` switcher seamlessly. */
  headerRightExtra?: ReactNode;
  /** Optional callback to open the Guilds manager modal. */
  onOpenGuildsModal?: () => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

import { flavorToSlug, normalizeGameFlavor } from "../lib/flavors";

const CLASS_FILTERS = [
  "",
  "Warrior",
  "Paladin",
  "Hunter",
  "Rogue",
  "Priest",
  "Shaman",
  "Mage",
  "Warlock",
  "Druid",
];

function fmtDur(ms: number): string {
  const totalSec = Math.max(0, Math.round(ms / 1000));
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  return `${m}:${s < 10 ? "0" : ""}${s}`;
}

function fmtOffsetSec(ms: number): string {
  const s = Math.max(0, ms / 1000);
  const m = Math.floor(s / 60);
  const rem = (s - m * 60).toFixed(1);
  return m > 0 ? `${m}:${Number(rem) < 10 ? "0" : ""}${rem}` : `${rem}s`;
}

function fmtCompact(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 10_000) return `${(n / 1_000).toFixed(1)}k`;
  return Math.round(n).toLocaleString();
}

function fmtFileSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

function fmtDateShort(unixSec: number): string {
  if (!unixSec) return "";
  return new Date(unixSec * 1000).toLocaleString([], {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function RaidTimelineChart(props: {
  dps: number[];
  hps: number[];
  bucketSec: number;
  deathsMs: number[];
  deathLabels?: string[];
  onSelectDeath?: (idx: number) => void;
}) {
  const [scrubBucket, setScrubBucket] = useState<number | null>(null);
  if (!props.dps.length) return null;
  const w = 680;
  const h = 116;
  const padX = 8;
  const padY = 12;
  const maxVal = Math.max(1, ...props.dps, ...props.hps);
  const len = props.dps.length;
  const totalMs = Math.max(1000, len * props.bucketSec * 1000);
  const activeIdx = scrubBucket != null ? Math.min(len - 1, Math.max(0, scrubBucket)) : null;
  const activeMs = activeIdx != null ? activeIdx * props.bucketSec * 1000 : null;
  const nearbyDeaths =
    activeMs != null
      ? props.deathsMs
          .map((dm, idx) => ({ dm, idx, label: props.deathLabels?.[idx] || `Death #${idx + 1}` }))
          .filter((d) => Math.abs(d.dm - activeMs) <= 6000)
      : [];

  const buildPath = (arr: number[]) =>
    arr
      .map((v, i) => {
        const x =
          padX + (len <= 1 ? 0 : (i / (len - 1)) * (w - padX * 2));
        const y = h - padY - (v / maxVal) * (h - padY * 2);
        return `${i === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");

  const dpsLine = buildPath(props.dps);
  const hpsLine = buildPath(props.hps);
  const dpsArea = `${dpsLine} L${(w - padX).toFixed(1)},${h - padY} L${padX},${h - padY} Z`;

  return (
    <div className="lf-timeline-card">
      <div className="lf-timeline-legend">
        <span>
          <i className="dot dps" /> Raid DPS (Peak {fmtCompact( Math.max(...props.dps) )}/s)
        </span>
        <span>
          <i className="dot hps" /> Raid HPS (Peak {fmtCompact( Math.max(...props.hps) )}/s)
        </span>
        {props.deathsMs.length > 0 && (
          <span className="death-tag">☠ {props.deathsMs.length} Deaths</span>
        )}
      </div>
      <svg
        viewBox={`0 0 ${w} ${h}`}
        className="lf-timeline-svg"
        preserveAspectRatio="none"
      >
        <defs>
          <linearGradient id="lfDpsFill" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#f59e0b" stopOpacity="0.32" />
            <stop offset="100%" stopColor="#f59e0b" stopOpacity="0.01" />
          </linearGradient>
        </defs>
        <path d={dpsArea} fill="url(#lfDpsFill)" />
        <path
          d={hpsLine}
          fill="none"
          stroke="#34d399"
          strokeWidth="1.6"
          strokeOpacity="0.85"
        />
        <path d={dpsLine} fill="none" stroke="#f59e0b" strokeWidth="2" />
        {props.deathsMs.map((dm, idx) => {
          const x =
            padX +
            Math.max(0, Math.min(1, dm / totalMs)) * (w - padX * 2);
          return (
            <g
              key={idx}
              style={props.onSelectDeath ? { cursor: "pointer" } : undefined}
              onClick={() => props.onSelectDeath?.(idx)}
            >
              <title>{props.deathLabels?.[idx] || `Death #${idx + 1}`} — Click for 12s recap</title>
              <line
                x1={x}
                y1={padY - 4}
                x2={x}
                y2={h - padY}
                stroke="#ef4444"
                strokeWidth="1.6"
                strokeDasharray="3 2"
              />
              <circle cx={x} cy={padY - 2} r="3.6" fill="#ef4444" />
            </g>
          );
        })}
        {activeIdx != null && (
          <line
            x1={padX + (len <= 1 ? 0 : (activeIdx / (len - 1)) * (w - padX * 2))}
            y1={0}
            x2={padX + (len <= 1 ? 0 : (activeIdx / (len - 1)) * (w - padX * 2))}
            y2={h}
            stroke="#f5d78e"
            strokeWidth="1.4"
            strokeOpacity="0.85"
          />
        )}
      </svg>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 10,
          marginTop: 8,
          flexWrap: "wrap",
          fontSize: 12,
        }}
      >
        <input
          type="range"
          min={0}
          max={Math.max(0, len - 1)}
          value={activeIdx ?? 0}
          onChange={(e) => setScrubBucket(Number(e.target.value))}
          aria-label="Scrub fight timeline"
          style={{ flex: 1, minWidth: 160, accentColor: "#f59e0b" }}
        />
        {activeIdx != null && activeMs != null ? (
          <span className="meta">
            <strong>{fmtOffsetSec(activeMs)}</strong> · DPS{" "}
            <strong>{fmtCompact(props.dps[activeIdx] || 0)}</strong> · HPS{" "}
            <strong>{fmtCompact(props.hps[activeIdx] || 0)}</strong>
          </span>
        ) : (
          <span className="meta">Scrub timeline or click a red death pin</span>
        )}
        {nearbyDeaths.map((d) => (
          <button
            key={d.idx}
            type="button"
            className="lf-mini-btn"
            style={{ color: "#fca5a5", borderColor: "rgba(239,68,68,0.4)" }}
            onClick={() => props.onSelectDeath?.(d.idx)}
          >
            ☠ {d.label} ({fmtOffsetSec(d.dm)})
          </button>
        ))}
      </div>
    </div>
  );
}

export function LogsView(props: LogsViewProps) {
  const [flavor, setFlavor] = useState<string>(props.defaultFlavor || "forever");
  const [internalRoute, setInternalRoute] = useState<LogsRouteState>(
    props.routeState ?? { mode: "reports" },
  );
  const route = props.routeState ?? internalRoute;

  function setRoute(next: LogsRouteState) {
    setInternalRoute(next);
    props.onRouteChange?.(next);
  }

  function notify(msg: string, isErr = false) {
    props.showToast?.(msg, isErr);
  }

  useEffect(() => {
    const next = normalizeGameFlavor(props.defaultFlavor || "forever");
    if (next !== flavor) {
      setFlavor(next);
      setRankEncounterId(null);
    }
  }, [props.defaultFlavor]);

  // Desktop Local Combat Log Scanner & Local Archiving
  const [desktopLogs, setDesktopLogs] =
    useState<DesktopClientLoggingStatus | null>(null);
  const [selectedLocalPath, setSelectedLocalPath] = useState<string>("");
  const [uploadTitleDraft, setUploadTitleDraft] = useState<string>("");
  const [webRealmDraft, setWebRealmDraft] = useState<string>("Forever");
  const [uploadVisibility, setUploadVisibility] =
    useState<ShareVisibility>("public");
  const [uploadGuildId, setUploadGuildId] = useState<number | null>(null);
  const [myGuilds, setMyGuilds] = useState<LiteForgeGuild[]>([]);
  const [archiveAfterUpload, setArchiveAfterUpload] = useState<boolean>(true);
  const [showLocalArchives, setShowLocalArchives] = useState<boolean>(false);
  const [archivingLocal, setArchivingLocal] = useState<boolean>(false);
  const [uploading, setUploading] = useState(false);

  // Desktop Live Logging state (polls active WoWCombatLog.txt every 30s and merges into one report)
  const [liveLoggingActive, setLiveLoggingActive] = useState<boolean>(false);
  const [liveReportCode, setLiveReportCode] = useState<string | null>(null);
  const [liveLastSyncAt, setLiveLastSyncAt] = useState<number | null>(null);
  const [liveLastSizeBytes, setLiveLastSizeBytes] = useState<number>(0);
  const [liveSyncBusy, setLiveSyncBusy] = useState<boolean>(false);
  const liveSyncBusyRef = useRef(false);
  const liveLastSizeRef = useRef(0);
  const liveReportCodeRef = useRef<string | null>(null);
  liveReportCodeRef.current = liveReportCode;

  useEffect(() => {
    if (!props.loggedInUserId) {
      setMyGuilds([]);
      return;
    }
    void sharedClient
      .listMyGuilds()
      .then((gs) => {
        setMyGuilds(gs);
        if (gs.length > 0 && !uploadGuildId) {
          setUploadGuildId(gs[0].id);
        }
      })
      .catch(() => {});
  }, [props.loggedInUserId]);

  async function refreshDesktopLogs() {
    if (!isTauriDesktop() || !props.activeDesktopClient) return;
    try {
      const st = await sharedClient.inspectDesktopCombatLogs(
        props.activeDesktopClient,
      );
      setDesktopLogs(st);
      if (st.files.length > 0) {
        const stillExists = st.files.some((f) => f.path === selectedLocalPath);
        if (!selectedLocalPath || !stillExists) {
          setSelectedLocalPath(st.files[0].path);
        }
      } else {
        setSelectedLocalPath("");
      }
    } catch {
      // ignore
    }
  }

  useEffect(() => {
    void refreshDesktopLogs();
  }, [props.activeDesktopClient]);

  // Recent Reports Feed
  const [reports, setReports] = useState<LogReportListItem[]>(
    () => props.initialReports ?? [],
  );
  const [reportQuery, setReportQuery] = useState("");
  const [reportScope, setReportScope] = useState<"public" | "guild" | "mine">(
    "public",
  );
  const [filterGuildId, setFilterGuildId] = useState<number | null>(null);
  const [loadingReports, setLoadingReports] = useState(false);

  async function refreshReportsList() {
    setLoadingReports(true);
    try {
      const list = await sharedClient.listLogReports({
        flavor,
        q: reportQuery,
        scope: reportScope,
        guildId: reportScope === "guild" ? filterGuildId : null,
        limit: 40,
      });
      setReports(list);
    } catch (err) {
      notify(String(err), true);
    } finally {
      setLoadingReports(false);
    }
  }

  useEffect(() => {
    if (
      props.initialReports &&
      reportQuery === "" &&
      reportScope === "public" &&
      flavor === normalizeGameFlavor(props.defaultFlavor || "forever")
    ) {
      setReports(props.initialReports);
      return;
    }
    if (route.mode === "reports" && !route.reportCode) {
      const t = setTimeout(() => void refreshReportsList(), 100);
      return () => clearTimeout(t);
    }
  }, [
    flavor,
    reportQuery,
    reportScope,
    filterGuildId,
    route.mode,
    route.reportCode,
    props.initialReports,
  ]);

  // Active Report Overview & Selected Fight Detail (Cloud OR Instant Local Preview)
  const [localPreview, setLocalPreview] =
    useState<DesktopLocalCombatLogPreview | null>(null);
  const [previewingLocal, setPreviewingLocal] = useState(false);
  const [overview, setOverview] = useState<LogReportOverview | null>(
    () => props.initialOverview ?? null,
  );
  const [fightDetail, setFightDetail] = useState<LogFightDetailPayload | null>(
    () => props.initialFightDetail ?? null,
  );
  const [loadingReport, setLoadingReport] = useState(false);
  const [loadingFight, setLoadingFight] = useState(false);
  const [localFightTab, setLocalFightTab] = useState<FightAnalysisTab>(
    route.tab || "damage",
  );
  const [showUploadPanel, setShowUploadPanel] = useState<boolean>(() =>
    isTauriDesktop(),
  );
  const [showTrashFights, setShowTrashFights] = useState(false);
  const [expandedPlayer, setExpandedPlayer] = useState<string | null>(null);
  const [expandedDeathIdx, setExpandedDeathIdx] = useState<number | null>(0);

  const fightTab: FightAnalysisTab = route.tab || localFightTab;
  function setFightTab(nextTab: FightAnalysisTab) {
    setLocalFightTab(nextTab);
    if (route.reportCode) {
      setRoute({ ...route, tab: nextTab });
    }
  }

  const selectedPlayerName = route.player?.trim() || null;
  function selectPlayerDrilldown(
    playerName: string | null,
    preferredTab?: FightAnalysisTab,
  ) {
    const nextTab =
      preferredTab ??
      (playerName &&
      !["summary", "damage", "healing", "casts", "taken", "buffs", "deaths"].includes(
        fightTab,
      )
        ? "summary"
        : fightTab);
    setLocalFightTab(nextTab);
    setRoute({
      ...route,
      player: playerName,
      tab: nextTab,
    });
  }

  useEffect(() => {
    const code = route.reportCode?.trim();
    if (!code) {
      setOverview(null);
      setFightDetail(null);
      setLocalPreview(null);
      return;
    }
    if (code === "LOCAL" && localPreview) {
      setOverview(localPreview.overview);
      return;
    }
    if (
      props.initialOverview &&
      props.initialOverview.code.toUpperCase() === code.toUpperCase()
    ) {
      setOverview(props.initialOverview);
      setLoadingReport(false);
      return;
    }
    let cancelled = false;
    void sharedClient
      .getLogReportOverview(code)
      .then((ov) => {
        if (cancelled) return;
        setLocalPreview(null);
        setOverview(ov);
        const preferredFight =
          (route.fightId &&
            ov.fights.find((f) => f.fightId === route.fightId)?.fightId) ||
          ov.fights.find((f) => f.isBoss && f.kill)?.fightId ||
          ov.fights.find((f) => f.isBoss)?.fightId ||
          ov.fights[0]?.fightId ||
          null;
        if (preferredFight && preferredFight !== route.fightId) {
          setRoute({ ...route, fightId: preferredFight });
        }
      })
      .catch((err) => {
        if (!cancelled) notify(String(err), true);
      })
      .finally(() => {
        if (!cancelled) setLoadingReport(false);
      });
    return () => {
      cancelled = true;
    };
  }, [route.reportCode]);

  const activeFightId = useMemo(() => {
    if (!overview) return null;
    if (
      route.fightId &&
      overview.fights.some((f) => f.fightId === route.fightId)
    ) {
      return route.fightId;
    }
    return (
      overview.fights.find((f) => f.isBoss && f.kill)?.fightId ??
      overview.fights.find((f) => f.isBoss)?.fightId ??
      overview.fights[0]?.fightId ??
      null
    );
  }, [overview, route.fightId]);

  useEffect(() => {
    if (!overview || !activeFightId) {
      setFightDetail(null);
      return;
    }
    if (overview.code === "LOCAL" && localPreview) {
      const found =
        localPreview.fights.find((f) => f.summary.fightId === activeFightId) ??
        localPreview.fights[0] ??
        null;
      setFightDetail(found);
      setExpandedPlayer(null);
      return;
    }
    if (
      props.initialFightDetail &&
      props.initialOverview?.code.toUpperCase() === overview.code.toUpperCase() &&
      props.initialFightDetail.summary.fightId === activeFightId
    ) {
      setFightDetail(props.initialFightDetail);
      setLoadingFight(false);
      return;
    }
    let cancelled = false;
    setLoadingFight(true);
    setExpandedPlayer(null);
    void sharedClient
      .getLogFightDetail(overview.code, activeFightId)
      .then((d) => {
        if (!cancelled) setFightDetail(d);
      })
      .catch((err) => {
        if (!cancelled) notify(String(err), true);
      })
      .finally(() => {
        if (!cancelled) setLoadingFight(false);
      });
    return () => {
      cancelled = true;
    };
  }, [overview?.code, activeFightId, localPreview]);

  // Cloud Raw Events Explorer State
  const [rawEventsPage, setRawEventsPage] = useState<LogRawEventsPage | null>(
    null,
  );
  const [loadingRawEvents, setLoadingRawEvents] = useState(false);
  const [rawEventType, setRawEventType] = useState<string>("all");
  const [rawActorFilter, setRawActorFilter] = useState<string>("");
  const [rawTextQuery, setRawTextQuery] = useState<string>("");
  const [rawEntireReport, setRawEntireReport] = useState<boolean>(false);
  const [showRawCleuLines, setShowRawCleuLines] = useState<boolean>(false);
  const [rawOffset, setRawOffset] = useState<number>(0);
  const RAW_PAGE_LIMIT = 150;

  useEffect(() => {
    setRawOffset(0);
  }, [
    overview?.code,
    activeFightId,
    rawEventType,
    rawActorFilter,
    rawTextQuery,
    rawEntireReport,
  ]);

  useEffect(() => {
    if (fightTab !== "events" || !overview?.code) return;
    let cancelled = false;
    setLoadingRawEvents(true);
    const t = setTimeout(() => {
      const reqPromise =
        overview.code === "LOCAL" && localPreview
          ? (() => {
              const curFight = !rawEntireReport
                ? overview.fights.find((f) => f.fightId === activeFightId)
                : null;
              return sharedClient.queryDesktopLocalRawEvents({
                logPath: localPreview.sourcePath,
                startLine: curFight?.rawStartLine ?? null,
                endLine: curFight?.rawEndLine ?? null,
                eventType: rawEventType,
                actor: rawActorFilter,
                q: rawTextQuery,
                offset: rawOffset,
                limit: RAW_PAGE_LIMIT,
              });
            })()
          : sharedClient.getLogRawEvents({
              code: overview.code,
              fightId: rawEntireReport ? null : activeFightId,
              eventType: rawEventType,
              actor: rawActorFilter,
              q: rawTextQuery,
              offset: rawOffset,
              limit: RAW_PAGE_LIMIT,
            });

      void reqPromise
        .then((page) => {
          if (!cancelled) setRawEventsPage(page);
        })
        .catch((err) => {
          if (!cancelled) notify(String(err), true);
        })
        .finally(() => {
          if (!cancelled) setLoadingRawEvents(false);
        });
    }, 120);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [
    fightTab,
    overview?.code,
    activeFightId,
    rawEventType,
    rawActorFilter,
    rawTextQuery,
    rawEntireReport,
    rawOffset,
    localPreview,
  ]);

  // Boss Rankings Mode
  const [rankingsData, setRankingsData] = useState<LogRankingsResponse | null>(
    null,
  );
  const [rankEncounterId, setRankEncounterId] = useState<number | null>(null);
  const [rankClass, setRankClass] = useState<string>("");
  const [rankMetric, setRankMetric] = useState<"dps" | "hps">("dps");
  const [loadingRankings, setLoadingRankings] = useState(false);

  useEffect(() => {
    if (route.mode !== "rankings") return;
    let cancelled = false;
    setLoadingRankings(true);
    void sharedClient
      .getLogRankings({
        flavor,
        encounterId: rankEncounterId,
        className: rankClass,
        metric: rankMetric,
      })
      .then((res) => {
        if (!cancelled) setRankingsData(res);
      })
      .catch((err) => {
        if (!cancelled) notify(String(err), true);
      })
      .finally(() => {
        if (!cancelled) setLoadingRankings(false);
      });
    return () => {
      cancelled = true;
    };
  }, [route.mode, flavor, rankEncounterId, rankClass, rankMetric]);

  // Character Profile Mode
  const [charSearchName, setCharSearchName] = useState<string>(
    route.charName ?? "",
  );
  const [charSearchRealm, setCharSearchRealm] = useState<string>(
    route.charRealm ?? "",
  );
  const [charProfile, setCharProfile] = useState<LogCharacterProfile | null>(
    null,
  );
  const [charArmory, setCharArmory] = useState<ArmoryCharacterDetail | null>(
    null,
  );
  const [loadingChar, setLoadingChar] = useState(false);

  async function loadCharacter(name: string, realm: string) {
    if (!name.trim()) return;
    setLoadingChar(true);
    setCharProfile(null);
    setCharArmory(null);
    try {
      const prof = await sharedClient.getCharacterLogsProfile({
        flavor,
        realm,
        name,
      });
      setCharProfile(prof);
      // Opportunistically fetch the player's auto-profiled Armory snapshot
      const effRealm = prof.realm || realm || (flavor === "forever" ? "pvp" : "forever");
      void sharedClient
        .getArmoryCharacter(effRealm, prof.name, flavor)
        .then((arm) => setCharArmory(arm))
        .catch(() => {});
    } catch (err) {
      notify(String(err), true);
    } finally {
      setLoadingChar(false);
    }
  }

  useEffect(() => {
    if (route.mode === "character" && route.charName) {
      setCharSearchName(route.charName);
      setCharSearchRealm(route.charRealm ?? "");
      void loadCharacter(route.charName, route.charRealm ?? "");
    }
  }, [route.mode, route.charName, route.charRealm, flavor]);

  async function handleDesktopLocalPreview(overridePath?: string) {
    const targetPath = overridePath || selectedLocalPath;
    if (!props.activeDesktopClient || !targetPath) return;
    setPreviewingLocal(true);
    try {
      const prev = await sharedClient.previewDesktopCombatLog(
        props.activeDesktopClient,
        targetPath,
        uploadTitleDraft,
      );
      setLocalPreview(prev);
      setOverview(prev.overview);
      const preferredFight =
        prev.overview.fights.find((f) => f.isBoss && f.kill)?.fightId ??
        prev.overview.fights.find((f) => f.isBoss)?.fightId ??
        prev.overview.fights[0]?.fightId ??
        1;
      setRoute({
        mode: "reports",
        reportCode: "LOCAL",
        fightId: preferredFight,
      });
      notify(
        `Opened instant local preview (${prev.overview.fights.length} pulls parsed offline).`,
      );
    } catch (err) {
      notify(String(err), true);
    } finally {
      setPreviewingLocal(false);
    }
  }

  async function handleDesktopUpload(
    overridePath?: string,
    afterSignIn = false,
  ) {
    const targetPath = overridePath || selectedLocalPath;
    if (!props.activeDesktopClient || !targetPath) return;
    if (!props.loggedInUserId && !afterSignIn) {
      notify(
        "Sign in with Battle.net to upload combat logs to LiteForge Cloud. Local preview and local .txt.gz archiving remain available offline.",
      );
      props.onRequestLogin?.(() => {
        void handleDesktopUpload(targetPath, true);
      });
      return;
    }
    setUploading(true);
    try {
      const res = await sharedClient.uploadDesktopCombatLog(
        props.activeDesktopClient,
        targetPath,
        uploadTitleDraft,
        archiveAfterUpload,
        uploadVisibility,
        uploadVisibility === "guild" ? (uploadGuildId ?? myGuilds[0]?.id ?? null) : null,
      );
      setUploadTitleDraft("");
      const archiveMsg = res.archivedLocalPath
        ? res.rotatedActiveLog
          ? " & rotated local log into LiteForgeArchive (.txt.gz)"
          : " & saved local .txt.gz archive"
        : "";
      const splitList = res.createdReports ?? [];
      const splitMsg =
        splitList.length > 1
          ? `Split 1 file into ${splitList.length} instance reports: ${splitList.map((r) => r.zoneName).join(", ")}`
          : null;
      const dedupMsg = res.merged
        ? ` — merged (+${res.newFightsAdded ?? 0} new, ${res.duplicateFightsSkipped ?? 0} dupes skipped)`
        : res.deduplicated
          ? " — already uploaded (deduplicated)"
          : "";
      notify(
        splitMsg
          ? `${splitMsg}${archiveMsg}`
          : `Uploaded ${res.overview.title}${dedupMsg}${archiveMsg}`,
      );
      await refreshDesktopLogs();
      setOverview(res.overview);
      setRoute({
        mode: "reports",
        reportCode: res.code,
        fightId:
          res.overview.fights.find((f) => f.isBoss)?.fightId ??
          res.overview.fights[0]?.fightId ??
          1,
      });
    } catch (err) {
      notify(String(err), true);
    } finally {
      setUploading(false);
    }
  }

  async function runLiveLogSyncTick(force = false) {
    if (!props.activeDesktopClient || !selectedLocalPath) return;
    if (!props.loggedInUserId || liveSyncBusyRef.current) return;
    liveSyncBusyRef.current = true;
    setLiveSyncBusy(true);
    try {
      const status = await sharedClient.inspectDesktopCombatLogs(
        props.activeDesktopClient,
      );
      const matched =
        status.files.find((f) => f.path === selectedLocalPath) ??
        status.files[0];
      if (!matched || matched.sizeBytes === 0) return;
      if (!force && matched.sizeBytes <= liveLastSizeRef.current) {
        return;
      }
      const res = await sharedClient.uploadDesktopCombatLog(
        props.activeDesktopClient,
        matched.path,
        uploadTitleDraft || undefined,
        false, // never rotate/delete active file while live logging!
        uploadVisibility,
        uploadVisibility === "guild"
          ? (uploadGuildId ?? myGuilds[0]?.id ?? null)
          : null,
        liveReportCodeRef.current,
        true,
      );
      liveLastSizeRef.current = matched.sizeBytes;
      setLiveLastSizeBytes(matched.sizeBytes);
      setLiveReportCode(res.code);
      liveReportCodeRef.current = res.code;
      setLiveLastSyncAt(Math.floor(Date.now() / 1000));
      setOverview(res.overview);
      if (force || (res.newFightsAdded ?? 0) > 0) {
        notify(
          `Live Log ${res.code}: +${res.newFightsAdded ?? 0} new fight${(res.newFightsAdded ?? 0) === 1 ? "" : "s"} (${res.overview.fights.length} total)`,
        );
      }
    } catch (err) {
      if (force) notify(String(err), true);
    } finally {
      liveSyncBusyRef.current = false;
      setLiveSyncBusy(false);
    }
  }

  useEffect(() => {
    if (!liveLoggingActive || !isTauriDesktop()) return;
    void runLiveLogSyncTick(true);
    const timer = setInterval(() => {
      void runLiveLogSyncTick(false);
    }, 30_000);
    return () => clearInterval(timer);
  }, [
    liveLoggingActive,
    selectedLocalPath,
    props.activeDesktopClient,
    props.loggedInUserId,
  ]);

  function handleToggleLiveLogging() {
    if (liveLoggingActive) {
      setLiveLoggingActive(false);
      notify(
        liveReportCode
          ? `Stopped Live Logging for ${liveReportCode}. You can archive or rotate the local file now.`
          : "Stopped Live Logging.",
      );
      return;
    }
    if (!props.loggedInUserId) {
      notify("Sign in with Battle.net first to start Live Logging.");
      props.onRequestLogin?.(() => setLiveLoggingActive(true));
      return;
    }
    if (!selectedLocalPath) {
      notify("Select an active WoWCombatLog.txt file to live log.", true);
      return;
    }
    liveLastSizeRef.current = 0;
    setLiveLastSizeBytes(0);
    setLiveReportCode(null);
    liveReportCodeRef.current = null;
    setLiveLoggingActive(true);
  }

  async function handleArchiveLocalOnly() {
    if (!props.activeDesktopClient || !selectedLocalPath) return;
    setArchivingLocal(true);
    try {
      const archived = await sharedClient.archiveDesktopCombatLog(
        props.activeDesktopClient,
        selectedLocalPath,
        true,
      );
      notify(
        `Archived & rotated to LiteForgeArchive/${archived.fileName} (${fmtFileSize(archived.sizeBytes)})!`,
      );
      setShowLocalArchives(true);
      await refreshDesktopLogs();
    } catch (err) {
      notify(String(err), true);
    } finally {
      setArchivingLocal(false);
    }
  }

  async function handleDeleteArchivedLog(filePath: string, fileName: string) {
    if (!props.activeDesktopClient) return;
    try {
      await sharedClient.deleteDesktopCombatLogFile(
        props.activeDesktopClient,
        filePath,
      );
      notify(`Deleted local archive ${fileName}.`);
      await refreshDesktopLogs();
    } catch (err) {
      notify(String(err), true);
    }
  }

  async function handleBrowserFileUpload(e: ChangeEvent<HTMLInputElement>) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    if (!props.loggedInUserId) {
      notify("Sign in with Battle.net first to upload combat logs.", true);
      props.onRequestLogin?.();
      return;
    }
    setUploading(true);
    try {
      const res = await sharedClient.uploadRawBrowserCombatLog({
        file,
        flavor,
        realm: webRealmDraft,
        title: uploadTitleDraft,
        visibility: uploadVisibility,
        guildId:
          uploadVisibility === "guild"
            ? (uploadGuildId ?? myGuilds[0]?.id ?? null)
            : null,
      });
      setUploadTitleDraft("");
      const splitList = res.createdReports ?? [];
      const dedupMsg = res.merged
        ? ` — merged (+${res.newFightsAdded ?? 0} new, ${res.duplicateFightsSkipped ?? 0} dupes skipped)`
        : res.deduplicated
          ? " — already uploaded (deduplicated)"
          : "";
      notify(
        splitList.length > 1
          ? `Split 1 log into ${splitList.length} instance reports: ${splitList.map((r) => r.zoneName).join(", ")}!`
          : `Uploaded ${res.overview.title}${dedupMsg}!`,
      );
      setOverview(res.overview);
      setRoute({
        mode: "reports",
        reportCode: res.code,
        fightId:
          res.overview.fights.find((f) => f.isBoss)?.fightId ??
          res.overview.fights[0]?.fightId ??
          1,
      });
    } catch (err) {
      notify(String(err), true);
    } finally {
      setUploading(false);
    }
  }

  async function handleEnableAdvLogging() {
    if (!props.activeDesktopClient) return;
    try {
      await sharedClient.enableDesktopAdvancedLogging(
        props.activeDesktopClient,
      );
      notify(
        'Enabled SET advancedCombatLogging "1" in WTF/Config.wtf! Type /combatlog in-game during raids.',
      );
      await refreshDesktopLogs();
    } catch (err) {
      notify(String(err), true);
    }
  }

  function copyReportPermalink(code: string, fightId?: number | null) {
    const url = sharedClient.getWebReportUrl(
      code,
      fightId,
      overview?.flavor || flavor,
    );
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(url);
    }
    notify(`Copied Cloud Web link: ${url}`);
  }

  const activePlayerObj = useMemo(() => {
    if (!fightDetail || !selectedPlayerName) return null;
    const needle = selectedPlayerName.toLowerCase();
    return (
      fightDetail.players.find((p) => p.name.trim().toLowerCase() === needle) ??
      null
    );
  }, [fightDetail, selectedPlayerName]);

  const sortedPlayersForTab: LogFightPlayerStats[] = useMemo(() => {
    if (!fightDetail) return [];
    const arr = [...fightDetail.players];
    if (fightTab === "healing") {
      arr.sort((a, b) => b.healingDone - a.healingDone);
    } else if (fightTab === "taken") {
      arr.sort((a, b) => b.damageTaken - a.damageTaken);
    } else if (fightTab === "casts") {
      arr.sort((a, b) => b.casts - a.casts);
    } else {
      arr.sort((a, b) => b.damageDone - a.damageDone);
    }
    return arr;
  }, [fightDetail, fightTab]);

  const effectiveFlavor = overview?.flavor || flavor;
  const flSlug = flavorToSlug(effectiveFlavor);
  const activeFightSummary = useMemo(
    () =>
      overview?.fights.find((f) => f.fightId === activeFightId) ??
      fightDetail?.summary ??
      null,
    [overview, activeFightId, fightDetail],
  );
  const activeInstanceName =
    activeFightSummary?.zoneName || overview?.zoneName || "Raid / Dungeon";
  const isOwner = Boolean(
    props.loggedInUserId &&
      overview &&
      overview.authorUserId === props.loggedInUserId,
  );
  const isPublicReport = (overview?.visibility || "public") === "public";

  return (
    <div className="lf-codex-wrap lf-logs-shell">
      <div className="stage-body lf-codex-body lf-logs-body">
        {/* ===================================================================
            MODE 1A: REPORT EXPLORER & UPLOADER (when no reportCode is open)
           =================================================================== */}
        {route.mode === "reports" && !route.reportCode ? (
          <div style={{ display: "flex", flexDirection: "column", gap: "14px" }}>
            {/* Seamless Top Pivot Bar (No Heavy Mode Tab Bar) */}
            <div className="lf-log-pivot-bar lf-log-index-bar">
              <div className="lf-log-pivot-left" style={{ flex: 1 }}>
                <div className="search-box" style={{ flex: 1, minWidth: "220px" }}>
                  <SearchIcon />
                  <input
                    type="text"
                    placeholder="Search raids, zones, bosses, or paste a report link..."
                    value={reportQuery}
                    onChange={(e) => {
                      const val = e.currentTarget.value;
                      setReportQuery(val);
                      const trimmed = val.trim();
                      const matchCode = trimmed.match(/\b(LF[0-9A-F]{10,16})\b/i);
                      if (matchCode) {
                        setRoute({
                          mode: "reports",
                          reportCode: matchCode[1].toUpperCase(),
                        });
                      }
                    }}
                  />
                </div>

                <div className="lf-kind-pills">
                  <button
                    type="button"
                    className={reportScope === "public" ? "active" : ""}
                    onClick={() => setReportScope("public")}
                  >
                    Public
                  </button>
                  <button
                    type="button"
                    className={reportScope === "guild" ? "active" : ""}
                    onClick={() => {
                      if (!props.loggedInUserId) {
                        notify("Sign in with Battle.net to view Guild reports.", true);
                        return;
                      }
                      setReportScope("guild");
                    }}
                  >
                    Guild
                  </button>
                  <button
                    type="button"
                    className={reportScope === "mine" ? "active" : ""}
                    onClick={() => {
                      if (!props.loggedInUserId) {
                        notify("Sign in with Battle.net to view your reports.", true);
                        return;
                      }
                      setReportScope("mine");
                    }}
                  >
                    Mine
                  </button>
                </div>

                {reportScope === "guild" && myGuilds.length > 1 && (
                  <select
                    className="lf-select"
                    value={filterGuildId ? String(filterGuildId) : ""}
                    onChange={(e) =>
                      setFilterGuildId(
                        e.currentTarget.value
                          ? Number(e.currentTarget.value)
                          : null,
                      )
                    }
                  >
                    <option value="">All My Guilds</option>
                    {myGuilds.map((g) => (
                      <option key={g.id} value={String(g.id)}>
                        &lt;{g.name}&gt;
                      </option>
                    ))}
                  </select>
                )}
              </div>

              <div className="lf-log-pivot-right">
                <a
                  href={`/${flSlug}/logs/rankings`}
                  className="lf-mini-btn"
                  onClick={(e) => {
                    if (
                      e.metaKey ||
                      e.ctrlKey ||
                      e.shiftKey ||
                      e.altKey ||
                      e.button !== 0
                    )
                      return;
                    e.preventDefault();
                    setRoute({ mode: "rankings" });
                  }}
                >
                  <FlameIcon />
                  <span>Rankings</span>
                </a>
                <button
                  type="button"
                  className={showUploadPanel ? "lf-mini-btn active" : "primary"}
                  onClick={() => setShowUploadPanel((v) => !v)}
                >
                  <UploadIcon />
                  <span>{showUploadPanel ? "Hide Uploader" : "Upload Log"}</span>
                </button>
                {props.headerRightExtra}
              </div>
            </div>

            {/* Collapsible Upload Box: Desktop Local Logs Scanner + Universal File Upload */}
            {showUploadPanel && (
            <div className="lf-section-card lf-upload-banner">
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "flex-start",
                  gap: "12px",
                  flexWrap: "wrap",
                }}
              >
                <div>
                  <h3 style={{ margin: "0 0 4px" }}>
                    Upload Combat Log
                  </h3>
                  <div className="meta">
                    Enable <code>/combatlog</code> before raid pulls. Upload{" "}
                    <code>WoWCombatLog.txt</code> or <code>.gz</code> for
                    encounter analysis, boss rankings, and raw event inspection.
                  </div>
                </div>
                <div style={{ display: "flex", gap: "8px", flexWrap: "wrap", alignItems: "center" }}>
                  <label style={{ display: "inline-flex", alignItems: "center", gap: "6px" }}>
                    <span className="meta" style={{ fontWeight: 600 }}>Sharing:</span>
                    <select
                      className="lf-select"
                      value={uploadVisibility}
                      onChange={(e) => {
                        const next = e.currentTarget.value as ShareVisibility;
                        if (next !== "public" && !props.loggedInUserId) {
                          notify("Sign in with Battle.net first to upload Private or Guild logs.", true);
                          return;
                        }
                        setUploadVisibility(next);
                        if (next === "guild" && myGuilds.length > 0 && !uploadGuildId) {
                          setUploadGuildId(myGuilds[0].id);
                        }
                      }}
                    >
                      <option value="public">Public (Listed &amp; Ranked)</option>
                      <option value="guild">Guild Only</option>
                      <option value="private">Private (Only Me)</option>
                    </select>
                  </label>

                  {uploadVisibility === "guild" && (
                    myGuilds.length > 0 ? (
                      <select
                        className="lf-select"
                        value={String(uploadGuildId ?? myGuilds[0].id)}
                        onChange={(e) => setUploadGuildId(Number(e.currentTarget.value))}
                      >
                        {myGuilds.map((g) => (
                          <option key={g.id} value={String(g.id)}>
                            &lt;{g.name}&gt; ({g.realm})
                          </option>
                        ))}
                      </select>
                    ) : props.onOpenGuildsModal ? (
                      <button
                        type="button"
                        className="lf-mini-btn"
                        onClick={props.onOpenGuildsModal}
                      >
                        <ShieldIcon />
                        <span>Create or Join Guild</span>
                      </button>
                    ) : (
                      <span className="meta" style={{ color: "var(--warn)" }}>
                        Join a guild on LiteForge Web first
                      </span>
                    )
                  )}
                  {isTauriDesktop() && desktopLogs && (
                    <button
                      type="button"
                      className="lf-mini-btn"
                      onClick={() => setShowLocalArchives((v) => !v)}
                    >
                      <FolderIcon />
                      <span>
                        Local Archives ({desktopLogs.archives.length})
                      </span>
                    </button>
                  )}
                  {isTauriDesktop() &&
                    desktopLogs &&
                    !desktopLogs.advancedLoggingEnabled && (
                      <button
                        type="button"
                        className="lf-mini-btn"
                        onClick={() => void handleEnableAdvLogging()}
                      >
                        <CheckIcon />
                        <span>Enable Advanced Combat Logging (Config.wtf)</span>
                      </button>
                    )}
                </div>
              </div>

              <div className="lf-upload-controls">
                {isTauriDesktop() &&
                desktopLogs &&
                desktopLogs.files.length > 0 ? (
                  <>
                    <select
                      className="lf-select"
                      style={{ flex: 2, minWidth: "240px" }}
                      value={selectedLocalPath}
                      onChange={(e) =>
                        setSelectedLocalPath(e.currentTarget.value)
                      }
                    >
                      {desktopLogs.files.map((f) => (
                        <option key={f.path} value={f.path}>
                          {f.fileName} — {fmtFileSize(f.sizeBytes)} (
                          {fmtDateShort(f.modifiedUnix)})
                        </option>
                      ))}
                    </select>
                    <input
                      type="text"
                      className="lf-text-input"
                      style={{ flex: 1, minWidth: "180px" }}
                      placeholder="Optional report title (e.g. Guild Hyjal Clear)"
                      value={uploadTitleDraft}
                      onChange={(e) =>
                        setUploadTitleDraft(e.currentTarget.value)
                      }
                    />
                    <button
                      type="button"
                      className="lf-mini-btn"
                      disabled={uploading || archivingLocal || previewingLocal}
                      title="Parse locally in <50ms using the shared Rust combat-log crate without uploading"
                      onClick={() => void handleDesktopLocalPreview()}
                    >
                      <BarChartIcon />
                      <span>
                        {previewingLocal ? "Parsing..." : "Preview Locally"}
                      </span>
                    </button>
                    <button
                      type="button"
                      className="primary"
                      disabled={uploading || archivingLocal || previewingLocal}
                      title={
                        props.loggedInUserId
                          ? "Compress and upload raw WoWCombatLog.txt to LiteForge Cloud"
                          : "Battle.net login required to upload combat logs to LiteForge Cloud"
                      }
                      onClick={() => void handleDesktopUpload()}
                    >
                      {props.loggedInUserId ? <UploadIcon /> : <UserIcon />}
                      <span>
                        {uploading
                          ? "Uploading Raw to Cloud..."
                          : props.loggedInUserId
                            ? "Upload Raw to Cloud"
                            : "Sign in to Upload to Cloud"}
                      </span>
                    </button>
                    <button
                      type="button"
                      className="lf-mini-btn"
                      disabled={uploading || archivingLocal}
                      title="Compress WoWCombatLog.txt into Logs/LiteForgeArchive/*.txt.gz and rotate the active file locally without uploading"
                      onClick={() => void handleArchiveLocalOnly()}
                    >
                      <DownloadIcon />
                      <span>
                        {archivingLocal
                          ? "Archiving..."
                          : "Archive Locally (.txt.gz)"}
                      </span>
                    </button>
                  </>
                ) : (
                  <>
                    <input
                      type="text"
                      className="lf-text-input"
                      style={{ width: "150px" }}
                      placeholder="Realm (e.g. Forever)"
                      value={webRealmDraft}
                      onChange={(e) => setWebRealmDraft(e.currentTarget.value)}
                    />
                    <input
                      type="text"
                      className="lf-text-input"
                      style={{ flex: 1, minWidth: "190px" }}
                      placeholder="Optional report title (e.g. Barrow Deeps 10m)"
                      value={uploadTitleDraft}
                      onChange={(e) =>
                        setUploadTitleDraft(e.currentTarget.value)
                      }
                    />
                    {props.loggedInUserId ? (
                      <label className="lf-file-upload-btn primary">
                        <UploadIcon />
                        <span>
                          {uploading
                            ? "Uploading Raw Log to Cloud..."
                            : "Upload Raw WoWCombatLog.txt / .gz"}
                        </span>
                        <input
                          type="file"
                          accept=".txt,.gz,.log"
                          disabled={uploading}
                          style={{ display: "none" }}
                          onChange={(e) => void handleBrowserFileUpload(e)}
                        />
                      </label>
                    ) : (
                      <button
                        type="button"
                        className="primary"
                        onClick={() => {
                          if (props.onRequestLogin) {
                            props.onRequestLogin();
                          } else if (
                            !isTauriDesktop() &&
                            typeof window !== "undefined"
                          ) {
                            window.location.href =
                              sharedClient.getWebBnetSignInUrl(
                                window.location.pathname +
                                  window.location.search,
                              );
                          } else {
                            notify(
                              "Sign in with Battle.net to upload combat logs to LiteForge Cloud.",
                            );
                          }
                        }}
                      >
                        <UserIcon />
                        <span>Sign in with Battle.net to Upload Logs</span>
                      </button>
                    )}
                  </>
                )}
              </div>

              {isTauriDesktop() && desktopLogs && (
                <div
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    flexWrap: "wrap",
                    gap: "10px",
                    marginTop: "10px",
                  }}
                >
                  <label
                    className="meta"
                    style={{
                      display: "inline-flex",
                      alignItems: "center",
                      gap: "6px",
                      cursor: "pointer",
                    }}
                  >
                    <input
                      type="checkbox"
                      checked={archiveAfterUpload}
                      onChange={(e) =>
                        setArchiveAfterUpload(e.currentTarget.checked)
                      }
                    />
                    <span>
                      Auto-archive &amp; rotate local{" "}
                      <code>WoWCombatLog.txt</code> into{" "}
                      <code>Logs/LiteForgeArchive/*.txt.gz</code> after Cloud
                      upload (~92% disk saved)
                    </span>
                  </label>
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: "8px",
                      flexWrap: "wrap",
                    }}
                  >
                    <button
                      type="button"
                      className={`lf-mini-btn ${liveLoggingActive ? "active" : ""}`}
                      onClick={handleToggleLiveLogging}
                      title="Continuously upload new fights from your active WoWCombatLog.txt every 30s into one deduplicated Cloud report"
                    >
                      <span>
                        {liveLoggingActive
                          ? `● Stop Live Log${liveReportCode ? ` (${liveReportCode})` : ""}`
                          : "● Start Live Logging"}
                      </span>
                    </button>
                    {liveLoggingActive && (
                      <span className="meta">
                        {liveSyncBusy
                          ? "Syncing…"
                          : liveLastSyncAt
                            ? `Synced ${new Date(liveLastSyncAt * 1000).toLocaleTimeString()} · ${fmtFileSize(liveLastSizeBytes)}`
                            : "Waiting for combat data…"}
                      </span>
                    )}
                    <button
                      type="button"
                      className="lf-mini-btn"
                      onClick={() =>
                        void sharedClient.revealDesktopPath(desktopLogs.logsDir)
                      }
                    >
                      <FolderIcon />
                      <span>Open Logs Folder</span>
                    </button>
                  </div>
                </div>
              )}

              {isTauriDesktop() &&
                desktopLogs &&
                (showLocalArchives ||
                  (desktopLogs.files.length === 0 &&
                    desktopLogs.archives.length > 0)) && (
                  <div className="lf-archive-drawer">
                    <div className="lf-archive-drawer-head">
                      <div>
                        <strong>
                          Local Compressed Archives (
                          {desktopLogs.archives.length})
                        </strong>{" "}
                        <span className="meta">{desktopLogs.archiveDir}</span>
                      </div>
                      <div style={{ display: "flex", gap: "6px" }}>
                        <button
                          type="button"
                          className="lf-mini-btn"
                          onClick={() =>
                            void sharedClient.revealDesktopPath(
                              desktopLogs.archiveDir,
                            )
                          }
                        >
                          <FolderIcon />
                          <span>Reveal Archive Folder</span>
                        </button>
                        <button
                          type="button"
                          className="lf-mini-btn"
                          onClick={() => void refreshDesktopLogs()}
                        >
                          <RefreshIcon />
                          <span>Rescan</span>
                        </button>
                      </div>
                    </div>

                    {desktopLogs.archives.length === 0 ? (
                      <div className="meta" style={{ padding: "8px 0" }}>
                        No archived <code>.txt.gz</code> logs yet. Upload or
                        archive an active <code>WoWCombatLog.txt</code> above to
                        rotate and compress it automatically.
                      </div>
                    ) : (
                      <table className="lf-sub-ability-table">
                        <thead>
                          <tr>
                            <th>Archived File</th>
                            <th>Compressed Size</th>
                            <th>Cloud Report</th>
                            <th>Archived Date</th>
                            <th style={{ textAlign: "right" }}>Actions</th>
                          </tr>
                        </thead>
                        <tbody>
                          {desktopLogs.archives.map((arc) => (
                            <tr key={arc.path}>
                              <td>
                                <code>{arc.fileName}</code>
                              </td>
                              <td>{fmtFileSize(arc.sizeBytes)}</td>
                              <td>
                                {arc.reportCode ? (
                                  <button
                                    type="button"
                                    className="lf-mini-btn"
                                    onClick={() =>
                                      setRoute({
                                        mode: "reports",
                                        reportCode: arc.reportCode!,
                                      })
                                    }
                                  >
                                    <ExternalLinkIcon />
                                    <span>#{arc.reportCode}</span>
                                  </button>
                                ) : (
                                  <span className="meta">Local only</span>
                                )}
                              </td>
                              <td className="meta">
                                {fmtDateShort(arc.modifiedUnix)}
                              </td>
                              <td style={{ textAlign: "right" }}>
                                <div
                                  style={{
                                    display: "inline-flex",
                                    gap: "6px",
                                    justifyContent: "flex-end",
                                  }}
                                >
                                  <button
                                    type="button"
                                    className="lf-mini-btn"
                                    disabled={previewingLocal || uploading}
                                    onClick={() =>
                                      void handleDesktopLocalPreview(arc.path)
                                    }
                                  >
                                    <BarChartIcon />
                                    <span>Preview</span>
                                  </button>
                                  <button
                                    type="button"
                                    className="lf-mini-btn"
                                    disabled={uploading}
                                    onClick={() =>
                                      void handleDesktopUpload(arc.path)
                                    }
                                  >
                                    {props.loggedInUserId ? (
                                      <UploadIcon />
                                    ) : (
                                      <UserIcon />
                                    )}
                                    <span>
                                      {!props.loggedInUserId
                                        ? "Sign in to Upload"
                                        : arc.reportCode
                                          ? "Re-Upload"
                                          : "Upload to Cloud"}
                                    </span>
                                  </button>
                                  <button
                                    type="button"
                                    className="lf-mini-btn"
                                    title="Delete local .txt.gz archive"
                                    onClick={() =>
                                      void handleDeleteArchivedLog(
                                        arc.path,
                                        arc.fileName,
                                      )
                                    }
                                  >
                                    <TrashIcon />
                                  </button>
                                </div>
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    )}
                  </div>
                )}
            </div>
            )}

            {/* Recent Reports List */}
            <div className="lf-section-card">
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
                <h3 style={{ margin: 0 }}>Recent Raid &amp; Dungeon Logs</h3>
                <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
                  {props.onOpenGuildsModal && (
                    <button
                      type="button"
                      className="lf-mini-btn"
                      onClick={props.onOpenGuildsModal}
                    >
                      <ShieldIcon />
                      <span>Guilds</span>
                    </button>
                  )}
                  <button
                    type="button"
                    className="lf-mini-btn"
                    onClick={() => void refreshReportsList()}
                  >
                    <RefreshIcon />
                    <span>Refresh</span>
                  </button>
                </div>
              </div>

              {loadingReports ? (
                <div className="empty-state">
                  <RefreshIcon />
                  <p>Loading combat reports...</p>
                </div>
              ) : reports.length === 0 ? (
                <div className="empty-state">
                  <BarChartIcon />
                  <p>No combat reports uploaded for this filter yet.</p>
                  <p className="meta">
                    Click <strong>Upload Log</strong> above to publish the
                    first raid report &amp; boss rankings!
                  </p>
                </div>
              ) : (
                <table className="lf-data-table">
                  <thead>
                    <tr>
                      <th>Report</th>
                      <th>Instance / Raid</th>
                      <th>Bosses</th>
                      <th>Raiders</th>
                      <th>Duration</th>
                      <th style={{ textAlign: "right" }}>Date</th>
                    </tr>
                  </thead>
                  <tbody>
                    {reports.map((r) => {
                      const reportHref = `/${flavorToSlug(r.flavor || flavor)}/logs/report/${r.code}`;
                      return (
                        <tr
                          key={r.code}
                          className="clickable"
                          onClick={() =>
                            setRoute({
                              mode: "reports",
                              reportCode: r.code,
                            })
                          }
                        >
                          <td>
                            <a
                              href={reportHref}
                              className="lf-log-row-link"
                              onClick={(e) => {
                                if (
                                  e.metaKey ||
                                  e.ctrlKey ||
                                  e.shiftKey ||
                                  e.altKey ||
                                  e.button !== 0
                                ) {
                                  e.stopPropagation();
                                  return;
                                }
                                e.preventDefault();
                                e.stopPropagation();
                                setRoute({
                                  mode: "reports",
                                  reportCode: r.code,
                                });
                              }}
                            >
                              <strong>{r.title}</strong>
                            </a>{" "}
                            {r.visibility === "private" && (
                              <span
                                className="lf-codex-chip"
                                style={{ color: "#fbbf24" }}
                              >
                                Private
                              </span>
                            )}{" "}
                            {r.visibility === "guild" && (
                              <span
                                className="lf-codex-chip"
                                style={{ color: "#60a5fa" }}
                              >
                                Guild{r.guildName ? `: <${r.guildName}>` : ""}
                              </span>
                            )}
                          </td>
                          <td>
                            <a
                              href={buildCodexAreaHref(r.flavor || flavor, r.zoneName)}
                              className="lf-codex-chip forever lf-log-codex-chip-link"
                              onClick={(e) => e.stopPropagation()}
                            >
                              {r.zoneName}
                            </a>{" "}
                            <span className="meta">{r.realm}</span>
                          </td>
                          <td>
                            <span style={{ color: "#4ade80", fontWeight: 600 }}>
                              {r.bossKills} {r.bossKills === 1 ? "Kill" : "Kills"}
                            </span>
                            {r.wipes > 0 && (
                              <span className="meta">
                                {" "}
                                · {r.wipes} {r.wipes === 1 ? "Wipe" : "Wipes"}
                              </span>
                            )}
                          </td>
                          <td>{r.playerCount}</td>
                          <td className="meta">{fmtDur(r.durationMs)}</td>
                          <td style={{ textAlign: "right" }} className="meta">
                            {fmtDateShort(r.createdAt)}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              )}
            </div>
          </div>
        ) : route.mode === "reports" && route.reportCode ? (
          /* =================================================================
             MODE 1B: FULL REPORT & FIGHT ANALYZER (Seamless WCL-style Pivot)
             ================================================================= */
          <div style={{ display: "flex", flexDirection: "column", gap: "14px" }}>
            {/* Top Pivot Navigation Bar: Reports / Instance+Boss Menu / Player Filter ... [Share] [Visibility] */}
            <div className="lf-log-pivot-bar">
              <div className="lf-log-pivot-left">
                <a
                  href={`/${flSlug}/logs`}
                  className="lf-mini-btn"
                  onClick={(e) => {
                    if (
                      e.metaKey ||
                      e.ctrlKey ||
                      e.shiftKey ||
                      e.altKey ||
                      e.button !== 0
                    )
                      return;
                    e.preventDefault();
                    setRoute({ mode: "reports", reportCode: null });
                  }}
                >
                  ← Reports
                </a>

                {overview && (
                  <EncounterSelectorMenu
                    overview={overview}
                    activeFightId={activeFightId}
                    flavor={effectiveFlavor}
                    showTrash={showTrashFights}
                    onToggleTrash={setShowTrashFights}
                    onSelectFight={(fid) =>
                      setRoute({
                        ...route,
                        fightId: fid,
                      })
                    }
                  />
                )}

                {fightDetail && (
                  <PlayerSelectorMenu
                    players={fightDetail.players}
                    selectedPlayer={selectedPlayerName}
                    onSelectPlayer={(name) =>
                      selectPlayerDrilldown(name, name ? "summary" : fightTab)
                    }
                  />
                )}
              </div>

              {/* Right-aligned actions: Share ONLY when public (left of Visibility dropdown); Visibility flush right */}
              {overview && (
                <div className="lf-log-pivot-right">
                  {overview.code === "LOCAL" && localPreview ? (
                    <>
                      <span className="lf-codex-chip forever">
                        Local Preview
                      </span>
                      <button
                        type="button"
                        className="primary"
                        disabled={uploading}
                        onClick={() =>
                          void handleDesktopUpload(localPreview.sourcePath)
                        }
                      >
                        {props.loggedInUserId ? <UploadIcon /> : <UserIcon />}
                        <span>
                          {uploading
                            ? "Publishing..."
                            : props.loggedInUserId
                              ? "Publish to Cloud"
                              : "Sign in to Publish"}
                        </span>
                      </button>
                    </>
                  ) : (
                    <>
                      {isPublicReport && (
                        <button
                          type="button"
                          className="lf-mini-btn lf-share-public-btn"
                          onClick={() =>
                            copyReportPermalink(overview.code, activeFightId)
                          }
                        >
                          <ShareIcon />
                          <span>Share</span>
                        </button>
                      )}

                      {isOwner ? (
                        <select
                          className="lf-select lf-log-visibility-select"
                          aria-label="Report visibility"
                          value={
                            overview.visibility === "guild" && overview.guildId
                              ? `guild:${overview.guildId}`
                              : overview.visibility || "public"
                          }
                          onChange={(e) => {
                            const raw = e.currentTarget.value;
                            let vis: ShareVisibility = "public";
                            let gid: number | null = null;
                            if (raw === "private") {
                              vis = "private";
                            } else if (raw.startsWith("guild:")) {
                              vis = "guild";
                              gid = Number(raw.slice(6));
                            }
                            void sharedClient
                              .updateLogReportVisibility({
                                code: overview.code,
                                visibility: vis,
                                guildId: gid,
                              })
                              .then((res) => {
                                setOverview({
                                  ...overview,
                                  visibility: res.visibility,
                                  guildId: res.guildId ?? null,
                                  guildName: res.guildName ?? null,
                                });
                                notify(
                                  `Updated report visibility to ${res.visibility}${res.guildName ? ` (<${res.guildName}>)` : ""}.`,
                                );
                              })
                              .catch((err) => notify(String(err), true));
                          }}
                        >
                          <option value="public">Public</option>
                          {myGuilds.map((g) => (
                            <option key={g.id} value={`guild:${g.id}`}>
                              Guild &lt;{g.name}&gt;
                            </option>
                          ))}
                          <option value="private">Private</option>
                        </select>
                      ) : (
                        <span
                          className="lf-codex-chip"
                          style={{
                            color:
                              overview.visibility === "private"
                                ? "#fbbf24"
                                : overview.visibility === "guild"
                                  ? "#60a5fa"
                                  : "#34d399",
                          }}
                        >
                          {overview.visibility === "private"
                            ? "Private"
                            : overview.visibility === "guild"
                              ? `Guild${overview.guildName ? `: <${overview.guildName}>` : ""}`
                              : "Public"}
                        </span>
                      )}
                    </>
                  )}
                </div>
              )}
            </div>

            {/* Sibling Instance Switcher (when 1 uploaded log was smart-split into multiple raids/dungeons) */}
            {overview &&
              overview.siblingReports &&
              overview.siblingReports.length > 0 && (
                <div className="lf-sibling-session-bar">
                  <span className="meta" style={{ fontWeight: 600 }}>
                    Same Session:
                  </span>
                  <span className="lf-codex-chip forever">
                    {overview.zoneName} ({overview.bossKills}K
                    {overview.wipes > 0 ? ` · ${overview.wipes}W` : ""})
                  </span>
                  {overview.siblingReports.map((sib) => {
                    const sibHref = `/${flSlug}/logs/report/${sib.code}`;
                    return (
                      <a
                        key={sib.code}
                        href={sibHref}
                        className="lf-mini-btn"
                        onClick={(e) => {
                          if (
                            e.metaKey ||
                            e.ctrlKey ||
                            e.shiftKey ||
                            e.altKey ||
                            e.button !== 0
                          )
                            return;
                          e.preventDefault();
                          setRoute({
                            mode: "reports",
                            reportCode: sib.code,
                            fightId: null,
                            player: null,
                          });
                        }}
                      >
                        <strong>{sib.zoneName}</strong>
                        <span className="meta">
                          {sib.bossKills}K
                          {sib.wipes > 0 ? ` · ${sib.wipes}W` : ""}
                        </span>
                      </a>
                    );
                  })}
                </div>
              )}

            {loadingReport || !overview ? (
              <div className="empty-state">
                <RefreshIcon />
                <p>Loading combat report...</p>
              </div>
            ) : loadingFight || !fightDetail ? (
              <div className="empty-state">
                <RefreshIcon />
                <p>Loading encounter breakdown...</p>
              </div>
            ) : activePlayerObj ? (
              /* =============================================================
                 DEDICATED INDIVIDUAL PLAYER PARSE PAGE
                 ============================================================= */
              <PlayerDrilldownPanel
                player={activePlayerObj}
                overview={overview}
                fightDetail={fightDetail}
                flavor={effectiveFlavor}
                defaultRealm={overview.realm}
                activeTab={fightTab}
                onSelectTab={(t) => setFightTab(t as FightAnalysisTab)}
                onSelectPlayer={(name) =>
                  selectPlayerDrilldown(name, fightTab)
                }
                onSelectFightForPlayer={(fid) =>
                  setRoute({
                    ...route,
                    fightId: fid,
                    player: activePlayerObj.name,
                    tab: "summary",
                  })
                }
                onClearPlayer={() => selectPlayerDrilldown(null)}
                onOpenCharacterParses={(name, realm) =>
                  setRoute({
                    mode: "character",
                    charName: name,
                    charRealm: realm,
                  })
                }
              />
            ) : (
              /* =============================================================
                 RAID-WIDE ENCOUNTER VIEW
                 ============================================================= */
              <>
                {/* Clean Encounter Header Strip with Codex Backlinks */}
                <div className="lf-encounter-meta-strip">
                  <div className="lf-encounter-meta-left">
                    <a
                      href={`/${flSlug}/codex?q=${encodeURIComponent(fightDetail.summary.name)}&kind=npc`}
                      className="lf-encounter-boss-title"
                      title={`View ${fightDetail.summary.name} in Codex`}
                    >
                      {fightDetail.summary.name}
                    </a>
                    <span
                      className={`lf-log-pull-tag ${!fightDetail.summary.isBoss ? "trash" : fightDetail.summary.kill ? "kill" : "wipe"}`}
                    >
                      {!fightDetail.summary.isBoss
                        ? "Trash"
                        : fightDetail.summary.kill
                          ? "✓ Kill"
                          : "✕ Wipe"}
                    </span>
                    <a
                      href={`/${flSlug}/codex?q=${encodeURIComponent(activeInstanceName)}&kind=area`}
                      className="lf-codex-chip forever lf-log-codex-chip-link"
                      title={`View ${activeInstanceName} in Codex`}
                    >
                      {activeInstanceName}
                    </a>
                    <span className="meta">
                      {overview.realm} · {fightDetail.players.length} Raiders ·{" "}
                      {fmtDur(fightDetail.summary.durationMs)} ·{" "}
                      {fmtCompact(fightDetail.summary.raidDps)} Raid DPS
                    </span>
                  </div>
                  <div className="lf-encounter-meta-right">
                    <a
                      href={`/${flSlug}/logs/rankings`}
                      className="lf-mini-btn"
                      onClick={(e) => {
                        if (
                          e.metaKey ||
                          e.ctrlKey ||
                          e.shiftKey ||
                          e.altKey ||
                          e.button !== 0
                        )
                          return;
                        e.preventDefault();
                        if (fightDetail.summary.encounterId > 0) {
                          setRankEncounterId(fightDetail.summary.encounterId);
                        }
                        setRoute({ mode: "rankings" });
                      }}
                    >
                      <FlameIcon />
                      <span>Boss Rankings</span>
                    </a>
                  </div>
                </div>

                {/* Timeline Chart */}
                <RaidTimelineChart
                  dps={fightDetail.timelineDps}
                  hps={fightDetail.timelineHps}
                  bucketSec={fightDetail.bucketSec}
                  deathsMs={fightDetail.deaths.map((d) => d.offsetMs)}
                  deathLabels={fightDetail.deaths.map(
                    (d) => `${d.playerName} (${d.killingAbility})`,
                  )}
                  onSelectDeath={(idx) => {
                    setFightTab("deaths");
                    setExpandedDeathIdx(idx);
                  }}
                />

                {/* Fight Analysis Sub-Tabs */}
                <div className="lf-fight-subtabs">
                  {(
                    [
                      ["summary", "Summary"],
                      ["damage", "Damage Done"],
                      ["healing", "Healing"],
                      ["taken", "Damage Taken"],
                      ["deaths", `Deaths (${fightDetail.deaths.length})`],
                      ["replay", "Replay & Map"],
                      ["compare", "Compare Pulls"],
                      ["buffs", "Buffs & Consumables"],
                      ["casts", "Casts & Interrupts"],
                      ["events", "Raw Events"],
                      ["coach", `Raid Coach (${fightDetail.coachTips.length})`],
                    ] as const
                  ).map(([tid, label]) => (
                    <button
                      type="button"
                      key={tid}
                      className={fightTab === tid ? "active" : ""}
                      onClick={() => setFightTab(tid)}
                    >
                      {label}
                    </button>
                  ))}
                </div>

                {/* TAB: SUMMARY */}
                {fightTab === "summary" && (
                  <div className="lf-summary-columns">
                    <div className="lf-section-card">
                      <h4>
                        Encounter Overview — {fightDetail.summary.name} (
                        {fmtDur(fightDetail.summary.durationMs)})
                      </h4>
                      <div className="lf-kpi-row">
                        <div className="lf-kpi-box">
                          <span className="meta">Raid DPS</span>
                          <strong>
                            {fmtCompact(fightDetail.summary.raidDps)}/s
                          </strong>
                        </div>
                        <div className="lf-kpi-box">
                          <span className="meta">Raid HPS</span>
                          <strong>
                            {fmtCompact(fightDetail.summary.raidHps)}/s
                          </strong>
                        </div>
                        <div className="lf-kpi-box">
                          <span className="meta">Total Damage</span>
                          <strong>
                            {fmtCompact(fightDetail.summary.totalDamage)}
                          </strong>
                        </div>
                        <div className="lf-kpi-box">
                          <span className="meta">Deaths</span>
                          <strong
                            style={{
                              color:
                                fightDetail.summary.deathsCount > 0
                                  ? "#f87171"
                                  : "#4ade80",
                            }}
                          >
                            {fightDetail.summary.deathsCount}
                          </strong>
                        </div>
                      </div>

                      <h4 style={{ marginTop: "14px" }}>Top Damage Done</h4>
                      <div className="lf-mini-bars">
                        {fightDetail.players.slice(0, 8).map((p) => (
                          <div
                            key={p.guid}
                            className="lf-mini-bar-row clickable"
                            onClick={() =>
                              selectPlayerDrilldown(p.name, "summary")
                            }
                          >
                            <div
                              style={{
                                display: "flex",
                                alignItems: "center",
                                gap: "6px",
                              }}
                            >
                              {p.parsePct != null && (
                                <ParsePercentileBadge pct={p.parsePct} />
                              )}
                              <a
                                href={buildPlayerParseHref(
                                  effectiveFlavor,
                                  overview.code,
                                  fightDetail.summary.fightId,
                                  p.name,
                                  "summary",
                                )}
                                className="lf-player-name-btn"
                                style={{ color: wowClassColor(p.className) }}
                                onClick={(e) => {
                                  if (
                                    e.metaKey ||
                                    e.ctrlKey ||
                                    e.shiftKey ||
                                    e.altKey ||
                                    e.button !== 0
                                  ) {
                                    e.stopPropagation();
                                    return;
                                  }
                                  e.preventDefault();
                                  e.stopPropagation();
                                  selectPlayerDrilldown(p.name, "summary");
                                }}
                              >
                                {p.name}
                              </a>
                              <span className="meta">{p.specName}</span>
                              {p.avgItemLevel && p.avgItemLevel > 0 ? (
                                <span className="lf-log-ilvl-mini">
                                  {p.avgItemLevel}
                                </span>
                              ) : null}
                            </div>
                            <span>
                              <strong>{p.dps.toFixed(1)}</strong> DPS (
                              {fmtCompact(p.damageDone)})
                            </span>
                          </div>
                        ))}
                      </div>
                    </div>

                    <div className="lf-section-card">
                      <h4>Raid Coach Highlights</h4>
                      <div className="lf-coach-stack">
                        {fightDetail.coachTips.slice(0, 4).map((tip, i) => (
                          <div
                            key={i}
                            className={`lf-coach-card ${tip.severity}`}
                          >
                            <div className="lf-coach-title">
                              <span className="lf-codex-chip">
                                {tip.category}
                              </span>
                              <strong>{tip.title}</strong>
                            </div>
                            <p>{tip.detail}</p>
                            {tip.marketQuery && props.onJumpToMarket && (
                              <button
                                type="button"
                                className="lf-mini-btn"
                                onClick={() =>
                                  props.onJumpToMarket?.(tip.marketQuery!)
                                }
                              >
                                <TrendingUpIcon />
                                <span>
                                  Check {tip.marketQuery} in Codex Market
                                </span>
                              </button>
                            )}
                          </div>
                        ))}
                      </div>
                    </div>
                  </div>
                )}

                {/* TABS: DAMAGE DONE / HEALING / DAMAGE TAKEN */}
                {(fightTab === "damage" ||
                  fightTab === "healing" ||
                  fightTab === "taken") && (
                  <div className="lf-section-card">
                    <div className="meta" style={{ marginBottom: "8px" }}>
                      Click any player&apos;s name to inspect their{" "}
                      <strong>Gear, Casts, Stats &amp; Breakdown</strong>, or
                      click a row to expand abilities inline.
                    </div>
                    <table className="lf-data-table lf-meter-table">
                      <thead>
                        <tr>
                          {fightTab !== "taken" && (
                            <th style={{ width: "62px" }}>Parse</th>
                          )}
                          <th>Player</th>
                          <th style={{ width: "34%" }}>Amount</th>
                          <th style={{ textAlign: "right" }}>
                            {fightTab === "healing" ? "Overheal" : "Active %"}
                          </th>
                          <th style={{ textAlign: "right" }}>
                            {fightTab === "healing"
                              ? "HPS"
                              : fightTab === "taken"
                                ? "DTPS"
                                : "DPS"}
                          </th>
                        </tr>
                      </thead>
                      <tbody>
                        {(() => {
                          const topVal = Math.max(
                            1,
                            ...sortedPlayersForTab.map((p) =>
                              fightTab === "healing"
                                ? p.healingDone
                                : fightTab === "taken"
                                  ? p.damageTaken
                                  : p.damageDone,
                            ),
                          );
                          const durSec = Math.max(
                            1,
                            fightDetail.summary.durationMs / 1000,
                          );
                          return sortedPlayersForTab.map((p) => {
                            const val =
                              fightTab === "healing"
                                ? p.healingDone
                                : fightTab === "taken"
                                  ? p.damageTaken
                                  : p.damageDone;
                            const perSec =
                              fightTab === "healing"
                                ? p.hps
                                : fightTab === "taken"
                                  ? p.damageTaken / durSec
                                  : p.dps;
                            const barW = Math.max(
                              2,
                              Math.round((val / topVal) * 100),
                            );
                            const cCol = wowClassColor(p.className);
                            const isOpen = expandedPlayer === p.guid;
                            const armoryHref = buildArmoryCharacterHref(
                              effectiveFlavor,
                              p.realm || overview.realm,
                              p.name,
                            );
                            return (
                              <>
                                <tr
                                  key={p.guid}
                                  className={`clickable ${isOpen ? "selected-row" : ""}`}
                                  onClick={() =>
                                    setExpandedPlayer(isOpen ? null : p.guid)
                                  }
                                >
                                  {fightTab !== "taken" && (
                                    <td>
                                      {p.parsePct != null ? (
                                        <ParsePercentileBadge
                                          pct={p.parsePct}
                                        />
                                      ) : (
                                        <span className="meta">—</span>
                                      )}
                                    </td>
                                  )}
                                  <td>
                                    <div
                                      style={{
                                        display: "flex",
                                        alignItems: "center",
                                        gap: "7px",
                                        flexWrap: "wrap",
                                      }}
                                    >
                                      <a
                                        href={buildPlayerParseHref(
                                          effectiveFlavor,
                                          overview.code,
                                          fightDetail.summary.fightId,
                                          p.name,
                                          "summary",
                                        )}
                                        className="lf-player-name-btn"
                                        style={{ color: cCol }}
                                        title={`Open ${p.name}'s dedicated parse page (gear, casts & breakdown)`}
                                        onClick={(ev) => {
                                          if (
                                            ev.metaKey ||
                                            ev.ctrlKey ||
                                            ev.shiftKey ||
                                            ev.altKey ||
                                            ev.button !== 0
                                          ) {
                                            ev.stopPropagation();
                                            return;
                                          }
                                          ev.preventDefault();
                                          ev.stopPropagation();
                                          selectPlayerDrilldown(
                                            p.name,
                                            "summary",
                                          );
                                        }}
                                      >
                                        {p.name}
                                      </a>
                                      <span className="meta">{p.specName}</span>
                                      {p.avgItemLevel && p.avgItemLevel > 0 ? (
                                        <span
                                          className="lf-log-ilvl-mini"
                                          title={`Average Item Level ${p.avgItemLevel}`}
                                        >
                                          {p.avgItemLevel}
                                        </span>
                                      ) : null}
                                      {p.deaths > 0 && (
                                        <span className="death-inline">
                                          ☠ {p.deaths}
                                        </span>
                                      )}
                                      <a
                                        href={armoryHref}
                                        className="lf-inline-profile-btn"
                                        title={`View ${p.name}'s Armory Profile`}
                                        onClick={(ev) => ev.stopPropagation()}
                                      >
                                        <ShieldIcon />
                                      </a>
                                    </div>
                                  </td>
                                  <td>
                                    <div className="lf-meter-bar-cell">
                                      <div
                                        className="lf-meter-bar-fill"
                                        style={{
                                          width: `${barW}%`,
                                          background: `${cCol}44`,
                                          borderLeft: `3px solid ${cCol}`,
                                        }}
                                      />
                                      <span className="lf-meter-bar-label">
                                        {fmtCompact(val)}
                                        {fightTab === "damage"
                                          ? ` (${p.damagePct.toFixed(1)}%)`
                                          : ""}
                                      </span>
                                    </div>
                                  </td>
                                  <td
                                    style={{ textAlign: "right" }}
                                    className="meta"
                                  >
                                    {fightTab === "healing"
                                      ? `${p.overhealPct.toFixed(1)}%`
                                      : `${p.activePct.toFixed(0)}%`}
                                  </td>
                                  <td style={{ textAlign: "right" }}>
                                    <strong>{perSec.toFixed(1)}</strong>
                                  </td>
                                </tr>
                                {isOpen && (
                                  <tr key={`${p.guid}:abilities`}>
                                    <td
                                      colSpan={fightTab !== "taken" ? 5 : 4}
                                      className="lf-ability-drawer-td"
                                    >
                                      <AbilityBreakdownTable
                                        rows={
                                          fightTab === "healing"
                                            ? p.healingAbilities
                                            : fightTab === "taken"
                                              ? p.damageTakenAbilities
                                              : p.damageAbilities
                                        }
                                        totalAmount={val}
                                        flavor={effectiveFlavor}
                                        isHealing={fightTab === "healing"}
                                        isDamageTaken={fightTab === "taken"}
                                      />
                                    </td>
                                  </tr>
                                )}
                              </>
                            );
                          });
                        })()}
                      </tbody>
                    </table>
                  </div>
                )}

                {fightTab === "compare" && (
                  <PullComparePanel
                    reportCode={overview.code}
                    currentFight={fightDetail}
                    allFights={overview.fights}
                  />
                )}

                {fightTab === "replay" && (
                  <FightReplayViewer
                    zoneName={activeInstanceName}
                    bossName={fightDetail.summary.name}
                    bounds={fightDetail.replayBounds}
                    frames={fightDetail.replayFrames}
                  />
                )}

                {fightTab === "deaths" && (
                  <div className="lf-section-card">
                    <h3>
                      Player Deaths &amp; Event-by-Event Recaps (
                      {fightDetail.deaths.length})
                    </h3>
                    {fightDetail.deaths.length === 0 ? (
                      <p className="meta">
                        Zero player deaths occurred during this pull!
                      </p>
                    ) : (
                      <div className="lf-deaths-list">
                        {fightDetail.deaths.map((d, idx) => {
                          const open = expandedDeathIdx === idx;
                          return (
                            <div key={idx} className="lf-death-card">
                              <div
                                className="lf-death-header"
                                onClick={() =>
                                  setExpandedDeathIdx(open ? null : idx)
                                }
                              >
                                <div>
                                  <span className="lf-death-time">
                                    {fmtOffsetSec(d.offsetMs)}
                                  </span>
                                  <a
                                    href={buildPlayerParseHref(
                                      effectiveFlavor,
                                      overview.code,
                                      fightDetail.summary.fightId,
                                      d.playerName,
                                      "deaths",
                                    )}
                                    className="lf-player-name-btn"
                                    style={{
                                      color: wowClassColor(d.playerClass),
                                    }}
                                    onClick={(e) => {
                                      if (
                                        e.metaKey ||
                                        e.ctrlKey ||
                                        e.shiftKey ||
                                        e.altKey ||
                                        e.button !== 0
                                      ) {
                                        e.stopPropagation();
                                        return;
                                      }
                                      e.preventDefault();
                                      e.stopPropagation();
                                      selectPlayerDrilldown(
                                        d.playerName,
                                        "deaths",
                                      );
                                    }}
                                  >
                                    {d.playerName}
                                  </a>{" "}
                                  <span className="meta">
                                    killed by{" "}
                                    <CodexSpellLink
                                      name={d.killingAbility}
                                      flavor={effectiveFlavor}
                                    />{" "}
                                    (
                                    <a
                                      href={buildCodexNpcHref(
                                        effectiveFlavor,
                                        d.killingSource,
                                      )}
                                      className="lf-log-codex-link"
                                      onClick={(e) => e.stopPropagation()}
                                    >
                                      {d.killingSource}
                                    </a>
                                    {d.killingAmount > 0
                                      ? ` · ${d.killingAmount.toLocaleString()} dmg`
                                      : ""}
                                    )
                                  </span>
                                </div>
                                <span className="meta">
                                  {open ? "Hide Recap ▲" : "View 12s Recap ▼"}
                                </span>
                              </div>
                              {open && d.events.length > 0 && (
                                <table className="lf-sub-ability-table">
                                  <thead>
                                    <tr>
                                      <th>Time</th>
                                      <th>Type</th>
                                      <th>Ability</th>
                                      <th>Source</th>
                                      <th style={{ textAlign: "right" }}>
                                        Amount
                                      </th>
                                    </tr>
                                  </thead>
                                  <tbody>
                                    {d.events.map((ev, ei) => (
                                      <tr key={ei}>
                                        <td className="meta">
                                          {fmtOffsetSec(ev.offsetMs)}
                                        </td>
                                        <td>
                                          <span
                                            style={{
                                              color:
                                                ev.kind === "heal"
                                                  ? "#4ade80"
                                                  : "#f87171",
                                              fontWeight: 600,
                                            }}
                                          >
                                            {ev.kind === "heal"
                                              ? "+HEAL"
                                              : "-DMG"}
                                          </span>
                                        </td>
                                        <td>
                                          <CodexSpellLink
                                            spellId={ev.spellId}
                                            name={ev.abilityName}
                                            flavor={effectiveFlavor}
                                          />
                                          {ev.crit && (
                                            <span
                                              className="lf-codex-chip elite"
                                              style={{ marginLeft: "6px" }}
                                            >
                                              Crit
                                            </span>
                                          )}
                                          {ev.crushing && (
                                            <span
                                              className="lf-codex-chip boss"
                                              style={{ marginLeft: "6px" }}
                                            >
                                              Crushing
                                            </span>
                                          )}
                                        </td>
                                        <td className="meta">
                                          <a
                                            href={buildCodexNpcHref(
                                              effectiveFlavor,
                                              ev.sourceName,
                                            )}
                                            className="lf-log-codex-link"
                                          >
                                            {ev.sourceName}
                                          </a>
                                        </td>
                                        <td
                                          style={{
                                            textAlign: "right",
                                            color:
                                              ev.kind === "heal"
                                                ? "#4ade80"
                                                : "#fca5a5",
                                          }}
                                        >
                                          {ev.kind === "heal" ? "+" : "-"}
                                          {ev.amount.toLocaleString()}
                                          {ev.overkill > 0
                                            ? ` (${ev.overkill} overkill)`
                                            : ""}
                                        </td>
                                      </tr>
                                    ))}
                                  </tbody>
                                </table>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>
                )}

                {/* TAB: BUFFS, WORLD BUFFS & CONSUMABLES */}
                {fightTab === "buffs" && (
                  <div className="lf-section-card">
                    <h3>Buffs, World Buffs &amp; Consumables</h3>
                    <RaidPrepCostChecker
                      flavor={effectiveFlavor}
                      realm={overview?.realm || ""}
                      players={fightDetail.players}
                      onNotify={notify}
                    />
                    <table className="lf-data-table">
                      <thead>
                        <tr>
                          <th>Player</th>
                          <th>World Buffs</th>
                          <th>Consumables Used / Active</th>
                          <th>Top Aura Uptimes</th>
                        </tr>
                      </thead>
                      <tbody>
                        {fightDetail.players.map((p) => (
                          <tr key={p.guid}>
                            <td>
                              <a
                                href={buildPlayerParseHref(
                                  effectiveFlavor,
                                  overview.code,
                                  fightDetail.summary.fightId,
                                  p.name,
                                  "buffs",
                                )}
                                className="lf-player-name-btn"
                                style={{ color: wowClassColor(p.className) }}
                                onClick={(e) => {
                                  if (
                                    e.metaKey ||
                                    e.ctrlKey ||
                                    e.shiftKey ||
                                    e.altKey ||
                                    e.button !== 0
                                  )
                                    return;
                                  e.preventDefault();
                                  selectPlayerDrilldown(p.name, "buffs");
                                }}
                              >
                                {p.name}
                              </a>
                              <div className="meta">{p.specName}</div>
                            </td>
                            <td>
                              {p.worldBuffs.length > 0 ? (
                                <div className="lf-badge-wrap">
                                  {p.worldBuffs.map((wb) => (
                                    <CodexAuraChip
                                      key={wb}
                                      name={wb}
                                      flavor={effectiveFlavor}
                                      buffs={p.buffs}
                                      variant="forever"
                                    />
                                  ))}
                                </div>
                              ) : (
                                <span className="meta">—</span>
                              )}
                            </td>
                            <td>
                              {p.consumables.length > 0 ? (
                                <div className="lf-badge-wrap">
                                  {p.consumables.map((c) => (
                                    <CodexAuraChip
                                      key={c}
                                      name={c}
                                      flavor={effectiveFlavor}
                                      buffs={p.buffs}
                                      variant="live"
                                    />
                                  ))}
                                </div>
                              ) : (
                                <span className="meta">None recorded</span>
                              )}
                            </td>
                            <td className="meta">
                              {p.buffs.slice(0, 4).map((b, bi) => (
                                <span key={`${b.spellId}:${b.name}`}>
                                  {bi > 0 ? " · " : ""}
                                  <CodexSpellLink
                                    spellId={b.spellId}
                                    name={b.name}
                                    flavor={effectiveFlavor}
                                  />{" "}
                                  ({b.uptimePct.toFixed(0)}%)
                                </span>
                              ))}
                              {p.buffs.length === 0 && "—"}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}

                {/* TAB: CASTS, INTERRUPTS & DISPELS */}
                {fightTab === "casts" && (
                  <div className="lf-summary-columns">
                    <div className="lf-section-card">
                      <h3>Casts &amp; Activity (CPM)</h3>
                      <div className="meta" style={{ marginBottom: "8px" }}>
                        Click any player to inspect their full spell cast
                        breakdown &amp; gear.
                      </div>
                      <table className="lf-data-table">
                        <thead>
                          <tr>
                            <th>Player</th>
                            <th style={{ textAlign: "right" }}>Casts</th>
                            <th style={{ textAlign: "right" }}>CPM</th>
                            <th style={{ textAlign: "right" }}>Interrupts</th>
                            <th style={{ textAlign: "right" }}>Dispels</th>
                          </tr>
                        </thead>
                        <tbody>
                          {sortedPlayersForTab.map((p) => {
                            const isOpen = expandedPlayer === `casts:${p.guid}`;
                            return (
                              <>
                                <tr
                                  key={p.guid}
                                  className={`clickable ${isOpen ? "selected-row" : ""}`}
                                  onClick={() =>
                                    setExpandedPlayer(
                                      isOpen ? null : `casts:${p.guid}`,
                                    )
                                  }
                                >
                                  <td>
                                    <a
                                      href={buildPlayerParseHref(
                                        effectiveFlavor,
                                        overview.code,
                                        fightDetail.summary.fightId,
                                        p.name,
                                        "casts",
                                      )}
                                      className="lf-player-name-btn"
                                      style={{
                                        color: wowClassColor(p.className),
                                      }}
                                      onClick={(e) => {
                                        if (
                                          e.metaKey ||
                                          e.ctrlKey ||
                                          e.shiftKey ||
                                          e.altKey ||
                                          e.button !== 0
                                        ) {
                                          e.stopPropagation();
                                          return;
                                        }
                                        e.preventDefault();
                                        e.stopPropagation();
                                        selectPlayerDrilldown(p.name, "casts");
                                      }}
                                    >
                                      {p.name}
                                    </a>{" "}
                                    <span className="meta">{p.specName}</span>
                                  </td>
                                  <td style={{ textAlign: "right" }}>
                                    {p.casts}
                                  </td>
                                  <td style={{ textAlign: "right" }}>
                                    <strong>{p.cpm.toFixed(1)}</strong>
                                  </td>
                                  <td style={{ textAlign: "right" }}>
                                    {p.interrupts || "—"}
                                  </td>
                                  <td style={{ textAlign: "right" }}>
                                    {p.dispels || "—"}
                                  </td>
                                </tr>
                                {isOpen && (
                                  <tr key={`${p.guid}:casts-drawer`}>
                                    <td
                                      colSpan={5}
                                      className="lf-ability-drawer-td"
                                    >
                                      <CastsBreakdownTable
                                        rows={p.castAbilities ?? []}
                                        totalCasts={p.casts}
                                        durationMs={
                                          fightDetail.summary.durationMs
                                        }
                                        flavor={effectiveFlavor}
                                      />
                                    </td>
                                  </tr>
                                )}
                              </>
                            );
                          })}
                        </tbody>
                      </table>
                    </div>

                    <div className="lf-section-card">
                      <h3>
                        Interrupts &amp; Dispels Log (
                        {fightDetail.mechanics.length})
                      </h3>
                      {fightDetail.mechanics.length === 0 ? (
                        <p className="meta">
                          No interrupts or dispels recorded on this pull.
                        </p>
                      ) : (
                        <table className="lf-data-table">
                          <thead>
                            <tr>
                              <th>Time</th>
                              <th>Player</th>
                              <th>Action</th>
                              <th>Spell / Target</th>
                            </tr>
                          </thead>
                          <tbody>
                            {fightDetail.mechanics.map((m, idx) => (
                              <tr key={idx}>
                                <td className="meta">
                                  {fmtOffsetSec(m.offsetMs)}
                                </td>
                                <td>
                                  <a
                                    href={buildPlayerParseHref(
                                      effectiveFlavor,
                                      overview.code,
                                      fightDetail.summary.fightId,
                                      m.actorName,
                                      "casts",
                                    )}
                                    className="lf-player-name-btn"
                                    style={{
                                      color: wowClassColor(m.actorClass),
                                    }}
                                    onClick={(e) => {
                                      if (
                                        e.metaKey ||
                                        e.ctrlKey ||
                                        e.shiftKey ||
                                        e.altKey ||
                                        e.button !== 0
                                      )
                                        return;
                                      e.preventDefault();
                                      selectPlayerDrilldown(
                                        m.actorName,
                                        "casts",
                                      );
                                    }}
                                  >
                                    {m.actorName}
                                  </a>
                                </td>
                                <td>
                                  <span className="lf-codex-chip">
                                    {m.kind.toUpperCase()}
                                  </span>
                                </td>
                                <td>
                                  <CodexSpellLink
                                    name={m.extraSpellName}
                                    flavor={effectiveFlavor}
                                  />{" "}
                                  <span className="meta">
                                    on{" "}
                                    <a
                                      href={buildCodexNpcHref(
                                        effectiveFlavor,
                                        m.targetName,
                                      )}
                                      className="lf-log-codex-link"
                                    >
                                      {m.targetName}
                                    </a>
                                  </span>
                                </td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      )}
                    </div>
                  </div>
                )}

                {/* TAB: CLOUD RAW EVENTS EXPLORER */}
                {fightTab === "events" && (
                  <div className="lf-section-card">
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
                        <h3 style={{ margin: 0 }}>
                          Raw Combat Log Events Explorer
                        </h3>
                        <div className="meta">
                          {!rawEntireReport && fightDetail.summary.rawStartLine
                            ? `Lines ${fightDetail.summary.rawStartLine.toLocaleString()}–${(fightDetail.summary.rawEndLine ?? fightDetail.summary.rawStartLine).toLocaleString()} for ${fightDetail.summary.name}`
                            : "Entire Raid Report"}
                        </div>
                      </div>
                    </div>

                        <div className="lf-raw-events-toolbar">
                          <div className="lf-kind-pills">
                            {(
                              [
                                ["all", "All"],
                                ["damage", "Damage"],
                                ["heal", "Healing"],
                                ["cast", "Casts"],
                                ["aura", "Buffs / Auras"],
                                ["interrupt", "Interrupts"],
                                ["death", "Deaths"],
                              ] as const
                            ).map(([id, lbl]) => (
                              <button
                                key={id}
                                type="button"
                                className={rawEventType === id ? "active" : ""}
                                onClick={() => setRawEventType(id)}
                              >
                                {lbl}
                              </button>
                            ))}
                          </div>

                          <select
                            className="lf-select"
                            value={rawActorFilter}
                            onChange={(e) =>
                              setRawActorFilter(e.currentTarget.value)
                            }
                          >
                            <option value="">All Raiders &amp; NPCs</option>
                            {fightDetail.players.map((p) => (
                              <option key={p.guid} value={p.name}>
                                {p.name} ({p.className})
                              </option>
                            ))}
                          </select>

                          <input
                            type="text"
                            className="lf-text-input"
                            style={{ flex: 1, minWidth: "180px" }}
                            placeholder="Filter spell, actor, or CLEU text (e.g. Stormstrike, Crushing)..."
                            value={rawTextQuery}
                            onChange={(e) =>
                              setRawTextQuery(e.currentTarget.value)
                            }
                          />

                          <label
                            className="meta"
                            style={{
                              display: "inline-flex",
                              alignItems: "center",
                              gap: "5px",
                              cursor: "pointer",
                            }}
                          >
                            <input
                              type="checkbox"
                              checked={rawEntireReport}
                              onChange={(e) =>
                                setRawEntireReport(e.currentTarget.checked)
                              }
                            />
                            <span>Entire Report</span>
                          </label>

                          <label
                            className="meta"
                            style={{
                              display: "inline-flex",
                              alignItems: "center",
                              gap: "5px",
                              cursor: "pointer",
                            }}
                          >
                            <input
                              type="checkbox"
                              checked={showRawCleuLines}
                              onChange={(e) =>
                                setShowRawCleuLines(e.currentTarget.checked)
                              }
                            />
                            <span>Raw CLEU</span>
                          </label>
                        </div>

                        {loadingRawEvents ? (
                          <div className="empty-state">
                            <RefreshIcon />
                            <p>Streaming raw CLEU lines from Cloud archive...</p>
                          </div>
                        ) : !rawEventsPage || !rawEventsPage.hasRawLog ? (
                          <div className="empty-state">
                            <BarChartIcon />
                            <p>
                              This report was uploaded as a summary-only log
                              without a Cloud <code>raw.log.gz</code> archive.
                            </p>
                            <p className="meta">
                              All new Desktop &amp; Web uploads automatically
                              include the compressed raw combat log for full
                              Cloud Raw Events viewing!
                            </p>
                          </div>
                        ) : rawEventsPage.events.length === 0 ? (
                          <div className="empty-state">
                            <SearchIcon />
                            <p>
                              No raw combat log events matched your current
                              filters.
                            </p>
                          </div>
                        ) : (
                          <>
                            <div
                              style={{
                                display: "flex",
                                justifyContent: "space-between",
                                alignItems: "center",
                                margin: "8px 0",
                                flexWrap: "wrap",
                                gap: "8px",
                              }}
                            >
                              <span className="meta">
                                Showing{" "}
                                <strong>
                                  {(rawEventsPage.offset + 1).toLocaleString()}–
                                  {(
                                    rawEventsPage.offset +
                                    rawEventsPage.events.length
                                  ).toLocaleString()}
                                </strong>{" "}
                                of{" "}
                                <strong>
                                  {rawEventsPage.totalMatched.toLocaleString()}
                                  {rawEventsPage.totalMatched >=
                                  rawEventsPage.offset +
                                    RAW_PAGE_LIMIT +
                                    5000
                                    ? "+"
                                    : ""}
                                </strong>{" "}
                                matching events
                              </span>
                              <div style={{ display: "flex", gap: "6px" }}>
                                <button
                                  type="button"
                                  className="lf-mini-btn"
                                  disabled={rawOffset === 0}
                                  onClick={() =>
                                    setRawOffset((o) =>
                                      Math.max(0, o - RAW_PAGE_LIMIT),
                                    )
                                  }
                                >
                                  ← Prev {RAW_PAGE_LIMIT}
                                </button>
                                <button
                                  type="button"
                                  className="lf-mini-btn"
                                  disabled={
                                    rawEventsPage.offset +
                                      rawEventsPage.events.length >=
                                    rawEventsPage.totalMatched
                                  }
                                  onClick={() =>
                                    setRawOffset((o) => o + RAW_PAGE_LIMIT)
                                  }
                                >
                                  Next {RAW_PAGE_LIMIT} →
                                </button>
                              </div>
                            </div>

                            <table className="lf-sub-ability-table lf-raw-events-table">
                              <thead>
                                <tr>
                                  <th style={{ width: "68px" }}>Line</th>
                                  <th style={{ width: "96px" }}>Time</th>
                                  <th style={{ width: "165px" }}>Subevent</th>
                                  <th>Source → Target</th>
                                  <th>Ability / Spell</th>
                                  <th style={{ textAlign: "right" }}>
                                    Amount / Detail
                                  </th>
                                </tr>
                              </thead>
                              <tbody>
                                {rawEventsPage.events.map((ev) => (
                                  <>
                                    <tr key={ev.lineNo}>
                                      <td className="meta">
                                        #{ev.lineNo.toLocaleString()}
                                      </td>
                                      <td className="lf-mono-cell">
                                        {ev.timestamp}
                                      </td>
                                      <td>
                                        <span className="lf-event-badge">
                                          {ev.subevent}
                                        </span>
                                      </td>
                                      <td>
                                        <strong>
                                          {ev.sourceName || "Environment"}
                                        </strong>
                                        {ev.destName ? (
                                          <>
                                            {" "}
                                            <span className="meta">→</span>{" "}
                                            <span>{ev.destName}</span>
                                          </>
                                        ) : null}
                                      </td>
                                      <td>
                                        {ev.spellName ? (
                                          <CodexSpellLink
                                            spellId={ev.spellId}
                                            name={ev.spellName}
                                            flavor={effectiveFlavor}
                                          />
                                        ) : (
                                          <span className="meta">—</span>
                                        )}
                                      </td>
                                      <td
                                        style={{ textAlign: "right" }}
                                        className="lf-mono-cell"
                                      >
                                        {ev.detail || "—"}
                                      </td>
                                    </tr>
                                    {showRawCleuLines && (
                                      <tr key={`${ev.lineNo}:raw`}>
                                        <td colSpan={6} className="lf-raw-cleu-td">
                                          <code>{ev.rawLine}</code>
                                        </td>
                                      </tr>
                                    )}
                                  </>
                                ))}
                              </tbody>
                            </table>
                          </>
                        )}
                      </div>
                    )}

                    {/* TAB: RAID COACH */}
                    {fightTab === "coach" && (
                      <div className="lf-section-card">
                        <h3
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: "8px",
                          }}
                        >
                          <ShieldIcon />
                          <span>Automated Raid Coach Analysis</span>
                        </h3>
                        <div className="lf-coach-stack">
                          {fightDetail.coachTips.map((tip, idx) => (
                            <div
                              key={idx}
                              className={`lf-coach-card ${tip.severity}`}
                            >
                              <div className="lf-coach-title">
                                <span className="lf-codex-chip">{tip.category}</span>
                                <strong>{tip.title}</strong>
                              </div>
                              <p>{tip.detail}</p>
                              {tip.marketQuery && props.onJumpToMarket && (
                                <button
                                  type="button"
                                  className="lf-mini-btn"
                                  onClick={() =>
                                    props.onJumpToMarket?.(tip.marketQuery!)
                                  }
                                >
                                  <TrendingUpIcon />
                                  <span>
                                    View {tip.marketQuery} Price in AH Market
                                  </span>
                                </button>
                              )}
                            </div>
                          ))}
                        </div>
                      </div>
                    )}
                  </>
            )}
          </div>
        ) : route.mode === "rankings" ? (
          /* =================================================================
             MODE 2: BOSS RANKINGS LEADERBOARD (Seamless Pivot)
             ================================================================= */
          <div style={{ display: "flex", flexDirection: "column", gap: "14px" }}>
          <div className="lf-log-pivot-bar">
            <div className="lf-log-pivot-left">
              <a
                href={`/${flSlug}/logs`}
                className="lf-mini-btn"
                onClick={(e) => {
                  if (
                    e.metaKey ||
                    e.ctrlKey ||
                    e.shiftKey ||
                    e.altKey ||
                    e.button !== 0
                  )
                    return;
                  e.preventDefault();
                  setRoute({ mode: "reports", reportCode: null });
                }}
              >
                ← Reports
              </a>
              {rankingsData && rankingsData.encounters.length > 0 && (
                <select
                  className="lf-select"
                  value={String(
                    rankEncounterId ?? rankingsData.activeEncounterId ?? "",
                  )}
                  onChange={(e) =>
                    setRankEncounterId(Number(e.currentTarget.value))
                  }
                >
                  {rankingsData.encounters.map((enc) => (
                    <option key={enc.encounterId} value={String(enc.encounterId)}>
                      {enc.bossName} ({enc.zoneName} · {enc.sampleKills} kills)
                    </option>
                  ))}
                </select>
              )}
              <select
                className="lf-select"
                value={rankClass}
                onChange={(e) => setRankClass(e.currentTarget.value)}
              >
                <option value="">All Classes</option>
                {CLASS_FILTERS.filter(Boolean).map((c) => (
                  <option key={c} value={c}>
                    {c}
                  </option>
                ))}
              </select>
            </div>
            <div className="lf-log-pivot-right">
              <div className="lf-kind-pills">
                <button
                  type="button"
                  className={rankMetric === "dps" ? "active" : ""}
                  onClick={() => setRankMetric("dps")}
                >
                  DPS
                </button>
                <button
                  type="button"
                  className={rankMetric === "hps" ? "active" : ""}
                  onClick={() => setRankMetric("hps")}
                >
                  HPS
                </button>
              </div>
            </div>
          </div>

          <SpeedrunsLeaderboardPanel
            flavor={flavor}
            onOpenReport={(code, fightId) => {
              setRoute({ mode: "reports", reportCode: code, fightId: fightId ?? null });
            }}
          />
          <div className="lf-section-card">
            <h3 style={{ margin: "0 0 12px", display: "flex", alignItems: "center", gap: "7px" }}>
              <FlameIcon />
              <span>Boss Parse Leaderboards</span>
            </h3>

            {loadingRankings ? (
              <div className="empty-state">
                <RefreshIcon />
                <p>Loading boss rankings...</p>
              </div>
            ) : !rankingsData || rankingsData.rankings.length === 0 ? (
              <div className="empty-state">
                <FlameIcon />
                <p>No boss kills indexed for this filter yet.</p>
                <p className="meta">
                  Upload a raid or dungeon combat log to populate boss
                  leaderboards!
                </p>
              </div>
            ) : (
              <table className="lf-data-table">
                <thead>
                  <tr>
                    <th style={{ width: "54px" }}>Rank</th>
                    <th style={{ width: "64px" }}>Parse</th>
                    <th>Character</th>
                    <th>Spec</th>
                    <th>Duration</th>
                    <th style={{ textAlign: "right" }}>
                      {rankMetric.toUpperCase()}
                    </th>
                    <th style={{ textAlign: "right" }}>Log</th>
                  </tr>
                </thead>
                <tbody>
                  {rankingsData.rankings.map((row) => {
                    const armHref = buildArmoryCharacterHref(
                      flavor,
                      row.realm,
                      row.charName,
                    );
                    return (
                      <tr
                        key={`${row.reportCode}:${row.fightId}:${row.charName}`}
                        className="clickable"
                        onClick={() =>
                          setRoute({
                            mode: "reports",
                            reportCode: row.reportCode,
                            fightId: row.fightId,
                            player: row.charName,
                            tab: "summary",
                          })
                        }
                      >
                        <td>
                          <strong>#{row.rank}</strong>
                        </td>
                        <td>
                          <ParsePercentileBadge pct={row.parsePct} />
                        </td>
                        <td>
                          <div style={{ display: "inline-flex", alignItems: "center", gap: "6px" }}>
                            <button
                              type="button"
                              className="lf-player-name-btn"
                              style={{ color: wowClassColor(row.className) }}
                              onClick={(e) => {
                                e.stopPropagation();
                                setRoute({
                                  mode: "character",
                                  charName: row.charName,
                                  charRealm: row.realm,
                                });
                              }}
                            >
                              {row.charName}
                            </button>
                            <span className="meta">{row.realm}</span>
                            <a
                              href={armHref}
                              className="lf-inline-profile-btn"
                              title={`View ${row.charName}'s Armory Profile`}
                              onClick={(e) => e.stopPropagation()}
                            >
                              <ShieldIcon />
                            </a>
                          </div>
                        </td>
                        <td className="meta">
                          {row.specName} {row.className}
                        </td>
                        <td className="meta">{fmtDur(row.durationMs)}</td>
                        <td style={{ textAlign: "right" }}>
                          <strong>
                            {(rankMetric === "hps" ? row.hps : row.dps).toFixed(1)}
                          </strong>
                        </td>
                        <td style={{ textAlign: "right" }} className="meta">
                          Inspect →
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            )}
          </div>
          </div>
        ) : (
          /* =================================================================
             MODE 3: CHARACTER PARSE PROFILE (Seamless Pivot + Armory Backlink)
             ================================================================= */
          <div style={{ display: "flex", flexDirection: "column", gap: "14px" }}>
            <div className="lf-log-pivot-bar">
              <div className="lf-log-pivot-left" style={{ flex: 1 }}>
                <a
                  href={`/${flSlug}/logs`}
                  className="lf-mini-btn"
                  onClick={(e) => {
                    if (
                      e.metaKey ||
                      e.ctrlKey ||
                      e.shiftKey ||
                      e.altKey ||
                      e.button !== 0
                    )
                      return;
                    e.preventDefault();
                    setRoute({ mode: "reports", reportCode: null });
                  }}
                >
                  ← Reports
                </a>
                <form
                  style={{
                    display: "flex",
                    gap: "8px",
                    flexWrap: "wrap",
                    alignItems: "center",
                    flex: 1,
                  }}
                  onSubmit={(e) => {
                    e.preventDefault();
                    setRoute({
                      mode: "character",
                      charName: charSearchName.trim(),
                      charRealm: charSearchRealm.trim(),
                    });
                    void loadCharacter(charSearchName, charSearchRealm);
                  }}
                >
                  <input
                    type="text"
                    className="lf-text-input"
                    style={{ flex: 2, minWidth: "170px" }}
                    placeholder="Character Name (e.g. Antonio Sanctus)"
                    value={charSearchName}
                    onChange={(e) => setCharSearchName(e.currentTarget.value)}
                  />
                  <input
                    type="text"
                    className="lf-text-input"
                    style={{ flex: 1, minWidth: "120px" }}
                    placeholder="Realm (optional)"
                    value={charSearchRealm}
                    onChange={(e) => setCharSearchRealm(e.currentTarget.value)}
                  />
                  <button type="submit" className="primary" disabled={loadingChar}>
                    <SearchIcon />
                    <span>Lookup</span>
                  </button>
                </form>
              </div>
              <div className="lf-log-pivot-right">
                {charProfile && (
                  <a
                    href={buildArmoryCharacterHref(
                      flavor,
                      charProfile.realm,
                      charProfile.name,
                    )}
                    className="lf-mini-btn lf-armory-cta"
                  >
                    <ShieldIcon />
                    <span>Armory Profile</span>
                    <ExternalLinkIcon />
                  </a>
                )}
              </div>
            </div>

            {props.knownCharacters && props.knownCharacters.length > 0 && (
              <div
                style={{
                  display: "flex",
                  gap: "6px",
                  flexWrap: "wrap",
                  alignItems: "center",
                }}
              >
                <span className="meta">Your Characters:</span>
                {props.knownCharacters.slice(0, 8).map((c) => (
                  <button
                    type="button"
                    key={`${c.realm}:${c.name}`}
                    className="lf-zone-pill"
                    onClick={() => {
                      setCharSearchName(c.name);
                      setCharSearchRealm(c.realm);
                      setRoute({
                        mode: "character",
                        charName: c.name,
                        charRealm: c.realm,
                      });
                    }}
                  >
                    <span style={{ color: wowClassColor(c.className) }}>
                      {c.name}
                    </span>
                    <span className="lf-zone-pill-lvl">{c.realm}</span>
                  </button>
                ))}
              </div>
            )}

            {loadingChar ? (
              <div className="empty-state">
                <RefreshIcon />
                <p>Loading character parses...</p>
              </div>
            ) : charProfile ? (
              <div style={{ display: "flex", flexDirection: "column", gap: "14px" }}>
                <div className="lf-section-card">
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      flexWrap: "wrap",
                      gap: "12px",
                      marginBottom: "14px",
                    }}
                  >
                    <div>
                      <div style={{ display: "flex", alignItems: "center", gap: "8px", flexWrap: "wrap" }}>
                        <h2
                          style={{
                            margin: 0,
                            color: wowClassColor(charProfile.className),
                          }}
                        >
                          {charProfile.name}
                        </h2>
                        {charArmory && charArmory.avgItemLevel > 0 && (
                          <span className="lf-codex-chip forever">
                            iLvl {charArmory.avgItemLevel}
                          </span>
                        )}
                        {charArmory?.guildName && (
                          <span className="lf-codex-chip">
                            &lt;{charArmory.guildName}&gt;
                          </span>
                        )}
                      </div>
                      <div className="meta" style={{ marginTop: "3px" }}>
                        {charProfile.realm} • {charProfile.specName}{" "}
                        {charProfile.className}
                        {charArmory?.faction ? ` • ${charArmory.faction}` : ""}
                      </div>
                    </div>

                    <div className="lf-kpi-row">
                      <div className="lf-kpi-box">
                        <span className="meta">Best Perf. Avg</span>
                        <strong
                          style={{
                            color: parseBracketColor(charProfile.bestAvgParse),
                          }}
                        >
                          {charProfile.bestAvgParse.toFixed(1)}
                        </strong>
                      </div>
                      <div className="lf-kpi-box">
                        <span className="meta">Median %</span>
                        <strong
                          style={{
                            color: parseBracketColor(charProfile.medianParse),
                          }}
                        >
                          {charProfile.medianParse.toFixed(0)}
                        </strong>
                      </div>
                      <div className="lf-kpi-box">
                        <span className="meta">Total Kills</span>
                        <strong>{charProfile.totalKills}</strong>
                      </div>
                    </div>
                  </div>

                  <table className="lf-data-table">
                    <thead>
                      <tr>
                        <th>Boss</th>
                        <th>Instance</th>
                        <th>Best %</th>
                        <th style={{ textAlign: "right" }}>Best DPS</th>
                        <th style={{ textAlign: "right" }}>Kills</th>
                        <th style={{ textAlign: "right" }}>Fastest</th>
                        <th style={{ textAlign: "right" }}>Parse</th>
                      </tr>
                    </thead>
                    <tbody>
                      {charProfile.bosses.map((b) => {
                        const parseHref = buildPlayerParseHref(
                          flavor,
                          b.bestReportCode,
                          b.bestFightId,
                          charProfile.name,
                          "summary",
                        );
                        return (
                          <tr
                            key={b.encounterId}
                            className="clickable"
                            onClick={() =>
                              setRoute({
                                mode: "reports",
                                reportCode: b.bestReportCode,
                                fightId: b.bestFightId,
                                player: charProfile.name,
                                tab: "summary",
                              })
                            }
                          >
                            <td>
                              <a
                                href={buildCodexNpcHref(flavor, b.bossName)}
                                className="lf-log-codex-link"
                                onClick={(e) => e.stopPropagation()}
                              >
                                <strong className="lf-log-codex-spell-name">
                                  {b.bossName}
                                </strong>
                              </a>
                            </td>
                            <td>
                              <a
                                href={buildCodexAreaHref(flavor, b.zoneName)}
                                className="lf-codex-chip forever lf-log-codex-chip-link"
                                onClick={(e) => e.stopPropagation()}
                              >
                                {b.zoneName}
                              </a>
                            </td>
                            <td>
                              <ParsePercentileBadge pct={b.bestParsePct} />
                            </td>
                            <td style={{ textAlign: "right" }}>
                              <strong>
                                {Math.max(b.bestDps, b.bestHps).toFixed(1)}
                              </strong>
                            </td>
                            <td style={{ textAlign: "right" }}>{b.kills}</td>
                            <td style={{ textAlign: "right" }} className="meta">
                              {fmtDur(b.fastestMs)}
                            </td>
                            <td style={{ textAlign: "right" }}>
                              <a
                                href={parseHref}
                                className="lf-log-row-link meta"
                                onClick={(e) => {
                                  if (
                                    e.metaKey ||
                                    e.ctrlKey ||
                                    e.shiftKey ||
                                    e.altKey ||
                                    e.button !== 0
                                  ) {
                                    e.stopPropagation();
                                    return;
                                  }
                                  e.preventDefault();
                                  e.stopPropagation();
                                  setRoute({
                                    mode: "reports",
                                    reportCode: b.bestReportCode,
                                    fightId: b.bestFightId,
                                    player: charProfile.name,
                                    tab: "summary",
                                  });
                                }}
                              >
                                Inspect →
                              </a>
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>

                {charArmory && charArmory.equipment.length > 0 && (
                  <div className="lf-section-card">
                    <div className="lf-section-head-row">
                      <div>
                        <h3 style={{ margin: 0 }}>
                          Armory Equipped Gear ({charArmory.equipment.length}{" "}
                          slots)
                        </h3>
                        <div className="meta">
                          Latest indexed gear from Armory &amp; combat logs
                        </div>
                      </div>
                      <a
                        href={buildArmoryCharacterHref(
                          flavor,
                          charProfile.realm,
                          charProfile.name,
                        )}
                        className="lf-mini-btn lf-armory-cta"
                      >
                        <ShieldIcon />
                        <span>Full Armory Profile →</span>
                      </a>
                    </div>
                    <EquippedGearGrid
                      gear={charArmory.equipment.map((eq) => ({
                        slot: eq.slot,
                        itemId: eq.itemId,
                        itemLevel: eq.itemLevel,
                        enchantId: eq.enchantId,
                        name: eq.name,
                        icon: eq.icon,
                        quality: eq.quality,
                      }))}
                      flavor={flavor}
                    />
                  </div>
                )}
              </div>
            ) : (
              <div className="empty-state">
                <UserIcon />
                <p>
                  Enter a character name above to inspect their best boss parses
                  and kill history.
                </p>
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
