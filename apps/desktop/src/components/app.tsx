import {
  lazy,
  Suspense,
  useEffect,
  useMemo,
  useRef,
  useState,
  type FormEvent,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { api, type AppUpdateCheckResult, type DeepLinkInstall } from "../lib/api";
import { renderRichDescription } from "../lib/rich-text";
import { STARTER_PACKS, type StarterPack } from "../lib/starter-packs";
import {
  CandlestickChart,
  CopperPrice,
  formatCopperText,
  matchCooldownProfit,
  RAID_ROLE_PRESETS,
  Sparkline,
} from "@liteforge/ui/components/market-helpers";
import type { SelectedCodexEntity } from "@liteforge/ui/components/codex-view";
import type { ArmoryViewMode, PlannerDraftSeed } from "@liteforge/ui/components/armory-view";
import { WowItemTrigger } from "@liteforge/ui/components/wow-tooltip";
import {
  BarChartIcon,
  BrandMark,
  CheckIcon,
  CloudIcon,
  CompassIcon,
  CopyIcon,
  DownloadIcon,
  ExternalLinkIcon,
  FilterIcon,
  FlameIcon,
  FolderIcon,
  FolderPlusIcon,
  GlobeIcon,
  GridIcon,
  HelpCircleIcon,
  ListIcon,
  MapIcon,
  MonitorIcon,
  PackageIcon,
  PinIcon,
  PlayIcon,
  RefreshIcon,
  SearchIcon,
  SettingsIcon,
  ShareIcon,
  ShieldIcon,
  SortIcon,
  StarIcon,
  TrashIcon,
  TrendingUpIcon,
  UndoIcon,
  UploadIcon,
  UserIcon,
} from "@liteforge/ui/components/icons";
const preloadGuideView = () =>
  import("./guide-view").then((m) => ({ default: m.GuideView }));
const preloadParsesView = () =>
  import("./parses-view").then((m) => ({ default: m.ParsesView }));
const preloadCodexView = () =>
  import("@liteforge/ui/components/codex-view").then((m) => ({ default: m.CodexView }));
const preloadArmoryView = () =>
  import("@liteforge/ui/components/armory-view").then((m) => ({ default: m.ArmoryView }));

const LazyGuideView = lazy(preloadGuideView);
const LazyParsesView = lazy(preloadParsesView);
const LazyCodexView = lazy(preloadCodexView);
const LazyArmoryView = lazy(preloadArmoryView);
import {
  DEFAULT_SERVER_BASE,
  canonicalizeCustomServerBase,
  setSharedServerBase,
  sharedClient,
} from "@liteforge/ui/lib/client";
import { getFlavorInfo } from "@liteforge/ui/lib/flavors";
import type { CodexSyncSummary } from "@liteforge/ui/lib/types";
import type {
  AddonDetails,
  AddonHealthIssue,
  AddonProgressEvent,
  AllMarketSearchResult,
  ApiKeyStatus,
  AppConfig,
  BackupInfo,
  CloudWtfBackupSummary,
  CommunityPackSummary,
  CustomAddonPack,
  CustomMarketList,
  ExportedAddonEntry,
  InstalledAddonView,
  ItemCandlesResponse,
  LiteForgeAuthStatus,
  MachineInfo,
  MarketListItem,
  MarketSnapshot,
  ProviderKind,
  ReleaseChannel,
  SavedVarItem,
  SearchResult,
  TradeskillSnapshot,
  WowClient,
  WowFlavor,
} from "../lib/types";

interface CategoryDef {
  label: string;
  cfId: number | null;
  wowiId: number | null;
}

const CATEGORIES: CategoryDef[] = [
  { label: "Boss Encounters", cfId: 1014, wowiId: 26 },
  { label: "Action Bars", cfId: 1018, wowiId: 19 },
  { label: "Bags & Inventory", cfId: 1009, wowiId: 20 },
  { label: "Combat", cfId: 1019, wowiId: 25 },
  { label: "Unit Frames", cfId: 1016, wowiId: 21 },
  { label: "Map & Minimap", cfId: 1011, wowiId: 24 },
  { label: "Quests & Leveling", cfId: 1013, wowiId: 18 },
  { label: "Auction & Economy", cfId: 1002, wowiId: null },
  { label: "Buffs & Debuffs", cfId: 1005, wowiId: 22 },
  { label: "Professions", cfId: 1015, wowiId: 40 },
  { label: "Chat", cfId: 1001, wowiId: null },
  { label: "PvP", cfId: 1004, wowiId: null },
  { label: "UI & Misc", cfId: 1017, wowiId: 27 },
];

const SORT_OPTIONS = [
  { value: 2, label: "Popular" },
  { value: 6, label: "Most Downloaded" },
  { value: 3, label: "Recently Updated" },
];

const IS_MAC =
  typeof navigator !== "undefined" &&
  /Mac|iPhone|iPad/i.test(navigator.platform || navigator.userAgent);
const MOD_KEY_LABEL = IS_MAC ? "⌘K" : "Ctrl+K";

function providerLabel(p: ProviderKind): string {
  switch (p) {
    case "curse_forge":
      return "CurseForge";
    case "wow_interface":
      return "WoWI";
    case "tuk_ui":
      return "TukUI";
    case "git_hub":
      return "GitHub";
    default:
      return "Local";
  }
}

function formatDownloads(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return n > 0 ? String(n) : "";
}

function formatBytes(n: number): string {
  if (n >= 1_048_576) return `${(n / 1_048_576).toFixed(1)} MB`;
  if (n >= 1024) return `${(n / 1024).toFixed(0)} KB`;
  return `${n} B`;
}

function wowClassColor(classFile: string): string {
  switch (classFile.toUpperCase()) {
    case "WARRIOR": return "#C69B6D";
    case "PALADIN": return "#F48CBA";
    case "HUNTER": return "#AAD372";
    case "ROGUE": return "#FFF468";
    case "PRIEST": return "#FFFFFF";
    case "DEATHKNIGHT": return "#C41E3A";
    case "SHAMAN": return "#0070DD";
    case "MAGE": return "#3FC7EB";
    case "WARLOCK": return "#8788EE";
    case "MONK": return "#00FF98";
    case "DRUID": return "#FF7C0A";
    case "DEMONHUNTER": return "#A330C9";
    case "EVOKER": return "#33937F";
    default: return "#e8c474";
  }
}

function formatCountdown(readyAtSec: number, nowSec: number): string {
  const diff = readyAtSec - nowSec;
  if (diff <= 0) return "Ready!";
  const days = Math.floor(diff / 86400);
  const hours = Math.floor((diff % 86400) / 3600);
  const mins = Math.floor((diff % 3600) / 60);
  if (days > 0) return `${days}d ${hours}h`;
  if (hours > 0) return `${hours}h ${mins}m`;
  return `${Math.max(1, mins)}m`;
}

function formatUpdated(raw: string | null): string {
  if (!raw) return "";
  const ts = raw.startsWith("ms:") ? Number(raw.slice(3)) : Date.parse(raw);
  if (!ts || Number.isNaN(ts)) return "";
  const days = Math.floor((Date.now() - ts) / 86_400_000);
  if (days <= 0) return "Today";
  if (days === 1) return "1d ago";
  if (days < 30) return `${days}d ago`;
  if (days < 365) return `${Math.floor(days / 30)}mo ago`;
  return `${Math.floor(days / 365)}y ago`;
}

function plural(
  count: number,
  singular: string,
  pluralForm = `${singular}s`,
): string {
  return `${count.toLocaleString()} ${count === 1 ? singular : pluralForm}`;
}

function cleanVersionLabel(ver: string | null | undefined): string {
  if (!ver) return "";
  return ver.trim().replace(/\.zip$/i, "");
}

function friendlyError(err: unknown): string {
  const raw = String(err ?? "")
    .replace(/^Error:\s*/i, "")
    .trim();
  if (!raw) return "Something went wrong. Please try again.";
  if (/dns error|failed to lookup address|network|connect error|timed out/i.test(raw)) {
    return "Could not connect right now. Check your internet connection and try again.";
  }
  if (/os error 13|permission denied|access is denied/i.test(raw)) {
    return "LiteForge doesn't have permission to write to that WoW folder.";
  }
  if (/os error 32|sharing violation|being used by another process/i.test(raw)) {
    return "A file is currently locked by World of Warcraft. Try again after closing WoW.";
  }
  return raw;
}

const ADDON_UPDATE_CONCURRENCY = 8;

async function runWithConcurrency<T>(
  items: T[],
  limit: number,
  worker: (item: T) => Promise<void>,
) {
  let cursor = 0;
  const runners = Array.from(
    { length: Math.min(limit, items.length) },
    async () => {
      while (cursor < items.length) {
        const item = items[cursor++];
        await worker(item);
      }
    },
  );
  await Promise.all(runners);
}

export function App() {
  const [clients, setClients] = useState<WowClient[]>([]);
  const [selectedClientId, setSelectedClientId] = useState<string>("");
  const [draggingClientId, setDraggingClientId] = useState<string | null>(null);
  const [dragOverClientId, setDragOverClientId] = useState<string | null>(null);
  const [openClientMenu, setOpenClientMenu] = useState(false);
  const [pageView, setPageView] = useState<
    | "installed"
    | "companion"
    | "search"
    | "packs"
    | "tradeskills"
    | "market"
    | "codex"
    | "armory"
    | "parses"
    | "guide"
    | "backups"
    | "settings"
  >("installed");
  const [desktopArmoryState, setDesktopArmoryState] = useState<{
    mode: ArmoryViewMode;
    flavor?: string;
    realm?: string;
    name?: string;
    code?: string;
    seed?: PlannerDraftSeed | null;
  }>({ mode: "hub" });

  const [installed, setInstalled] = useState<InstalledAddonView[]>([]);
  const [installingCompanion, setInstallingCompanion] = useState(false);
  const [syncingCompanionHub, setSyncingCompanionHub] = useState(false);
  const [companionCodexSync, setCompanionCodexSync] =
    useState<CodexSyncSummary | null>(null);
  const [tradeskills, setTradeskills] = useState<TradeskillSnapshot | null>(
    null,
  );
  const [market, setMarket] = useState<MarketSnapshot | null>(null);
  const [marketTab, setMarketTab] = useState<"trends" | "cooldowns" | "raid">(
    "trends",
  );
  const [marketRealm, setMarketRealm] = useState<string | null>(null);
  const [activeMarketListId, setActiveMarketListId] = useState<string>("staples");
  const [marketCategory, setMarketCategory] = useState<string>("All");
  const [marketQuery, setMarketQuery] = useState("");
  const [marketCatalog, setMarketCatalog] = useState<MarketListItem[]>([]);
  const [showNewListModal, setShowNewListModal] = useState(false);
  const [newListName, setNewListName] = useState("");
  const [renamingListId, setRenamingListId] = useState<string | null>(null);
  const [showAddItemModal, setShowAddItemModal] = useState(false);
  const [addItemInput, setAddItemInput] = useState("");
  const [resolvingItem, setResolvingItem] = useState(false);
  const [addItemErr, setAddItemErr] = useState<string | null>(null);
  const [allAhResult, setAllAhResult] = useState<AllMarketSearchResult | null>(
    null,
  );
  const [allAhSignal, setAllAhSignal] = useState<"all" | "buy" | "sell">("all");
  const [allAhSort, setAllAhSort] = useState<"dip" | "spike" | "price" | "qty">(
    "dip",
  );
  const [resolvedItemNames, setResolvedItemNames] = useState<
    Record<number, string>
  >({});
  const [desktopCodexEntity, setDesktopCodexEntity] =
    useState<SelectedCodexEntity | null>(null);
  const [syncingMarket, setSyncingMarket] = useState(false);
  const [candleItem, setCandleItem] = useState<{
    itemId: number;
    name: string;
    category: string;
  } | null>(null);
  const [candleDays, setCandleDays] = useState<number>(30);
  const [candleData, setCandleData] = useState<ItemCandlesResponse | null>(
    null,
  );
  const [loadingCandles, setLoadingCandles] = useState(false);
  const [marketWatchlist, setMarketWatchlist] = useState<number[]>(() => {
    try {
      const raw = localStorage.getItem("lf:marketWatchlist");
      const parsed = raw ? JSON.parse(raw) : [];
      return Array.isArray(parsed)
        ? parsed.filter((x) => typeof x === "number")
        : [];
    } catch {
      return [];
    }
  });
  const [raidRole, setRaidRole] = useState<
    "melee" | "caster" | "healer" | "tank"
  >("melee");
  const [raidQtys, setRaidQtys] = useState<Record<string, number>>({});
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));
  const [loadingInstalled, setLoadingInstalled] = useState(false);
  const [installedQuery, setInstalledQuery] = useState("");
  const [installedFilters, setInstalledFilters] = useState<string[]>([]);
  const [openInstalledFilter, setOpenInstalledFilter] = useState(false);
  const [openToolsMenu, setOpenToolsMenu] = useState(false);
  const [healthIssues, setHealthIssues] = useState<AddonHealthIssue[]>([]);
  const [showDoctorModal, setShowDoctorModal] = useState(false);
  const [cleaningHealth, setCleaningHealth] = useState(false);

  const [searchQuery, setSearchQuery] = useState("");
  const searchProvider = "all";
  const [sortField, setSortField] = useState(2);
  const [selectedCategories, setSelectedCategories] = useState<number[]>([]);
  const [openMenu, setOpenMenu] = useState<"filter" | "sort" | null>(null);
  const [viewMode, setViewMode] = useState<"grid" | "list">("grid");
  const [page, setPage] = useState(0);
  const [hasMore, setHasMore] = useState(false);
  const [searchResults, setSearchResults] = useState<SearchResult[]>([]);
  const [searching, setSearching] = useState(false);

  const [backups, setBackups] = useState<BackupInfo[]>([]);
  const [machineInfo, setMachineInfo] = useState<MachineInfo | null>(null);
  const [cloudBackups, setCloudBackups] = useState<CloudWtfBackupSummary[]>([]);
  const [cloudBackupsTotalBytes, setCloudBackupsTotalBytes] = useState(0);
  const [loadingCloudBackups, setLoadingCloudBackups] = useState(false);
  const [uploadingBackupId, setUploadingBackupId] = useState<string | null>(
    null,
  );
  const [syncingAllCloudBackups, setSyncingAllCloudBackups] = useState(false);
  const [cloudBackupScope, setCloudBackupScope] = useState<"client" | "all">(
    "client",
  );
  const [backupsTab, setBackupsTab] = useState<"snapshots" | "savedvars">(
    "snapshots",
  );
  const [savedVars, setSavedVars] = useState<SavedVarItem[]>([]);
  const [confirmResetSvPath, setConfirmResetSvPath] = useState<string | null>(
    null,
  );
  const [busySvPath, setBusySvPath] = useState<string | null>(null);
  const [backupLabel, setBackupLabel] = useState("");
  const [busyBackup, setBusyBackup] = useState(false);
  const [backupConfirmAction, setBackupConfirmAction] = useState<{
    kind: "restore" | "delete";
    localBackup: BackupInfo | null;
    cloudBackup: CloudWtfBackupSummary | null;
  } | null>(null);
  const [packSkipped, setPackSkipped] = useState<Record<string, boolean>>({});
  const [installingPackId, setInstallingPackId] = useState<string | null>(null);
  const [showCreatePackModal, setShowCreatePackModal] = useState(false);
  const [newPackName, setNewPackName] = useState("");
  const [newPackTagline, setNewPackTagline] = useState("");
  const [newPackExcluded, setNewPackExcluded] = useState<
    Record<string, boolean>
  >({});
  const [showImportPackModal, setShowImportPackModal] = useState(false);
  const [importPackCode, setImportPackCode] = useState("");
  const [packsSubTab, setPacksSubTab] = useState<"local" | "community">(
    "local",
  );
  const [communityAddonPacks, setCommunityAddonPacks] = useState<
    CommunityPackSummary[]
  >([]);
  const [communityAddonTotal, setCommunityAddonTotal] = useState(0);
  const [loadingCommunityAddons, setLoadingCommunityAddons] = useState(false);
  const [communityAddonQuery, setCommunityAddonQuery] = useState("");
  const [communityAddonFlavorFilter, setCommunityAddonFlavorFilter] = useState<
    "client" | "all"
  >("client");
  const [communityAddonSort, setCommunityAddonSort] = useState<
    "popular" | "recent" | "name"
  >("popular");
  const [communityAddonMineOnly, setCommunityAddonMineOnly] = useState(false);
  const [busyCommunityPackId, setBusyCommunityPackId] = useState<string | null>(
    null,
  );
  const [publishAddonDraft, setPublishAddonDraft] = useState<{
    localPackId: string | null;
    serverPackId: string | null;
    name: string;
    tagline: string;
    description: string;
    flavor: WowFlavor;
    version: string;
    tagsInput: string;
    addons: ExportedAddonEntry[];
  } | null>(null);
  const [publishingAddonPack, setPublishingAddonPack] = useState(false);

  const [authStatus, setAuthStatus] = useState<LiteForgeAuthStatus | null>(
    null,
  );
  const [showBnetLoginModal, setShowBnetLoginModal] = useState(false);
  // Battle.net OAuth state (hosted server login + local callback)
  const [bnetOAuthPending, setBnetOAuthPending] = useState<{
    pollToken: string;
    authorizeUrl: string;
    callbackUrl: string;
  } | null>(null);
  const [bnetStarting, setBnetStarting] = useState(false);
  const [bnetError, setBnetError] = useState<string | null>(null);

  const [showShareModal, setShowShareModal] = useState(false);
  const [exportCode, setExportCode] = useState("");
  const [importInput, setImportInput] = useState("");
  const [importCleanInstall, setImportCleanInstall] = useState(false);
  const [importing, setImporting] = useState(false);

  const [showCloneModal, setShowCloneModal] = useState(false);
  const [cloneSourceId, setCloneSourceId] = useState("");
  const [cloneSourceAddons, setCloneSourceAddons] = useState<
    InstalledAddonView[]
  >([]);
  const [loadingCloneSource, setLoadingCloneSource] = useState(false);
  const [cloneExcluded, setCloneExcluded] = useState<Record<string, boolean>>(
    {},
  );
  const [cloneCleanInstall, setCloneCleanInstall] = useState(false);
  const [cloning, setCloning] = useState(false);

  const [showPalette, setShowPalette] = useState(false);
  const [paletteQuery, setPaletteQuery] = useState("");
  const [paletteIdx, setPaletteIdx] = useState(0);
  const paletteInputRef = useRef<HTMLInputElement | null>(null);

  const [detailTarget, setDetailTarget] = useState<SearchResult | null>(null);
  const [detailData, setDetailData] = useState<AddonDetails | null>(null);
  const [loadingDetail, setLoadingDetail] = useState(false);
  const [detailTab, setDetailTab] = useState<
    "description" | "gallery" | "files" | "changelog"
  >("description");
  const [detailChangelog, setDetailChangelog] = useState<string | null>(null);
  const [loadingChangelog, setLoadingChangelog] = useState(false);
  const [activeShot, setActiveShot] = useState(0);

  const [busyIds, setBusyIds] = useState<Record<string, boolean>>({});
  const [progressMap, setProgressMap] = useState<
    Record<string, AddonProgressEvent>
  >({});
  const [error, setError] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  const [config, setConfig] = useState<AppConfig | null>(null);
  const [apiKeyStatus, setApiKeyStatus] = useState<ApiKeyStatus | null>(null);
  const [cfKeyDraft, setCfKeyDraft] = useState("");
  const [marketServerUrlDraft, setMarketServerUrlDraft] = useState("");
  const [wclClientIdDraft, setWclClientIdDraft] = useState("");
  const [wclClientSecretDraft, setWclClientSecretDraft] = useState("");
  const [settingsSaveState, setSettingsSaveState] = useState<
    "idle" | "saving" | "saved"
  >("idle");
  const [openParsesHelpOnEnter, setOpenParsesHelpOnEnter] = useState(false);
  const [confirmUninstallApp, setConfirmUninstallApp] = useState(false);

  const [appVersion, setAppVersion] = useState("");
  const [appUpdate, setAppUpdate] = useState<AppUpdateCheckResult | null>(null);
  const [updatingApp, setUpdatingApp] = useState(false);
  const [appUpdatePercent, setAppUpdatePercent] = useState<number | null>(null);

  function orderClients(found: WowClient[], order: string[]): WowClient[] {
    const normalized = found.map((c) =>
      c.flavor === "retail" && c.name === "Retail"
        ? { ...c, name: "Retail: Midnight" }
        : c,
    );
    if (!order || order.length === 0) return normalized;
    const rank = new Map(order.map((id, i) => [id, i]));
    return [...normalized].sort((a, b) => {
      const ra = rank.has(a.id) ? rank.get(a.id)! : Number.MAX_SAFE_INTEGER;
      const rb = rank.has(b.id) ? rank.get(b.id)! : Number.MAX_SAFE_INTEGER;
      return ra - rb || a.name.localeCompare(b.name);
    });
  }

  async function handleToggleFavoriteClient(
    id: string,
    e: { stopPropagation: () => void },
  ) {
    e.stopPropagation();
    if (!config) return;
    const nextFav = config.favoriteClientId === id ? null : id;
    const next: AppConfig = { ...config, favoriteClientId: nextFav };
    setConfig(next);
    await api.saveConfig(next);
    const clientName = clients.find((c) => c.id === id)?.name ?? "Client";
    setStatusMsg(
      nextFav
        ? `Set ${clientName} as default favorite`
        : `Cleared default favorite`,
    );
  }

  const justDraggedClientRef = useRef(false);

  async function reorderClients(fromId: string, toId: string) {
    if (!config || fromId === toId) return;
    const ids = clients.map((c) => c.id);
    const fromIdx = ids.indexOf(fromId);
    const toIdx = ids.indexOf(toId);
    if (fromIdx === -1 || toIdx === -1) return;

    const reordered = [...clients];
    const [moved] = reordered.splice(fromIdx, 1);
    reordered.splice(toIdx, 0, moved);
    setClients(reordered);

    const next: AppConfig = {
      ...config,
      clientOrder: reordered.map((c) => c.id),
    };
    setConfig(next);
    await api.saveConfig(next);
  }

  function handleClientPointerDown(
    id: string,
    e: ReactPointerEvent<HTMLDivElement>,
  ) {
    if (e.button !== 0) return;
    if ((e.target as HTMLElement | null)?.closest("button")) return;
    const startY = e.clientY;
    let moved = false;
    let currentOver: string | null = null;

    const onMove = (ev: PointerEvent) => {
      if (!moved && Math.abs(ev.clientY - startY) < 5) return;
      if (!moved) {
        moved = true;
        setDraggingClientId(id);
      }
      const el = document
        .elementFromPoint(ev.clientX, ev.clientY)
        ?.closest("[data-client-id]") as HTMLElement | null;
      const targetId = el?.dataset.clientId ?? null;
      currentOver = targetId;
      setDragOverClientId(targetId);
    };

    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      setDraggingClientId(null);
      setDragOverClientId(null);
      if (moved) {
        justDraggedClientRef.current = true;
        setTimeout(() => {
          justDraggedClientRef.current = false;
        }, 50);
        if (currentOver && currentOver !== id) {
          void reorderClients(id, currentOver);
        }
      }
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  const activeClient = clients.find((c) => c.id === selectedClientId) ?? null;
  const activeClientRef = useRef<WowClient | null>(null);
  activeClientRef.current = activeClient;
  const clientsRef = useRef<WowClient[]>([]);
  clientsRef.current = clients;
  const configRef = useRef<AppConfig | null>(null);
  configRef.current = config;
  const authStatusRef = useRef<LiteForgeAuthStatus | null>(null);
  authStatusRef.current = authStatus;
  const pendingDeeplinksRef = useRef<DeepLinkInstall[]>([]);
  const searchSeqRef = useRef(0);
  const toolbarControlsRef = useRef<HTMLDivElement | null>(null);
  const installedFilterRef = useRef<HTMLDivElement | null>(null);
  const toolsMenuRef = useRef<HTMLDivElement | null>(null);
  const clientMenuRef = useRef<HTMLDivElement | null>(null);
  const lastNotifiedSigRef = useRef<string>("");
  const notifiedReadyCdsRef = useRef<Set<string>>(new Set());
  const activeCooldownsRef = useRef<Set<string>>(new Set());
  const appUpdateInFlightRef = useRef(false);
  const autoUpdatedCompanionRef = useRef<Set<string>>(new Set());
  const configSaveQueueRef = useRef<Promise<void>>(Promise.resolve());
  const settingsSavedTimerRef = useRef<ReturnType<typeof setTimeout> | null>(
    null,
  );
  const textSettingsTimerRef = useRef<ReturnType<typeof setTimeout> | null>(
    null,
  );
  const textDraftsRef = useRef({
    cfKey: "",
    marketServerUrl: "",
    wclClientId: "",
    wclClientSecret: "",
  });

  async function handleDiscoveredAppUpdate(upd: AppUpdateCheckResult) {
    if (upd.kind === "ota_ui" || upd.kind === "binary_ota") {
      if (appUpdateInFlightRef.current) return;
      appUpdateInFlightRef.current = true;
      setStatusMsg(
        upd.kind === "ota_ui"
          ? `Applying LiteForge v${upd.version}...`
          : `Updating LiteForge to v${upd.version} and restarting...`,
      );
      try {
        await api.installAppUpdate(upd);
      } catch {
        // If silent auto-update fails (e.g. offline mid-download), surface the banner to retry
        setAppUpdate(upd);
      } finally {
        appUpdateInFlightRef.current = false;
      }
      return;
    }
    setAppUpdate(upd);
  }

  useEffect(() => {
    if (
      !openMenu &&
      !openInstalledFilter &&
      !openToolsMenu &&
      !openClientMenu
    )
      return;
    const onPointerDown = (e: MouseEvent) => {
      if (
        openMenu &&
        toolbarControlsRef.current &&
        !toolbarControlsRef.current.contains(e.target as Node)
      ) {
        setOpenMenu(null);
      }
      if (
        openInstalledFilter &&
        installedFilterRef.current &&
        !installedFilterRef.current.contains(e.target as Node)
      ) {
        setOpenInstalledFilter(false);
      }
      if (
        openToolsMenu &&
        toolsMenuRef.current &&
        !toolsMenuRef.current.contains(e.target as Node)
      ) {
        setOpenToolsMenu(false);
      }
      if (
        openClientMenu &&
        clientMenuRef.current &&
        !clientMenuRef.current.contains(e.target as Node)
      ) {
        setOpenClientMenu(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpenMenu(null);
        setOpenInstalledFilter(false);
        setOpenToolsMenu(false);
        setOpenClientMenu(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [openMenu, openInstalledFilter, openToolsMenu, openClientMenu]);

  useEffect(() => {
    const onGlobalKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setShowPalette((open) => {
          if (!open) {
            setPaletteQuery("");
            setPaletteIdx(0);
          }
          return !open;
        });
      }
    };
    document.addEventListener("keydown", onGlobalKey);
    return () => document.removeEventListener("keydown", onGlobalKey);
  }, []);

  useEffect(() => {
    if (showPalette) {
      setTimeout(() => paletteInputRef.current?.focus(), 0);
    }
  }, [showPalette]);

  useEffect(() => {
    const anyModalOpen =
      showPalette ||
      showCloneModal ||
      showCreatePackModal ||
      showImportPackModal ||
      showDoctorModal ||
      showShareModal ||
      showBnetLoginModal ||
      !!publishAddonDraft ||
      showNewListModal ||
      showAddItemModal ||
      !!backupConfirmAction ||
      !!candleItem ||
      !!detailTarget;
    if (!anyModalOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (showPalette) {
        setShowPalette(false);
      } else if (showBnetLoginModal) {
        setShowBnetLoginModal(false);
        setBnetOAuthPending(null);
      } else if (publishAddonDraft) {
        setPublishAddonDraft(null);
      } else if (detailTarget) {
        setDetailTarget(null);
        setDetailData(null);
      } else if (backupConfirmAction) {
        setBackupConfirmAction(null);
      } else if (candleItem) {
        setCandleItem(null);
        setCandleData(null);
      } else if (showAddItemModal) {
        setShowAddItemModal(false);
      } else if (showNewListModal) {
        setShowNewListModal(false);
      } else if (showCloneModal) {
        setShowCloneModal(false);
      } else if (showCreatePackModal) {
        setShowCreatePackModal(false);
      } else if (showImportPackModal) {
        setShowImportPackModal(false);
      } else if (showDoctorModal) {
        setShowDoctorModal(false);
      } else if (showShareModal) {
        setShowShareModal(false);
      }
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [
    showPalette,
    showCloneModal,
    showCreatePackModal,
    showImportPackModal,
    showDoctorModal,
    showShareModal,
    showBnetLoginModal,
    publishAddonDraft,
    showNewListModal,
    showAddItemModal,
    backupConfirmAction,
    candleItem,
    detailTarget,
  ]);

  useEffect(() => {
    if (!statusMsg) return;
    const t = setTimeout(() => setStatusMsg(null), 4500);
    return () => clearTimeout(t);
  }, [statusMsg]);

  async function processDeeplink(dl: DeepLinkInstall) {
    const targetClient = activeClientRef.current;
    if (!targetClient) {
      pendingDeeplinksRef.current.push(dl);
      return;
    }
    setStatusMsg("Installing addon from CurseForge link...");
    setError(null);
    try {
      const view = await api.installAddon(
        targetClient,
        "curse_forge",
        dl.addonId,
        dl.fileId,
      );
      const ver = cleanVersionLabel(view.installedVersion);
      setStatusMsg(
        `Installed ${view.name}${ver ? ` (${ver})` : ""} in ${targetClient.name}`,
      );
      await refreshInstalled(targetClient, true);
    } catch (err) {
      setError(friendlyError(err));
    }
  }

  useEffect(() => {
    let cleanupDl = () => {};
    let cleanupTray = () => {};
    let cleanupProgress = () => {};
    let cleanupBg = () => {};
    let cleanupMarketAuto = () => {};
    let cleanupCodexAuto = () => {};

    void api
      .subscribeDeeplinks((dl) => void processDeeplink(dl))
      .then((fn) => (cleanupDl = fn));

    void api
      .onTrayCheckUpdates(() => {
        const c = activeClientRef.current;
        if (c) {
          setPageView("installed");
          void refreshInstalled(c, true);
        }
      })
      .then((fn) => (cleanupTray = fn));

    void api
      .onAddonProgress((ev) => {
        setProgressMap((prev) => {
          if (ev.stage === "done") {
            const next = { ...prev };
            delete next[ev.key];
            return next;
          }
          return { ...prev, [ev.key]: ev };
        });
      })
      .then((fn) => (cleanupProgress = fn));

    void api
      .onBackgroundUpdateTick(async (wowRunning) => {
        const c = activeClientRef.current;
        const cfg = configRef.current;
        if (!c || !cfg) return;
        const list = await api.scanInstalled(c, true).catch(() => null);
        if (!list) return;
        setInstalled(list);
        const pending = list.filter(
          (a) => a.status === "update_available" && !a.pinned && a.externalId,
        );
        const autoUpdatable = pending.filter((a) => !a.manualDownloadUrl);
        if (
          autoUpdatable.length > 0 &&
          cfg.autoUpdateInBackground &&
          !wowRunning
        ) {
          if (cfg.autoBackupWtf) {
            await api.createWtfBackup(c, "auto-update").catch(() => {});
          }
          await runWithConcurrency(
            autoUpdatable,
            ADDON_UPDATE_CONCURRENCY,
            async (addon) => {
              await api
                .installAddon(
                  c,
                  addon.provider,
                  addon.externalId!,
                  addon.latestFileId,
                  addon.id,
                )
                .catch(() => {});
            },
          );
          await refreshInstalled(c, true);
          const msg = `Updated ${plural(autoUpdatable.length, "addon")} in the background for ${c.name}`;
          setStatusMsg(msg);
          void api.sendDesktopNotification("LiteForge — Addons Updated", msg);
        } else if (pending.length > 0) {
          const sig = pending
            .map((a) => `${a.id}:${a.latestVersion ?? ""}`)
            .sort()
            .join("|");
          if (sig !== lastNotifiedSigRef.current) {
            lastNotifiedSigRef.current = sig;
            const names = pending
              .slice(0, 3)
              .map((a) => a.name)
              .join(", ");
            const extra = pending.length > 3 ? ` +${pending.length - 3} more` : "";
            void api.sendDesktopNotification(
              `LiteForge — ${pending.length} update${pending.length === 1 ? "" : "s"} ready`,
              `${names}${extra} for ${c.name}`,
            );
          }
        }
      })
      .then((fn) => (cleanupBg = fn));

    void api
      .onMarketAutoUploaded((ev) => {
        if (!ev.uploaded) return;
        const c = activeClientRef.current;
        if (c && c.id === ev.clientId) {
          void refreshMarket(c);
        }
        const scopeLabel = ev.uploadedRealms.join(", ");
        setStatusMsg(
          `Auto-uploaded market scan${scopeLabel ? ` for ${scopeLabel}` : ""} (${plural(ev.totalAccepted, "item")})`,
        );
      })
      .then((fn) => (cleanupMarketAuto = fn));

    void api
      .onCodexAutoUploaded((ev) => {
        const c = activeClientRef.current;
        if (!ev.clientId || (c && c.id === ev.clientId)) {
          setCompanionCodexSync(ev);
        }
        const totalEntities =
          ev.uploadedItems +
          ev.uploadedQuests +
          ev.uploadedNpcs +
          (ev.uploadedObjects ?? 0) +
          (ev.uploadedSpells ?? 0);
        if (totalEntities > 0 || ev.uploadedDropSamples > 0) {
          setStatusMsg(
            `Auto-uploaded Codex discoveries (${totalEntities.toLocaleString()} entities${ev.uploadedDropSamples > 0 ? `, ${ev.uploadedDropSamples.toLocaleString()} drop samples` : ""})`,
          );
        }
      })
      .then((fn) => (cleanupCodexAuto = fn));

    return () => {
      cleanupDl();
      cleanupTray();
      cleanupProgress();
      cleanupBg();
      cleanupMarketAuto();
      cleanupCodexAuto();
    };
  }, []);

  useEffect(() => {
    if (activeClient && pendingDeeplinksRef.current.length > 0) {
      const queued = pendingDeeplinksRef.current.splice(0);
      for (const dl of queued) {
        void processDeeplink(dl);
      }
    }
  }, [selectedClientId]);

  useEffect(() => {
    (async () => {
      try {
        const [rawCfg, keyStat, found, ver, catalog, mach] = await Promise.all([
          api.getConfig(),
          api.getApiKeyStatus(),
          api.discoverClients(),
          api.getAppVersion(),
          api.getMarketCatalog().catch(() => [] as MarketListItem[]),
          api.getMachineInfo().catch(() => null),
        ]);
        const customMarketUrl = canonicalizeCustomServerBase(
          rawCfg.marketServerUrl,
        );
        const cfg: AppConfig =
          (rawCfg.marketServerUrl ?? null) !== customMarketUrl
            ? { ...rawCfg, marketServerUrl: customMarketUrl }
            : rawCfg;
        if (cfg !== rawCfg) {
          await api.saveConfig(cfg).catch(() => {});
        }
        if (mach) setMachineInfo(mach);
        setAppVersion(ver);
        setMarketCatalog(catalog);
        setConfig(cfg);
        configRef.current = cfg;
        const initCfKey = cfg.curseforgeApiKey ?? "";
        const initMarketUrl = cfg.marketServerUrl ?? "";
        const initWclId = cfg.wclClientId ?? "";
        const initWclSecret = cfg.wclClientSecret ?? "";
        textDraftsRef.current = {
          cfKey: initCfKey,
          marketServerUrl: initMarketUrl,
          wclClientId: initWclId,
          wclClientSecret: initWclSecret,
        };
        setCfKeyDraft(initCfKey);
        setMarketServerUrlDraft(initMarketUrl);
        setWclClientIdDraft(initWclId);
        setWclClientSecretDraft(initWclSecret);
        setApiKeyStatus(keyStat);
        void api
          .getLiteForgeAuthStatus(true)
          .then((st) => {
            setAuthStatus(st);
            if (st.loggedIn) {
              void refreshCloudBackups(true);
            }
          })
          .catch(() => {});
        const ordered = orderClients(found, cfg.clientOrder ?? []);
        setClients(ordered);

        const initial =
          ordered.find((c) => c.id === cfg.favoriteClientId)?.id ??
          ordered.find((c) => c.id === cfg.selectedClientId)?.id ??
          ordered[0]?.id ??
          "";
        setSelectedClientId(initial);
      } catch (e) {
        setError(friendlyError(e));
      }

      const upd = await api.checkAppUpdate();
      if (upd) void handleDiscoveredAppUpdate(upd);
    })();
  }, []);

  useEffect(() => {
    setSharedServerBase(config?.marketServerUrl);
  }, [config?.marketServerUrl]);

  useEffect(() => {
    if (!activeClient) {
      setCompanionCodexSync(null);
      return;
    }
    const t = setTimeout(() => {
      void sharedClient
        .syncPassiveCodexFromClient(activeClient)
        .then((res) => {
          if (activeClientRef.current?.id === activeClient.id) {
            setCompanionCodexSync(res);
          }
        })
        .catch(() => {});
    }, 1800);
    return () => clearTimeout(t);
  }, [activeClient?.id]);

  // Periodic in-app checks while LiteForge is open:
  // - Addon updates every 5 minutes
  // - LiteForge app / Hot-UI OTA updates every 1 hour
  useEffect(() => {
    let addonCheckInFlight = false;
    let lastNotifiedAppVer = "";

    const addonTimer = setInterval(async () => {
      const c = activeClientRef.current;
      if (!c || addonCheckInFlight) return;
      addonCheckInFlight = true;
      try {
        const list = await api.scanInstalled(c, true);
        if (activeClientRef.current?.id !== c.id) return;
        setInstalled(list);
        void refreshTradeskills(c);
        void refreshMarket(c);
        const pending = list.filter(
          (a) => a.status === "update_available" && !a.pinned && a.externalId,
        );
        if (pending.length > 0) {
          const cfg = configRef.current;
          const autoUpdatable = pending.filter((a) => !a.manualDownloadUrl);
          const wowRunning =
            cfg?.autoUpdateInBackground && autoUpdatable.length > 0
              ? await api.isWowRunning().catch(() => true)
              : true;
          if (cfg?.autoUpdateInBackground && autoUpdatable.length > 0 && !wowRunning) {
            if (cfg.autoBackupWtf) {
              await api.createWtfBackup(c, "auto-update").catch(() => {});
            }
            await runWithConcurrency(
              autoUpdatable,
              ADDON_UPDATE_CONCURRENCY,
              async (addon) => {
                await api
                  .installAddon(
                    c,
                    addon.provider,
                    addon.externalId!,
                    addon.latestFileId,
                    addon.id,
                  )
                  .catch(() => {});
              },
            );
            await refreshInstalled(c, true);
            const msg = `Automatically updated ${plural(autoUpdatable.length, "addon")} for ${c.name}`;
            setStatusMsg(msg);
            void api.sendDesktopNotification("LiteForge — Addons Updated", msg);
          } else {
            const sig = pending
              .map((a) => `${a.id}:${a.latestVersion ?? ""}`)
              .sort()
              .join("|");
            if (sig !== lastNotifiedSigRef.current) {
              lastNotifiedSigRef.current = sig;
              const names = pending
                .slice(0, 3)
                .map((a) => a.name)
                .join(", ");
              const extra =
                pending.length > 3 ? ` +${pending.length - 3} more` : "";
              void api.sendDesktopNotification(
                `LiteForge — ${pending.length} update${pending.length === 1 ? "" : "s"} ready`,
                `${names}${extra} for ${c.name}`,
              );
            }
          }
        }
      } catch {
        // Silent background poll; ignore transient network errors
      } finally {
        addonCheckInFlight = false;
      }
    }, 5 * 60 * 1000);

    const appTimer = setInterval(async () => {
      try {
        const upd = await api.checkAppUpdate();
        if (upd) {
          if (upd.kind === "ota_ui" || upd.kind === "binary_ota") {
            void handleDiscoveredAppUpdate(upd);
          } else {
            setAppUpdate(upd);
            if (upd.version !== lastNotifiedAppVer) {
              lastNotifiedAppVer = upd.version;
              void api.sendDesktopNotification(
                `LiteForge v${upd.version} available`,
                "Open LiteForge to download the new release.",
              );
            }
          }
        }
      } catch {
        // Ignore transient network errors
      }
    }, 60 * 60 * 1000);

    return () => {
      clearInterval(addonTimer);
      clearInterval(appTimer);
    };
  }, []);

  // Live cached search across ALL Auctionator AH items when "All AH" list is selected
  useEffect(() => {
    if (
      pageView !== "market" ||
      marketTab !== "trends" ||
      activeMarketListId !== "all_ah" ||
      !activeClient
    ) {
      return;
    }
    let cancelled = false;
    const timer = setTimeout(async () => {
      try {
        const res = await api.searchAllMarketItems(
          activeClient,
          marketRealm,
          marketQuery,
          allAhSignal,
          allAhSort,
          80,
        );
        if (cancelled) return;
        setAllAhResult(res);
        const unknownIds = res.items
          .filter(
            (it) =>
              it.name.startsWith("Item #") && !resolvedItemNames[it.itemId],
          )
          .map((it) => it.itemId)
          .slice(0, 30);
        if (unknownIds.length > 0) {
          const names = await api
            .resolveMarketItemNames(unknownIds)
            .catch(() => ({}));
          if (!cancelled && Object.keys(names).length > 0) {
            setResolvedItemNames((prev) => {
              const next = { ...prev };
              for (const [k, v] of Object.entries(names)) {
                next[Number(k)] = v;
              }
              return next;
            });
          }
        }
      } catch {
        if (!cancelled) setAllAhResult(null);
      }
    }, 100);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [
    pageView,
    marketTab,
    activeMarketListId,
    activeClient,
    marketRealm,
    marketQuery,
    allAhSignal,
    allAhSort,
    market?.lastScannedAt,
  ]);

  // Live 30s clock tick for Trade Skills cooldown countdowns + Ready notifications
  useEffect(() => {
    const t = setInterval(
      () => setNowSec(Math.floor(Date.now() / 1000)),
      30_000,
    );
    return () => clearInterval(t);
  }, []);

  // Auto-refresh Trade Skills whenever LiteForge regains window focus (e.g. after /reload or exiting WoW)
  useEffect(() => {
    let lastFocusRefresh = 0;
    const onFocus = () => {
      const c = activeClientRef.current;
      if (!c) return;
      const now = Date.now();
      if (now - lastFocusRefresh < 3000) return;
      lastFocusRefresh = now;
      void refreshTradeskills(c);
      void refreshMarket(c);
      void api.checkMarketAutoSync(c, null).catch(() => {});
      void sharedClient
        .syncPassiveCodexFromClient(c)
        .then((res) => {
          if (activeClientRef.current?.id === c.id) {
            setCompanionCodexSync(res);
          }
        })
        .catch(() => {});
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);

  // Notify via native OS notification the moment an active tracked cooldown transitions to Ready!
  useEffect(() => {
    if (!tradeskills?.hasData) return;

    const newlyReady: string[] = [];
    for (const ch of tradeskills.characters) {
      for (const cd of ch.cooldowns) {
        const cdKey = `${selectedClientId}:${ch.account}:${ch.key}:${cd.name.trim().toLowerCase()}`;
        const sig = `${cdKey}:${cd.readyAt}`;
        if (cd.readyAt > nowSec) {
          activeCooldownsRef.current.add(cdKey);
        } else {
          if (activeCooldownsRef.current.has(cdKey)) {
            activeCooldownsRef.current.delete(cdKey);
            if (!notifiedReadyCdsRef.current.has(sig)) {
              notifiedReadyCdsRef.current.add(sig);
              newlyReady.push(`${ch.name}'s ${cd.name}`);
            }
          }
        }
      }
    }
    if (newlyReady.length > 0) {
      const preview = newlyReady.slice(0, 3).join(", ");
      const extra =
        newlyReady.length > 3 ? ` +${newlyReady.length - 3} more` : "";
      void api.sendDesktopNotification(
        "LiteForge — Tradeskill Cooldown Ready!",
        `${preview}${extra}`,
      );
    }
  }, [tradeskills, nowSec, selectedClientId]);

  useEffect(() => {
    if (activeClient) {
      // Phase 1: show local disk addons immediately (<50ms) so fresh installs never look empty
      void api
        .scanInstalled(activeClient, false)
        .then((localList) => {
          if (activeClientRef.current?.id === activeClient.id) {
            setInstalled((prev) => (prev.length === 0 ? localList : prev));
          }
        })
        .catch(() => {});
      // Phase 2: full remote reconciliation & CurseForge fingerprint matching
      refreshInstalled(activeClient, true);
      refreshBackups(activeClient);
      refreshHealth(activeClient);
      refreshSavedVars(activeClient);
      void refreshTradeskills(activeClient);
      const savedRealm =
        configRef.current?.marketSelectedRealms?.[activeClient.id] ?? null;
      setMarketRealm(savedRealm);
      void refreshMarket(activeClient, savedRealm);
    } else {
      setInstalled([]);
      setBackups([]);
      setHealthIssues([]);
      setSavedVars([]);
      setTradeskills(null);
      setMarket(null);
      setMarketRealm(null);
    }
  }, [selectedClientId]);

  function currentCategoryIds(provider: string, catIndices: number[]): number[] {
    const ids: number[] = [];
    for (const idx of catIndices) {
      const cat = CATEGORIES[idx];
      if (!cat) continue;
      if (provider === "all") {
        if (cat.cfId != null && !ids.includes(cat.cfId)) ids.push(cat.cfId);
        if (cat.wowiId != null && !ids.includes(cat.wowiId))
          ids.push(cat.wowiId);
      } else {
        const id =
          provider === "curseforge"
            ? cat.cfId
            : provider === "wowinterface" || provider === "github"
              ? cat.wowiId
              : null;
        if (id != null && !ids.includes(id)) {
          ids.push(id);
        }
      }
    }
    return ids;
  }

  function toggleCategory(idx: number) {
    setSelectedCategories((prev) =>
      prev.includes(idx) ? prev.filter((i) => i !== idx) : [...prev, idx],
    );
  }

  useEffect(() => {
    if (pageView !== "search" || !activeClient) return;
    const timer = setTimeout(() => {
      runSearch(
        activeClient,
        searchQuery,
        searchProvider,
        sortField,
        selectedCategories,
        0,
        false,
      );
    }, 200);
    return () => clearTimeout(timer);
  }, [
    pageView,
    searchQuery,
    sortField,
    selectedCategories,
    selectedClientId,
  ]);

  async function runSearch(
    client: WowClient,
    query: string,
    provider: string,
    sort: number,
    catIndices: number[],
    targetPage: number,
    append: boolean,
  ) {
    const seq = ++searchSeqRef.current;
    setSearching(true);
    setError(null);
    try {
      const catIds = currentCategoryIds(provider, catIndices);
      const res = await api.searchAddons(
        client,
        query,
        provider,
        sort,
        catIds,
        targetPage,
      );
      if (seq !== searchSeqRef.current) return;
      setSearchResults((prev) => {
        if (!append) return res;
        const seen = new Set(prev.map((r) => `${r.provider}:${r.externalId}`));
        const additions = res.filter(
          (r) => !seen.has(`${r.provider}:${r.externalId}`),
        );
        return [...prev, ...additions];
      });
      setPage(targetPage);
      setHasMore(
        res.length >= 18 && provider !== "tukui" && provider !== "github",
      );
    } catch (err) {
      if (seq !== searchSeqRef.current) return;
      setError(friendlyError(err));
    } finally {
      if (seq === searchSeqRef.current) {
        setSearching(false);
      }
    }
  }

  async function refreshInstalled(client: WowClient, checkRemote: boolean) {
    setLoadingInstalled(true);
    setError(null);
    try {
      const list = await api.scanInstalled(client, checkRemote);
      setInstalled(list);
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setLoadingInstalled(false);
    }
  }

  async function refreshCloudBackups(loggedInOverride?: boolean) {
    const isLogged = loggedInOverride ?? Boolean(authStatusRef.current?.loggedIn);
    if (!isLogged) {
      setCloudBackups([]);
      setCloudBackupsTotalBytes(0);
      return;
    }
    setLoadingCloudBackups(true);
    try {
      const res = await api.listCloudWtfBackups(null);
      setCloudBackups(res.backups);
      setCloudBackupsTotalBytes(res.totalBytes);
      const curClient = activeClientRef.current;
      if (curClient) {
        const refreshedLocal = await api.listWtfBackups(curClient).catch(() => null);
        if (refreshedLocal && activeClientRef.current?.id === curClient.id) {
          setBackups(refreshedLocal);
        }
      }
    } catch {
      // ignore transient network errors so local backups continue working offline
    } finally {
      setLoadingCloudBackups(false);
    }
  }

  async function refreshBackups(client: WowClient) {
    try {
      const list = await api.listWtfBackups(client);
      setBackups(list);
    } catch {
      setBackups([]);
    }
    if (authStatusRef.current?.loggedIn) {
      void refreshCloudBackups(true);
    }
  }

  async function refreshSavedVars(client: WowClient) {
    try {
      const list = await api.scanSavedVariables(client);
      setSavedVars(list);
    } catch {
      setSavedVars([]);
    }
  }

  async function refreshTradeskills(client: WowClient) {
    try {
      const snap = await api.readTradeskillCooldowns(client);
      const maxValidSpan = 14 * 86400;
      const uint32Wrap = 4294967;
      const nowUnix = Math.floor(Date.now() / 1000);
      // Sanitize wrapped/corrupt readyAt timestamps (heals existing SavedVariables even via Hot-UI OTA)
      // and deduplicate cooldowns per character by name.
      const dedupedChars = snap.characters
        .filter(
          (ch) =>
            ch.name.trim() !== "" &&
            ch.name.trim().toLowerCase() !== "unknown" &&
            !ch.key.endsWith(" - Unknown"),
        )
        .map((ch) => {
          const byName = new Map<string, (typeof ch.cooldowns)[number]>();
          for (const rawCd of ch.cooldowns) {
            const ref =
              rawCd.recordedAt > 0
                ? rawCd.recordedAt
                : ch.lastSeen > 0
                  ? ch.lastSeen
                  : nowUnix;
            let readyAt = rawCd.readyAt;
            if (ref > 0 && readyAt > ref + maxValidSpan) {
              const unwrapped = readyAt - uint32Wrap;
              readyAt =
                unwrapped >= ref - 90 * 86400 && unwrapped <= ref + maxValidSpan
                  ? unwrapped
                  : ref;
            }
            const cd = readyAt === rawCd.readyAt ? rawCd : { ...rawCd, readyAt };
            const k = cd.name.trim().toLowerCase();
            const prev = byName.get(k);
            if (!prev || cd.readyAt > prev.readyAt) {
              byName.set(k, cd);
            }
          }
          const cooldowns = Array.from(byName.values()).sort(
            (a, b) => a.readyAt - b.readyAt || a.name.localeCompare(b.name),
          );
          return { ...ch, cooldowns };
        });
      const hasData = dedupedChars.some((c) => c.cooldowns.length > 0);
      setTradeskills({ ...snap, hasData, characters: dedupedChars });
    } catch {
      setTradeskills(null);
    }
  }

  function collectExtraMarketItems(cfgOverride?: AppConfig | null): MarketListItem[] {
    const cfg = cfgOverride !== undefined ? cfgOverride : configRef.current;
    const map = new Map<number, MarketListItem>();
    for (const item of cfg?.extraStapleItems ?? []) {
      map.set(item.itemId, item);
    }
    for (const list of cfg?.customMarketLists ?? []) {
      for (const item of list.items) {
        if (!map.has(item.itemId)) map.set(item.itemId, item);
      }
    }
    for (const id of marketWatchlist) {
      if (!map.has(id)) {
        map.set(id, { itemId: id, name: "", category: "Watchlist" });
      }
    }
    return Array.from(map.values());
  }

  async function refreshMarket(
    client: WowClient,
    realmOverride?: string | null,
    cfgOverride?: AppConfig | null,
  ) {
    try {
      const realm = realmOverride !== undefined ? realmOverride : marketRealm;
      const extras = collectExtraMarketItems(cfgOverride);
      const snap = await api.readMarketSnapshot(client, realm, extras);
      setMarket(snap);
    } catch {
      setMarket(null);
    }
  }

  async function saveMarketConfig(nextCfg: AppConfig) {
    setConfig(nextCfg);
    configRef.current = nextCfg;
    await api.saveConfig(nextCfg);
    if (activeClient) {
      void refreshMarket(activeClient, undefined, nextCfg);
    }
  }

  async function handleSelectMarketRealm(client: WowClient, nextRealm: string) {
    setMarketRealm(nextRealm);
    const curCfg = configRef.current;
    if (curCfg) {
      const nextCfg: AppConfig = {
        ...curCfg,
        marketSelectedRealms: {
          ...(curCfg.marketSelectedRealms ?? {}),
          [client.id]: nextRealm,
        },
      };
      setConfig(nextCfg);
      configRef.current = nextCfg;
      await api.saveConfig(nextCfg).catch(() => {});
      await refreshMarket(client, nextRealm, nextCfg);
    } else {
      await refreshMarket(client, nextRealm);
    }
    void api.checkMarketAutoSync(client, nextRealm).catch(() => {});
  }

  async function handleManualMarketRefresh(client: WowClient) {
    setSyncingMarket(true);
    try {
      await api.checkMarketAutoSync(client, marketRealm).catch(() => {});
      await refreshMarket(client);
    } finally {
      setSyncingMarket(false);
    }
  }

  async function openItemCandles(
    item: { itemId: number; name: string; category: string },
    days = 30,
  ) {
    if (!activeClient) return;
    setCandleItem(item);
    setCandleDays(days);
    setLoadingCandles(true);
    try {
      const res = await api.getItemCandles(
        activeClient,
        marketRealm,
        item.itemId,
        days,
      );
      setCandleData(res);
    } catch {
      setCandleData(null);
    } finally {
      setLoadingCandles(false);
    }
  }

  async function handleSaveMarketListName() {
    if (!config) return;
    const name = newListName.trim();
    if (!name) return;
    const lists = [...(config.customMarketLists ?? [])];
    if (renamingListId) {
      const idx = lists.findIndex((l) => l.id === renamingListId);
      if (idx !== -1) lists[idx] = { ...lists[idx], name };
      await saveMarketConfig({ ...config, customMarketLists: lists });
      setStatusMsg(`Renamed list to "${name}"`);
    } else {
      const newList: CustomMarketList = {
        id: `ml-${Date.now()}`,
        name,
        items: [],
      };
      lists.push(newList);
      await saveMarketConfig({ ...config, customMarketLists: lists });
      setActiveMarketListId(newList.id);
      setStatusMsg(`Created market list "${name}"`);
    }
    setShowNewListModal(false);
    setNewListName("");
    setRenamingListId(null);
  }

  async function handleDeleteMarketList(listId: string) {
    if (!config) return;
    const lists = (config.customMarketLists ?? []).filter((l) => l.id !== listId);
    await saveMarketConfig({ ...config, customMarketLists: lists });
    if (activeMarketListId === listId) setActiveMarketListId("staples");
    setStatusMsg("Deleted custom market list");
  }

  async function handleAddItemToActiveList(item: MarketListItem) {
    if (!config) return;
    if (activeMarketListId === "staples" || activeMarketListId === "watchlist") {
      // Un-hide if it was a hidden built-in staple, otherwise add to extraStapleItems
      const hidden = (config.hiddenStapleIds ?? []).filter(
        (id) => id !== item.itemId,
      );
      const extras = [...(config.extraStapleItems ?? [])];
      if (!extras.some((e) => e.itemId === item.itemId)) {
        extras.push(item);
      }
      await saveMarketConfig({
        ...config,
        hiddenStapleIds: hidden,
        extraStapleItems: extras,
      });
      if (activeMarketListId === "watchlist" && !marketWatchlist.includes(item.itemId)) {
        toggleMarketWatch(item.itemId);
      }
      setStatusMsg(`Added ${item.name} to Staples`);
    } else {
      const lists = (config.customMarketLists ?? []).map((l) => {
        if (l.id !== activeMarketListId) return l;
        if (l.items.some((i) => i.itemId === item.itemId)) return l;
        return { ...l, items: [...l.items, item] };
      });
      await saveMarketConfig({ ...config, customMarketLists: lists });
      setStatusMsg(`Added ${item.name}`);
    }
  }

  async function handleRemoveItemFromActiveList(itemId: number) {
    if (!config) return;
    if (activeMarketListId === "watchlist") {
      toggleMarketWatch(itemId);
      return;
    }
    if (activeMarketListId === "staples") {
      const extras = (config.extraStapleItems ?? []).filter(
        (i) => i.itemId !== itemId,
      );
      const hidden = [...(config.hiddenStapleIds ?? [])];
      if (!hidden.includes(itemId)) hidden.push(itemId);
      await saveMarketConfig({
        ...config,
        extraStapleItems: extras,
        hiddenStapleIds: hidden,
      });
      return;
    }
    const lists = (config.customMarketLists ?? []).map((l) =>
      l.id === activeMarketListId
        ? { ...l, items: l.items.filter((i) => i.itemId !== itemId) }
        : l,
    );
    await saveMarketConfig({ ...config, customMarketLists: lists });
  }

  async function handleResetStaples() {
    if (!config) return;
    await saveMarketConfig({
      ...config,
      hiddenStapleIds: [],
      extraStapleItems: [],
    });
    setStatusMsg("Restored built-in WoW Forever Staples");
  }

  async function handleResolveAndAddItem(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (!addItemInput.trim()) return;
    setResolvingItem(true);
    setAddItemErr(null);
    try {
      const resolved = await api.resolveMarketItem(addItemInput);
      await handleAddItemToActiveList(resolved);
      setAddItemInput("");
      setShowAddItemModal(false);
    } catch (err) {
      setAddItemErr(friendlyError(err));
    } finally {
      setResolvingItem(false);
    }
  }

  function toggleMarketWatch(itemId: number) {
    setMarketWatchlist((prev) => {
      const next = prev.includes(itemId)
        ? prev.filter((id) => id !== itemId)
        : [...prev, itemId];
      try {
        localStorage.setItem("lf:marketWatchlist", JSON.stringify(next));
      } catch {
        // ignore storage quota errors
      }
      return next;
    });
  }

  async function handleInstallCompanion() {
    if (!activeClient) return;
    setInstallingCompanion(true);
    setError(null);
    try {
      await api.installCompanionAddon(activeClient);
      setStatusMsg(
        `Installed LiteForge Companion suite in ${activeClient.name} (Codex Collector, Leveling Guide HUD & Cooldowns). Type /reload or /lc in-game.`,
      );
      await Promise.all([
        refreshTradeskills(activeClient),
        refreshInstalled(activeClient, false),
      ]);
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setInstallingCompanion(false);
    }
  }

  async function handleSyncCompanionHub() {
    if (!activeClient) return;
    setSyncingCompanionHub(true);
    setError(null);
    try {
      const [, codexRes] = await Promise.all([
        refreshTradeskills(activeClient),
        sharedClient.syncPassiveCodexFromClient(activeClient),
      ]);
      setCompanionCodexSync(codexRes);
      const pending =
        (codexRes.pendingItems ?? 0) +
        (codexRes.pendingQuests ?? 0) +
        (codexRes.pendingNpcs ?? 0) +
        (codexRes.pendingObjects ?? 0) +
        (codexRes.pendingSpells ?? 0);
      if (codexRes.requiresAuth) {
        setStatusMsg(
          pending > 0
            ? `Harvested ${pending.toLocaleString()} Companion discoveries to local disk spool — sign in with Battle.net to sync them to LiteForge Cloud.`
            : "Synced local Companion SavedVariables on disk.",
        );
      } else if (
        codexRes.uploadedItems > 0 ||
        codexRes.uploadedQuests > 0 ||
        codexRes.uploadedNpcs > 0 ||
        codexRes.uploadedDropSamples > 0
      ) {
        setStatusMsg(
          `Synced Companion: uploaded ${codexRes.uploadedItems} items, ${codexRes.uploadedQuests} quests, ${codexRes.uploadedNpcs} NPCs & ${codexRes.uploadedDropSamples} drop samples!`,
        );
      } else {
        setStatusMsg("Companion local data & Cloud sync are up to date.");
      }
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setSyncingCompanionHub(false);
    }
  }

  async function handleResetSavedVar(item: SavedVarItem) {
    if (!activeClient) return;
    setBusySvPath(item.path);
    setError(null);
    try {
      await api.resetSavedVariable(activeClient, item.path, true);
      setConfirmResetSvPath(null);
      setStatusMsg(
        `Backed up settings and reset ${item.addonName} (${formatBytes(item.sizeBytes)} freed)`,
      );
      await Promise.all([
        refreshSavedVars(activeClient),
        refreshBackups(activeClient),
      ]);
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setBusySvPath(null);
    }
  }

  function isPackAddonInstalled(provider: ProviderKind, externalId: string): boolean {
    const extLower = externalId.toLowerCase();
    const shortName = externalId.split("/").pop()?.toLowerCase() ?? extLower;
    return installed.some(
      (a) =>
        (a.provider === provider &&
          a.externalId?.toLowerCase() === extLower) ||
        a.name.toLowerCase() === shortName ||
        a.folders.some((f) => f.toLowerCase() === shortName),
    );
  }

  async function handleSharePack(pack: StarterPack) {
    if (!activeClient) return;
    try {
      const code = await api.encodeAddonPack({
        version: 1,
        flavor: pack.recommendedFlavors[0] ?? activeClient.flavor,
        name: pack.name,
        tagline: pack.tagline,
        addons: pack.addons.map((a) => ({
          provider: a.provider,
          externalId: a.externalId,
          name: a.name,
        })),
      });
      await navigator.clipboard.writeText(code);
      setStatusMsg(`Copied share code for "${pack.name}" to clipboard`);
    } catch (e) {
      setError(friendlyError(e));
    }
  }

  async function handleSaveCustomPack(mode: "save" | "share" | "publish") {
    if (!activeClient || !config) return;
    const shareableAddons = installed.filter(
      (a) =>
        a.provider !== "local" &&
        a.externalId &&
        !newPackExcluded[`${a.provider}:${a.externalId}`],
    );
    if (shareableAddons.length === 0) {
      setError("Select at least one addon to include in the pack.");
      return;
    }
    const name = newPackName.trim() || `${activeClient.name} Setup`;
    const tagline =
      newPackTagline.trim() ||
      `Custom ${activeClient.name} loadout (${plural(shareableAddons.length, "addon")})`;
    const custom: CustomAddonPack = {
      id: `custom-${Date.now()}`,
      name,
      tagline,
      flavor: activeClient.flavor,
      addons: shareableAddons.map((a) => ({
        provider: a.provider,
        externalId: a.externalId!,
        name: a.name,
      })),
    };
    const nextConfig: AppConfig = {
      ...config,
      customPacks: [custom, ...(config.customPacks ?? [])],
    };
    await api.saveConfig(nextConfig);
    setConfig(nextConfig);
    setShowCreatePackModal(false);
    setNewPackName("");
    setNewPackTagline("");
    setNewPackExcluded({});

    if (mode === "share") {
      const code = await api.encodeAddonPack({
        version: 1,
        flavor: custom.flavor,
        name: custom.name,
        tagline: custom.tagline,
        addons: custom.addons,
      });
      await navigator.clipboard.writeText(code);
      setStatusMsg(`Saved "${name}" and copied share code to clipboard`);
    } else if (mode === "publish") {
      requestOpenPublishAddonPack({
        localPackId: custom.id,
        serverPackId: null,
        name: custom.name,
        tagline: custom.tagline,
        description: "",
        flavor: custom.flavor,
        version: "1.0.0",
        tagsInput: `${custom.flavor}`,
        addons: custom.addons,
      });
    } else {
      setStatusMsg(`Saved custom pack "${name}"`);
    }
  }

  const pendingAfterLoginRef = useRef<(() => void) | null>(null);
  const [desktopHasBnetProfileScope, setDesktopHasBnetProfileScope] =
    useState<boolean>(true);
  const [desktopScopeBannerDismissed, setDesktopScopeBannerDismissed] =
    useState<boolean>(false);

  useEffect(() => {
    if (!authStatus?.loggedIn || !authStatus.user?.id) {
      setDesktopHasBnetProfileScope(true);
      setDesktopScopeBannerDismissed(false);
      return;
    }
    let cancelled = false;
    void sharedClient
      .getMyArmoryCharacters()
      .then((res) => {
        if (!cancelled && typeof res.hasBnetProfileScope === "boolean") {
          setDesktopHasBnetProfileScope(res.hasBnetProfileScope);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [authStatus?.loggedIn, authStatus?.user?.id]);

  function requestBattleNetScopeUpgrade() {
    setBnetError(null);
    if (!bnetStarting) {
      void handleStartBnetLogin();
    }
  }

  function requestBattleNetLogin(afterLogin?: () => void) {
    if (typeof afterLogin === "function") {
      pendingAfterLoginRef.current = afterLogin;
    }
    setBnetError(null);
    setShowBnetLoginModal(true);
    if (!authStatus?.loggedIn && !bnetOAuthPending && !bnetStarting) {
      void handleStartBnetLogin();
    } else {
      void api
        .getLiteForgeAuthStatus(false)
        .then((st) => setAuthStatus(st))
        .catch(() => {});
    }
  }

  function requestOpenPublishAddonPack(draft: {
    localPackId: string | null;
    serverPackId: string | null;
    name: string;
    tagline: string;
    description: string;
    flavor: WowFlavor;
    version: string;
    tagsInput: string;
    addons: ExportedAddonEntry[];
  }) {
    if (!authStatus?.loggedIn) {
      setStatusMsg("Sign in with Battle.net to publish packs under your BattleTag");
      requestBattleNetLogin(() => setPublishAddonDraft(draft));
      return;
    }
    setPublishAddonDraft(draft);
  }

  function completeDesktopBnetSignIn(st: LiteForgeAuthStatus) {
    setAuthStatus(st);
    setBnetOAuthPending(null);
    setShowBnetLoginModal(false);
    void sharedClient
      .getMyArmoryCharacters()
      .then((res) => {
        if (typeof res.hasBnetProfileScope === "boolean") {
          setDesktopHasBnetProfileScope(res.hasBnetProfileScope);
        }
      })
      .catch(() => {});
    void api
      .getConfig()
      .then((freshCfg) => {
        setConfig(freshCfg);
        configRef.current = freshCfg;
        const allClients =
          clientsRef.current.length > 0
            ? clientsRef.current
            : activeClientRef.current
              ? [activeClientRef.current]
              : [];
        for (const c of allClients) {
          void api.checkMarketAutoSync(c, null).catch(() => {});
          void sharedClient
            .syncPassiveCodexFromClient(c)
            .then((res) => {
              if (activeClientRef.current?.id === c.id) {
                setCompanionCodexSync(res);
              }
            })
            .catch(() => {});
        }
        void refreshCloudBackups(true);
      })
      .catch(() => {});
    setStatusMsg(
      `Signed in with Battle.net as ${st.user?.battletag ?? "Account"}`,
    );
    const nextFn = pendingAfterLoginRef.current;
    pendingAfterLoginRef.current = null;
    if (nextFn) nextFn();
  }

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    void api
      .subscribeLiteForgeAuth((st) => {
        if (st.loggedIn) {
          completeDesktopBnetSignIn(st);
        } else {
          setAuthStatus(st);
        }
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    if (!bnetOAuthPending) return;
    let cancelled = false;
    const timer = setInterval(async () => {
      try {
        const res = await api.pollBnetOAuthLogin(bnetOAuthPending.pollToken);
        if (cancelled) return;
        if (res.status === "complete" && res.auth) {
          completeDesktopBnetSignIn(res.auth);
        } else if (res.status === "expired" || res.status === "error") {
          setBnetOAuthPending(null);
          setBnetError(
            res.error || "Battle.net sign-in timed out. Please try again.",
          );
        }
      } catch (e) {
        if (!cancelled) {
          setBnetOAuthPending(null);
          setBnetError(friendlyError(e));
        }
      }
    }, 1500);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [bnetOAuthPending]);

  async function handleStartBnetLogin() {
    setBnetStarting(true);
    setBnetError(null);
    try {
      const started = await api.startBnetOAuthLogin();
      setBnetOAuthPending({
        pollToken: started.pollToken,
        authorizeUrl: started.authorizeUrl,
        callbackUrl: started.callbackUrl,
      });
      await api.openExternal(started.authorizeUrl);
    } catch (e) {
      setBnetError(friendlyError(e));
    } finally {
      setBnetStarting(false);
    }
  }

  async function handleLogoutBnet() {
    setError(null);
    try {
      const st = await api.logoutLiteForgeAccount();
      setAuthStatus(st);
      setBnetOAuthPending(null);
      setCloudBackups([]);
      setCloudBackupsTotalBytes(0);
      const freshCfg = await api.getConfig().catch(() => null);
      if (freshCfg) setConfig(freshCfg);
      setStatusMsg("Signed out of Battle.net account");
    } catch (e) {
      setError(friendlyError(e));
    }
  }

  async function refreshCommunityAddonPacks() {
    setLoadingCommunityAddons(true);
    try {
      const res = await api.searchCommunityPacks({
        kind: "addon",
        flavor:
          communityAddonFlavorFilter === "client"
            ? activeClient?.flavor ?? null
            : null,
        query: communityAddonQuery.trim(),
        sort: communityAddonSort,
        mineOnly: communityAddonMineOnly,
      });
      setCommunityAddonPacks(res.packs);
      setCommunityAddonTotal(res.total);
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setLoadingCommunityAddons(false);
    }
  }

  useEffect(() => {
    if (pageView !== "packs" || packsSubTab !== "community") return;
    const t = setTimeout(() => {
      void refreshCommunityAddonPacks();
    }, 180);
    return () => clearTimeout(t);
  }, [
    pageView,
    packsSubTab,
    communityAddonQuery,
    communityAddonFlavorFilter,
    communityAddonSort,
    communityAddonMineOnly,
    activeClient?.flavor,
    authStatus?.loggedIn,
  ]);

  async function handlePublishAddonPackSubmit(e?: { preventDefault: () => void }) {
    e?.preventDefault();
    if (!publishAddonDraft) return;
    if (!publishAddonDraft.name.trim()) {
      setError("Pack name is required.");
      return;
    }
    setPublishingAddonPack(true);
    setError(null);
    try {
      const tags = publishAddonDraft.tagsInput
        .split(",")
        .map((t) => t.trim())
        .filter(Boolean);
      const summary = await api.publishAddonPackToServer({
        localPackId: publishAddonDraft.localPackId,
        serverPackId: publishAddonDraft.serverPackId,
        name: publishAddonDraft.name.trim(),
        tagline:
          publishAddonDraft.tagline.trim() ||
          `${plural(publishAddonDraft.addons.length, "addon")} for ${publishAddonDraft.flavor}`,
        description: publishAddonDraft.description.trim(),
        flavor: publishAddonDraft.flavor,
        version: publishAddonDraft.version.trim() || "1.0.0",
        tags,
        addons: publishAddonDraft.addons,
      });
      const freshCfg = await api.getConfig();
      setConfig(freshCfg);
      setPublishAddonDraft(null);
      setStatusMsg(
        `Published "${summary.name}" (v${summary.version})`,
      );
      if (packsSubTab === "community") {
        void refreshCommunityAddonPacks();
      }
    } catch (err) {
      setError(friendlyError(err));
    } finally {
      setPublishingAddonPack(false);
    }
  }

  async function handlePullCommunityAddonPack(
    cp: CommunityPackSummary,
    installImmediately: boolean,
  ) {
    setBusyCommunityPackId(cp.id);
    setError(null);
    try {
      const saved = await api.pullCommunityAddonPack(cp.id);
      const freshCfg = await api.getConfig();
      setConfig(freshCfg);
      setCommunityAddonPacks((prev) =>
        prev.map((item) =>
          item.id === cp.id
            ? { ...item, downloads: item.downloads + 1 }
            : item,
        ),
      );
      if (installImmediately && activeClient) {
        await handleInstallPack({
          id: saved.id,
          name: saved.name,
          tagline: saved.tagline,
          badge: "Community",
          recommendedFlavors: [saved.flavor],
          addons: saved.addons.map((a) => ({
            provider: a.provider,
            externalId: a.externalId,
            name: a.name,
            role: providerLabel(a.provider),
          })),
        });
      } else {
        setStatusMsg(`Pulled "${saved.name}" to My Packs`);
      }
    } catch (err) {
      setError(friendlyError(err));
    } finally {
      setBusyCommunityPackId(null);
    }
  }

  async function handleDeleteCommunityAddonPack(cp: CommunityPackSummary) {
    setBusyCommunityPackId(cp.id);
    setError(null);
    try {
      await api.deleteCommunityPack(cp.id);
      setCommunityAddonPacks((prev) => prev.filter((item) => item.id !== cp.id));
      setCommunityAddonTotal((t) => Math.max(0, t - 1));
      if (config) {
        const nextCfg: AppConfig = {
          ...config,
          customPacks: (config.customPacks ?? []).map((local) =>
            local.serverId === cp.id ? { ...local, serverId: null } : local,
          ),
        };
        await api.saveConfig(nextCfg);
        setConfig(nextCfg);
      }
      setStatusMsg(`Deleted "${cp.name}" from community server`);
    } catch (err) {
      setError(friendlyError(err));
    } finally {
      setBusyCommunityPackId(null);
    }
  }

  async function handleSaveImportedPack() {
    if (!config || !importPackCode.trim()) return;
    setError(null);
    try {
      const parsed = await api.parseAddonPack(importPackCode);
      if (parsed.addons.length === 0) {
        setError("That share code doesn't contain any downloadable addons.");
        return;
      }
      const custom: CustomAddonPack = {
        id: `imported-${Date.now()}`,
        name: parsed.name?.trim() || "Shared Community Pack",
        tagline:
          parsed.tagline?.trim() ||
          `Imported loadout (${plural(parsed.addons.length, "addon")})`,
        flavor: parsed.flavor,
        addons: parsed.addons,
      };
      const nextConfig: AppConfig = {
        ...config,
        customPacks: [custom, ...(config.customPacks ?? [])],
      };
      await api.saveConfig(nextConfig);
      setConfig(nextConfig);
      setShowImportPackModal(false);
      setImportPackCode("");
      setStatusMsg(`Saved "${custom.name}" to your Starter Packs`);
    } catch (e) {
      setError(friendlyError(e));
    }
  }

  async function handleDeleteCustomPack(packId: string) {
    if (!config) return;
    const nextConfig: AppConfig = {
      ...config,
      customPacks: (config.customPacks ?? []).filter((p) => p.id !== packId),
    };
    await api.saveConfig(nextConfig);
    setConfig(nextConfig);
    setStatusMsg("Removed custom pack");
  }

  async function handleInstallPack(pack: StarterPack) {
    if (!activeClient) return;
    const toInstall = pack.addons.filter((addon) => {
      const k = `${pack.id}:${addon.externalId}`;
      const already = isPackAddonInstalled(addon.provider, addon.externalId);
      const checked = packSkipped[k] !== undefined ? !packSkipped[k] : !already;
      return checked;
    });
    if (toInstall.length === 0) return;

    setInstallingPackId(pack.id);
    setError(null);
    setStatusMsg(`Installing ${plural(toInstall.length, "addon")} from ${pack.name}...`);
    try {
      await runWithConcurrency(toInstall, ADDON_UPDATE_CONCURRENCY, async (addon) => {
        const key = `${addon.provider}:${addon.externalId}`;
        await handleInstall(addon.provider, addon.externalId, null, key, true);
      });
      await refreshInstalled(activeClient, true);
      setStatusMsg(`Installed ${plural(toInstall.length, "addon")} from ${pack.name}`);
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setInstallingPackId(null);
    }
  }

  async function refreshHealth(client: WowClient) {
    try {
      const issues = await api.scanAddonHealth(client);
      setHealthIssues(issues);
    } catch {
      setHealthIssues([]);
    }
  }

  async function handleCleanFolders(folders: string[]) {
    if (!activeClient || folders.length === 0) return;
    setCleaningHealth(true);
    setError(null);
    try {
      const removed = await api.cleanAddonFolders(activeClient, folders);
      setStatusMsg(`Removed ${plural(removed.length, "unused folder")}`);
      await Promise.all([
        refreshHealth(activeClient),
        refreshInstalled(activeClient, false),
      ]);
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setCleaningHealth(false);
    }
  }

  async function loadChangelog(
    item: SearchResult,
    fileId: string | null,
  ) {
    if (!activeClient) return;
    setLoadingChangelog(true);
    try {
      const text = await api.getAddonChangelog(
        activeClient,
        item.provider,
        item.externalId,
        fileId,
      );
      setDetailChangelog(text || "No changelog provided for this release.");
    } catch {
      setDetailChangelog("Changelog not available for this release.");
    } finally {
      setLoadingChangelog(false);
    }
  }

  async function openDetail(
    item: SearchResult,
    initialTab: "description" | "gallery" | "files" | "changelog" = "description",
  ) {
    if (!activeClient) return;
    setDetailTarget(item);
    setDetailData(null);
    setDetailChangelog(null);
    setDetailTab(initialTab);
    setActiveShot(0);
    setLoadingDetail(true);
    if (initialTab === "changelog") {
      void loadChangelog(item, item.latestFileId);
    }
    try {
      const details = await api.getAddonDetails(
        activeClient,
        item.provider,
        item.externalId,
      );
      setDetailData(details);
    } catch {
      // Keep card summary visible
    } finally {
      setLoadingDetail(false);
    }
  }

  function openInstalledDetail(addon: InstalledAddonView) {
    if (!addon.externalId || addon.provider === "local") return;
    const target: SearchResult = {
      provider: addon.provider,
      externalId: addon.externalId,
      name: addon.name,
      author: addon.author,
      summary: addon.summary,
      downloadCount: 0,
      thumbnailUrl: addon.thumbnailUrl,
      websiteUrl: addon.websiteUrl,
      latestVersion: addon.latestVersion ?? addon.installedVersion,
      latestFileId: addon.latestFileId,
      allowModDistribution: true,
      installed: true,
      categories: [],
      gameVersions: addon.gameVersion ? [addon.gameVersion] : [],
      lastUpdated: null,
      screenshots: [],
    };
    void openDetail(
      target,
      addon.status === "update_available" ? "changelog" : "description",
    );
  }

  async function handleSelectClient(id: string) {
    setSelectedClientId(id);
    if (config) {
      const next = { ...config, selectedClientId: id };
      setConfig(next);
      await api.saveConfig(next);
    }
  }

  async function handleAddFolder() {
    const folder = await api.pickFolder();
    if (!folder) return;
    try {
      const updated = await api.addCustomPath(folder);
      const cfg = await api.getConfig();
      setConfig(cfg);
      const ordered = orderClients(updated, cfg.clientOrder ?? []);
      setClients(ordered);
      if (!selectedClientId && ordered.length > 0) {
        handleSelectClient(ordered[0].id);
      }
      setStatusMsg(`Added WoW folder: ${folder}`);
    } catch (e) {
      setError(friendlyError(e));
    }
  }

  async function handleRescanClients() {
    const found = await api.discoverClients();
    const ordered = orderClients(found, config?.clientOrder ?? []);
    setClients(ordered);
    if (ordered.length > 0 && !ordered.some((c) => c.id === selectedClientId)) {
      handleSelectClient(ordered[0].id);
    }
    setStatusMsg(`Found ${plural(ordered.length, "WoW installation")}`);
  }

  async function handleSearchSubmit(e?: { preventDefault: () => void }) {
    e?.preventDefault();
    if (!activeClient) return;
    await runSearch(
      activeClient,
      searchQuery,
      searchProvider,
      sortField,
      selectedCategories,
      0,
      false,
    );
  }

  async function handleInstall(
    provider: ProviderKind,
    externalId: string,
    fileId: string | null,
    key: string,
    skipRefresh = false,
  ) {
    if (!activeClient) return;
    setBusyIds((b) => ({ ...b, [key]: true }));
    setError(null);
    try {
      const view = await api.installAddon(
        activeClient,
        provider,
        externalId,
        fileId,
        key,
      );
      // Immediately reflect completion on this exact row so parallel updates visibly tick off in real time
      setInstalled((prev) => {
        const idx = prev.findIndex(
          (a) =>
            a.id === key ||
            (a.provider === provider && a.externalId === externalId),
        );
        if (idx === -1) return prev;
        const next = prev.slice();
        next[idx] = {
          ...next[idx],
          ...view,
          status: next[idx].pinned ? "pinned" : "up_to_date",
        };
        return next;
      });
      if (!skipRefresh) {
        const ver = cleanVersionLabel(view.installedVersion);
        setStatusMsg(`Installed ${view.name}${ver ? ` (${ver})` : ""}`);
      }
      setSearchResults((prev) =>
        prev.map((r) =>
          r.provider === provider && r.externalId === externalId
            ? { ...r, installed: true }
            : r,
        ),
      );
      if (
        detailTarget &&
        detailTarget.provider === provider &&
        detailTarget.externalId === externalId
      ) {
        setDetailTarget({ ...detailTarget, installed: true });
      }
      if (!skipRefresh) {
        await refreshInstalled(activeClient, true);
      }
    } catch (err) {
      setError(friendlyError(err));
    } finally {
      setBusyIds((b) => ({ ...b, [key]: false }));
    }
  }

  async function handleUpdateAll() {
    if (!activeClient) return;
    const pending = installed.filter(
      (a) => a.status === "update_available" && !a.pinned && a.externalId,
    );
    if (pending.length === 0) return;

    if (config?.autoBackupWtf) {
      await api
        .createWtfBackup(activeClient, "pre-update")
        .then(() => refreshBackups(activeClient))
        .catch(() => {});
    }

    let doneCount = 0;
    setStatusMsg(`Updating 0/${pending.length} addons in parallel…`);
    await runWithConcurrency(pending, ADDON_UPDATE_CONCURRENCY, async (addon) => {
      await handleInstall(
        addon.provider,
        addon.externalId!,
        addon.latestFileId,
        addon.id,
        true,
      );
      doneCount += 1;
      setStatusMsg(
        doneCount < pending.length
          ? `Updating addons… ${doneCount}/${pending.length} done (${addon.name} updated)`
          : `Updated ${plural(pending.length, "addon")}`,
      );
    });
    await refreshInstalled(activeClient, true);
    setStatusMsg(`Updated ${plural(pending.length, "addon")}`);
  }

  async function handleTogglePin(addon: InstalledAddonView) {
    if (!activeClient || !addon.externalId) return;
    try {
      const next = await api.togglePinAddon(
        activeClient,
        addon.provider,
        addon.externalId,
        !addon.pinned,
      );
      setStatusMsg(
        next
          ? `Pinned ${addon.name} (skipped during Update All)`
          : `Unpinned ${addon.name}`,
      );
      await refreshInstalled(activeClient, true);
    } catch (err) {
      setError(friendlyError(err));
    }
  }

  async function handleRollback(addon: InstalledAddonView) {
    if (!activeClient || !addon.externalId) return;
    setBusyIds((b) => ({ ...b, [addon.id]: true }));
    setError(null);
    try {
      await api.rollbackAddon(activeClient, addon.provider, addon.externalId);
      setStatusMsg(`Restored previous version of ${addon.name} and pinned it`);
      await refreshInstalled(activeClient, true);
    } catch (err) {
      setError(friendlyError(err));
    } finally {
      setBusyIds((b) => ({ ...b, [addon.id]: false }));
    }
  }

  async function handleLaunchWow() {
    if (!activeClient) return;
    setError(null);
    try {
      const msg = await api.launchWowClient(activeClient);
      setStatusMsg(msg);
    } catch (e) {
      setError(friendlyError(e));
    }
  }

  async function loadCloneSource(sourceId: string) {
    const src = clients.find((c) => c.id === sourceId);
    if (!src) {
      setCloneSourceAddons([]);
      return;
    }
    setLoadingCloneSource(true);
    try {
      const list = await api.scanInstalled(src, false);
      setCloneSourceAddons(
        list.filter((a) => a.provider !== "local" && a.externalId),
      );
      setCloneExcluded({});
    } catch (e) {
      setError(friendlyError(e));
      setCloneSourceAddons([]);
    } finally {
      setLoadingCloneSource(false);
    }
  }

  function handleOpenCloneModal() {
    if (!activeClient) return;
    const others = clients.filter((c) => c.id !== activeClient.id);
    if (others.length === 0) {
      setStatusMsg("Need at least two detected WoW clients to clone between.");
      return;
    }
    const firstId = others[0].id;
    setCloneSourceId(firstId);
    setCloneCleanInstall(false);
    setShowCloneModal(true);
    void loadCloneSource(firstId);
  }

  async function handleRunClone() {
    if (!activeClient) return;
    const toClone = cloneSourceAddons.filter((a) => {
      const k = `${a.provider}:${a.externalId}`;
      const already = isPackAddonInstalled(a.provider, a.externalId!);
      return cloneExcluded[k] !== undefined ? !cloneExcluded[k] : !already;
    });
    if (toClone.length === 0) return;

    setCloning(true);
    setError(null);
    setShowCloneModal(false);
    try {
      if (cloneCleanInstall) {
        if (config?.autoBackupWtf) {
          await api
            .createWtfBackup(activeClient, "pre-clone")
            .then(() => refreshBackups(activeClient))
            .catch(() => {});
        }
        const existing = [...installed];
        if (existing.length > 0) {
          setStatusMsg(
            `Removing ${plural(existing.length, "existing addon")} before cloning...`,
          );
          for (const addon of existing) {
            await api.uninstallAddon(
              activeClient,
              addon.provider,
              addon.externalId,
              addon.folders,
            );
          }
        }
      }

      setStatusMsg(
        `Cloning ${plural(toClone.length, "addon")} into ${activeClient.name}...`,
      );
      await runWithConcurrency(toClone, ADDON_UPDATE_CONCURRENCY, async (addon) => {
        const key = `${addon.provider}:${addon.externalId}`;
        await handleInstall(addon.provider, addon.externalId!, null, key, true);
      });
      await refreshInstalled(activeClient, true);
      setStatusMsg(
        `Cloned ${plural(toClone.length, "addon")} into ${activeClient.name}`,
      );
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setCloning(false);
    }
  }

  async function handleOpenShareModal() {
    if (!activeClient) return;
    setShowShareModal(true);
    setImportInput("");
    setImportCleanInstall(false);
    try {
      const code = await api.exportAddonList(activeClient);
      setExportCode(code);
    } catch (e) {
      setError(friendlyError(e));
    }
  }

  async function handleImportPack() {
    if (!activeClient || !importInput.trim()) return;
    setImporting(true);
    setError(null);
    try {
      const pack = await api.parseAddonPack(importInput);
      if (pack.addons.length === 0) {
        setStatusMsg("That share code doesn't contain any downloadable addons.");
        return;
      }
      const cleanInstall = importCleanInstall;
      setShowShareModal(false);

      if (cleanInstall) {
        if (config?.autoBackupWtf) {
          await api
            .createWtfBackup(activeClient, "pre-clean-import")
            .then(() => refreshBackups(activeClient))
            .catch(() => {});
        }
        const existing = [...installed];
        if (existing.length > 0) {
          setStatusMsg(
            `Removing ${plural(existing.length, "existing addon")} before importing...`,
          );
          for (const addon of existing) {
            await api.uninstallAddon(
              activeClient,
              addon.provider,
              addon.externalId,
              addon.folders,
            );
          }
        }
      }

      setStatusMsg(
        `Importing ${plural(pack.addons.length, "addon")}...`,
      );
      await runWithConcurrency(pack.addons, ADDON_UPDATE_CONCURRENCY, async (entry) => {
        const key = `${entry.provider}:${entry.externalId}`;
        await handleInstall(entry.provider, entry.externalId, null, key, true);
      });
      await refreshInstalled(activeClient, true);
      setStatusMsg(
        `Imported ${plural(pack.addons.length, "addon")}`,
      );
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setImporting(false);
    }
  }

  async function handleCreateBackup() {
    if (!activeClient) return;
    setBusyBackup(true);
    setError(null);
    try {
      const info = await api.createWtfBackup(
        activeClient,
        backupLabel.trim() || null,
      );
      setBackupLabel("");
      await refreshBackups(activeClient);
      const syncedCloud = Boolean(
        info.cloudId && authStatus?.loggedIn && (config?.cloudSyncWtfBackups ?? true),
      );
      setStatusMsg(
        syncedCloud
          ? `Saved WTF snapshot (${formatBytes(info.sizeBytes)}) locally & to LiteForge Cloud`
          : `Saved WTF snapshot (${formatBytes(info.sizeBytes)}) for ${activeClient.name}`,
      );
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setBusyBackup(false);
    }
  }

  async function handleUploadBackupToCloud(localBackup: BackupInfo) {
    if (!activeClient) return;
    if (!authStatus?.loggedIn) {
      setStatusMsg("Sign in with Battle.net to save WTF backups to LiteForge Cloud");
      requestBattleNetLogin(() => {
        void handleUploadBackupToCloud(localBackup);
      });
      return;
    }
    setUploadingBackupId(localBackup.id);
    setError(null);
    try {
      const summary = await api.uploadWtfBackupToCloud(
        activeClient,
        localBackup.id,
      );
      await refreshBackups(activeClient);
      setStatusMsg(
        summary.deduplicated
          ? `Snapshot "${localBackup.label}" is already up to date in LiteForge Cloud`
          : `Saved "${localBackup.label}" (${formatBytes(summary.sizeBytes)}) to LiteForge Cloud`,
      );
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setUploadingBackupId(null);
    }
  }

  async function handleSyncAllLocalBackupsToCloud(unsynced: BackupInfo[]) {
    if (!activeClient || unsynced.length === 0) return;
    if (!authStatus?.loggedIn) {
      requestBattleNetLogin(() => {
        void handleSyncAllLocalBackupsToCloud(unsynced);
      });
      return;
    }
    setSyncingAllCloudBackups(true);
    setError(null);
    try {
      let uploaded = 0;
      for (const b of unsynced) {
        await api.uploadWtfBackupToCloud(activeClient, b.id);
        uploaded += 1;
      }
      await refreshBackups(activeClient);
      setStatusMsg(
        `Synced ${plural(uploaded, "WTF snapshot")} to LiteForge Cloud`,
      );
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setSyncingAllCloudBackups(false);
    }
  }

  function handleToggleCloudSyncInline(enabled: boolean) {
    if (!configRef.current) return;
    persistConfigPatch({ cloudSyncWtfBackups: enabled });
    setStatusMsg(
      enabled
        ? "Enabled automatic Cloud WTF backup sync"
        : "Paused automatic Cloud WTF backup sync (manual uploads still available)",
    );
  }

  async function handleRestoreBackupAction(
    localBackup: BackupInfo | null,
    cloudBackup: CloudWtfBackupSummary | null,
  ) {
    if (!activeClient) return;
    setBusyBackup(true);
    setError(null);
    try {
      if (localBackup) {
        await api.restoreWtfBackup(activeClient, localBackup.id);
        setBackupConfirmAction(null);
        setStatusMsg(`Restored WTF snapshot "${localBackup.label}" for ${activeClient.name}`);
      } else if (cloudBackup) {
        await api.restoreCloudWtfBackup(activeClient, cloudBackup, true);
        setBackupConfirmAction(null);
        await refreshBackups(activeClient);
        setStatusMsg(
          `Downloaded & restored Cloud WTF snapshot "${cloudBackup.label}" (from ${cloudBackup.machineName || "Cloud"})`,
        );
      }
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setBusyBackup(false);
    }
  }

  async function handleDeleteBackupAction(
    localBackup: BackupInfo | null,
    cloudBackup: CloudWtfBackupSummary | null,
    target: "local" | "cloud" | "both",
  ) {
    if (!activeClient) return;
    setBusyBackup(true);
    setError(null);
    try {
      if ((target === "local" || target === "both") && localBackup) {
        await api.deleteWtfBackup(localBackup.id);
      }
      if ((target === "cloud" || target === "both") && cloudBackup) {
        await api.deleteCloudWtfBackup(cloudBackup.id);
      }
      setBackupConfirmAction(null);
      await refreshBackups(activeClient);
      setStatusMsg(
        target === "both"
          ? "Deleted WTF snapshot from disk and LiteForge Cloud"
          : target === "cloud"
            ? "Removed WTF snapshot from LiteForge Cloud"
            : "Deleted local WTF snapshot from disk",
      );
    } catch (e) {
      setError(friendlyError(e));
    } finally {
      setBusyBackup(false);
    }
  }

  async function handleInstallLocalZip() {
    if (!activeClient) return;
    const zip = await api.pickZipFile();
    if (!zip) return;
    setError(null);
    try {
      const folders = await api.installLocalZip(activeClient, zip);
      const extra =
        folders.length > 1
          ? ` (+${plural(folders.length - 1, "other folder")})`
          : "";
      setStatusMsg(`Installed ${folders[0] ?? "addon"}${extra} from .zip`);
      await refreshInstalled(activeClient, true);
    } catch (err) {
      setError(friendlyError(err));
    }
  }

  async function handleUninstall(addon: InstalledAddonView) {
    if (!activeClient) return;
    setBusyIds((b) => ({ ...b, [addon.id]: true }));
    setError(null);
    try {
      await api.uninstallAddon(
        activeClient,
        addon.provider,
        addon.externalId,
        addon.folders,
      );
      setStatusMsg(`Removed ${addon.name}`);
      await refreshInstalled(activeClient, false);
    } catch (err) {
      setError(friendlyError(err));
    } finally {
      setBusyIds((b) => ({ ...b, [addon.id]: false }));
    }
  }

  function persistConfigPatch(
    patch: Partial<AppConfig>,
    opts?: {
      refreshApiKey?: boolean;
      syncWcl?: boolean;
      refreshInstalled?: boolean;
    },
  ) {
    const base = configRef.current;
    if (!base) return;
    const next: AppConfig = {
      ...base,
      ...patch,
      backgroundCheckMinutes: 0,
    };
    configRef.current = next;
    setConfig(next);
    setConfirmUninstallApp(false);
    setSettingsSaveState("saving");
    if (settingsSavedTimerRef.current) {
      clearTimeout(settingsSavedTimerRef.current);
      settingsSavedTimerRef.current = null;
    }

    configSaveQueueRef.current = configSaveQueueRef.current
      .catch(() => {})
      .then(async () => {
        await api.saveConfig(next);
        if (opts?.syncWcl && activeClientRef.current) {
          void api.saveWclCredentials(
            next.wclClientId ?? null,
            next.wclClientSecret ?? null,
            activeClientRef.current.flavor,
          );
        }
        if (opts?.refreshApiKey) {
          const keyStat = await api.getApiKeyStatus();
          setApiKeyStatus(keyStat);
        }
        if (opts?.refreshInstalled && activeClientRef.current) {
          void refreshInstalled(activeClientRef.current, true);
        }
        setSettingsSaveState("saved");
        settingsSavedTimerRef.current = setTimeout(() => {
          setSettingsSaveState("idle");
        }, 1800);
      })
      .catch((err) => {
        setSettingsSaveState("idle");
        setError(friendlyError(err));
      });
  }

  function flushPendingTextSettings() {
    if (textSettingsTimerRef.current) {
      clearTimeout(textSettingsTimerRef.current);
      textSettingsTimerRef.current = null;
    }
    const base = configRef.current;
    if (!base) return;

    const nextCfKey = textDraftsRef.current.cfKey.trim() || null;
    const nextMarketUrl = canonicalizeCustomServerBase(
      textDraftsRef.current.marketServerUrl,
    );
    const nextWclId = textDraftsRef.current.wclClientId.trim() || null;
    const nextWclSecret = textDraftsRef.current.wclClientSecret.trim() || null;

    const patch: Partial<AppConfig> = {};
    let changed = false;
    let refreshApiKey = false;
    let syncWcl = false;
    let refreshInstalledFlag = false;

    if ((base.curseforgeApiKey ?? null) !== nextCfKey) {
      patch.curseforgeApiKey = nextCfKey;
      changed = true;
      refreshApiKey = true;
      refreshInstalledFlag = true;
    }
    if ((base.marketServerUrl ?? null) !== nextMarketUrl) {
      patch.marketServerUrl = nextMarketUrl;
      changed = true;
    }
    if ((base.wclClientId ?? null) !== nextWclId) {
      patch.wclClientId = nextWclId;
      changed = true;
      syncWcl = true;
    }
    if ((base.wclClientSecret ?? null) !== nextWclSecret) {
      patch.wclClientSecret = nextWclSecret;
      changed = true;
      syncWcl = true;
    }

    if (changed) {
      persistConfigPatch(patch, {
        refreshApiKey,
        syncWcl,
        refreshInstalled: refreshInstalledFlag,
      });
    }
  }

  function updateTextSetting(
    field: "cfKey" | "marketServerUrl" | "wclClientId" | "wclClientSecret",
    value: string,
  ) {
    textDraftsRef.current[field] = value;
    if (field === "cfKey") setCfKeyDraft(value);
    else if (field === "marketServerUrl") setMarketServerUrlDraft(value);
    else if (field === "wclClientId") setWclClientIdDraft(value);
    else setWclClientSecretDraft(value);

    if (textSettingsTimerRef.current) {
      clearTimeout(textSettingsTimerRef.current);
    }
    textSettingsTimerRef.current = setTimeout(() => {
      flushPendingTextSettings();
    }, 450);
  }

  useEffect(() => {
    if (pageView !== "settings") {
      flushPendingTextSettings();
    }
  }, [pageView]);

  useEffect(() => {
    const onBeforeUnload = () => {
      flushPendingTextSettings();
    };
    window.addEventListener("beforeunload", onBeforeUnload);
    return () => {
      window.removeEventListener("beforeunload", onBeforeUnload);
      flushPendingTextSettings();
      if (settingsSavedTimerRef.current) {
        clearTimeout(settingsSavedTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    if (!config || textSettingsTimerRef.current) return;
    const nextCfKey = config.curseforgeApiKey ?? "";
    const nextMarketUrl = config.marketServerUrl ?? "";
    const nextWclId = config.wclClientId ?? "";
    const nextWclSecret = config.wclClientSecret ?? "";
    if (textDraftsRef.current.cfKey !== nextCfKey) {
      textDraftsRef.current.cfKey = nextCfKey;
      setCfKeyDraft(nextCfKey);
    }
    if (textDraftsRef.current.marketServerUrl !== nextMarketUrl) {
      textDraftsRef.current.marketServerUrl = nextMarketUrl;
      setMarketServerUrlDraft(nextMarketUrl);
    }
    if (textDraftsRef.current.wclClientId !== nextWclId) {
      textDraftsRef.current.wclClientId = nextWclId;
      setWclClientIdDraft(nextWclId);
    }
    if (textDraftsRef.current.wclClientSecret !== nextWclSecret) {
      textDraftsRef.current.wclClientSecret = nextWclSecret;
      setWclClientSecretDraft(nextWclSecret);
    }
  }, [
    config?.curseforgeApiKey,
    config?.marketServerUrl,
    config?.wclClientId,
    config?.wclClientSecret,
  ]);

  async function handleUninstallLiteForge() {
    try {
      const msg = await api.launchUninstaller();
      setConfirmUninstallApp(false);
      setStatusMsg(msg);
    } catch (e) {
      setError(friendlyError(e));
    }
  }

  async function handleRemoveCustomPath(path: string) {
    const updated = await api.removeCustomPath(path);
    setClients(updated);
    const cfg = await api.getConfig();
    setConfig(cfg);
  }

  async function handleApplyAppUpdate() {
    if (!appUpdate) return;
    setUpdatingApp(true);
    setAppUpdatePercent(0);
    try {
      await api.installAppUpdate(appUpdate, (pct) => setAppUpdatePercent(pct));
    } catch (e) {
      setError(`Could not install update: ${friendlyError(e)}`);
    } finally {
      setUpdatingApp(false);
      setAppUpdatePercent(null);
    }
  }

  const updatesCount = installed.filter(
    (a) => a.status === "update_available" && !a.pinned,
  ).length;

  const clientCloudBackups = useMemo(() => {
    if (!activeClient) return [];
    const curDir = activeClient.flavorDir.toLowerCase();
    return cloudBackups.filter(
      (c) =>
        c.flavor === activeClient.flavor ||
        c.flavorDir.toLowerCase() === curDir,
    );
  }, [cloudBackups, activeClient]);

  const mergedBackupRows = useMemo(() => {
    interface MergedBackupRow {
      key: string;
      local: BackupInfo | null;
      cloud: CloudWtfBackupSummary | null;
      createdAt: number;
    }
    const cloudById = new Map<string, CloudWtfBackupSummary>();
    const cloudByFlavorSha = new Map<string, CloudWtfBackupSummary>();
    const cloudByShaAny = new Map<string, CloudWtfBackupSummary>();
    for (const c of cloudBackups) {
      cloudById.set(c.id, c);
      if (c.sha256) {
        cloudByFlavorSha.set(`${c.flavor}:${c.sha256}`, c);
        if (!cloudByShaAny.has(c.sha256)) {
          cloudByShaAny.set(c.sha256, c);
        }
      }
    }

    const pairedCloudIds = new Set<string>();
    const rows: MergedBackupRow[] = [];

    for (const b of backups) {
      const matched =
        (b.cloudId ? cloudById.get(b.cloudId) : undefined) ??
        (b.sha256 && activeClient
          ? cloudByFlavorSha.get(`${activeClient.flavor}:${b.sha256}`)
          : undefined) ??
        (b.sha256 ? cloudByShaAny.get(b.sha256) : undefined) ??
        null;
      if (matched) {
        pairedCloudIds.add(matched.id);
      }
      rows.push({
        key: `local:${b.id}`,
        local: b,
        cloud: matched,
        createdAt: b.createdAt || matched?.originalTs || 0,
      });
    }

    const visibleCloud =
      cloudBackupScope === "all" ? cloudBackups : clientCloudBackups;
    for (const c of visibleCloud) {
      if (pairedCloudIds.has(c.id)) continue;
      rows.push({
        key: `cloud:${c.id}`,
        local: null,
        cloud: c,
        createdAt: c.originalTs || c.uploadedAt || 0,
      });
    }

    rows.sort((a, b) => b.createdAt - a.createdAt);
    return rows;
  }, [backups, cloudBackups, clientCloudBackups, cloudBackupScope, activeClient]);

  const unsyncedLocalBackups = useMemo(
    () =>
      mergedBackupRows
        .filter((r) => r.local && !r.cloud)
        .map((r) => r.local!),
    [mergedBackupRows],
  );

  const companionAddon = useMemo(
    () =>
      installed.find((a) =>
        a.folders.some((f) => f.toLowerCase() === "liteforgecompanion"),
      ) ?? null,
    [installed],
  );

  // Automatically update LiteForge Companion in the background for every client
  // where it is already installed whenever LiteForge Desktop is on a newer version.
  useEffect(() => {
    const target = appVersion.trim().replace(/^v/i, "");
    if (!target || clients.length === 0) return;

    const parseVer = (s: string) =>
      s
        .trim()
        .replace(/^v/i, "")
        .split(".")
        .slice(0, 3)
        .map((n) => parseInt(n, 10) || 0);
    const isOlder = (curRaw: string) => {
      const cur = curRaw.trim().replace(/^v/i, "");
      if (!cur) return false;
      const [a0, a1, a2] = parseVer(cur);
      const [b0, b1, b2] = parseVer(target);
      return b0 > a0 || (b0 === a0 && (b1 > a1 || (b1 === a1 && b2 > a2)));
    };

    let cancelled = false;
    void (async () => {
      for (const client of clients) {
        if (cancelled) break;
        const guardKey = `${client.id}:${target}`;
        if (autoUpdatedCompanionRef.current.has(guardKey)) continue;
        autoUpdatedCompanionRef.current.add(guardKey);

        try {
          const list = await api.scanInstalled(client, false);
          if (cancelled) break;
          const comp = list.find((a) =>
            a.folders.some((f) => f.toLowerCase() === "liteforgecompanion"),
          );
          if (!comp) continue;
          const hasAllModules = [
            "liteforgecompanion",
            "liteforgecompanion_codex",
            "liteforgecompanion_guide",
            "liteforgecompanion_cooldowns",
            "liteforgecompanion_armory",
            "liteforgecompanion_lootcouncil",
          ].every((req) =>
            comp.folders.some((f) => f.toLowerCase() === req),
          );
          const outdated = isOlder(comp.installedVersion ?? "");
          if (!outdated && hasAllModules) continue;

          await api.installCompanionAddon(client);
          if (cancelled) break;
          if (activeClient && client.id === activeClient.id) {
            setStatusMsg(
              `Auto-updated LiteForge Companion to v${target} in ${client.name}.`,
            );
            await Promise.all([
              refreshTradeskills(client),
              refreshInstalled(client, false),
            ]);
          }
        } catch {
          // Allow retry on next app version change or restart without blocking startup
          autoUpdatedCompanionRef.current.delete(guardKey);
        }
      }
    })();

    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [clients, appVersion]);

  const filteredInstalled = useMemo(() => {
    const q = installedQuery.trim().toLowerCase();
    return installed.filter((a) => {
      if (q) {
        const hay = `${a.name} ${a.author} ${a.folders.join(" ")}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      if (installedFilters.length > 0) {
        const matches = installedFilters.some((f) => {
          if (f === "updates") return a.status === "update_available" && !a.pinned;
          if (f === "pinned") return a.pinned;
          if (f === "local") return a.provider === "local";
          return false;
        });
        if (!matches) return false;
      }
      return true;
    });
  }, [installed, installedQuery, installedFilters]);

  function toggleInstalledFilter(key: string) {
    setInstalledFilters((prev) =>
      prev.includes(key) ? prev.filter((k) => k !== key) : [...prev, key],
    );
  }

  const paletteItems = useMemo(() => {
    interface PaletteAction {
      id: string;
      label: string;
      group: string;
      flavorDot?: string;
      run: () => void;
    }
    const items: PaletteAction[] = [];

    if (activeClient) {
      items.push({
        id: "act:launch",
        label: `Launch ${activeClient.name}`,
        group: "Action",
        run: () => void handleLaunchWow(),
      });
      if (updatesCount > 0) {
        items.push({
          id: "act:update-all",
          label: `Update All (${updatesCount} pending)`,
          group: "Action",
          run: () => {
            setPageView("installed");
            void handleUpdateAll();
          },
        });
      }
      items.push({
        id: "act:check",
        label: "Check for Addon Updates",
        group: "Action",
        run: () => {
          setPageView("installed");
          void refreshInstalled(activeClient, true);
        },
      });
      items.push({
        id: "act:wtf",
        label: `Create WTF Snapshot for ${activeClient.name}`,
        group: "Action",
        run: () => {
          setPageView("backups");
          void handleCreateBackup();
        },
      });
      items.push({
        id: "act:doctor",
        label: "Run AddOn Folder Doctor",
        group: "Action",
        run: () => {
          setPageView("installed");
          void refreshHealth(activeClient);
          setShowDoctorModal(true);
        },
      });
      if (clients.length > 1) {
        items.push({
          id: "act:clone",
          label: `Clone Addon Setup into ${activeClient.name}...`,
          group: "Action",
          run: () => handleOpenCloneModal(),
        });
      }
      items.push({
        id: "nav:companion",
        label: "Open LiteForge Companion Hub (Codex Collector, Guide HUD & Cooldowns)",
        group: "Navigate",
        run: () => setPageView("companion"),
      });
      if (!tradeskills?.companionInstalled) {
        items.push({
          id: "act:companion",
          label: `Install LiteForge Companion Addon (${activeClient.name})`,
          group: "Action",
          run: () => void handleInstallCompanion(),
        });
      }
      if (tradeskills?.hasData) {
        items.push({
          id: "nav:tradeskills",
          label: "Open Trade Skills Cooldowns",
          group: "Navigate",
          run: () => setPageView("tradeskills"),
        });
      }
      items.push({
        id: "nav:market",
        label: "Open Auction House Market Trends",
        group: "Navigate",
        run: () => {
          setPageView("market");
          if (activeClient) void refreshMarket(activeClient);
        },
      });
      items.push({
        id: "nav:parses",
        label: "Open Warcraft Logs Parses & Raid Coach",
        group: "Navigate",
        run: () => setPageView("parses"),
      });
      items.push({
        id: "nav:codex",
        label: "Open LiteForge Codex DB (Items, Quests, NPCs & Drop Rates)",
        group: "Navigate",
        run: () => setPageView("codex"),
      });
      items.push({
        id: "nav:guide",
        label: "Open WoW Forever Leveling Guide & Companion Sync",
        group: "Navigate",
        run: () => setPageView("guide"),
      });
      items.push({
        id: "act:share",
        label: "Share or Import Addon List",
        group: "Action",
        run: () => void handleOpenShareModal(),
      });
    }

    items.push(
      {
        id: "nav:packs",
        label: "Browse Addon Packs & Community Directory",
        group: "Navigate",
        run: () => setPageView("packs"),
      },
      {
        id: "act:bnet-auth",
        label: authStatus?.loggedIn
          ? `Battle.net Account (${authStatus.user?.battletag})`
          : "Sign in with Blizzard Battle.net",
        group: "Account",
        run: () => requestBattleNetLogin(),
      },
      {
        id: "nav:savedvars",
        label: "Open SavedVariables Bloat Inspector",
        group: "Navigate",
        run: () => {
          setBackupsTab("savedvars");
          setPageView("backups");
          if (activeClient) void refreshSavedVars(activeClient);
        },
      },
      {
        id: "nav:settings",
        label: "Open Settings",
        group: "Navigate",
        run: () => setPageView("settings"),
      },
    );

    for (const c of clients) {
      if (c.id === selectedClientId) continue;
      items.push({
        id: `client:${c.id}`,
        label: `Switch to ${c.name}`,
        group: "Client",
        flavorDot: c.flavor,
        run: () => void handleSelectClient(c.id),
      });
    }

    for (const addon of installed) {
      if (!addon.externalId || addon.provider === "local") continue;
      items.push({
        id: `addon:${addon.id}`,
        label: addon.name,
        group: "Installed",
        run: () => openInstalledDetail(addon),
      });
    }

    const q = paletteQuery.trim().toLowerCase();
    const filtered = q
      ? items.filter(
          (it) =>
            it.label.toLowerCase().includes(q) ||
            it.group.toLowerCase().includes(q),
        )
      : items;

    if (q) {
      filtered.push({
        id: "search:browse",
        label: `Search Browse & Install for "${paletteQuery.trim()}"`,
        group: "Search",
        run: () => {
          setSearchQuery(paletteQuery.trim());
          setPageView("search");
        },
      });
    }

    return filtered;
  }, [
    activeClient,
    clients,
    selectedClientId,
    installed,
    updatesCount,
    paletteQuery,
    searchProvider,
  ]);

  const detailShots = detailData?.screenshots.length
    ? detailData.screenshots
    : detailTarget?.screenshots ?? [];
  const detailFiles = detailData?.files ?? [];
  const detailCategories = detailData?.categories.length
    ? detailData.categories
    : detailTarget?.categories ?? [];
  const detailGameVersions = detailData?.gameVersions.length
    ? detailData.gameVersions
    : detailTarget?.gameVersions ?? [];
  const detailHtml = useMemo(
    () =>
      renderRichDescription(
        detailData?.description || detailTarget?.summary || "",
      ),
    [detailData?.description, detailTarget?.summary],
  );
  const changelogHtml = useMemo(
    () => renderRichDescription(detailChangelog ?? ""),
    [detailChangelog],
  );

  function handleRichTextClick(e: ReactMouseEvent<HTMLElement>) {
    const anchor = (e.target as HTMLElement | null)?.closest("a");
    if (!anchor) return;
    const href = anchor.getAttribute("href");
    if (href && /^https?:\/\//i.test(href)) {
      e.preventDefault();
      void api.openExternal(href);
    }
  }

  function renderProgress(key: string) {
    const p = progressMap[key];
    if (!p) return null;
    const pct =
      p.stage === "extracting"
        ? 100
        : p.stage === "browser_download"
          ? 55
          : (p.percent ?? 15);
    return (
      <div className="progress-wrap">
        <div className="progress-track">
          <div className="progress-fill" style={{ width: `${pct}%` }} />
        </div>
        <span className="progress-label">
          {p.stage === "extracting"
            ? "Extracting..."
            : p.stage === "browser_download"
              ? "Finish download in browser..."
              : p.percent != null
                ? `${p.percent}%`
                : "Downloading..."}
        </span>
      </div>
    );
  }

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand-row">
          <BrandMark />
          <span className="brand-title">LiteForge</span>
          {appVersion && <span className="version-chip">v{appVersion}</span>}
        </div>

        <div className="client-picker-wrap" ref={clientMenuRef}>
          <div className="client-picker-row">
            <button
              type="button"
              className={`client-picker-btn ${openClientMenu ? "open" : ""}`}
              onClick={() => setOpenClientMenu((v) => !v)}
              title={
                activeClient
                  ? `${activeClient.name} — ${activeClient.path}`
                  : "Select a WoW client"
              }
            >
              {activeClient ? (
                <>
                  <span className={`flavor-dot ${activeClient.flavor}`} />
                  <span className="client-name">{activeClient.name}</span>
                </>
              ) : (
                <span className="client-name" style={{ color: "var(--muted)" }}>
                  No WoW Client
                </span>
              )}
              <span className="client-picker-chevron">▾</span>
            </button>
            {activeClient && (
              <button
                type="button"
                className="primary client-launch-btn"
                onClick={() => void handleLaunchWow()}
                title={`Launch ${activeClient.name} via Battle.net`}
              >
                <PlayIcon />
              </button>
            )}
          </div>

          {openClientMenu && (
            <div className="client-dropdown-menu">
              <div className="dropdown-header">
                <span>WoW Clients</span>
                <span style={{ fontWeight: 500, textTransform: "none" }}>
                  drag to reorder
                </span>
              </div>
              {clients.length === 0 ? (
                <div className="meta" style={{ padding: "6px 8px" }}>
                  No installs detected
                </div>
              ) : (
                <div className="client-list">
                  {clients.map((c) => {
                    const isFav = config?.favoriteClientId === c.id;
                    const isDragging = draggingClientId === c.id;
                    return (
                      <div
                        key={c.id}
                        data-client-id={c.id}
                        onPointerDown={(e) => handleClientPointerDown(c.id, e)}
                        className={`client-item ${c.id === selectedClientId ? "active" : ""} ${isDragging ? "dragging" : ""} ${dragOverClientId === c.id && draggingClientId && draggingClientId !== c.id ? "drag-over" : ""}`}
                        onClick={() => {
                          if (justDraggedClientRef.current) return;
                          handleSelectClient(c.id);
                          setOpenClientMenu(false);
                        }}
                        title={`${c.path} (drag to reorder)`}
                      >
                        <span className={`flavor-dot ${c.flavor}`} />
                        <span className="client-name">{c.name}</span>
                        <button
                          type="button"
                          className={`star-btn ${isFav ? "starred" : ""}`}
                          onClick={(e) =>
                            void handleToggleFavoriteClient(c.id, e)
                          }
                          title={
                            isFav
                              ? "Default favorite client (click to clear)"
                              : "Set as default favorite client"
                          }
                        >
                          <StarIcon filled={isFav} />
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}
              <div className="client-dropdown-footer">
                {clients.length > 1 && activeClient && (
                  <button
                    type="button"
                    className="client-dropdown-action"
                    onClick={() => {
                      setOpenClientMenu(false);
                      handleOpenCloneModal();
                    }}
                  >
                    <CopyIcon />
                    <span>Clone Setup From...</span>
                  </button>
                )}
                <button
                  type="button"
                  className="client-dropdown-action"
                  onClick={() => {
                    setOpenClientMenu(false);
                    void handleAddFolder();
                  }}
                >
                  <FolderPlusIcon />
                  <span>Add WoW Folder...</span>
                </button>
                <button
                  type="button"
                  className="client-dropdown-action"
                  onClick={() => {
                    setOpenClientMenu(false);
                    void handleRescanClients();
                  }}
                >
                  <RefreshIcon />
                  <span>Rescan WoW Installs</span>
                </button>
              </div>
            </div>
          )}
        </div>

        <nav className="nav-section">
          <div className="nav-label">Library</div>
          <button
            className={`nav-item ${pageView === "installed" || pageView === "search" || pageView === "packs" ? "active" : ""}`}
            onClick={() => setPageView("installed")}
          >
            <PackageIcon />
            <span>Addons</span>
            {updatesCount > 0 ? (
              <span className="nav-badge accent">{updatesCount}</span>
            ) : (
              <span className="nav-badge">{installed.length}</span>
            )}
          </button>
          <button
            className={`nav-item ${pageView === "companion" ? "active" : ""}`}
            onClick={() => {
              setPageView("companion");
              if (activeClient) {
                void refreshTradeskills(activeClient);
                void sharedClient
                  .syncPassiveCodexFromClient(activeClient)
                  .then(setCompanionCodexSync)
                  .catch(() => {});
              }
            }}
            title="LiteForge Companion in-game WoW addon suite: Codex Collector, Leveling Guide HUD, Character Telemetry & Tradeskill Cooldowns"
          >
            <CompassIcon />
            <span>Companion</span>
            {activeClient &&
              (!tradeskills?.companionInstalled ? (
                <span className="nav-badge accent">Install</span>
              ) : (
                <span className="nav-badge">
                  {companionAddon?.installedVersion
                    ? `v${companionAddon.installedVersion.replace(/^v/i, "")}`
                    : "Active"}
                </span>
              ))}
          </button>
          <button
            className={`nav-item ${pageView === "tradeskills" ? "active" : ""}`}
            onClick={() => {
              setPageView("tradeskills");
              if (activeClient) {
                void refreshTradeskills(activeClient);
                void refreshMarket(activeClient);
              }
            }}
          >
            <FlameIcon />
            <span>Trade Skills</span>
            {tradeskills?.hasData &&
              (() => {
                const readyCount = tradeskills.characters.reduce(
                  (sum, c) =>
                    sum + c.cooldowns.filter((cd) => cd.readyAt <= nowSec).length,
                  0,
                );
                const totalCount = tradeskills.characters.reduce(
                  (sum, c) => sum + c.cooldowns.length,
                  0,
                );
                return readyCount > 0 ? (
                  <span className="nav-badge accent">{readyCount}</span>
                ) : (
                  <span className="nav-badge">{totalCount}</span>
                );
              })()}
          </button>
          <button
            className={`nav-item ${pageView === "market" ? "active" : ""}`}
            onClick={() => {
              setPageView("market");
              if (activeClient) void refreshMarket(activeClient);
            }}
          >
            <TrendingUpIcon />
            <span>Market</span>
            {market?.hasData &&
              (() => {
                const buys = market.items.filter(
                  (it) => it.signal === "buy",
                ).length;
                return buys > 0 ? (
                  <span className="nav-badge accent">{buys}</span>
                ) : null;
              })()}
          </button>
          <button
            className={`nav-item ${pageView === "parses" ? "active" : ""}`}
            onMouseEnter={() => void preloadParsesView()}
            onFocus={() => void preloadParsesView()}
            onClick={() => setPageView("parses")}
          >
            <BarChartIcon />
            <span>Parses</span>
            {(config?.wclRecentReports?.length ?? 0) > 0 && (
              <span className="nav-badge">
                {config!.wclRecentReports!.length}
              </span>
            )}
          </button>
          <button
            className={`nav-item ${pageView === "guide" ? "active" : ""}`}
            onMouseEnter={() => void preloadGuideView()}
            onFocus={() => void preloadGuideView()}
            onClick={() => setPageView("guide")}
          >
            <MapIcon />
            <span>Guide</span>
          </button>
          <button
            className={`nav-item ${pageView === "codex" ? "active" : ""}`}
            onMouseEnter={() => void preloadCodexView()}
            onFocus={() => void preloadCodexView()}
            onClick={() => setPageView("codex")}
          >
            <GlobeIcon />
            <span>Codex</span>
          </button>
          <button
            className={`nav-item ${pageView === "armory" ? "active" : ""}`}
            onMouseEnter={() => void preloadArmoryView()}
            onFocus={() => void preloadArmoryView()}
            onClick={() => {
              setDesktopArmoryState({ mode: "hub" });
              setPageView("armory");
            }}
          >
            <UserIcon />
            <span>Armory</span>
          </button>
        </nav>

        <div className="sidebar-footer">
          <button
            type="button"
            className={`nav-item account-nav-item ${authStatus?.loggedIn ? "logged-in" : ""}`}
            onClick={() => requestBattleNetLogin()}
            title={
              authStatus?.loggedIn
                ? `Signed in with Battle.net as ${authStatus.user?.battletag}`
                : "Sign in with Blizzard Battle.net to publish & sync community packs"
            }
          >
            <UserIcon />
            <span className="account-nav-label">
              {authStatus?.loggedIn && authStatus.user
                ? authStatus.user.battletag
                : "Battle.net Sign In"}
            </span>
            {authStatus?.loggedIn && <span className="bnet-online-dot" />}
          </button>
          <button
            className={`nav-item ${pageView === "backups" ? "active" : ""}`}
            onClick={() => {
              setPageView("backups");
              if (activeClient) {
                void refreshBackups(activeClient);
                void refreshSavedVars(activeClient);
              }
            }}
          >
            <ShieldIcon />
            <span>WTF Backups</span>
            {mergedBackupRows.length > 0 && (
              <span className="nav-badge">{mergedBackupRows.length}</span>
            )}
          </button>
          <button
            className={`nav-item ${pageView === "settings" ? "active" : ""}`}
            onClick={() => setPageView("settings")}
          >
            <SettingsIcon />
            <span>Settings</span>
          </button>
        </div>
      </aside>

      <main className="main-stage">
        {authStatus?.loggedIn &&
          !desktopHasBnetProfileScope &&
          !desktopScopeBannerDismissed && (
            <div
              className="lf-topbar-scope-banner desktop"
              role="region"
              aria-label="Battle.net WoW Profile authorization"
            >
              <div className="lf-topbar-scope-inner">
                <div className="lf-topbar-scope-msg">
                  <span className="lf-topbar-scope-dot" aria-hidden="true" />
                  <span>
                    Grant Battle.net <strong>WoW Profile</strong> access once to
                    auto-sync your characters to Armory.
                  </span>
                </div>
                <div className="lf-topbar-scope-actions">
                  <button
                    type="button"
                    className="lf-topbar-scope-cta"
                    disabled={bnetStarting}
                    onClick={() => requestBattleNetScopeUpgrade()}
                  >
                    {bnetStarting ? "Opening Battle.net…" : "Authorize WoW Profile →"}
                  </button>
                  <button
                    type="button"
                    className="lf-topbar-scope-close"
                    onClick={() => setDesktopScopeBannerDismissed(true)}
                    aria-label="Dismiss WoW Profile banner"
                    title="Dismiss"
                  >
                    ×
                  </button>
                </div>
              </div>
            </div>
          )}
        {appUpdate && (
          <div className="update-banner">
            <span>
              LiteForge <strong>v{appUpdate.version}</strong> is ready
              {appVersion ? ` (currently v${appVersion})` : ""}
            </span>
            <div className="actions">
              <button
                className="primary"
                disabled={updatingApp}
                onClick={handleApplyAppUpdate}
              >
                {updatingApp
                  ? appUpdatePercent != null
                    ? `Updating (${appUpdatePercent}%)...`
                    : "Updating..."
                  : appUpdate.kind === "ota_ui"
                    ? "Apply Update"
                    : appUpdate.kind === "binary_ota"
                      ? "Update & Relaunch"
                      : "Download Update"}
              </button>
            </div>
          </div>
        )}

        {pageView === "settings" ? (
          <>
            <div className="stage-header">
              <div className="stage-title-group">
                <h1 className="stage-title">Settings</h1>
                <div className="stage-subtitle">
                  Preferred addon source, background updates, and desktop
                  behavior
                </div>
              </div>
              <div className="header-actions">
                {settingsSaveState === "saving" ? (
                  <span className="pill">Saving…</span>
                ) : settingsSaveState === "saved" ? (
                  <span className="pill ok">Saved</span>
                ) : (
                  <span className="meta" style={{ fontSize: "12px" }}>
                    Changes save automatically
                  </span>
                )}
              </div>
            </div>

            <div className="stage-content">
              {config && (
                <div className="settings-grid">
                  <div className="settings-card">
                    <h4>Preferred Addon Provider</h4>
                    <div className="field">
                      <label>
                        Default source for browsing and adopting newly detected
                        addons
                      </label>
                      <select
                        value={config.preferredProvider}
                        onChange={(e) =>
                          persistConfigPatch(
                            {
                              preferredProvider: e.currentTarget
                                .value as ProviderKind,
                            },
                            { refreshInstalled: true },
                          )
                        }
                      >
                        <option value="curse_forge">CurseForge</option>
                        <option value="git_hub">GitHub Releases</option>
                        <option value="wow_interface">WoWInterface</option>
                        <option value="tuk_ui">TukUI / ElvUI</option>
                      </select>
                    </div>

                    <div className="field">
                      <label>Default Release Channel</label>
                      <select
                        value={config.defaultChannel}
                        onChange={(e) =>
                          persistConfigPatch(
                            {
                              defaultChannel: e.currentTarget
                                .value as ReleaseChannel,
                            },
                            { refreshInstalled: true },
                          )
                        }
                      >
                        <option value="release">Release (Stable)</option>
                        <option value="beta">Beta</option>
                        <option value="alpha">Alpha</option>
                      </select>
                    </div>
                  </div>

                  <div className="settings-card">
                    <h4>CurseForge Connection</h4>
                    <div className="field">
                      <label>
                        {apiKeyStatus?.configured
                          ? `Connected (${apiKeyStatus.source})`
                          : "Using open addon sources (GitHub, WoWInterface, TukUI)"}
                      </label>
                      <input
                        type="password"
                        placeholder="Optional: paste a personal CurseForge API key"
                        value={cfKeyDraft}
                        onChange={(e) =>
                          updateTextSetting("cfKey", e.currentTarget.value)
                        }
                        onBlur={flushPendingTextSettings}
                      />
                    </div>
                  </div>

                  <div className="settings-card">
                    <div
                      className="title-line"
                      style={{ justifyContent: "space-between" }}
                    >
                      <h4 style={{ margin: 0 }}>Warcraft Logs Connection</h4>
                      <button
                        onClick={() => {
                          setOpenParsesHelpOnEnter(true);
                          setPageView("parses");
                        }}
                      >
                        <HelpCircleIcon />
                        <span>(?) Setup Guide</span>
                      </button>
                    </div>
                    <div className="field" style={{ marginTop: "8px" }}>
                      <label>
                        Client ID (Callback URL: <code>https://www.localhost</code>)
                      </label>
                      <input
                        type="text"
                        placeholder="Paste WCL v2 Client ID"
                        value={wclClientIdDraft}
                        onChange={(e) =>
                          updateTextSetting(
                            "wclClientId",
                            e.currentTarget.value,
                          )
                        }
                        onBlur={flushPendingTextSettings}
                      />
                    </div>
                    <div className="field">
                      <label>Client Secret (leave Public Client unchecked)</label>
                      <input
                        type="password"
                        placeholder="Paste WCL v2 Client Secret"
                        value={wclClientSecretDraft}
                        onChange={(e) =>
                          updateTextSetting(
                            "wclClientSecret",
                            e.currentTarget.value,
                          )
                        }
                        onBlur={flushPendingTextSettings}
                      />
                    </div>
                  </div>

                  <div className="settings-card">
                    <h4>Background Mode &amp; Safety</h4>
                    <label className="checkbox-row">
                      <input
                        type="checkbox"
                        checked={config.closeToTray}
                        onChange={(e) =>
                          persistConfigPatch({
                            closeToTray: e.currentTarget.checked,
                          })
                        }
                      />
                      <span>
                        Close to system tray (keep running in background for
                        deeplinks &amp; checks)
                      </span>
                    </label>
                    <label className="checkbox-row">
                      <input
                        type="checkbox"
                        checked={config.autoBackupWtf}
                        onChange={(e) =>
                          persistConfigPatch({
                            autoBackupWtf: e.currentTarget.checked,
                          })
                        }
                      />
                      <span>
                        Auto-backup <code>WTF/</code> before Update All
                      </span>
                    </label>
                    <label className="checkbox-row">
                      <input
                        type="checkbox"
                        checked={config.cloudSyncWtfBackups ?? true}
                        onChange={(e) =>
                          persistConfigPatch({
                            cloudSyncWtfBackups: e.currentTarget.checked,
                          })
                        }
                      />
                      <span>
                        Sync <code>WTF/</code> snapshots to LiteForge Cloud when
                        signed into Battle.net (tagged with this computer&apos;s
                        info)
                      </span>
                    </label>
                    <div className="meta">
                      Addon updates are checked automatically every 5 minutes
                      and LiteForge app updates every hour while open.
                    </div>
                    <label className="checkbox-row">
                      <input
                        type="checkbox"
                        checked={config.autoUpdateInBackground}
                        onChange={(e) =>
                          persistConfigPatch({
                            autoUpdateInBackground: e.currentTarget.checked,
                          })
                        }
                      />
                      <span>
                        Auto-update unpinned addons in background (only when WoW
                        is not running)
                      </span>
                    </label>
                  </div>

                  <div className="settings-card">
                    <h4>Custom WoW Folders</h4>
                    {config.customPaths.length === 0 ? (
                      <div className="meta">
                        No custom folders added. Use "+ Folder" in the sidebar
                        to add one.
                      </div>
                    ) : (
                      config.customPaths.map((p) => (
                        <div className="path-item" key={p}>
                          <span>{p}</span>
                          <button
                            className="danger"
                            onClick={() => handleRemoveCustomPath(p)}
                          >
                            Remove
                          </button>
                        </div>
                      ))
                    )}
                  </div>

                  <div className="settings-card">
                    <h4>Community Market Server</h4>
                    <div className="meta">
                      Automatically loads historic Auction House prices and
                      checks local scan file SHA-256 hashes every 10 minutes to
                      auto-upload new scans by{" "}
                      <strong>Ruleset</strong> (WoW Forever) or{" "}
                      <strong>Server</strong> (Retail &amp; Classic) under your
                      Battle.net BattleTag.
                    </div>
                    <div className="field">
                      <label>Custom Server URL (optional)</label>
                      <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
                        <input
                          type="text"
                          placeholder={`${DEFAULT_SERVER_BASE} (default)`}
                          value={marketServerUrlDraft}
                          onChange={(e) =>
                            updateTextSetting(
                              "marketServerUrl",
                              e.currentTarget.value,
                            )
                          }
                          onBlur={flushPendingTextSettings}
                          style={{ flex: 1 }}
                        />
                        {marketServerUrlDraft.trim() ? (
                          <button
                            type="button"
                            onClick={() => {
                              textDraftsRef.current.marketServerUrl = "";
                              setMarketServerUrlDraft("");
                              flushPendingTextSettings();
                            }}
                          >
                            Reset
                          </button>
                        ) : null}
                      </div>
                      <div className="meta" style={{ marginTop: "4px" }}>
                        Leave blank to always use the official LiteForge server (
                        <code>{DEFAULT_SERVER_BASE}</code>). Only set a custom
                        URL for self-hosting or local development.
                      </div>
                    </div>
                    <div className="field">
                      <label>Region</label>
                      <select
                        value={config.marketRegion ?? "us"}
                        onChange={(e) =>
                          persistConfigPatch({
                            marketRegion: e.currentTarget.value,
                          })
                        }
                      >
                        <option value="us">US</option>
                        <option value="eu">EU</option>
                        <option value="kr">KR</option>
                        <option value="tw">TW</option>
                      </select>
                    </div>
                  </div>

                  <div className="settings-card">
                    <h4>LiteForge Companion Suite</h4>
                    <div className="meta">
                      Modular 4-addon in-game WoW suite (compatible with WoW
                      Forever, Retail, Classic, Anniversary &amp; Era): Core
                      minimap &amp; module manager (<code>/lc</code>), passive{" "}
                      <strong>Codex Collector</strong>, synced 1–60{" "}
                      <strong>Leveling Guide HUD</strong> (
                      <code>/lfguide</code>), and 1h+{" "}
                      <strong>Tradeskill Cooldowns</strong>.
                    </div>
                    <div className="settings-actions">
                      {!tradeskills?.companionInstalled && (
                        <button
                          className="primary"
                          disabled={!activeClient || installingCompanion}
                          onClick={() => void handleInstallCompanion()}
                        >
                          <CompassIcon />
                          <span>
                            {installingCompanion
                              ? "Installing..."
                              : `Install Companion into ${activeClient?.name ?? "WoW"}`}
                          </span>
                        </button>
                      )}
                      <button
                        disabled={!activeClient}
                        onClick={() => setPageView("companion")}
                      >
                        <span>Open Companion Hub</span>
                      </button>
                      {tradeskills?.companionInstalled && (
                        <span className="pill ok">
                          Installed · Auto-updates with LiteForge
                        </span>
                      )}
                    </div>
                  </div>

                  <div className="settings-card">
                    <h4>LiteForge Application</h4>
                    <div className="settings-actions">
                      <button
                        onClick={async () => {
                          const u = await api.checkAppUpdate();
                          if (u) {
                            setAppUpdate(u);
                          } else {
                            setStatusMsg("LiteForge is up to date.");
                          }
                        }}
                      >
                        <RefreshIcon />
                        <span>Check for App Updates</span>
                      </button>
                      {!confirmUninstallApp ? (
                        <button
                          className="danger"
                          onClick={() => setConfirmUninstallApp(true)}
                        >
                          <TrashIcon />
                          <span>Uninstall LiteForge</span>
                        </button>
                      ) : (
                        <>
                          <button
                            className="danger"
                            onClick={handleUninstallLiteForge}
                          >
                            Confirm Uninstall
                          </button>
                          <button
                            className="ghost"
                            onClick={() => setConfirmUninstallApp(false)}
                          >
                            Cancel
                          </button>
                        </>
                      )}
                    </div>
                  </div>
                </div>
              )}
            </div>
          </>
        ) : !activeClient ? (
          <div className="stage-content">
            <div className="empty-card">
              <BrandMark />
              <h4>No World of Warcraft client found</h4>
              <p>
                Point LiteForge to your World of Warcraft directory (or any
                flavor folder like <code>_retail_</code> or{" "}
                <code>__forever__</code>).
              </p>
              <button className="primary" onClick={handleAddFolder}>
                <FolderPlusIcon />
                <span>Select WoW Folder</span>
              </button>
            </div>
          </div>
        ) : pageView === "companion" ? (
          (() => {
            const hasFolder = (folderLower: string) =>
              Boolean(tradeskills?.companionInstalled) &&
              (installed.length === 0 ||
                installed.some((a) =>
                  a.folders.some((f) => f.toLowerCase() === folderLower),
                ));
            const coreReady = Boolean(tradeskills?.companionInstalled);
            const codexModReady = hasFolder("liteforgecompanion_codex");
            const guideModReady = hasFolder("liteforgecompanion_guide");
            const cdsModReady = hasFolder("liteforgecompanion_cooldowns");

            const pendingSpoolTotal =
              (companionCodexSync?.pendingItems ?? 0) +
              (companionCodexSync?.pendingQuests ?? 0) +
              (companionCodexSync?.pendingNpcs ?? 0) +
              (companionCodexSync?.pendingObjects ?? 0) +
              (companionCodexSync?.pendingSpells ?? 0);
            const charsTracked = tradeskills?.characters?.length ?? 0;
            const readyCdsCount = (tradeskills?.characters ?? []).reduce(
              (sum, ch) =>
                sum + ch.cooldowns.filter((cd) => cd.readyAt <= nowSec).length,
              0,
            );

            return (
              <>
                <div className="stage-header">
                  <div className="stage-title-group">
                    <div className="title-line">
                      <h1 className="stage-title">LiteForge Companion</h1>
                      {coreReady ? (
                        <span className="pill ok">
                          Installed
                          {companionAddon?.installedVersion
                            ? ` v${companionAddon.installedVersion.replace(/^v/i, "")}`
                            : ""}
                          {" · Auto-updated"}
                        </span>
                      ) : (
                        <span className="pill">Not Installed</span>
                      )}
                    </div>
                    <div className="stage-subtitle">
                      Modular in-game WoW addon suite for{" "}
                      <strong>{activeClient.name}</strong> — Codex Collector,
                      1–60 Leveling HUD, Character Telemetry &amp; Tradeskill
                      Cooldowns
                    </div>
                  </div>
                  <div className="header-actions">
                    {coreReady ? (
                      <button
                        disabled={syncingCompanionHub || installingCompanion}
                        onClick={() => void handleSyncCompanionHub()}
                        title="Harvest local Companion SavedVariables and sync pending discoveries"
                      >
                        <RefreshIcon />
                        <span>
                          {syncingCompanionHub ? "Syncing..." : "Sync Now"}
                        </span>
                      </button>
                    ) : (
                      <button
                        className="primary"
                        disabled={installingCompanion}
                        onClick={() => void handleInstallCompanion()}
                      >
                        <CompassIcon />
                        <span>
                          {installingCompanion
                            ? "Installing..."
                            : "Install Companion Suite"}
                        </span>
                      </button>
                    )}
                  </div>
                </div>

                <div className="stage-content">
                  {/* Local-First Spool & Battle.net Sync Banner */}
                  <div
                    className="settings-card"
                    style={{
                      marginBottom: "14px",
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      gap: "14px",
                      flexWrap: "wrap",
                    }}
                  >
                    <div style={{ flex: 1, minWidth: "260px" }}>
                      <div
                        className="title-line"
                        style={{ marginBottom: "4px", gap: "8px" }}
                      >
                        <h4 style={{ margin: 0 }}>
                          Local-First Disk Spool &amp; Battle.net Catch-Up Sync
                        </h4>
                        {authStatus?.loggedIn && authStatus.user ? (
                          <span
                            className="pill ok"
                            title={
                              companionCodexSync?.fileSha256
                                ? `SavedVariables SHA-256 ${companionCodexSync.fileSha256.slice(0, 10)}…${companionCodexSync.batchSha256 ? ` • Batch SHA-256 ${companionCodexSync.batchSha256.slice(0, 10)}…` : ""}${companionCodexSync.lastUploadedAt ? ` • Last uploaded ${new Date(companionCodexSync.lastUploadedAt * 1000).toLocaleString()}` : ""} • Checked automatically every 10 minutes`
                                : "Companion SavedVariables & entity contents are SHA-256 hashed and auto-uploaded every 10 minutes"
                            }
                          >
                            Auto-Sync (10m)
                          </span>
                        ) : (
                          <span className="pill">
                            {pendingSpoolTotal > 0
                              ? `${pendingSpoolTotal.toLocaleString()} Queued Locally`
                              : "Local Disk Mode"}
                          </span>
                        )}
                      </div>
                      <div className="meta">
                        In-game modules write strictly to local disk (
                        <code>SavedVariables/LiteForgeCompanion.lua</code>) out
                        of combat. LiteForge hashes file &amp; entity contents
                        (SHA-256) every 10 minutes to prevent duplicates—spooling
                        discoveries locally while logged out and syncing
                        automatically without exposing your BattleTag.
                      </div>
                    </div>
                    <div className="settings-actions" style={{ marginTop: 0 }}>
                      {!authStatus?.loggedIn ? (
                        <button
                          className="primary"
                          onClick={() => requestBattleNetLogin()}
                        >
                          <UserIcon />
                          <span>
                            {pendingSpoolTotal > 0
                              ? `Sign in to Sync (${pendingSpoolTotal.toLocaleString()})`
                              : "Sign in with Battle.net"}
                          </span>
                        </button>
                      ) : (
                        <button
                          disabled={syncingCompanionHub}
                          onClick={() => void handleSyncCompanionHub()}
                        >
                          <UploadIcon />
                          <span>Flush Local Spool</span>
                        </button>
                      )}
                    </div>
                  </div>

                  {/* 4 Modular Addons Grid */}
                  <div className="settings-grid">
                    <div className="settings-card">
                      <div
                        className="title-line"
                        style={{ justifyContent: "space-between" }}
                      >
                        <h4 style={{ margin: 0 }}>
                          Core Hub &amp; Module Manager
                        </h4>
                        <span className={`pill ${coreReady ? "ok" : ""}`}>
                          {coreReady ? "Active" : "Not Installed"}
                        </span>
                      </div>
                      <div className="meta">
                        <code>LiteForgeCompanion</code> — Lightweight shared{" "}
                        <code>SavedVariables</code> hub, minimap launcher,
                        character &amp; realm roster detection, and per-module
                        enable/disable manager (like BigWigs).
                      </div>
                      <div className="meta">
                        In-game commands: <code>/lc</code> •{" "}
                        <code>/lc modules</code> • Right-click minimap icon
                      </div>
                      <div className="settings-actions">
                        <button
                          onClick={() => {
                            setInstalledQuery("LiteForge");
                            setPageView("installed");
                          }}
                        >
                          <PackageIcon />
                          <span>View in Installed Addons</span>
                        </button>
                      </div>
                    </div>

                    <div className="settings-card">
                      <div
                        className="title-line"
                        style={{ justifyContent: "space-between" }}
                      >
                        <h4 style={{ margin: 0 }}>Codex Collector</h4>
                        <span className={`pill ${codexModReady ? "ok" : ""}`}>
                          {codexModReady ? "Active" : "Not Installed"}
                        </span>
                      </div>
                      <div className="meta">
                        <code>LiteForgeCompanion_Codex</code> — Passively
                        collects item tooltips, spells, quests, multi-pin NPC
                        &amp; object spawn coordinates, vendor inventories, and
                        real loot drop counts out of combat.
                      </div>
                      <div className="meta">
                        Local DB:{" "}
                        <strong>
                          {(
                            companionCodexSync?.localItemsTracked ?? 0
                          ).toLocaleString()}
                        </strong>{" "}
                        items •{" "}
                        <strong>
                          {(
                            companionCodexSync?.localQuestsTracked ?? 0
                          ).toLocaleString()}
                        </strong>{" "}
                        quests •{" "}
                        <strong>
                          {(
                            companionCodexSync?.localNpcsTracked ?? 0
                          ).toLocaleString()}
                        </strong>{" "}
                        NPCs tracked
                        {pendingSpoolTotal > 0
                          ? ` (${pendingSpoolTotal.toLocaleString()} queued in local spool)`
                          : ""}
                      </div>
                      <div className="settings-actions">
                        <button onClick={() => setPageView("codex")}>
                          <GlobeIcon />
                          <span>Open Codex DB</span>
                        </button>
                      </div>
                    </div>

                    <div className="settings-card">
                      <div
                        className="title-line"
                        style={{ justifyContent: "space-between" }}
                      >
                        <h4 style={{ margin: 0 }}>
                          In-Game Leveling Guide HUD
                        </h4>
                        <span className={`pill ${guideModReady ? "ok" : ""}`}>
                          {guideModReady ? "Active" : "Not Installed"}
                        </span>
                      </div>
                      <div className="meta">
                        <code>LiteForgeCompanion_Guide</code> — Draggable 1–60
                        class &amp; spec questing HUD (<code>/lfguide</code>),
                        live quest-log step auto-advance, skill trainer
                        reminders, and custom community route sync.
                      </div>
                      <div className="meta">
                        In-game command: <code>/lfguide</code> (auto-syncs on{" "}
                        <code>/reload</code>)
                      </div>
                      <div className="settings-actions">
                        <button onClick={() => setPageView("guide")}>
                          <MapIcon />
                          <span>Open Leveling Guide</span>
                        </button>
                      </div>
                    </div>

                    <div className="settings-card">
                      <div
                        className="title-line"
                        style={{ justifyContent: "space-between" }}
                      >
                        <h4 style={{ margin: 0 }}>Tradeskill Cooldowns</h4>
                        <span className={`pill ${cdsModReady ? "ok" : ""}`}>
                          {cdsModReady ? "Active" : "Not Installed"}
                        </span>
                      </div>
                      <div className="meta">
                        <code>LiteForgeCompanion_Cooldowns</code> — Tracks 1h+
                        profession cooldowns (Transmutes, Mooncloth, Salt
                        Shaker, Imperial Silk) across all characters with
                        desktop ready notifications &amp; Market profit checks.
                      </div>
                      <div className="meta">
                        Characters tracked: <strong>{charsTracked}</strong>
                        {readyCdsCount > 0
                          ? ` • ${readyCdsCount} cooldown${readyCdsCount === 1 ? "" : "s"} ready now`
                          : ""}
                      </div>
                      <div className="settings-actions">
                        <button onClick={() => setPageView("tradeskills")}>
                          <FlameIcon />
                          <span>Open Trade Skills</span>
                        </button>
                        <button
                          onClick={() => {
                            setMarketTab("cooldowns");
                            setPageView("market");
                            void refreshMarket(activeClient);
                          }}
                        >
                          <TrendingUpIcon />
                          <span>Cooldown Profits</span>
                        </button>
                      </div>
                    </div>
                  </div>
                </div>
              </>
            );
          })()
        ) : pageView === "tradeskills" ? (
          <>
            <div className="stage-header">
              <div className="stage-title-group">
                <h1 className="stage-title">Trade Skills</h1>
                <div className="stage-subtitle">
                  Long profession cooldowns (≥ 1h) tracked for{" "}
                  <strong>{activeClient.name}</strong>
                </div>
              </div>
              <div className="header-actions">
                <button onClick={() => void refreshTradeskills(activeClient)}>
                  <RefreshIcon />
                  <span>Refresh</span>
                </button>
              </div>
            </div>

            <div className="stage-content">
              {!tradeskills?.companionInstalled ? (
                <div className="empty-card">
                  <FlameIcon />
                  <h4>Track Long Tradeskill Cooldowns</h4>
                  <p>
                    Install the ultra-lightweight{" "}
                    <strong>LiteForge Companion</strong> addon into{" "}
                    <strong>{activeClient.name}</strong> to automatically track
                    Transmutes, Mooncloth, Salt Shaker, Imperial Silk, and other
                    1h+ profession cooldowns across all your characters—without
                    launching WoW.
                  </p>
                  <button
                    className="primary"
                    onClick={() => void handleInstallCompanion()}
                  >
                    <FlameIcon />
                    <span>Install LiteForge Companion</span>
                  </button>
                </div>
              ) : !tradeskills.hasData ? (
                <div className="empty-card">
                  <FlameIcon />
                  <h4>Companion Installed — Waiting for First Sync</h4>
                  <p>
                    <strong>LiteForge Companion</strong> is installed in{" "}
                    <strong>{activeClient.name}</strong>. Log in on a character,
                    open your profession windows (or type <code>/lc</code>),
                    then log out or <code>/reload</code> so WoW writes your
                    cooldowns to SavedVariables.
                  </p>
                  <button onClick={() => void refreshTradeskills(activeClient)}>
                    <RefreshIcon />
                    <span>Check for Cooldown Data</span>
                  </button>
                </div>
              ) : (
                (() => {
                const charsWithCds = (tradeskills?.characters ?? []).filter(
                  (c) => c.cooldowns.length > 0,
                );
                const readyTotal = charsWithCds.reduce(
                  (sum, c) =>
                    sum + c.cooldowns.filter((cd) => cd.readyAt <= nowSec).length,
                  0,
                );
                const coolingTotal = charsWithCds.reduce(
                  (sum, c) =>
                    sum + c.cooldowns.filter((cd) => cd.readyAt > nowSec).length,
                  0,
                );
                return (
                  <>
                    <div className="sv-summary">
                      <span>
                        <strong>{readyTotal}</strong> ready now •{" "}
                        <strong>{coolingTotal}</strong> cooling down across{" "}
                        <strong>{charsWithCds.length}</strong> character
                        {charsWithCds.length === 1 ? "" : "s"}
                      </span>
                      <span className="meta">
                        Run <code>/lc</code> in-game or open your profession
                        window to sync
                      </span>
                    </div>
                    {charsWithCds.map((ch) => (
                      <div className="ts-char-card" key={`${ch.account}:${ch.key}`}>
                        <div className="ts-char-head">
                          <div>
                            <span
                              className="ts-char-name"
                              style={{ color: wowClassColor(ch.classFile) }}
                            >
                              {ch.name}
                            </span>
                            <span className="meta" style={{ marginLeft: "8px" }}>
                              {ch.realm}
                              {ch.level > 0 ? ` • Lv ${ch.level}` : ""}
                            </span>
                          </div>
                          <span className="meta">
                            Synced{" "}
                            {ch.lastSeen > 0
                              ? new Date(ch.lastSeen * 1000).toLocaleString()
                              : "recently"}
                          </span>
                        </div>
                        <div className="ts-cd-list">
                          {ch.cooldowns.map((cd) => {
                            const isReady = cd.readyAt <= nowSec;
                            const profit = matchCooldownProfit(
                              cd.name,
                              market?.cooldownProfits,
                            );
                            return (
                              <div
                                className={`ts-cd-row ${isReady ? "ready" : ""}`}
                                key={cd.id}
                              >
                                <div className="title-line">
                                  <span className="addon-name">{cd.name}</span>
                                  <span className="pill">{cd.profession}</span>
                                  {profit && (
                                    <span
                                      className={`profit-pill ${profit.profitCopper >= 0 ? "pos" : "neg"}`}
                                      title={`Auctionator live profit (${profit.reagentsSummary})`}
                                    >
                                      {formatCopperText(
                                        profit.profitCopper,
                                        true,
                                      )}{" "}
                                      profit
                                    </span>
                                  )}
                                </div>
                                <div className="title-line">
                                  {!isReady && (
                                    <span className="meta">
                                      Ready{" "}
                                      {new Date(
                                        cd.readyAt * 1000,
                                      ).toLocaleString([], {
                                        month: "short",
                                        day: "numeric",
                                        hour: "numeric",
                                        minute: "2-digit",
                                      })}
                                    </span>
                                  )}
                                  <span
                                    className={`pill ${isReady ? "ok" : "gold"}`}
                                  >
                                    {formatCountdown(cd.readyAt, nowSec)}
                                  </span>
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      </div>
                    ))}
                  </>
                );
              })()
              )}
            </div>
          </>
        ) : pageView === "parses" && activeClient ? (
          <Suspense fallback={<div className="stage-body" style={{ opacity: 0.7 }}>Loading Parses…</div>}>
            <LazyParsesView
              activeClient={activeClient}
              config={config}
              liteforgeUserId={authStatus?.user?.id ?? null}
              onRequestLogin={(afterLogin) => requestBattleNetLogin(afterLogin)}
              onConfigUpdated={async () => {
                const fresh = await api.getConfig();
                setConfig(fresh);
                setWclClientIdDraft(fresh.wclClientId ?? "");
                setWclClientSecretDraft(fresh.wclClientSecret ?? "");
              }}
              onJumpToMarket={(q) => {
                setMarketTab("trends");
                setActiveMarketListId("all_ah");
                setAllAhSignal("all");
                setMarketQuery(q);
                setPageView("market");
                void refreshMarket(activeClient);
              }}
              showToast={(msg, isErr) => {
                if (isErr) setError(msg);
                else setStatusMsg(msg);
              }}
              externalHelpOpen={openParsesHelpOnEnter}
              onExternalHelpHandled={() => setOpenParsesHelpOnEnter(false)}
            />
          </Suspense>
        ) : pageView === "armory" ? (
          <div className="stage-content" style={{ paddingTop: 18 }}>
            <Suspense
              fallback={
                <div className="stage-body" style={{ opacity: 0.7 }}>
                  Loading Armory…
                </div>
              }
            >
              <LazyArmoryView
                flavor={
                  desktopArmoryState.flavor ||
                  activeClient?.flavor ||
                  "forever"
                }
                mode={desktopArmoryState.mode}
                characterRealm={desktopArmoryState.realm}
                characterName={desktopArmoryState.name}
                buildCode={desktopArmoryState.code}
                initialPlannerSeed={desktopArmoryState.seed ?? null}
                authUser={
                  authStatus?.loggedIn && authStatus.user
                    ? {
                        id: authStatus.user.id,
                        bnetSub: authStatus.user.bnetSub,
                        battletag: authStatus.user.battletag,
                        createdAt: authStatus.user.createdAt,
                      }
                    : null
                }
                hasBnetProfileScope={desktopHasBnetProfileScope}
                onRequestSignIn={() => requestBattleNetLogin()}
                onRequestBnetProfileScope={() => requestBattleNetScopeUpgrade()}
                onFlavorChange={(fl) =>
                  setDesktopArmoryState((prev) => ({ ...prev, flavor: fl }))
                }
                onNavigateHub={(fl) =>
                  setDesktopArmoryState({ mode: "hub", flavor: fl })
                }
                onNavigateCharacter={(fl, realmSlug, name) =>
                  setDesktopArmoryState({
                    mode: "character",
                    flavor: fl,
                    realm: realmSlug,
                    name,
                  })
                }
                onNavigateBuild={(fl, code) =>
                  setDesktopArmoryState({
                    mode: "build",
                    flavor: fl,
                    code,
                  })
                }
                onNavigatePlanner={(fl, seed) =>
                  setDesktopArmoryState({
                    mode: "planner",
                    flavor: fl,
                    seed: seed ?? null,
                  })
                }
                onNavigateCodexItem={(_fl, itemId) => {
                  setDesktopCodexEntity({ kind: "item", id: itemId });
                  setPageView("codex");
                }}
              />
            </Suspense>
          </div>
        ) : pageView === "codex" ? (
          <Suspense fallback={<div className="stage-body" style={{ opacity: 0.7 }}>Loading Codex…</div>}>
            <LazyCodexView
              defaultFlavor={activeClient?.flavor ?? "forever"}
              activeDesktopClient={activeClient}
              companionInstalled={tradeskills?.companionInstalled}
              externalSyncSummary={companionCodexSync}
              onInstallCompanion={() => void handleInstallCompanion()}
              onOpenCompanionHub={() => setPageView("companion")}
              authUser={authStatus?.user ?? null}
              onRequestLogin={(afterLogin) => requestBattleNetLogin(afterLogin)}
              selectedEntity={desktopCodexEntity}
              onSelectEntity={(ent) => setDesktopCodexEntity(ent)}
              onJumpToMarket={(q) => {
                setMarketTab("trends");
                setActiveMarketListId("all_ah");
                setAllAhSignal("all");
                setMarketQuery(q);
                setPageView("market");
                if (activeClient) void refreshMarket(activeClient);
              }}
              showToast={(msg, isErr) => {
                if (isErr) setError(msg);
                else setStatusMsg(msg);
              }}
            />
          </Suspense>
        ) : pageView === "guide" && activeClient ? (
          <Suspense fallback={<div className="stage-body" style={{ opacity: 0.7 }}>Loading Leveling Guide…</div>}>
            <LazyGuideView
              activeClient={activeClient}
              authStatus={authStatus}
              onRequestLogin={(afterLogin) => requestBattleNetLogin(afterLogin)}
              onInstallCompanion={async () => {
                await handleInstallCompanion();
              }}
              showToast={(msg, isErr) => {
                if (isErr) setError(msg);
                else setStatusMsg(msg);
              }}
            />
          </Suspense>
        ) : pageView === "market" ? (
          <>
            <div className="stage-header has-tabs">
              <div className="stage-title-group">
                <h1 className="stage-title">Market</h1>
                <div className="stage-subtitle">
                  {market?.source === "community"
                    ? "Community historic Auction House prices, cooldown profits & raid shopping for "
                    : market?.source === "hybrid"
                      ? "Local + community Auction House prices, cooldown profits & raid shopping for "
                      : "Auction House price trends, cooldown profits & raid shopping for "}
                  <strong>{activeClient.name}</strong>
                  {market?.lastScannedAt
                    ? ` • Updated ${new Date(market.lastScannedAt * 1000).toLocaleString()}`
                    : ""}
                </div>
              </div>
              <div className="header-actions">
                {market?.realms && market.realms.length > 0 && (
                  <label
                    style={{
                      display: "inline-flex",
                      alignItems: "center",
                      gap: "6px",
                    }}
                    title={
                      activeClient.flavor === "forever"
                        ? "Select WoW Forever ruleset for prices & automatic uploads"
                        : "Select server for prices & automatic uploads"
                    }
                  >
                    <span className="meta" style={{ fontWeight: 600 }}>
                      {activeClient.flavor === "forever"
                        ? "Ruleset:"
                        : "Server:"}
                    </span>
                    <select
                      value={market.activeRealm}
                      onChange={(e) => {
                        const nextRealm = e.currentTarget.value;
                        void handleSelectMarketRealm(activeClient, nextRealm);
                      }}
                    >
                      {market.realms.map((r) => (
                        <option key={r} value={r}>
                          {r}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                {market?.hasLocalScan && (
                  <>
                    <span
                      className={`pill ${syncingMarket ? "" : authStatus?.loggedIn ? "ok" : ""}`}
                      title={
                        authStatus?.loggedIn
                          ? market.localScanSha256
                            ? `SHA-256 ${market.localScanSha256.slice(0, 10)}… • Checked automatically every 10 minutes${market.lastAutoUploadedAt ? ` • Last uploaded ${new Date(market.lastAutoUploadedAt * 1000).toLocaleString()}` : ""}`
                            : "Local Auctionator / Auctioneer scan files are hashed and auto-uploaded every 10 minutes"
                          : "Local scan cached on disk — sign in with Battle.net to enable automatic 10-minute uploads and catch-up sync"
                      }
                    >
                      {syncingMarket
                        ? "Checking Scan..."
                        : authStatus?.loggedIn && authStatus.user
                          ? "Auto-Sync (10m)"
                          : "Saved Locally (Sign in to Sync)"}
                    </span>
                    {!authStatus?.loggedIn && (
                      <button
                        className="primary"
                        onClick={() => requestBattleNetLogin()}
                        title="Sign in with Battle.net to sync queued local scans to LiteForge Market"
                      >
                        <UserIcon />
                        <span>Sign in with Battle.net</span>
                      </button>
                    )}
                  </>
                )}
                <button
                  disabled={syncingMarket}
                  onClick={() => void handleManualMarketRefresh(activeClient)}
                >
                  <RefreshIcon />
                  <span>Refresh</span>
                </button>
              </div>
            </div>
            <div className="stage-tabs">
              <button
                className={`stage-tab ${marketTab === "trends" ? "active" : ""}`}
                onClick={() => setMarketTab("trends")}
              >
                Trends &amp; Watchlist
              </button>
              <button
                className={`stage-tab ${marketTab === "cooldowns" ? "active" : ""}`}
                onClick={() => setMarketTab("cooldowns")}
              >
                Cooldown Profits
              </button>
              <button
                className={`stage-tab ${marketTab === "raid" ? "active" : ""}`}
                onClick={() => setMarketTab("raid")}
              >
                Raid Shopping List
              </button>
            </div>

            <div className="stage-content">
              {!market?.hasData ? (
                <div className="empty-card">
                  <TrendingUpIcon />
                  <h4>No Market Prices Available Yet</h4>
                  <p>
                    LiteForge automatically pulls historic prices from the
                    community market server when available, or reads local{" "}
                    <strong>Auctionator</strong> / <strong>Auctioneer</strong>{" "}
                    scans from <strong>{activeClient.name}</strong>. Check your
                    internet connection or run an in-game Auction House scan and{" "}
                    <code>/reload</code>.
                  </p>
                  <button onClick={() => void refreshMarket(activeClient)}>
                    <RefreshIcon />
                    <span>Refresh Prices</span>
                  </button>
                </div>
              ) : marketTab === "trends" ? (
                (() => {
                  const customLists = config?.customMarketLists ?? [];
                  const activeCustomList = customLists.find(
                    (l) => l.id === activeMarketListId,
                  );
                  const hiddenSet = new Set(config?.hiddenStapleIds ?? []);
                  const extraStapleIds = new Set(
                    (config?.extraStapleItems ?? []).map((i) => i.itemId),
                  );
                  const trendById = new Map(
                    market.items.map((it) => [it.itemId, it]),
                  );

                  // Build the active list's items (preserving custom items even if not yet in recent AH scan)
                  interface DisplayMarketRow {
                    itemId: number;
                    name: string;
                    category: string;
                    trend: (typeof market.items)[number] | null;
                  }

                  let baseRows: DisplayMarketRow[] = [];
                  if (activeMarketListId === "all_ah") {
                    baseRows = (allAhResult?.items ?? []).map((tr) => ({
                      itemId: tr.itemId,
                      name: resolvedItemNames[tr.itemId] || tr.name,
                      category: tr.category,
                      trend: tr,
                    }));
                  } else if (activeCustomList) {
                    baseRows = activeCustomList.items.map((it) => {
                      const tr = trendById.get(it.itemId) ?? null;
                      return {
                        itemId: it.itemId,
                        name: it.name || tr?.name || `Item #${it.itemId}`,
                        category: it.category || tr?.category || "Custom",
                        trend: tr,
                      };
                    });
                  } else if (activeMarketListId === "watchlist") {
                    baseRows = marketWatchlist.map((id) => {
                      const tr = trendById.get(id) ?? null;
                      const catMatch = marketCatalog.find((c) => c.itemId === id);
                      return {
                        itemId: id,
                        name: tr?.name || catMatch?.name || `Item #${id}`,
                        category: tr?.category || catMatch?.category || "Watchlist",
                        trend: tr,
                      };
                    });
                  } else {
                    // Built-in Staples (customizable: minus hiddenStapleIds, plus extraStapleItems)
                    const hasCoreStaples = market.items.some(
                      (tr) =>
                        tr.category === "Cooldowns & Mats" ||
                        tr.category === "Herbs & Flasks" ||
                        tr.category === "Consumables",
                    );
                    const seen = new Set<number>();
                    for (const tr of market.items) {
                      if (hiddenSet.has(tr.itemId)) continue;
                      const isCore =
                        !hasCoreStaples ||
                        tr.category === "Cooldowns & Mats" ||
                        tr.category === "Herbs & Flasks" ||
                        tr.category === "Consumables";
                      if (!isCore && !extraStapleIds.has(tr.itemId)) continue;
                      seen.add(tr.itemId);
                      baseRows.push({
                        itemId: tr.itemId,
                        name: tr.name,
                        category: tr.category,
                        trend: tr,
                      });
                    }
                    for (const extra of config?.extraStapleItems ?? []) {
                      if (seen.has(extra.itemId)) continue;
                      baseRows.push({
                        itemId: extra.itemId,
                        name: extra.name,
                        category: extra.category || "Custom",
                        trend: trendById.get(extra.itemId) ?? null,
                      });
                    }
                  }

                  const categories = [
                    "All",
                    "Cooldowns & Mats",
                    "Herbs & Flasks",
                    "Consumables",
                  ];
                  const q = marketQuery.trim().toLowerCase();
                  const filtered =
                    activeMarketListId === "all_ah"
                      ? baseRows
                      : baseRows.filter((row) => {
                          if (
                            activeMarketListId === "staples" &&
                            marketCategory !== "All" &&
                            row.category !== marketCategory
                          ) {
                            return false;
                          }
                          if (q && !row.name.toLowerCase().includes(q))
                            return false;
                          return true;
                        });
                  const buyCount = baseRows.filter(
                    (r) => r.trend?.signal === "buy",
                  ).length;
                  const sellCount = baseRows.filter(
                    (r) => r.trend?.signal === "sell",
                  ).length;
                  const isStaplesCustomized =
                    (config?.hiddenStapleIds?.length ?? 0) > 0 ||
                    (config?.extraStapleItems?.length ?? 0) > 0;

                  return (
                    <>
                      <div className="market-toolbar">
                        <div className="market-cats">
                          <button
                            type="button"
                            className={`market-cat-btn ${activeMarketListId === "staples" ? "active" : ""}`}
                            onClick={() => setActiveMarketListId("staples")}
                          >
                            Staples
                          </button>
                          <button
                            type="button"
                            className={`market-cat-btn ${activeMarketListId === "watchlist" ? "active" : ""}`}
                            onClick={() => setActiveMarketListId("watchlist")}
                          >
                            Watchlist
                            {marketWatchlist.length > 0
                              ? ` (${marketWatchlist.length})`
                              : ""}
                          </button>
                          <button
                            type="button"
                            className={`market-cat-btn ${activeMarketListId === "all_ah" ? "active" : ""}`}
                            onClick={() => setActiveMarketListId("all_ah")}
                          >
                            All AH
                            {market.totalScannedItems
                              ? ` (${market.totalScannedItems.toLocaleString()})`
                              : ""}
                          </button>
                          {customLists.map((list) => (
                            <button
                              key={list.id}
                              type="button"
                              className={`market-cat-btn ${activeMarketListId === list.id ? "active" : ""}`}
                              onClick={() => setActiveMarketListId(list.id)}
                            >
                              {list.name}
                              {list.items.length > 0
                                ? ` (${list.items.length})`
                                : ""}
                            </button>
                          ))}
                          <button
                            type="button"
                            className="market-cat-btn"
                            onClick={() => {
                              setRenamingListId(null);
                              setNewListName("");
                              setShowNewListModal(true);
                            }}
                            title="Create a custom market list"
                          >
                            + New List
                          </button>
                        </div>
                        <div className="spacer" />
                        <input
                          type="text"
                          placeholder="Filter items..."
                          value={marketQuery}
                          onChange={(e) => setMarketQuery(e.currentTarget.value)}
                          style={{ width: "170px" }}
                        />
                        <button
                          type="button"
                          className="primary"
                          onClick={() => {
                            setAddItemInput("");
                            setAddItemErr(null);
                            setShowAddItemModal(true);
                          }}
                        >
                          + Add Item
                        </button>
                      </div>

                      {activeMarketListId === "staples" && (
                        <div
                          className="market-cats"
                          style={{ marginBottom: "10px" }}
                        >
                          {categories.map((cat) => (
                            <button
                              key={cat}
                              type="button"
                              className={`market-cat-btn ${marketCategory === cat ? "active" : ""}`}
                              onClick={() => setMarketCategory(cat)}
                            >
                              {cat}
                            </button>
                          ))}
                        </div>
                      )}

                      {activeMarketListId === "all_ah" && (
                        <div
                          className="market-toolbar"
                          style={{ marginBottom: "10px" }}
                        >
                          <div className="market-cats">
                            {(
                              [
                                { id: "all", label: "All Signals" },
                                { id: "buy", label: "Buy Dips" },
                                { id: "sell", label: "Sell Spikes" },
                              ] as const
                            ).map((s) => (
                              <button
                                key={s.id}
                                type="button"
                                className={`market-cat-btn ${allAhSignal === s.id ? "active" : ""}`}
                                onClick={() => setAllAhSignal(s.id)}
                              >
                                {s.label}
                              </button>
                            ))}
                          </div>
                          <div className="spacer" />
                          <select
                            value={allAhSort}
                            onChange={(e) =>
                              setAllAhSort(
                                e.currentTarget.value as
                                  | "dip"
                                  | "spike"
                                  | "price"
                                  | "qty",
                              )
                            }
                          >
                            <option value="dip">Sort: Biggest Dip</option>
                            <option value="spike">Sort: Biggest Spike</option>
                            <option value="price">Sort: Highest Price</option>
                            <option value="qty">Sort: Most Posted</option>
                          </select>
                        </div>
                      )}

                      <div className="sv-summary">
                        <span>
                          {activeMarketListId === "all_ah" ? (
                            <>
                              Showing <strong>{filtered.length}</strong> of{" "}
                              <strong>
                                {(
                                  allAhResult?.totalMatched ?? 0
                                ).toLocaleString()}
                              </strong>{" "}
                              matched (
                              <strong>
                                {(
                                  market.totalScannedItems ?? 0
                                ).toLocaleString()}
                              </strong>{" "}
                              cached items on{" "}
                              <strong>{market.activeRealm}</strong>)
                            </>
                          ) : (
                            <>
                              <strong>{baseRows.length}</strong> items in{" "}
                              <strong>
                                {activeCustomList
                                  ? activeCustomList.name
                                  : activeMarketListId === "watchlist"
                                    ? "Watchlist"
                                    : "Staples"}
                              </strong>{" "}
                              on <strong>{market.activeRealm}</strong> •{" "}
                              <strong style={{ color: "#34d399" }}>
                                {buyCount}
                              </strong>{" "}
                              buy dips •{" "}
                              <strong style={{ color: "#fb7185" }}>
                                {sellCount}
                              </strong>{" "}
                              high sell windows
                            </>
                          )}
                        </span>
                        <div className="actions">
                          {activeMarketListId === "staples" &&
                            isStaplesCustomized && (
                              <button
                                className="ghost"
                                onClick={() => void handleResetStaples()}
                              >
                                Reset Staples
                              </button>
                            )}
                          {activeCustomList && (
                            <>
                              <button
                                className="ghost"
                                onClick={() => {
                                  setRenamingListId(activeCustomList.id);
                                  setNewListName(activeCustomList.name);
                                  setShowNewListModal(true);
                                }}
                              >
                                Rename
                              </button>
                              <button
                                className="ghost"
                                onClick={() =>
                                  void handleDeleteMarketList(
                                    activeCustomList.id,
                                  )
                                }
                              >
                                Delete List
                              </button>
                            </>
                          )}
                        </div>
                      </div>

                      {filtered.length === 0 ? (
                        <div className="empty-card">
                          <SearchIcon />
                          <h4>
                            {activeCustomList && baseRows.length === 0
                              ? `"${activeCustomList.name}" is empty`
                              : activeMarketListId === "watchlist"
                                ? "Your Watchlist is empty"
                                : "No items match your filter"}
                          </h4>
                          <p>
                            {activeCustomList && baseRows.length === 0
                              ? "Add any Classic / WoW Forever item by name, Item ID, or Wowhead link."
                              : activeMarketListId === "watchlist"
                                ? "Click the star icon next to any item or use + Add Item."
                                : "Try clearing your search or switching categories."}
                          </p>
                          <button
                            className="primary"
                            onClick={() => {
                              setAddItemInput("");
                              setAddItemErr(null);
                              setShowAddItemModal(true);
                            }}
                          >
                            + Add Item
                          </button>
                        </div>
                      ) : (
                        <div className="market-table">
                          <div className="market-head-row">
                            <span />
                            <span>Item</span>
                            <span>Current</span>
                            <span>30d Trend</span>
                            <span>7d / 30d Avg</span>
                            <span>vs 30d</span>
                            <span>Signal</span>
                            <span />
                          </div>
                          {filtered.map((row) => {
                            const item = row.trend;
                            const starred = marketWatchlist.includes(
                              row.itemId,
                            );
                            const pctStr = item
                              ? `${item.pctVsAvg > 0 ? "+" : ""}${item.pctVsAvg.toFixed(1)}%`
                              : "—";
                            return (
                              <div
                                className="market-row"
                                key={row.itemId}
                                style={{ cursor: "pointer" }}
                                onClick={() =>
                                  void openItemCandles({
                                    itemId: row.itemId,
                                    name: row.name,
                                    category: row.category,
                                  })
                                }
                              >
                                <button
                                  type="button"
                                  className={`market-star ${starred ? "active" : ""}`}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    toggleMarketWatch(row.itemId);
                                  }}
                                  title={
                                    starred
                                      ? "Remove from Watchlist"
                                      : "Pin to Watchlist"
                                  }
                                >
                                  <StarIcon filled={starred} />
                                </button>
                                <div className="market-item-title">
                                  <WowItemTrigger
                                    itemId={row.itemId}
                                    flavor={activeClient?.flavor ?? "forever"}
                                    showIcon
                                    iconSize={26}
                                    seed={{
                                      name: row.name,
                                      marketCopper: item?.currentCopper,
                                    }}
                                    onResolved={(d) => {
                                      if (row.name.startsWith("Item #") && d.name) {
                                        setResolvedItemNames((prev) =>
                                          prev[d.id] ? prev : { ...prev, [d.id]: d.name },
                                        );
                                      }
                                    }}
                                  >
                                    <div>
                                      <span className="market-item-name">
                                        {resolvedItemNames[row.itemId] || row.name}
                                      </span>
                                      <span
                                        className="market-item-sub"
                                        style={{ display: "block" }}
                                      >
                                        {row.category}
                                        {item?.availableQty != null
                                          ? ` • ${item.availableQty} posted`
                                          : !item
                                            ? " • Not in recent AH scan"
                                            : ""}
                                        {" • "}
                                        <span
                                          role="button"
                                          tabIndex={0}
                                          className="lf-row-codex-link"
                                          onClick={(e) => {
                                            e.stopPropagation();
                                            setDesktopCodexEntity({
                                              kind: "item",
                                              id: row.itemId,
                                            });
                                            setPageView("codex");
                                          }}
                                        >
                                          Codex →
                                        </span>
                                      </span>
                                    </div>
                                  </WowItemTrigger>
                                </div>
                                <div>
                                  {item ? (
                                    <CopperPrice copper={item.currentCopper} />
                                  ) : (
                                    <span className="meta">—</span>
                                  )}
                                </div>
                                <div>
                                  {item ? (
                                    <Sparkline
                                      points={item.history}
                                      signal={item.signal}
                                    />
                                  ) : (
                                    <span className="meta">—</span>
                                  )}
                                </div>
                                <div className="market-item-sub">
                                  {item ? (
                                    <>
                                      <div>
                                        7d:{" "}
                                        <CopperPrice copper={item.avg7dCopper} />
                                      </div>
                                      <div>
                                        30d:{" "}
                                        <CopperPrice
                                          copper={item.avg30dCopper}
                                        />
                                      </div>
                                    </>
                                  ) : (
                                    "—"
                                  )}
                                </div>
                                <div
                                  className="price-num"
                                  style={{
                                    fontWeight: 600,
                                    color: !item
                                      ? "var(--muted)"
                                      : item.pctVsAvg <= -10
                                        ? "#34d399"
                                        : item.pctVsAvg >= 12
                                          ? "#fb7185"
                                          : "var(--text-secondary)",
                                  }}
                                >
                                  {pctStr}
                                </div>
                                <div>
                                  {item ? (
                                    <span className={`signal-pill ${item.signal}`}>
                                      {item.signal}
                                    </span>
                                  ) : (
                                    <span className="meta">—</span>
                                  )}
                                </div>
                                {activeMarketListId === "all_ah" ? (
                                  <button
                                    type="button"
                                    className="market-remove-btn"
                                    style={{ opacity: 0.75 }}
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      setActiveMarketListId("staples");
                                      void handleAddItemToActiveList({
                                        itemId: row.itemId,
                                        name: row.name,
                                        category: row.category,
                                      });
                                    }}
                                    title="Add item to Staples"
                                  >
                                    +
                                  </button>
                                ) : (
                                  <button
                                    type="button"
                                    className="market-remove-btn"
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      void handleRemoveItemFromActiveList(
                                        row.itemId,
                                      );
                                    }}
                                    title={
                                      activeMarketListId === "staples"
                                        ? "Remove from Staples"
                                        : "Remove from list"
                                    }
                                  >
                                    ✕
                                  </button>
                                )}
                              </div>
                            );
                          })}
                        </div>
                      )}
                    </>
                  );
                })()
              ) : marketTab === "cooldowns" ? (
                market.cooldownProfits.length === 0 ? (
                  <div className="empty-card">
                    <FlameIcon />
                    <h4>Not Enough Price Data for Cooldown Crafts</h4>
                    <p>
                      Run a full AH scan in Auctionator so LiteForge has prices
                      for cooldown outputs and reagents.
                    </p>
                  </div>
                ) : (
                  <>
                    <div className="sv-summary">
                      <span>
                        Live net profit for WoW Forever long cooldowns on{" "}
                        <strong>{market.activeRealm}</strong> (before 5% AH cut)
                      </span>
                      <span className="meta">
                        Also shown inline on your Trade Skills tab
                      </span>
                    </div>
                    <div className="addon-list">
                      {market.cooldownProfits.map((cp, idx) => (
                        <div
                          className={`cd-profit-card ${idx === 0 && cp.profitCopper > 0 ? "top" : ""}`}
                          key={cp.name}
                        >
                          <div className="info">
                            <div className="title-line">
                              <span className="addon-name">{cp.name}</span>
                              <span className="pill">{cp.profession}</span>
                              {idx === 0 && cp.profitCopper > 0 && (
                                <span className="pill ok">Best Profit</span>
                              )}
                            </div>
                            <div className="meta">
                              Output:{" "}
                              <CopperPrice copper={cp.outputCopper} /> − Mats (
                              {cp.reagentsSummary}):{" "}
                              <CopperPrice copper={cp.reagentCopper} />
                            </div>
                          </div>
                          <div>
                            <span
                              className={`profit-pill ${cp.profitCopper >= 0 ? "pos" : "neg"}`}
                            >
                              <CopperPrice
                                copper={cp.profitCopper}
                                showSign={true}
                              />
                            </span>
                          </div>
                        </div>
                      ))}
                    </div>
                  </>
                )
              ) : (
                (() => {
                  const preset =
                    RAID_ROLE_PRESETS.find((r) => r.id === raidRole) ??
                    RAID_ROLE_PRESETS[0];
                  const priceMap = new Map(
                    market.items.map((it) => [it.itemId, it]),
                  );
                  const rows = preset.items.map((item) => {
                    const qtyKey = `${preset.id}:${item.itemId}`;
                    const qty =
                      raidQtys[qtyKey] !== undefined
                        ? raidQtys[qtyKey]
                        : item.defaultQty;
                    const trend = priceMap.get(item.itemId);
                    const unitCopper = trend?.currentCopper ?? 0;
                    const subtotal = unitCopper * qty;
                    const isDip =
                      trend !== undefined && trend.pctVsAvg <= -10;
                    return { item, qtyKey, qty, trend, unitCopper, subtotal, isDip };
                  });
                  const totalCopper = rows.reduce(
                    (sum, r) => sum + r.subtotal,
                    0,
                  );
                  const dipCount = rows.filter(
                    (r) => r.qty > 0 && r.isDip,
                  ).length;

                  return (
                    <>
                      <div className="market-toolbar">
                        <div className="market-cats">
                          {RAID_ROLE_PRESETS.map((r) => (
                            <button
                              key={r.id}
                              type="button"
                              className={`market-cat-btn ${raidRole === r.id ? "active" : ""}`}
                              onClick={() => setRaidRole(r.id)}
                            >
                              {r.label}
                            </button>
                          ))}
                        </div>
                        <div className="spacer" />
                        <button
                          className="ghost"
                          onClick={() => {
                            setRaidQtys((prev) => {
                              const next = { ...prev };
                              for (const it of preset.items) {
                                delete next[`${preset.id}:${it.itemId}`];
                              }
                              return next;
                            });
                          }}
                        >
                          Reset Quantities
                        </button>
                      </div>

                      <div className="raid-summary-bar">
                        <div>
                          <div className="meta">
                            Estimated Weekly Raid Cost ({preset.label} •{" "}
                            {market.activeRealm})
                          </div>
                          <div className="raid-total-value">
                            <CopperPrice copper={totalCopper} />
                          </div>
                        </div>
                        {dipCount > 0 && (
                          <span className="signal-pill buy">
                            {dipCount} item{dipCount === 1 ? "" : "s"} on dip —
                            stock up now
                          </span>
                        )}
                      </div>

                      <div className="market-table">
                        {rows.map((r) => (
                          <div className="raid-row" key={r.item.itemId}>
                            <div className="market-item-title">
                              <WowItemTrigger
                                itemId={r.item.itemId}
                                flavor={activeClient?.flavor ?? "forever"}
                                showIcon
                                iconSize={24}
                                seed={{
                                  name: r.item.name,
                                  marketCopper: r.unitCopper,
                                }}
                              >
                                <div>
                                  <span className="market-item-name">
                                    {r.item.name}
                                  </span>
                                  <span
                                    className="market-item-sub"
                                    style={{ display: "block" }}
                                  >
                                    {r.trend
                                      ? `30d avg: ${formatCopperText(r.trend.avg30dCopper)}`
                                      : "Not in recent scan"}
                                    {" • "}
                                    <span
                                      role="button"
                                      tabIndex={0}
                                      className="lf-row-codex-link"
                                      onClick={() => {
                                        setDesktopCodexEntity({
                                          kind: "item",
                                          id: r.item.itemId,
                                        });
                                        setPageView("codex");
                                      }}
                                    >
                                      Codex →
                                    </span>
                                  </span>
                                </div>
                              </WowItemTrigger>
                            </div>
                            <div>
                              {r.unitCopper > 0 ? (
                                <CopperPrice copper={r.unitCopper} />
                              ) : (
                                <span className="meta">—</span>
                              )}
                            </div>
                            <div>
                              <div className="qty-stepper">
                                <button
                                  type="button"
                                  onClick={() =>
                                    setRaidQtys((prev) => ({
                                      ...prev,
                                      [r.qtyKey]: Math.max(0, r.qty - 1),
                                    }))
                                  }
                                >
                                  −
                                </button>
                                <span>{r.qty}</span>
                                <button
                                  type="button"
                                  onClick={() =>
                                    setRaidQtys((prev) => ({
                                      ...prev,
                                      [r.qtyKey]: r.qty + 1,
                                    }))
                                  }
                                >
                                  +
                                </button>
                              </div>
                            </div>
                            <div>
                              {r.subtotal > 0 ? (
                                <CopperPrice copper={r.subtotal} />
                              ) : (
                                <span className="meta">0g</span>
                              )}
                            </div>
                            <div>
                              {r.isDip && r.qty > 0 ? (
                                <span className="signal-pill buy">Buy Dip</span>
                              ) : r.trend?.signal === "sell" && r.qty > 0 ? (
                                <span className="signal-pill sell">High</span>
                              ) : null}
                            </div>
                          </div>
                        ))}
                      </div>
                    </>
                  );
                })()
              )}
            </div>
          </>
        ) : pageView === "backups" ? (
          <>
            <div className="stage-header has-tabs">
              <div className="stage-title-group">
                <h1 className="stage-title">WTF Backups &amp; SavedVariables</h1>
                <div className="stage-subtitle">
                  Snapshots &amp; SavedVariables bloat inspector for{" "}
                  <strong>{activeClient.name}</strong>
                </div>
              </div>
              <div className="header-actions">
                {backupsTab === "snapshots" ? (
                  <>
                    <input
                      type="text"
                      placeholder="Optional label (e.g. pre-patch)"
                      value={backupLabel}
                      onChange={(e) => setBackupLabel(e.currentTarget.value)}
                      style={{ width: "180px" }}
                    />
                    <button
                      className="primary"
                      disabled={busyBackup}
                      onClick={handleCreateBackup}
                    >
                      <ShieldIcon />
                      <span>
                        {busyBackup ? "Working..." : "Create Snapshot"}
                      </span>
                    </button>
                  </>
                ) : (
                  <button onClick={() => void refreshSavedVars(activeClient)}>
                    <RefreshIcon />
                    <span>Rescan</span>
                  </button>
                )}
              </div>
            </div>
            <div className="stage-tabs">
              <button
                className={`stage-tab ${backupsTab === "snapshots" ? "active" : ""}`}
                onClick={() => setBackupsTab("snapshots")}
              >
                <span>Snapshots</span>
                <span className="stage-tab-count">
                  {mergedBackupRows.length}
                </span>
              </button>
              <button
                className={`stage-tab ${backupsTab === "savedvars" ? "active" : ""}`}
                onClick={() => {
                  setBackupsTab("savedvars");
                  void refreshSavedVars(activeClient);
                }}
              >
                <span>SavedVariables</span>
                {savedVars.filter((s) => s.isBloated).length > 0 && (
                  <span className="stage-tab-count">
                    {savedVars.filter((s) => s.isBloated).length} bloated
                  </span>
                )}
              </button>
            </div>

            <div className="stage-content">
              {backupsTab === "savedvars" ? (
                savedVars.length === 0 ? (
                  <div className="empty-card">
                    <ShieldIcon />
                    <h4>No SavedVariables files found</h4>
                    <p>
                      Log into World of Warcraft once with addons enabled to
                      generate <code>WTF/Account/*/SavedVariables/*.lua</code>.
                    </p>
                  </div>
                ) : (
                  <>
                    {(() => {
                      const totalBytes = savedVars.reduce(
                        (sum, s) => sum + s.sizeBytes,
                        0,
                      );
                      const bloatedCount = savedVars.filter(
                        (s) => s.isBloated,
                      ).length;
                      const maxBytes = Math.max(
                        1,
                        ...savedVars.map((s) => s.sizeBytes),
                      );
                      return (
                        <>
                          <div className="sv-summary">
                            <span>
                              Found <strong>{savedVars.length}</strong>{" "}
                              SavedVariables files totaling{" "}
                              <strong>{formatBytes(totalBytes)}</strong>
                            </span>
                            <span>
                              {bloatedCount > 0 ? (
                                <span className="pill warn">
                                  {bloatedCount} file
                                  {bloatedCount === 1 ? "" : "s"} ≥ 5 MB (may
                                  slow WoW load screens)
                                </span>
                              ) : (
                                <span className="pill ok">
                                  All files healthy (&lt; 5 MB)
                                </span>
                              )}
                            </span>
                          </div>
                          <div className="addon-list">
                            {savedVars.slice(0, 120).map((sv) => {
                              const pct = Math.max(
                                3,
                                Math.round((sv.sizeBytes / maxBytes) * 100),
                              );
                              return (
                                <div className="addon-row" key={sv.path}>
                                  <div className="thumb-placeholder">LUA</div>
                                  <div className="info">
                                    <div className="title-line">
                                      <span className="addon-name">
                                        {sv.addonName}
                                      </span>
                                      <span className="pill">
                                        {formatBytes(sv.sizeBytes)}
                                      </span>
                                      <span className="pill">{sv.scope}</span>
                                      {sv.isBloated && (
                                        <span className="pill warn">Bloated</span>
                                      )}
                                    </div>
                                    <div className="meta">{sv.fileName}</div>
                                    <div className="sv-meter">
                                      <div
                                        className={`sv-meter-fill ${sv.isBloated ? "bloated" : ""}`}
                                        style={{ width: `${pct}%` }}
                                      />
                                    </div>
                                  </div>
                                  <div className="actions">
                                    <button
                                      className="ghost"
                                      onClick={() =>
                                        void api.revealInFileManager(sv.path)
                                      }
                                      title="Reveal file in Finder / Explorer"
                                    >
                                      Reveal
                                    </button>
                                    {confirmResetSvPath === sv.path ? (
                                      <>
                                        <button
                                          className="danger"
                                          disabled={busySvPath === sv.path}
                                          onClick={() =>
                                            void handleResetSavedVar(sv)
                                          }
                                        >
                                          {busySvPath === sv.path
                                            ? "Resetting..."
                                            : "Confirm Backup & Reset"}
                                        </button>
                                        <button
                                          className="ghost"
                                          onClick={() =>
                                            setConfirmResetSvPath(null)
                                          }
                                        >
                                          Cancel
                                        </button>
                                      </>
                                    ) : (
                                      <button
                                        className={sv.isBloated ? "danger" : ""}
                                        disabled={busySvPath === sv.path}
                                        onClick={() =>
                                          setConfirmResetSvPath(sv.path)
                                        }
                                        title="Takes a WTF snapshot first, then resets this SavedVariables file"
                                      >
                                        Backup &amp; Reset
                                      </button>
                                    )}
                                  </div>
                                </div>
                              );
                            })}
                          </div>
                        </>
                      );
                    })()}
                  </>
                )
              ) : (
                <>
                  {/* Cloud WTF Backup Storage & Computer Tagging Banner */}
                  <div className="wtf-cloud-banner">
                    <div className="wtf-cloud-banner-main">
                      <div className="title-line" style={{ gap: "8px", flexWrap: "wrap" }}>
                        <h4 style={{ margin: 0, display: "inline-flex", alignItems: "center", gap: "6px" }}>
                          <CloudIcon />
                          <span>LiteForge Cloud WTF Storage</span>
                        </h4>
                        {authStatus?.loggedIn ? (
                          <span
                            className={`pill ${(config?.cloudSyncWtfBackups ?? true) ? "ok" : ""}`}
                          >
                            {(config?.cloudSyncWtfBackups ?? true)
                              ? "Auto-Sync On"
                              : "Manual Cloud Sync"}
                          </span>
                        ) : (
                          <span className="pill">Local Disk Only</span>
                        )}
                        {machineInfo && (
                          <span
                            className="wtf-machine-pill current"
                            title={`Machine ID: ${machineInfo.machineId}`}
                          >
                            <MonitorIcon />
                            <span>
                              This computer: {machineInfo.machineName} ·{" "}
                              {machineInfo.machineOs}
                              {machineInfo.machineArch
                                ? ` (${machineInfo.machineArch})`
                                : ""}
                            </span>
                          </span>
                        )}
                      </div>
                      <div className="meta" style={{ marginTop: "5px" }}>
                        {authStatus?.loggedIn && authStatus.user ? (
                          <>
                            Private to{" "}
                            <strong>{authStatus.user.battletag}</strong> •{" "}
                            <strong>{clientCloudBackups.length}</strong> cloud
                            snapshot
                            {clientCloudBackups.length === 1 ? "" : "s"} for{" "}
                            <strong>{activeClient.name}</strong>
                            {cloudBackups.length > clientCloudBackups.length
                              ? ` (${cloudBackups.length} across all WoW editions)`
                              : ""}{" "}
                            • {formatBytes(cloudBackupsTotalBytes)} stored. Each
                            backup keeps the computer name &amp; OS where it was
                            originally created.
                          </>
                        ) : (
                          <>
                            Sign in with Battle.net to back up your{" "}
                            <code>WTF/</code> snapshots to LiteForge Cloud so
                            your ElvUI profiles, WeakAuras, and keybinds are
                            never lost across PCs or OS reinstalls.
                          </>
                        )}
                      </div>
                      {authStatus?.loggedIn && (
                        <div className="wtf-cloud-banner-controls">
                          <label className="checkbox-row" style={{ margin: 0 }}>
                            <input
                              type="checkbox"
                              checked={config?.cloudSyncWtfBackups ?? true}
                              onChange={(e) =>
                                void handleToggleCloudSyncInline(
                                  e.currentTarget.checked,
                                )
                              }
                            />
                            <span>
                              Automatically save new snapshots to LiteForge
                              Cloud
                            </span>
                          </label>
                          {cloudBackups.length > clientCloudBackups.length && (
                            <div className="wtf-scope-toggle">
                              <button
                                type="button"
                                className={
                                  cloudBackupScope === "client" ? "active" : ""
                                }
                                onClick={() => setCloudBackupScope("client")}
                              >
                                {activeClient.name} ({clientCloudBackups.length})
                              </button>
                              <button
                                type="button"
                                className={
                                  cloudBackupScope === "all" ? "active" : ""
                                }
                                onClick={() => setCloudBackupScope("all")}
                              >
                                All Cloud ({cloudBackups.length})
                              </button>
                            </div>
                          )}
                        </div>
                      )}
                    </div>

                    <div className="wtf-cloud-banner-actions">
                      {!authStatus?.loggedIn ? (
                        <button
                          type="button"
                          className="primary"
                          onClick={() => requestBattleNetLogin()}
                        >
                          <UserIcon />
                          <span>Sign in for Cloud Backups</span>
                        </button>
                      ) : (
                        <>
                          {unsyncedLocalBackups.length > 0 && (
                            <button
                              type="button"
                              className="primary"
                              disabled={
                                syncingAllCloudBackups ||
                                busyBackup ||
                                Boolean(uploadingBackupId)
                              }
                              onClick={() =>
                                void handleSyncAllLocalBackupsToCloud(
                                  unsyncedLocalBackups,
                                )
                              }
                              title="Upload all local snapshots not yet saved in LiteForge Cloud"
                            >
                              <UploadIcon />
                              <span>
                                {syncingAllCloudBackups
                                  ? "Uploading..."
                                  : `Upload Unsynced (${unsyncedLocalBackups.length})`}
                              </span>
                            </button>
                          )}
                          <button
                            type="button"
                            disabled={loadingCloudBackups}
                            onClick={() => void refreshBackups(activeClient)}
                            title="Refresh local and Cloud WTF snapshots"
                          >
                            <RefreshIcon />
                            <span>
                              {loadingCloudBackups ? "Syncing..." : "Refresh"}
                            </span>
                          </button>
                        </>
                      )}
                    </div>
                  </div>

                  {mergedBackupRows.length === 0 ? (
                    <div className="empty-card">
                      <ShieldIcon />
                      <h4>No WTF backups yet</h4>
                      <p>
                        Create a 1-click snapshot of your <code>WTF/</code>{" "}
                        folder to safeguard ElvUI profiles, WeakAuras, and addon
                        settings
                        {authStatus?.loggedIn
                          ? " — automatically backed up to LiteForge Cloud under your Battle.net login."
                          : "."}
                      </p>
                      <button
                        className="primary"
                        disabled={busyBackup}
                        onClick={handleCreateBackup}
                      >
                        Create First Snapshot
                      </button>
                    </div>
                  ) : (
                    <div className="addon-list">
                      {mergedBackupRows.map((row) => {
                        const { local: b, cloud: c } = row;
                        const label = b?.label ?? c?.label ?? "snapshot";
                        const sizeBytes = b?.sizeBytes ?? c?.sizeBytes ?? 0;
                        const ts = row.createdAt;
                        const mName =
                          c?.machineName ||
                          b?.machineName ||
                          (b ? machineInfo?.machineName : "") ||
                          "";
                        const mOs =
                          c?.machineOs ||
                          b?.machineOs ||
                          (b ? machineInfo?.machineOs : "") ||
                          "";
                        const mArch = c?.machineArch || b?.machineArch || "";
                        const mId = c?.machineId || b?.machineId || "";
                        const isThisComputer = Boolean(
                          mId &&
                            machineInfo?.machineId &&
                            mId === machineInfo.machineId,
                        );
                        const sha = c?.sha256 || b?.sha256 || "";
                        const isForeignFlavor = Boolean(
                          c &&
                            !b &&
                            c.flavor !== activeClient.flavor &&
                            c.flavorDir.toLowerCase() !==
                              activeClient.flavorDir.toLowerCase(),
                        );

                        return (
                          <div className="addon-row" key={row.key}>
                            <div
                              className={`thumb-placeholder ${c && !b ? "cloud" : ""}`}
                            >
                              {c && !b ? <CloudIcon /> : "WTF"}
                            </div>
                            <div className="info">
                              <div
                                className="title-line"
                                style={{ flexWrap: "wrap", gap: "6px" }}
                              >
                                <span className="addon-name">{label}</span>
                                <span className="pill">
                                  {formatBytes(sizeBytes)}
                                </span>
                                {b && c ? (
                                  <>
                                    <span className="pill">Local</span>
                                    <span
                                      className="pill ok wtf-cloud-pill"
                                      title={
                                        c.uploadedAt
                                          ? `Synced to LiteForge Cloud ${new Date(c.uploadedAt * 1000).toLocaleString()}`
                                          : "Stored in LiteForge Cloud"
                                      }
                                    >
                                      <CloudIcon />
                                      <span>Cloud Saved</span>
                                    </span>
                                  </>
                                ) : b ? (
                                  <span className="pill">Local Only</span>
                                ) : (
                                  <span
                                    className="pill wtf-cloud-only-pill"
                                    title="Stored in LiteForge Cloud — click Restore to download and apply to this computer"
                                  >
                                    <CloudIcon />
                                    <span>Cloud</span>
                                  </span>
                                )}
                                {isForeignFlavor && c && (
                                  <span className="pill gold">
                                    {c.clientName ||
                                      getFlavorInfo(c.flavor).shortLabel}
                                  </span>
                                )}
                              </div>
                              <div
                                className="meta"
                                style={{
                                  display: "flex",
                                  alignItems: "center",
                                  gap: "8px",
                                  flexWrap: "wrap",
                                  marginTop: "3px",
                                }}
                              >
                                <span>
                                  {ts > 0
                                    ? new Date(ts * 1000).toLocaleString()
                                    : "Unknown date"}
                                </span>
                                {(mName || mOs) && (
                                  <span
                                    className={`wtf-machine-pill ${isThisComputer ? "current" : "remote"}`}
                                    title={
                                      sha
                                        ? `Originally created on ${mName || "Computer"}${mOs ? ` (${mOs}${mArch ? ` · ${mArch}` : ""})` : ""} • SHA-256 ${sha.slice(0, 12)}…`
                                        : `Originally created on ${mName || "Computer"}`
                                    }
                                  >
                                    <MonitorIcon />
                                    <span>
                                      {mName || "Computer"}
                                      {mOs ? ` · ${mOs}` : ""}
                                      {mArch ? ` (${mArch})` : ""}
                                      {isThisComputer ? " · This Computer" : ""}
                                    </span>
                                  </span>
                                )}
                              </div>
                            </div>
                            <div className="actions">
                              {b && !c && (
                                <button
                                  type="button"
                                  className="ghost"
                                  disabled={
                                    busyBackup || uploadingBackupId === b.id
                                  }
                                  onClick={() =>
                                    void handleUploadBackupToCloud(b)
                                  }
                                  title={
                                    authStatus?.loggedIn
                                      ? "Upload this WTF snapshot to LiteForge Cloud"
                                      : "Sign in with Battle.net to save this snapshot to LiteForge Cloud"
                                  }
                                >
                                  <CloudIcon />
                                  <span>
                                    {uploadingBackupId === b.id
                                      ? "Saving..."
                                      : "Save to Cloud"}
                                  </span>
                                </button>
                              )}
                              {b && (
                                <button
                                  type="button"
                                  className="ghost"
                                  onClick={() =>
                                    void api.revealInFileManager(b.path)
                                  }
                                  title="Show backup .zip in Explorer / Finder"
                                >
                                  <FolderIcon />
                                </button>
                              )}
                              <button
                                type="button"
                                className={!b && c ? "" : "ghost"}
                                disabled={busyBackup}
                                onClick={() =>
                                  setBackupConfirmAction({
                                    kind: "restore",
                                    localBackup: b,
                                    cloudBackup: c,
                                  })
                                }
                                title={
                                  !b && c
                                    ? "Download from LiteForge Cloud and restore WTF snapshot"
                                    : "Restore WTF snapshot"
                                }
                              >
                                {!b && c ? <DownloadIcon /> : <UndoIcon />}
                                {!b && c && <span>Restore</span>}
                              </button>
                              <button
                                type="button"
                                className="ghost"
                                disabled={busyBackup}
                                onClick={() =>
                                  setBackupConfirmAction({
                                    kind: "delete",
                                    localBackup: b,
                                    cloudBackup: c,
                                  })
                                }
                                title="Delete WTF snapshot"
                              >
                                <TrashIcon />
                              </button>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </>
              )}
            </div>
          </>
        ) : pageView === "installed" ? (
          <>
            <div className="stage-header has-tabs">
              <div className="stage-title-group">
                <h1 className="stage-title">Addons</h1>
                <div className="stage-subtitle">
                  <strong>{activeClient.name}</strong> •{" "}
                  {activeClient.addonsPath.replace(/^\\\\\?\\/, "")}
                </div>
              </div>
              <div className="header-actions">
                <div className="dropdown-anchor" ref={toolsMenuRef}>
                  <button
                    type="button"
                    className={openToolsMenu || healthIssues.length > 0 ? "active" : ""}
                    onClick={() => setOpenToolsMenu((v) => !v)}
                  >
                    <span>Tools</span>
                    {healthIssues.length > 0 && (
                      <span className="icon-count">({healthIssues.length})</span>
                    )}
                    <span style={{ fontSize: "10px", opacity: 0.7 }}>▾</span>
                  </button>
                  {openToolsMenu && (
                    <div className="dropdown-menu" style={{ minWidth: "210px" }}>
                      <button
                        type="button"
                        className="dropdown-item"
                        onClick={() => {
                          setOpenToolsMenu(false);
                          void refreshInstalled(activeClient, true);
                        }}
                      >
                        <RefreshIcon />
                        <span>Scan for Updates</span>
                      </button>
                      <button
                        type="button"
                        className="dropdown-item"
                        onClick={() => {
                          setOpenToolsMenu(false);
                          void handleInstallLocalZip();
                        }}
                      >
                        <DownloadIcon />
                        <span>Install from .zip...</span>
                      </button>
                      <button
                        type="button"
                        className="dropdown-item"
                        onClick={() => {
                          setOpenToolsMenu(false);
                          void handleOpenShareModal();
                        }}
                      >
                        <ShareIcon />
                        <span>Share / Import List</span>
                      </button>
                      <button
                        type="button"
                        className="dropdown-item"
                        onClick={() => {
                          setOpenToolsMenu(false);
                          void refreshHealth(activeClient);
                          setShowDoctorModal(true);
                        }}
                      >
                        <ShieldIcon />
                        <span>
                          Folder Doctor
                          {healthIssues.length > 0
                            ? ` (${healthIssues.length})`
                            : ""}
                        </span>
                      </button>
                    </div>
                  )}
                </div>
                {updatesCount > 0 ? (
                  <button
                    className="primary"
                    disabled={loadingInstalled}
                    onClick={handleUpdateAll}
                  >
                    Update All ({updatesCount})
                  </button>
                ) : (
                  <button
                    onClick={() => refreshInstalled(activeClient, true)}
                    disabled={loadingInstalled}
                  >
                    <RefreshIcon />
                    <span>
                      {loadingInstalled ? "Scanning..." : "Scan for Updates"}
                    </span>
                  </button>
                )}
              </div>
            </div>
            <div className="stage-tabs">
              <button
                className="stage-tab active"
                onClick={() => setPageView("installed")}
              >
                <span>My Addons</span>
                <span className="stage-tab-count">{installed.length}</span>
              </button>
              <button
                className="stage-tab"
                onClick={() => setPageView("search")}
              >
                Browse &amp; Install
              </button>
              <button
                className="stage-tab"
                onClick={() => setPageView("packs")}
              >
                Addon Packs
              </button>
            </div>

            <div className="search-bar-wrap">
              <div className="search-row">
                <div className="search-input-box">
                  <SearchIcon />
                  <input
                    type="text"
                    placeholder="Filter installed addons by name, author, or folder..."
                    value={installedQuery}
                    onChange={(e) => setInstalledQuery(e.currentTarget.value)}
                  />
                  {installedQuery && (
                    <button
                      type="button"
                      className="search-clear"
                      onClick={() => setInstalledQuery("")}
                      title="Clear filter"
                    >
                      ✕
                    </button>
                  )}
                </div>

                <div className="toolbar-controls" ref={installedFilterRef}>
                  <div className="dropdown-anchor">
                    <button
                      type="button"
                      className={`icon-btn ${installedFilters.length > 0 || openInstalledFilter ? "active" : ""}`}
                      onClick={() => setOpenInstalledFilter((v) => !v)}
                      title="Filter installed addons"
                    >
                      <FilterIcon />
                      {installedFilters.length > 0 && (
                        <span className="icon-count">
                          ({installedFilters.length})
                        </span>
                      )}
                    </button>
                    {openInstalledFilter && (
                      <div className="dropdown-menu">
                        <div className="dropdown-header">
                          <span>Filter Installed</span>
                          {installedFilters.length > 0 && (
                            <button
                              type="button"
                              className="dropdown-clear"
                              onClick={() => setInstalledFilters([])}
                            >
                              Clear
                            </button>
                          )}
                        </div>
                        {[
                          { id: "updates", label: "Updates Available" },
                          { id: "pinned", label: "Pinned" },
                          { id: "local", label: "Local / Untracked" },
                        ].map((opt) => {
                          const isSelected = installedFilters.includes(opt.id);
                          return (
                            <button
                              type="button"
                              key={opt.id}
                              className={`dropdown-item ${isSelected ? "selected" : ""}`}
                              onClick={() => toggleInstalledFilter(opt.id)}
                            >
                              <span className="dropdown-check">
                                {isSelected && <CheckIcon />}
                              </span>
                              <span>{opt.label}</span>
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>
                </div>
              </div>
            </div>

            <div className="stage-content">
              {installed.length === 0 ? (
                <div className="empty-card">
                  <PackageIcon />
                  <h4>
                    {loadingInstalled
                      ? "Scanning Interface/AddOns..."
                      : "No addons installed yet"}
                  </h4>
                  <p>
                    {loadingInstalled
                      ? "Checking installed folders and remote versions."
                      : "Head over to Browse & Install to add your favorite WoW addons."}
                  </p>
                  {!loadingInstalled && (
                    <button
                      className="primary"
                      onClick={() => setPageView("search")}
                    >
                      <CompassIcon />
                      <span>Browse Addons</span>
                    </button>
                  )}
                </div>
              ) : filteredInstalled.length === 0 ? (
                <div className="empty-card">
                  <SearchIcon />
                  <h4>No installed addons match your filter</h4>
                  <p>Clear your search or filter selection to see all {installed.length} installed addons.</p>
                  <button
                    onClick={() => {
                      setInstalledQuery("");
                      setInstalledFilters([]);
                    }}
                  >
                    Reset Filters
                  </button>
                </div>
              ) : (
                <div className="addon-list">
                  {filteredInstalled.map((addon) => (
                    <div
                      className="addon-row"
                      key={addon.id}
                      style={{
                        cursor:
                          addon.externalId && addon.provider !== "local"
                            ? "pointer"
                            : "default",
                      }}
                      onClick={() => openInstalledDetail(addon)}
                    >
                      {addon.thumbnailUrl ? (
                        <img className="thumb" src={addon.thumbnailUrl} alt="" />
                      ) : (
                        <div className="thumb-placeholder">
                          {addon.name.slice(0, 2).toUpperCase()}
                        </div>
                      )}
                      <div className="info">
                        <div className="title-line">
                          <span
                            className={`addon-name ${addon.externalId && addon.provider !== "local" ? "link" : ""}`}
                          >
                            {addon.name}
                          </span>
                          <span className="pill">
                            {providerLabel(addon.provider)}
                          </span>
                          {addon.status === "pinned" && (
                            <span className="pill gold">Pinned</span>
                          )}
                          {addon.status === "up_to_date" && (
                            <span className="pill ok">Up to date</span>
                          )}
                          {addon.status === "update_available" && (
                            <span className="pill warn">Update available</span>
                          )}
                        </div>
                        <div className="meta">
                          {cleanVersionLabel(addon.installedVersion) ||
                            "Installed"}
                          {addon.latestVersion &&
                          cleanVersionLabel(addon.latestVersion) !==
                            cleanVersionLabel(addon.installedVersion)
                            ? ` → ${cleanVersionLabel(addon.latestVersion)}`
                            : ""}
                          {addon.folders.length > 1
                            ? ` • ${addon.folders.length} folders`
                            : ""}
                        </div>
                        {renderProgress(addon.id)}
                      </div>
                      <div
                        className="actions"
                        onClick={(e) => e.stopPropagation()}
                      >
                        {addon.status === "update_available" &&
                          addon.externalId &&
                          !addon.pinned && (
                            <button
                              className="primary"
                              disabled={!!busyIds[addon.id]}
                              onClick={() =>
                                handleInstall(
                                  addon.provider,
                                  addon.externalId!,
                                  addon.latestFileId,
                                  addon.id,
                                )
                              }
                            >
                              {busyIds[addon.id] ? "Updating..." : "Update"}
                            </button>
                          )}
                        {addon.hasRollback && addon.externalId && (
                          <button
                            className="ghost"
                            disabled={!!busyIds[addon.id]}
                            onClick={() => handleRollback(addon)}
                            title="Roll back to previous version"
                          >
                            <UndoIcon />
                          </button>
                        )}
                        {addon.externalId && addon.provider !== "local" && (
                          <button
                            className={addon.pinned ? "" : "ghost"}
                            disabled={!!busyIds[addon.id]}
                            onClick={() => handleTogglePin(addon)}
                            title={
                              addon.pinned
                                ? "Unpin version (allow updates)"
                                : "Pin version (ignore updates)"
                            }
                          >
                            <PinIcon />
                          </button>
                        )}
                        <button
                          className="ghost"
                          disabled={!!busyIds[addon.id]}
                          onClick={() => handleUninstall(addon)}
                          title="Uninstall addon"
                        >
                          <TrashIcon />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </>
        ) : pageView === "packs" ? (
          <>
            <div className="stage-header has-tabs">
              <div className="stage-title-group">
                <h1 className="stage-title">Addons</h1>
                <div className="stage-subtitle">
                  <strong>{activeClient.name}</strong> •{" "}
                  {activeClient.addonsPath.replace(/^\\\\\?\\/, "")}
                </div>
              </div>
              <div className="header-actions">
                <button
                  onClick={() => requestBattleNetLogin()}
                  title={
                    authStatus?.loggedIn
                      ? `Signed in as ${authStatus.user?.battletag}`
                      : "Sign in with Battle.net to upload and sync packs"
                  }
                >
                  <UserIcon />
                  <span>
                    {authStatus?.loggedIn && authStatus.user
                      ? authStatus.user.battletag
                      : "Battle.net Sign In"}
                  </span>
                </button>
                <button
                  onClick={() => {
                    setImportPackCode("");
                    setShowImportPackModal(true);
                  }}
                >
                  <DownloadIcon />
                  <span>Import Code</span>
                </button>
                <button
                  className="primary"
                  onClick={() => {
                    setNewPackName(`${activeClient.name} Setup`);
                    setNewPackTagline("");
                    setNewPackExcluded({});
                    setShowCreatePackModal(true);
                  }}
                >
                  <ShareIcon />
                  <span>Create Pack</span>
                </button>
              </div>
            </div>
            <div className="stage-tabs">
              <button
                className="stage-tab"
                onClick={() => setPageView("installed")}
              >
                <span>My Addons</span>
                <span className="stage-tab-count">{installed.length}</span>
              </button>
              <button
                className="stage-tab"
                onClick={() => setPageView("search")}
              >
                Browse &amp; Install
              </button>
              <button
                className="stage-tab active"
                onClick={() => setPageView("packs")}
              >
                Addon Packs
              </button>
            </div>

            <div className="packs-subbar">
              <div className="segmented">
                <button
                  type="button"
                  className={`seg-btn ${packsSubTab === "local" ? "active" : ""}`}
                  onClick={() => setPacksSubTab("local")}
                >
                  My &amp; Starter Packs
                </button>
                <button
                  type="button"
                  className={`seg-btn ${packsSubTab === "community" ? "active" : ""}`}
                  onClick={() => setPacksSubTab("community")}
                >
                  <GlobeIcon />
                  <span>Community Directory</span>
                </button>
              </div>

              {packsSubTab === "community" ? (
                <div className="packs-subbar-filters">
                  <div className="search-input-box compact">
                    <SearchIcon />
                    <input
                      type="text"
                      placeholder="Search community addon packs, BattleTag, or tag..."
                      value={communityAddonQuery}
                      onChange={(e) =>
                        setCommunityAddonQuery(e.currentTarget.value)
                      }
                    />
                    {communityAddonQuery && (
                      <button
                        type="button"
                        className="search-clear"
                        onClick={() => setCommunityAddonQuery("")}
                      >
                        ✕
                      </button>
                    )}
                  </div>
                  <select
                    value={communityAddonFlavorFilter}
                    onChange={(e) =>
                      setCommunityAddonFlavorFilter(
                        e.currentTarget.value as "client" | "all",
                      )
                    }
                    title="Filter by WoW flavor"
                  >
                    <option value="client">{activeClient.name} Only</option>
                    <option value="all">All WoW Flavors</option>
                  </select>
                  <select
                    value={communityAddonSort}
                    onChange={(e) =>
                      setCommunityAddonSort(
                        e.currentTarget.value as "popular" | "recent" | "name",
                      )
                    }
                    title="Sort community packs"
                  >
                    <option value="popular">Most Popular</option>
                    <option value="recent">Recently Updated</option>
                    <option value="name">Name (A–Z)</option>
                  </select>
                  {authStatus?.loggedIn && (
                    <button
                      type="button"
                      className={communityAddonMineOnly ? "active" : ""}
                      onClick={() => setCommunityAddonMineOnly((v) => !v)}
                    >
                      My Uploads
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => void refreshCommunityAddonPacks()}
                    disabled={loadingCommunityAddons}
                    title="Refresh community directory"
                  >
                    <RefreshIcon />
                  </button>
                </div>
              ) : (
                <span className="meta">
                  Build a custom pack from your installed addons and upload it to
                  the server under your Battle.net login
                </span>
              )}
            </div>

            <div className="stage-content">
              {packsSubTab === "community" ? (
                loadingCommunityAddons && communityAddonPacks.length === 0 ? (
                  <div className="empty-card">
                    <GlobeIcon />
                    <h4>Loading community addon packs...</h4>
                    <p>
                      Fetching shared addon loadouts from the LiteForge community
                      directory.
                    </p>
                  </div>
                ) : communityAddonPacks.length === 0 ? (
                  <div className="empty-card">
                    <GlobeIcon />
                    <h4>No community addon packs found</h4>
                    <p>
                      {communityAddonQuery || communityAddonMineOnly
                        ? "No packs matched your current search filters. Try clearing your query or switching to All WoW Flavors."
                        : `Be the first to publish an addon pack for ${activeClient.name}! Click Create Pack above to build and upload one under your BattleTag.`}
                    </p>
                    <button
                      className="primary"
                      onClick={() => {
                        setNewPackName(`${activeClient.name} Setup`);
                        setNewPackTagline("");
                        setNewPackExcluded({});
                        setShowCreatePackModal(true);
                      }}
                    >
                      <UploadIcon />
                      <span>Create &amp; Upload Pack</span>
                    </button>
                  </div>
                ) : (
                  <>
                    <div className="sv-summary" style={{ marginBottom: "12px" }}>
                      <span>
                        Showing <strong>{communityAddonPacks.length}</strong> of{" "}
                        <strong>{communityAddonTotal}</strong> community addon
                        pack{communityAddonTotal === 1 ? "" : "s"}
                      </span>
                      <span className="meta">
                        Pull a pack to inspect its addons locally, or Pull &amp;
                        Install in one click
                      </span>
                    </div>
                    <div className="packs-grid">
                      {communityAddonPacks.map((cp) => {
                        const isBusy = busyCommunityPackId === cp.id;
                        const alreadyPulled = (config?.customPacks ?? []).some(
                          (local) => local.serverId === cp.id,
                        );
                        return (
                          <div
                            className={`pack-card ${cp.isOwner ? "recommended" : ""}`}
                            key={cp.id}
                          >
                            <div className="pack-head">
                              <div>
                                <div className="title-line" style={{ flexWrap: "wrap" }}>
                                  <h3 className="pack-title">{cp.name}</h3>
                                  <span className="pill">v{cp.version}</span>
                                  {cp.isOwner && (
                                    <span className="pill gold">Your Pack</span>
                                  )}
                                </div>
                                <p className="pack-tagline">{cp.tagline}</p>
                              </div>
                              <span className="pill">
                                {plural(cp.itemCount, "addon")}
                              </span>
                            </div>

                            {cp.description && (
                              <p className="community-pack-desc">{cp.description}</p>
                            )}

                            <div className="community-pack-meta">
                              <span>v{cp.version}</span>
                              <span>•</span>
                              <span>{cp.flavor}</span>
                              <span>•</span>
                              <span>↓ {cp.downloads.toLocaleString()}</span>
                              {cp.updatedAt > 0 && (
                                <>
                                  <span>•</span>
                                  <span>
                                    {formatUpdated(`ms:${cp.updatedAt * 1000}`)}
                                  </span>
                                </>
                              )}
                            </div>

                            {cp.tags.length > 0 && (
                              <div className="community-pack-tags">
                                {cp.tags.map((tag) => (
                                  <span className="pill" key={tag}>
                                    #{tag}
                                  </span>
                                ))}
                              </div>
                            )}

                            <div className="pack-footer">
                              <div className="actions">
                                <button
                                  disabled={isBusy}
                                  onClick={() =>
                                    void handlePullCommunityAddonPack(cp, false)
                                  }
                                  title="Save a copy to My & Starter Packs so you can customize checkboxes"
                                >
                                  <DownloadIcon />
                                  <span>
                                    {alreadyPulled ? "Sync Copy" : "Pull Pack"}
                                  </span>
                                </button>
                                {cp.isOwner && (
                                  <button
                                    className="ghost"
                                    disabled={isBusy}
                                    onClick={() =>
                                      void handleDeleteCommunityAddonPack(cp)
                                    }
                                    title="Delete your pack from the community server"
                                  >
                                    <TrashIcon />
                                  </button>
                                )}
                              </div>
                              <button
                                className="primary"
                                disabled={isBusy || installingPackId !== null}
                                onClick={() =>
                                  void handlePullCommunityAddonPack(cp, true)
                                }
                              >
                                {isBusy ? "Pulling..." : "Pull & Install"}
                              </button>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </>
                )
              ) : (
                (() => {
                  const visiblePacks = [
                    ...(config?.customPacks ?? [])
                      .filter((cp) => cp.flavor === activeClient.flavor)
                      .map((cp) => ({
                        id: cp.id,
                        name: cp.name,
                        tagline: cp.tagline,
                        badge: cp.serverId ? "Synced" : "Custom",
                        recommendedFlavors: [cp.flavor],
                        isCustom: true,
                        serverId: cp.serverId ?? null,
                        author: cp.author ?? null,
                        version: cp.version ?? "1.0.0",
                        tags: cp.tags ?? [],
                        addons: cp.addons.map((a) => ({
                          provider: a.provider,
                          externalId: a.externalId,
                          name: a.name,
                          role: providerLabel(a.provider),
                        })),
                      })),
                    ...STARTER_PACKS.filter((sp) =>
                      sp.recommendedFlavors.includes(activeClient.flavor),
                    ).map((sp) => ({
                      ...sp,
                      isCustom: false,
                      serverId: null as string | null,
                      author: null as string | null,
                      version: "1.0.0",
                      tags: [] as string[],
                    })),
                  ];

                  if (visiblePacks.length === 0) {
                    return (
                      <div className="empty-card">
                        <PackageIcon />
                        <h4>No starter packs for {activeClient.name} yet</h4>
                        <p>
                          Create a custom pack from your installed addons, browse
                          the Community Directory, or import a friend's share
                          code.
                        </p>
                      </div>
                    );
                  }

                  return (
                    <div className="packs-grid">
                      {visiblePacks.map((pack) => {
                        const selectedCount = pack.addons.filter((addon) => {
                          const k = `${pack.id}:${addon.externalId}`;
                          const already = isPackAddonInstalled(
                            addon.provider,
                            addon.externalId,
                          );
                          return packSkipped[k] !== undefined
                            ? !packSkipped[k]
                            : !already;
                        }).length;
                        const isBusyPack = installingPackId === pack.id;
                        const isOwnServerPack =
                          !!pack.serverId &&
                          (!pack.author ||
                            pack.author === authStatus?.user?.battletag);

                        return (
                          <div
                            className={`pack-card ${pack.isCustom ? "recommended" : ""}`}
                            key={pack.id}
                          >
                            <div className="pack-head">
                              <div>
                                <div className="title-line" style={{ flexWrap: "wrap" }}>
                                  <h3 className="pack-title">{pack.name}</h3>
                                  {pack.isCustom && pack.version && (
                                    <span className="pill">v{pack.version}</span>
                                  )}
                                </div>
                                <p className="pack-tagline">{pack.tagline}</p>
                              </div>
                              <span
                                className={`pill ${pack.isCustom ? "gold" : ""}`}
                              >
                                {pack.badge}
                              </span>
                            </div>

                            <div className="pack-addon-list">
                              {pack.addons.map((addon) => {
                                const k = `${pack.id}:${addon.externalId}`;
                                const already = isPackAddonInstalled(
                                  addon.provider,
                                  addon.externalId,
                                );
                                const checked =
                                  packSkipped[k] !== undefined
                                    ? !packSkipped[k]
                                    : !already;
                                return (
                                  <label className="pack-addon-row" key={k}>
                                    <input
                                      type="checkbox"
                                      checked={checked}
                                      disabled={isBusyPack}
                                      onChange={(e) =>
                                        setPackSkipped((prev) => ({
                                          ...prev,
                                          [k]: !e.currentTarget.checked,
                                        }))
                                      }
                                    />
                                    <span>{addon.name}</span>
                                    {already && (
                                      <span className="pill ok">Installed</span>
                                    )}
                                    <span className="pack-addon-role">
                                      {addon.role}
                                    </span>
                                  </label>
                                );
                              })}
                            </div>

                            <div className="pack-footer">
                              <div className="actions">
                                <button
                                  className="ghost"
                                  onClick={() =>
                                    requestOpenPublishAddonPack({
                                      localPackId: pack.isCustom
                                        ? pack.id
                                        : null,
                                      serverPackId: isOwnServerPack
                                        ? pack.serverId
                                        : null,
                                      name: pack.name,
                                      tagline: pack.tagline,
                                      description: "",
                                      flavor: activeClient.flavor,
                                      version: pack.version || "1.0.0",
                                      tagsInput:
                                        pack.tags.length > 0
                                          ? pack.tags.join(", ")
                                          : activeClient.flavor,
                                      addons: pack.addons.map((a) => ({
                                        provider: a.provider,
                                        externalId: a.externalId,
                                        name: a.name,
                                      })),
                                    })
                                  }
                                  title={
                                    isOwnServerPack
                                      ? "Push an updated version of this pack to the community server"
                                      : "Upload this addon pack to the community server under your BattleTag"
                                  }
                                >
                                  <UploadIcon />
                                  <span>
                                    {isOwnServerPack ? "Update" : "Upload"}
                                  </span>
                                </button>
                                <button
                                  className="ghost"
                                  onClick={() => void handleSharePack(pack)}
                                  title="Copy offline share code for this pack"
                                >
                                  <ShareIcon />
                                  <span>Code</span>
                                </button>
                                {pack.isCustom && (
                                  <button
                                    className="ghost"
                                    onClick={() =>
                                      void handleDeleteCustomPack(pack.id)
                                    }
                                    title="Delete local custom pack"
                                  >
                                    <TrashIcon />
                                  </button>
                                )}
                              </div>
                              <button
                                className="primary"
                                disabled={
                                  selectedCount === 0 ||
                                  installingPackId !== null
                                }
                                onClick={() => void handleInstallPack(pack)}
                              >
                                {isBusyPack
                                  ? "Installing..."
                                  : selectedCount === 0
                                    ? "All Installed"
                                    : `Install Selected (${selectedCount})`}
                              </button>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  );
                })()
              )}
            </div>
          </>
        ) : (
          <>
            <div className="stage-header has-tabs">
              <div className="stage-title-group">
                <h1 className="stage-title">Addons</h1>
                <div className="stage-subtitle">
                  <strong>{activeClient.name}</strong> •{" "}
                  {activeClient.addonsPath.replace(/^\\\\\?\\/, "")}
                </div>
              </div>
              <div className="header-actions" />
            </div>
            <div className="stage-tabs">
              <button
                className="stage-tab"
                onClick={() => setPageView("installed")}
              >
                <span>My Addons</span>
                <span className="stage-tab-count">{installed.length}</span>
              </button>
              <button
                className="stage-tab active"
                onClick={() => setPageView("search")}
              >
                Browse &amp; Install
              </button>
              <button
                className="stage-tab"
                onClick={() => setPageView("packs")}
              >
                Addon Packs
              </button>
            </div>

            <div className="search-bar-wrap">
              <form className="search-row" onSubmit={handleSearchSubmit}>
                <div className="search-input-box">
                  <SearchIcon />
                  <input
                    type="text"
                    placeholder="Search addons or paste a CurseForge or GitHub link..."
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.currentTarget.value)}
                  />
                  {searching ? (
                    <span className="search-status">Searching...</span>
                  ) : searchQuery ? (
                    <button
                      type="button"
                      className="search-clear"
                      onClick={() => setSearchQuery("")}
                      title="Clear search"
                    >
                      ✕
                    </button>
                  ) : null}
                </div>
                <div className="toolbar-controls" ref={toolbarControlsRef}>
                  <div className="dropdown-anchor">
                    <button
                      type="button"
                      className={`icon-btn ${selectedCategories.length > 0 || openMenu === "filter" ? "active" : ""}`}
                      onClick={() =>
                        setOpenMenu((m) => (m === "filter" ? null : "filter"))
                      }
                      title="Filter by category"
                    >
                      <FilterIcon />
                      {selectedCategories.length > 0 && (
                        <span className="icon-count">
                          ({selectedCategories.length})
                        </span>
                      )}
                    </button>
                    {openMenu === "filter" && (
                      <div className="dropdown-menu">
                        <div className="dropdown-header">
                          <span>Categories</span>
                          {selectedCategories.length > 0 && (
                            <button
                              type="button"
                              className="dropdown-clear"
                              onClick={() => setSelectedCategories([])}
                            >
                              Clear
                            </button>
                          )}
                        </div>
                        {CATEGORIES.map((cat, idx) => {
                          const isSelected = selectedCategories.includes(idx);
                          return (
                            <button
                              type="button"
                              key={cat.label}
                              className={`dropdown-item ${isSelected ? "selected" : ""}`}
                              onClick={() => toggleCategory(idx)}
                            >
                              <span className="dropdown-check">
                                {isSelected && <CheckIcon />}
                              </span>
                              <span>{cat.label}</span>
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>

                  <div className="dropdown-anchor">
                    <button
                      type="button"
                      className={`icon-btn ${sortField !== 2 || openMenu === "sort" ? "active" : ""}`}
                      onClick={() =>
                        setOpenMenu((m) => (m === "sort" ? null : "sort"))
                      }
                      title="Sort addons"
                    >
                      <SortIcon />
                      {sortField !== 2 && <span className="icon-count">(1)</span>}
                    </button>
                    {openMenu === "sort" && (
                      <div className="dropdown-menu">
                        <div className="dropdown-header">
                          <span>Sort By</span>
                          {sortField !== 2 && (
                            <button
                              type="button"
                              className="dropdown-clear"
                              onClick={() => {
                                setSortField(2);
                                setOpenMenu(null);
                              }}
                            >
                              Reset
                            </button>
                          )}
                        </div>
                        {SORT_OPTIONS.map((opt) => {
                          const isSelected = sortField === opt.value;
                          return (
                            <button
                              type="button"
                              key={opt.value}
                              className={`dropdown-item ${isSelected ? "selected" : ""}`}
                              onClick={() => {
                                setSortField(opt.value);
                                setOpenMenu(null);
                              }}
                            >
                              <span className="dropdown-check radio">
                                {isSelected && <CheckIcon />}
                              </span>
                              <span>{opt.label}</span>
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>

                  <button
                    type="button"
                    className="icon-btn"
                    onClick={() =>
                      setViewMode((v) => (v === "grid" ? "list" : "grid"))
                    }
                    title="Toggle Grid / List view"
                  >
                    {viewMode === "grid" ? <ListIcon /> : <GridIcon />}
                  </button>
                </div>
              </form>
            </div>

            <div className="stage-content">
              {searchResults.length === 0 ? (
                <div className="empty-card">
                  <CompassIcon />
                  <h4>
                    {searching ? "Loading addons..." : "No matching addons"}
                  </h4>
                  <p>
                    {searching
                      ? "Fetching compatible addons for your selected WoW client."
                      : "Try a different search query, category, or addon source."}
                  </p>
                </div>
              ) : viewMode === "grid" ? (
                <div className="gallery-grid">
                  {searchResults.map((item) => {
                    const key = `${item.provider}:${item.externalId}`;
                    const coverUrl = item.screenshots[0]?.thumbnailUrl ?? null;
                    const updatedStr = formatUpdated(item.lastUpdated);
                    return (
                      <div
                        className="card"
                        key={key}
                        onClick={() => openDetail(item)}
                      >
                        <div className="card-banner">
                          {coverUrl ? (
                            <img
                              className="cover"
                              src={coverUrl}
                              alt=""
                              loading="lazy"
                            />
                          ) : item.thumbnailUrl ? (
                            <img
                              className="logo-bg"
                              src={item.thumbnailUrl}
                              alt=""
                              loading="lazy"
                            />
                          ) : (
                            <div className="mono-badge">
                              {item.name.slice(0, 2).toUpperCase()}
                            </div>
                          )}
                          <span className="card-badge-top">
                            {providerLabel(item.provider)}
                            {item.downloadCount > 0
                              ? ` • ${formatDownloads(item.downloadCount)}`
                              : ""}
                          </span>
                        </div>
                        <div className="card-body">
                          <div className="card-title">{item.name}</div>
                          <div className="meta">
                            {item.author ? `by ${item.author}` : ""}
                            {updatedStr ? ` • ${updatedStr}` : ""}
                          </div>
                          <div className="card-summary">{item.summary}</div>
                          {(item.categories.length > 0 ||
                            item.gameVersions.length > 0) && (
                            <div className="card-tags">
                              {item.categories.slice(0, 2).map((c) => (
                                <span className="pill" key={c}>
                                  {c}
                                </span>
                              ))}
                              {item.gameVersions.slice(0, 2).map((gv) => (
                                <span className="pill ok" key={gv}>
                                  {gv}
                                </span>
                              ))}
                            </div>
                          )}
                          {renderProgress(key)}
                          <div
                            className="card-footer"
                            onClick={(e) => e.stopPropagation()}
                          >
                            <span className="meta">
                              {item.screenshots.length > 0
                                ? `${item.screenshots.length} screenshot${item.screenshots.length > 1 ? "s" : ""}`
                                : "Details"}
                            </span>
                            <button
                              className={item.installed ? "" : "primary"}
                              disabled={!!busyIds[key]}
                              onClick={() =>
                                handleInstall(
                                  item.provider,
                                  item.externalId,
                                  item.latestFileId,
                                  key,
                                )
                              }
                            >
                              {busyIds[key]
                                ? "Installing..."
                                : item.installed
                                  ? "Installed"
                                  : "Install"}
                            </button>
                          </div>
                        </div>
                      </div>
                    );
                  })}
                </div>
              ) : (
                <div className="addon-list">
                  {searchResults.map((item) => {
                    const key = `${item.provider}:${item.externalId}`;
                    return (
                      <div
                        className="addon-row"
                        key={key}
                        style={{ cursor: "pointer" }}
                        onClick={() => openDetail(item)}
                      >
                        {item.thumbnailUrl ? (
                          <img className="thumb" src={item.thumbnailUrl} alt="" />
                        ) : (
                          <div className="thumb-placeholder">
                            {item.name.slice(0, 2).toUpperCase()}
                          </div>
                        )}
                        <div className="info">
                          <div className="title-line">
                            <span className="addon-name">{item.name}</span>
                            <span className="pill">
                              {providerLabel(item.provider)}
                            </span>
                            {item.downloadCount > 0 && (
                              <span className="meta">
                                {formatDownloads(item.downloadCount)}
                              </span>
                            )}
                            {item.lastUpdated && (
                              <span className="meta">
                                • {formatUpdated(item.lastUpdated)}
                              </span>
                            )}
                          </div>
                          <div className="meta">
                            {item.author ? `by ${item.author} — ` : ""}
                            {item.summary}
                          </div>
                          {renderProgress(key)}
                        </div>
                        <div
                          className="actions"
                          onClick={(e) => e.stopPropagation()}
                        >
                          <button
                            className={item.installed ? "" : "primary"}
                            disabled={!!busyIds[key]}
                            onClick={() =>
                              handleInstall(
                                item.provider,
                                item.externalId,
                                item.latestFileId,
                                key,
                              )
                            }
                          >
                            {busyIds[key]
                              ? "Installing..."
                              : item.installed
                                ? "Reinstall"
                                : "Install"}
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}

              {hasMore && (
                <div className="load-more">
                  <button
                    disabled={searching}
                    onClick={() =>
                      runSearch(
                        activeClient,
                        searchQuery,
                        searchProvider,
                        sortField,
                        selectedCategories,
                        page + 1,
                        true,
                      )
                    }
                  >
                    {searching ? "Loading..." : "Load More Addons"}
                  </button>
                </div>
              )}
            </div>
          </>
        )}

        {(error || statusMsg) && (
          <div className={`toast ${error ? "error" : ""}`}>
            <span style={{ flex: 1 }}>{error ?? statusMsg}</span>
            <button
              className="ghost"
              onClick={() => {
                setError(null);
                setStatusMsg(null);
              }}
            >
              ✕
            </button>
          </div>
        )}
      </main>

      {/* Command Palette (Cmd+K / Ctrl+K) */}
      {showPalette && (
        <div className="palette-backdrop" onClick={() => setShowPalette(false)}>
          <div className="palette-modal" onClick={(e) => e.stopPropagation()}>
            <div className="palette-input-row">
              <SearchIcon />
              <input
                ref={paletteInputRef}
                type="text"
                placeholder="Type a command, WoW client, or addon name..."
                value={paletteQuery}
                onChange={(e) => {
                  setPaletteQuery(e.currentTarget.value);
                  setPaletteIdx(0);
                }}
                onKeyDown={(e) => {
                  if (e.key === "ArrowDown") {
                    e.preventDefault();
                    setPaletteIdx((i) =>
                      paletteItems.length === 0
                        ? 0
                        : (i + 1) % paletteItems.length,
                    );
                  } else if (e.key === "ArrowUp") {
                    e.preventDefault();
                    setPaletteIdx((i) =>
                      paletteItems.length === 0
                        ? 0
                        : (i - 1 + paletteItems.length) % paletteItems.length,
                    );
                  } else if (e.key === "Enter") {
                    e.preventDefault();
                    const picked = paletteItems[paletteIdx];
                    if (picked) {
                      setShowPalette(false);
                      picked.run();
                    }
                  }
                }}
              />
              <span className="kbd-hint">ESC</span>
            </div>
            <div className="palette-list">
              {paletteItems.length === 0 ? (
                <div className="detail-empty-tab">No matching commands</div>
              ) : (
                paletteItems.slice(0, 30).map((item, idx) => (
                  <button
                    type="button"
                    key={item.id}
                    className={`palette-item ${idx === paletteIdx ? "selected" : ""}`}
                    onMouseEnter={() => setPaletteIdx(idx)}
                    onClick={() => {
                      setShowPalette(false);
                      item.run();
                    }}
                  >
                    <span className="palette-item-left">
                      {item.flavorDot && (
                        <span className={`flavor-dot ${item.flavorDot}`} />
                      )}
                      <span className="palette-item-title">{item.label}</span>
                    </span>
                    <span className="palette-item-group">{item.group}</span>
                  </button>
                ))
              )}
            </div>
            <div className="palette-footer">
              <span>↑↓ Navigate • ↵ Run</span>
              <span>{MOD_KEY_LABEL} to toggle</span>
            </div>
          </div>
        </div>
      )}

      {/* One-Click Client Clone Modal */}
      {showCloneModal && activeClient && (
        <div
          className="modal-backdrop"
          onClick={() => setShowCloneModal(false)}
        >
          <div
            className="detail-modal share-modal"
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              className="modal-close-btn"
              onClick={() => setShowCloneModal(false)}
              title="Close (Esc)"
              aria-label="Close"
            >
              ✕
            </button>
            <h3
              style={{
                margin: 0,
                paddingRight: "34px",
                fontFamily: "var(--font-display)",
              }}
            >
              Clone Addons into {activeClient.name}
            </h3>
            <div className="field">
              <label>Copy addon setup from</label>
              <select
                value={cloneSourceId}
                onChange={(e) => {
                  const id = e.currentTarget.value;
                  setCloneSourceId(id);
                  void loadCloneSource(id);
                }}
              >
                {clients
                  .filter((c) => c.id !== activeClient.id)
                  .map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
              </select>
            </div>
            <div className="field">
              <label>
                Remote addons found ({cloneSourceAddons.length})
              </label>
              {loadingCloneSource ? (
                <div className="meta">Scanning source client...</div>
              ) : cloneSourceAddons.length === 0 ? (
                <div className="meta">
                  No tracked remote addons found in that WoW client.
                </div>
              ) : (
                <div
                  className="pack-addon-list"
                  style={{ maxHeight: "230px", overflowY: "auto" }}
                >
                  {cloneSourceAddons.map((addon) => {
                    const k = `${addon.provider}:${addon.externalId}`;
                    const already = isPackAddonInstalled(
                      addon.provider,
                      addon.externalId!,
                    );
                    const checked =
                      cloneExcluded[k] !== undefined
                        ? !cloneExcluded[k]
                        : !already;
                    return (
                      <label className="pack-addon-row" key={k}>
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={(e) =>
                            setCloneExcluded((prev) => ({
                              ...prev,
                              [k]: !e.currentTarget.checked,
                            }))
                          }
                        />
                        <span>{addon.name}</span>
                        {already && <span className="pill ok">Installed</span>}
                        <span className="pack-addon-role">
                          {providerLabel(addon.provider)}
                        </span>
                      </label>
                    );
                  })}
                </div>
              )}
              <label className="checkbox-row" style={{ marginTop: "6px" }}>
                <input
                  type="checkbox"
                  checked={cloneCleanInstall}
                  onChange={(e) =>
                    setCloneCleanInstall(e.currentTarget.checked)
                  }
                />
                <span>
                  Clean install: clear existing addons in {activeClient.name}{" "}
                  first
                </span>
              </label>
            </div>
            {(() => {
              const selectedCount = cloneSourceAddons.filter((a) => {
                const k = `${a.provider}:${a.externalId}`;
                const already = isPackAddonInstalled(a.provider, a.externalId!);
                return cloneExcluded[k] !== undefined
                  ? !cloneExcluded[k]
                  : !already;
              }).length;
              return (
                <div className="modal-footer">
                  <div className="spacer" />
                  <button onClick={() => setShowCloneModal(false)}>
                    Cancel
                  </button>
                  <button
                    className={cloneCleanInstall ? "danger" : "primary"}
                    disabled={cloning || selectedCount === 0}
                    onClick={() => void handleRunClone()}
                  >
                    {cloning
                      ? "Cloning..."
                      : cloneCleanInstall
                        ? `Clear & Clone (${selectedCount})`
                        : `Clone Selected (${selectedCount})`}
                  </button>
                </div>
              );
            })()}
          </div>
        </div>
      )}

      {/* Create Custom Shareable Pack Modal */}
      {showCreatePackModal && activeClient && (
        <div
          className="modal-backdrop"
          onClick={() => setShowCreatePackModal(false)}
        >
          <div
            className="detail-modal share-modal"
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              className="modal-close-btn"
              onClick={() => setShowCreatePackModal(false)}
              title="Close (Esc)"
              aria-label="Close"
            >
              ✕
            </button>
            <h3 style={{ margin: 0, paddingRight: "34px", fontFamily: "var(--font-display)" }}>
              Create Shareable Pack
            </h3>
            <div className="field">
              <label>Pack Name</label>
              <input
                type="text"
                placeholder="e.g. Jarrod's Mythic+ Loadout"
                value={newPackName}
                onChange={(e) => setNewPackName(e.currentTarget.value)}
              />
            </div>
            <div className="field">
              <label>Tagline / Notes (optional)</label>
              <input
                type="text"
                placeholder="e.g. Everything needed for Season 1 raids & M+"
                value={newPackTagline}
                onChange={(e) => setNewPackTagline(e.currentTarget.value)}
              />
            </div>
            <div className="field">
              <label>
                Select installed remote addons to include from{" "}
                <strong>{activeClient.name}</strong>
              </label>
              {installed.filter((a) => a.provider !== "local" && a.externalId)
                .length === 0 ? (
                <div className="meta">
                  No tracked remote addons installed in {activeClient.name} yet.
                </div>
              ) : (
                <div
                  className="pack-addon-list"
                  style={{ maxHeight: "220px", overflowY: "auto" }}
                >
                  {installed
                    .filter((a) => a.provider !== "local" && a.externalId)
                    .map((addon) => {
                      const k = `${addon.provider}:${addon.externalId}`;
                      const checked = !newPackExcluded[k];
                      return (
                        <label className="pack-addon-row" key={k}>
                          <input
                            type="checkbox"
                            checked={checked}
                            onChange={(e) =>
                              setNewPackExcluded((prev) => ({
                                ...prev,
                                [k]: !e.currentTarget.checked,
                              }))
                            }
                          />
                          <span>{addon.name}</span>
                          <span className="pack-addon-role">
                            {providerLabel(addon.provider)}
                          </span>
                        </label>
                      );
                    })}
                </div>
              )}
            </div>
            <div className="modal-footer">
              <div className="spacer" />
              <button onClick={() => setShowCreatePackModal(false)}>
                Cancel
              </button>
              <button onClick={() => void handleSaveCustomPack("save")}>
                Save Local
              </button>
              <button onClick={() => void handleSaveCustomPack("share")}>
                Save &amp; Copy Code
              </button>
              <button
                className="primary"
                onClick={() => void handleSaveCustomPack("publish")}
              >
                <UploadIcon />
                <span>Save &amp; Upload to Server</span>
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Import Community Pack Modal */}
      {showImportPackModal && (
        <div
          className="modal-backdrop"
          onClick={() => setShowImportPackModal(false)}
        >
          <div
            className="detail-modal share-modal"
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              className="modal-close-btn"
              onClick={() => setShowImportPackModal(false)}
              title="Close (Esc)"
              aria-label="Close"
            >
              ✕
            </button>
            <h3 style={{ margin: 0, paddingRight: "34px", fontFamily: "var(--font-display)" }}>
              Import Shared Pack
            </h3>
            <div className="field">
              <label>
                Paste a friend's share code to save it as a reusable pack card
              </label>
              <textarea
                placeholder="Paste LiteForge share code here..."
                value={importPackCode}
                onChange={(e) => setImportPackCode(e.currentTarget.value)}
              />
            </div>
            <div className="modal-footer">
              <div className="spacer" />
              <button onClick={() => setShowImportPackModal(false)}>
                Cancel
              </button>
              <button
                className="primary"
                disabled={!importPackCode.trim()}
                onClick={() => void handleSaveImportedPack()}
              >
                Save to My Packs
              </button>
            </div>
          </div>
        </div>
      )}

      {/* AddOn Folder Doctor Modal */}
      {showDoctorModal && activeClient && (
        <div
          className="modal-backdrop"
          onClick={() => setShowDoctorModal(false)}
        >
          <div
            className="detail-modal share-modal"
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              className="modal-close-btn"
              onClick={() => setShowDoctorModal(false)}
              title="Close (Esc)"
              aria-label="Close"
            >
              ✕
            </button>
            <h3 style={{ margin: 0, paddingRight: "34px", fontFamily: "var(--font-display)" }}>
              AddOn Folder Doctor — {activeClient.name}
            </h3>
            <div className="meta">
              Scans <code>Interface/AddOns</code> for empty or broken folders
              missing a <code>.toc</code> file (never touches Blizzard or valid
              addons).
            </div>
            {healthIssues.length === 0 ? (
              <div className="detail-empty-tab">
                All clean! No empty or broken addon folders detected.
              </div>
            ) : (
              <div className="detail-files">
                {healthIssues.map((issue) => (
                  <div className="detail-file-row" key={issue.folderName}>
                    <div className="detail-file-info">
                      <div className="detail-file-name">{issue.folderName}</div>
                      <div className="meta">{issue.reason}</div>
                    </div>
                    <button
                      className="danger"
                      disabled={cleaningHealth}
                      onClick={() => handleCleanFolders([issue.folderName])}
                    >
                      Remove
                    </button>
                  </div>
                ))}
              </div>
            )}
            <div className="modal-footer">
              <div className="spacer" />
              <button onClick={() => setShowDoctorModal(false)}>Close</button>
              {healthIssues.length > 0 && (
                <button
                  className="danger"
                  disabled={cleaningHealth}
                  onClick={() =>
                    handleCleanFolders(healthIssues.map((i) => i.folderName))
                  }
                >
                  {cleaningHealth
                    ? "Cleaning..."
                    : `Clean All (${healthIssues.length})`}
                </button>
              )}
            </div>
          </div>
        </div>
      )}

      {/* Export / Import Share Code Modal */}
      {showShareModal && (
        <div
          className="modal-backdrop"
          onClick={() => setShowShareModal(false)}
        >
          <div
            className="detail-modal share-modal"
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              className="modal-close-btn"
              onClick={() => setShowShareModal(false)}
              title="Close (Esc)"
              aria-label="Close"
            >
              ✕
            </button>
            <h3 style={{ margin: 0, paddingRight: "34px", fontFamily: "var(--font-display)" }}>
              Share &amp; Import Addon List
            </h3>
            <div className="field">
              <label>
                Export your current {activeClient?.name} addon list (paste in
                Discord or another PC)
              </label>
              <textarea readOnly value={exportCode} />
              <div>
                <button
                  onClick={() => {
                    void navigator.clipboard.writeText(exportCode);
                    setStatusMsg("Copied share code to clipboard!");
                  }}
                >
                  Copy Share Code
                </button>
              </div>
            </div>
            <div className="field">
              <label>Import a LiteForge share code</label>
              <textarea
                placeholder="Paste LiteForge share code here to install addons into this client..."
                value={importInput}
                onChange={(e) => setImportInput(e.currentTarget.value)}
              />
              <label className="checkbox-row" style={{ marginTop: "4px" }}>
                <input
                  type="checkbox"
                  checked={importCleanInstall}
                  onChange={(e) =>
                    setImportCleanInstall(e.currentTarget.checked)
                  }
                />
                <span>
                  Clean install: clear all existing addons before importing
                </span>
              </label>
            </div>
            <div className="modal-footer">
              <div className="spacer" />
              <button onClick={() => setShowShareModal(false)}>Close</button>
              <button
                className={importCleanInstall ? "danger" : "primary"}
                disabled={importing || !importInput.trim()}
                onClick={handleImportPack}
              >
                {importing
                  ? importCleanInstall
                    ? "Cleaning & Importing..."
                    : "Importing..."
                  : importCleanInstall
                    ? "Clear & Import All"
                    : "Import & Install All"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Addon Detail Modal (CurseForge-style Tabbed View) */}
      {backupConfirmAction &&
        (() => {
          const lb = backupConfirmAction.localBackup;
          const cb = backupConfirmAction.cloudBackup;
          const snapLabel = lb?.label ?? cb?.label ?? "snapshot";
          const snapSize = lb?.sizeBytes ?? cb?.sizeBytes ?? 0;
          const mName = cb?.machineName || lb?.machineName || "";
          const mOs = cb?.machineOs || lb?.machineOs || "";
          const mArch = cb?.machineArch || lb?.machineArch || "";
          const crossFlavorWarning = Boolean(
            backupConfirmAction.kind === "restore" &&
              cb &&
              !lb &&
              activeClient &&
              cb.flavor !== activeClient.flavor &&
              cb.flavorDir.toLowerCase() !==
                activeClient.flavorDir.toLowerCase(),
          );
          return (
            <div
              className="modal-backdrop"
              onClick={() => setBackupConfirmAction(null)}
            >
              <div
                className="modal"
                style={{ maxWidth: "480px", width: "92vw" }}
                onClick={(e) => e.stopPropagation()}
              >
                <div className="modal-head">
                  <h3>
                    {backupConfirmAction.kind === "restore"
                      ? lb
                        ? "Restore WTF Snapshot?"
                        : "Download & Restore Cloud WTF Snapshot?"
                      : "Delete WTF Snapshot?"}
                  </h3>
                  <button
                    className="modal-close"
                    onClick={() => setBackupConfirmAction(null)}
                  >
                    ✕
                  </button>
                </div>
                <p
                  className="meta"
                  style={{ margin: "0 0 12px", lineHeight: 1.5 }}
                >
                  {backupConfirmAction.kind === "restore" ? (
                    <>
                      This will overwrite your current <code>WTF/</code> folder
                      for <strong>{activeClient?.name}</strong> with snapshot{" "}
                      <strong>{snapLabel}</strong> ({formatBytes(snapSize)})
                      {!lb && cb ? " downloaded from LiteForge Cloud" : ""}.
                    </>
                  ) : lb && cb ? (
                    <>
                      Snapshot <strong>{snapLabel}</strong> (
                      {formatBytes(snapSize)}) is stored both on local disk and
                      in LiteForge Cloud. Choose where to remove it:
                    </>
                  ) : cb ? (
                    <>
                      Permanently delete snapshot <strong>{snapLabel}</strong> (
                      {formatBytes(snapSize)}) from LiteForge Cloud?
                    </>
                  ) : (
                    <>
                      Permanently delete snapshot <strong>{snapLabel}</strong> (
                      {formatBytes(snapSize)}) from local disk? This cannot be
                      undone.
                    </>
                  )}
                </p>
                {(mName || mOs) && (
                  <div style={{ marginBottom: "12px" }}>
                    <span className="wtf-machine-pill remote">
                      <MonitorIcon />
                      <span>
                        Originally saved on {mName || "Computer"}
                        {mOs ? ` · ${mOs}` : ""}
                        {mArch ? ` (${mArch})` : ""}
                      </span>
                    </span>
                  </div>
                )}
                {crossFlavorWarning && cb && (
                  <div className="banner error" style={{ marginBottom: "12px" }}>
                    <span>
                      Note: This Cloud backup was captured from{" "}
                      <strong>
                        {cb.clientName || getFlavorInfo(cb.flavor).shortLabel}
                      </strong>{" "}
                      (<code>{cb.flavorDir}</code>), which differs from{" "}
                      <strong>{activeClient?.name}</strong>.
                    </span>
                  </div>
                )}
                <div className="modal-footer" style={{ flexWrap: "wrap" }}>
                  <div className="spacer" />
                  <button
                    type="button"
                    onClick={() => setBackupConfirmAction(null)}
                  >
                    Cancel
                  </button>
                  {backupConfirmAction.kind === "restore" ? (
                    <button
                      type="button"
                      className="primary"
                      disabled={busyBackup}
                      onClick={() =>
                        void handleRestoreBackupAction(lb, cb)
                      }
                    >
                      {busyBackup
                        ? "Restoring..."
                        : lb
                          ? "Restore Snapshot"
                          : "Download & Restore"}
                    </button>
                  ) : lb && cb ? (
                    <>
                      <button
                        type="button"
                        disabled={busyBackup}
                        onClick={() =>
                          void handleDeleteBackupAction(lb, cb, "local")
                        }
                        title="Delete local .zip file while keeping the Cloud backup"
                      >
                        Remove Local Copy
                      </button>
                      <button
                        type="button"
                        disabled={busyBackup}
                        onClick={() =>
                          void handleDeleteBackupAction(lb, cb, "cloud")
                        }
                        title="Remove from LiteForge Cloud while keeping the local .zip file"
                      >
                        Remove from Cloud
                      </button>
                      <button
                        type="button"
                        className="danger"
                        disabled={busyBackup}
                        onClick={() =>
                          void handleDeleteBackupAction(lb, cb, "both")
                        }
                      >
                        {busyBackup ? "Deleting..." : "Delete Everywhere"}
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className="danger"
                      disabled={busyBackup}
                      onClick={() =>
                        void handleDeleteBackupAction(
                          lb,
                          cb,
                          cb ? "cloud" : "local",
                        )
                      }
                    >
                      {busyBackup
                        ? "Deleting..."
                        : cb
                          ? "Delete from Cloud"
                          : "Delete Snapshot"}
                    </button>
                  )}
                </div>
              </div>
            </div>
          );
        })()}

      {candleItem && (
        <div
          className="modal-backdrop"
          onClick={() => {
            setCandleItem(null);
            setCandleData(null);
          }}
        >
          <div
            className="modal"
            style={{ maxWidth: "740px", width: "92vw" }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-head">
              <div>
                <h3 style={{ margin: 0 }}>{candleItem.name}</h3>
                <div className="meta" style={{ marginTop: "2px" }}>
                  #{candleItem.itemId} • {candleItem.category}
                  {candleData && (
                    <>
                      {" "}
                      •{" "}
                      <span
                        className={`pill ${candleData.source === "community" ? "ok" : ""}`}
                        style={{ marginLeft: "4px" }}
                      >
                        {candleData.source === "community"
                          ? "Community History"
                          : "Local Scan"}
                      </span>
                    </>
                  )}
                </div>
              </div>
              <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
                <div className="segmented">
                  {[14, 30, 90].map((d) => (
                    <button
                      key={d}
                      type="button"
                      className={`seg-btn ${candleDays === d ? "active" : ""}`}
                      onClick={() => void openItemCandles(candleItem, d)}
                    >
                      {d}d
                    </button>
                  ))}
                </div>
                <button
                  className="modal-close"
                  onClick={() => {
                    setCandleItem(null);
                    setCandleData(null);
                  }}
                >
                  ✕
                </button>
              </div>
            </div>

            <div style={{ padding: "6px 0 12px" }}>
              {loadingCandles ? (
                <div
                  className="meta"
                  style={{ padding: "48px 16px", textAlign: "center" }}
                >
                  Loading daily candlestick history...
                </div>
              ) : (
                <CandlestickChart candles={candleData?.candles ?? []} />
              )}
            </div>

            <div className="modal-footer">
              <span className="meta">
                Green = price rose • Red = price fell • Thin lines = daily high
                &amp; low
              </span>
              <div className="spacer" />
              <button
                onClick={() => {
                  setCandleItem(null);
                  setCandleData(null);
                }}
              >
                Close
              </button>
            </div>
          </div>
        </div>
      )}

      {showNewListModal && (
        <div
          className="modal-backdrop"
          onClick={() => setShowNewListModal(false)}
        >
          <div
            className="modal"
            style={{ maxWidth: "420px" }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-head">
              <h3>{renamingListId ? "Rename Market List" : "New Market List"}</h3>
              <button
                className="modal-close"
                onClick={() => setShowNewListModal(false)}
              >
                ✕
              </button>
            </div>
            <form
              onSubmit={(e) => {
                e.preventDefault();
                void handleSaveMarketListName();
              }}
            >
              <div className="field">
                <label>List Name</label>
                <input
                  type="text"
                  autoFocus
                  placeholder="e.g. Naxx Prep, Flipping, Enchanting Mats"
                  value={newListName}
                  onChange={(e) => setNewListName(e.currentTarget.value)}
                />
              </div>
              <div className="modal-footer">
                <div className="spacer" />
                <button
                  type="button"
                  onClick={() => setShowNewListModal(false)}
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  className="primary"
                  disabled={!newListName.trim()}
                >
                  {renamingListId ? "Save Name" : "Create List"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {showAddItemModal && (
        <div
          className="modal-backdrop"
          onClick={() => setShowAddItemModal(false)}
        >
          <div
            className="modal"
            style={{ maxWidth: "520px" }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-head">
              <h3>
                Add Item to{" "}
                {(config?.customMarketLists ?? []).find(
                  (l) => l.id === activeMarketListId,
                )?.name ??
                  (activeMarketListId === "watchlist"
                    ? "Watchlist"
                    : "Staples")}
              </h3>
              <button
                className="modal-close"
                onClick={() => setShowAddItemModal(false)}
              >
                ✕
              </button>
            </div>

            <form
              className="search-row"
              style={{ marginBottom: "10px" }}
              onSubmit={(e) => void handleResolveAndAddItem(e)}
            >
              <div className="search-input-box">
                <SearchIcon />
                <input
                  type="text"
                  autoFocus
                  placeholder="Search Classic items, or paste Item ID / Wowhead URL..."
                  value={addItemInput}
                  onChange={(e) => {
                    setAddItemInput(e.currentTarget.value);
                    setAddItemErr(null);
                  }}
                />
              </div>
              <button
                type="submit"
                className="primary"
                disabled={resolvingItem || !addItemInput.trim()}
              >
                {resolvingItem ? "Looking up..." : "Add"}
              </button>
            </form>

            {addItemErr && (
              <div className="banner error" style={{ marginBottom: "10px" }}>
                <span>{addItemErr}</span>
              </div>
            )}

            <div
              className="pack-addon-list"
              style={{ maxHeight: "300px", overflowY: "auto" }}
            >
              {(() => {
                const q = addItemInput.trim().toLowerCase();
                const matches = marketCatalog
                  .filter(
                    (it) =>
                      !q ||
                      it.name.toLowerCase().includes(q) ||
                      String(it.itemId).includes(q) ||
                      (it.category ?? "").toLowerCase().includes(q),
                  )
                  .slice(0, 40);
                if (matches.length === 0) {
                  return (
                    <div
                      className="meta"
                      style={{ padding: "14px", textAlign: "center" }}
                    >
                      Not in quick catalog — enter its numeric Item ID (e.g.{" "}
                      <code>14551</code>) or paste a Wowhead link and press{" "}
                      <strong>Add</strong> to resolve any item.
                    </div>
                  );
                }
                return matches.map((it) => (
                  <div
                    className="pack-addon-row"
                    key={it.itemId}
                    onClick={() => void handleAddItemToActiveList(it)}
                  >
                    <span>{it.name}</span>
                    <span className="meta">#{it.itemId}</span>
                    <span className="pack-addon-role">{it.category ?? ""}</span>
                  </div>
                ));
              })()}
            </div>

            <div className="modal-footer">
              <span className="meta">
                Tip: paste any Wowhead Classic URL to track any item on the AH
              </span>
              <div className="spacer" />
              <button onClick={() => setShowAddItemModal(false)}>Done</button>
            </div>
          </div>
        </div>
      )}

      {detailTarget && (
        <div
          className="modal-backdrop"
          onClick={() => {
            setDetailTarget(null);
            setDetailData(null);
          }}
        >
          <div className="detail-modal" onClick={(e) => e.stopPropagation()}>
            <button
              type="button"
              className="modal-close-btn"
              onClick={() => {
                setDetailTarget(null);
                setDetailData(null);
              }}
              title="Close (Esc)"
              aria-label="Close"
            >
              ✕
            </button>
            <div className="detail-header">
              {detailTarget.thumbnailUrl ? (
                <img className="thumb" src={detailTarget.thumbnailUrl} alt="" />
              ) : (
                <div className="thumb-placeholder">
                  {detailTarget.name.slice(0, 2).toUpperCase()}
                </div>
              )}
              <div className="info">
                <div className="title-line">
                  <strong
                    style={{ fontSize: "18px", fontFamily: "var(--font-display)" }}
                  >
                    {detailTarget.name}
                  </strong>
                  <span className="pill">
                    {providerLabel(detailTarget.provider)}
                  </span>
                  {detailTarget.downloadCount > 0 && (
                    <span className="meta">
                      {formatDownloads(detailTarget.downloadCount)} downloads
                    </span>
                  )}
                </div>
                <div className="meta">
                  {detailTarget.author ? `by ${detailTarget.author}` : ""}
                  {(detailData?.latestVersion ?? detailTarget.latestVersion)
                    ? ` • Latest: ${detailData?.latestVersion ?? detailTarget.latestVersion}`
                    : ""}
                  {(detailData?.lastUpdated ?? detailTarget.lastUpdated)
                    ? ` • Updated ${formatUpdated(detailData?.lastUpdated ?? detailTarget.lastUpdated)}`
                    : ""}
                </div>
              </div>
            </div>

            <div className="detail-tabs">
              <button
                type="button"
                className={`detail-tab ${detailTab === "description" ? "active" : ""}`}
                onClick={() => setDetailTab("description")}
              >
                Description
              </button>
              <button
                type="button"
                className={`detail-tab ${detailTab === "gallery" ? "active" : ""}`}
                onClick={() => setDetailTab("gallery")}
              >
                <span>Gallery</span>
                {detailShots.length > 0 && (
                  <span className="tab-count">{detailShots.length}</span>
                )}
              </button>
              <button
                type="button"
                className={`detail-tab ${detailTab === "files" ? "active" : ""}`}
                onClick={() => setDetailTab("files")}
              >
                <span>Files</span>
                {detailFiles.length > 0 && (
                  <span className="tab-count">{detailFiles.length}</span>
                )}
              </button>
              <button
                type="button"
                className={`detail-tab ${detailTab === "changelog" ? "active" : ""}`}
                onClick={() => {
                  setDetailTab("changelog");
                  if (detailChangelog == null && !loadingChangelog) {
                    void loadChangelog(
                      detailTarget,
                      detailData?.latestFileId ?? detailTarget.latestFileId,
                    );
                  }
                }}
              >
                Changelog
              </button>
            </div>

            <div className="detail-tab-body">
              {detailTab === "description" ? (
                <>
                  {(detailCategories.length > 0 ||
                    detailGameVersions.length > 0) && (
                    <div className="detail-meta-tags">
                      {detailCategories.map((c) => (
                        <span className="pill" key={c}>
                          {c}
                        </span>
                      ))}
                      {detailGameVersions.slice(0, 6).map((gv) => (
                        <span className="pill ok" key={gv}>
                          {gv}
                        </span>
                      ))}
                    </div>
                  )}
                  {loadingDetail ? (
                    <div className="detail-desc">
                      Loading full description &amp; files...
                    </div>
                  ) : (
                    <div
                      className="detail-desc"
                      onClick={handleRichTextClick}
                      dangerouslySetInnerHTML={{
                        __html:
                          detailHtml || "<p>No description provided.</p>",
                      }}
                    />
                  )}
                </>
              ) : detailTab === "gallery" ? (
                detailShots.length === 0 ? (
                  <div className="detail-empty-tab">
                    {loadingDetail
                      ? "Loading screenshots..."
                      : "No screenshots provided for this addon."}
                  </div>
                ) : (
                  <div className="detail-gallery">
                    <div className="detail-hero">
                      <img
                        src={detailShots[activeShot]?.url ?? detailShots[0].url}
                        alt={detailShots[activeShot]?.title ?? ""}
                      />
                    </div>
                    {detailShots[activeShot]?.title && (
                      <div className="detail-caption">
                        {detailShots[activeShot].title}
                      </div>
                    )}
                    {detailShots.length > 1 && (
                      <div className="detail-thumbs">
                        {detailShots.map((s, i) => (
                          <img
                            key={s.url}
                            src={s.thumbnailUrl}
                            alt={s.title}
                            className={i === activeShot ? "active" : ""}
                            onClick={() => setActiveShot(i)}
                          />
                        ))}
                      </div>
                    )}
                  </div>
                )
              ) : detailTab === "changelog" ? (
                loadingChangelog ? (
                  <div className="detail-empty-tab">Loading release changelog...</div>
                ) : (
                  <div
                    className="detail-desc"
                    onClick={handleRichTextClick}
                    dangerouslySetInnerHTML={{
                      __html:
                        changelogHtml ||
                        "<p>No changelog provided for this release.</p>",
                    }}
                  />
                )
              ) : loadingDetail ? (
                <div className="detail-empty-tab">Loading compatible files...</div>
              ) : detailFiles.length === 0 ? (
                <div className="detail-empty-tab">
                  No individual file versions listed for this source. Use the
                  Install button below to install the latest release.
                </div>
              ) : (
                <div className="detail-files">
                  {detailFiles.map((file) => {
                    const fileKey = `${detailTarget.provider}:${detailTarget.externalId}:${file.fileId}`;
                    const mainKey = `${detailTarget.provider}:${detailTarget.externalId}`;
                    const isBusy = !!busyIds[fileKey] || !!busyIds[mainKey];
                    return (
                      <div className="detail-file-row" key={file.fileId}>
                        <div className="detail-file-info">
                          <div className="detail-file-name">
                            {file.displayName}
                          </div>
                          <div className="detail-meta-tags">
                            <span
                              className={`pill ${
                                file.releaseType === "release"
                                  ? "ok"
                                  : file.releaseType === "beta"
                                    ? "gold"
                                    : "warn"
                              }`}
                            >
                              {file.releaseType === "release"
                                ? "Release"
                                : file.releaseType === "beta"
                                  ? "Beta"
                                  : "Alpha"}
                            </span>
                            {file.gameVersion && (
                              <span className="pill">{file.gameVersion}</span>
                            )}
                          </div>
                        </div>
                        <button
                          type="button"
                          disabled={isBusy}
                          onClick={() =>
                            handleInstall(
                              detailTarget.provider,
                              detailTarget.externalId,
                              file.fileId,
                              fileKey,
                            )
                          }
                        >
                          {busyIds[fileKey] ? "Installing..." : "Install"}
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>

            <div className="modal-footer">
              <div className="spacer" />
              <button
                onClick={() => {
                  setDetailTarget(null);
                  setDetailData(null);
                }}
              >
                Close
              </button>
              <button
                className="primary"
                disabled={
                  !!busyIds[
                    `${detailTarget.provider}:${detailTarget.externalId}`
                  ]
                }
                onClick={() =>
                  handleInstall(
                    detailTarget.provider,
                    detailTarget.externalId,
                    detailData?.latestFileId ?? detailTarget.latestFileId,
                    `${detailTarget.provider}:${detailTarget.externalId}`,
                  )
                }
              >
                {busyIds[`${detailTarget.provider}:${detailTarget.externalId}`]
                  ? "Installing..."
                  : detailTarget.installed
                    ? "Reinstall"
                    : "Install"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Blizzard Battle.net OAuth Account Modal */}
      {showBnetLoginModal && (
        <div
          className="modal-backdrop"
          onClick={() => {
            setShowBnetLoginModal(false);
            if (bnetOAuthPending) {
              void api.cancelBnetOAuthLogin().catch(() => {});
              setBnetOAuthPending(null);
            }
          }}
        >
          <div
            className="modal"
            style={{ maxWidth: "460px", width: "92vw" }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-head">
              <div className="title-line">
                <UserIcon />
                <h3 style={{ margin: 0 }}>Blizzard Battle.net Account</h3>
              </div>
              <button
                className="modal-close"
                onClick={() => {
                  setShowBnetLoginModal(false);
                  if (bnetOAuthPending) {
                    void api.cancelBnetOAuthLogin().catch(() => {});
                    setBnetOAuthPending(null);
                  }
                }}
              >
                ✕
              </button>
            </div>

            {authStatus?.loggedIn && authStatus.user ? (
              <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
                <div className="bnet-account-card">
                  <div>
                    <div className="bnet-battletag">{authStatus.user.battletag}</div>
                    <div className="meta">
                      Connected to <code>{authStatus.serverUrl}</code>
                    </div>
                  </div>
                </div>
                <p className="meta" style={{ margin: 0, lineHeight: 1.5 }}>
                  Your synced Character Armory profiles, private Cloud WTF
                  Backups, Leveling Packs, Addon Packs, Combat Logs, and Auction
                  House market uploads are linked to{" "}
                  <strong>{authStatus.user.battletag}</strong> across Desktop
                  and Web.
                </p>
                <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
                  <button
                    type="button"
                    onClick={() => {
                      setShowBnetLoginModal(false);
                      setDesktopArmoryState({ mode: "hub" });
                      setPageView("armory");
                    }}
                  >
                    <UserIcon />
                    <span>My Character Armory</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setShowBnetLoginModal(false);
                      setDesktopArmoryState({ mode: "planner", seed: null });
                      setPageView("armory");
                    }}
                  >
                    <span>Gear &amp; Talent Planner</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setShowBnetLoginModal(false);
                      setBackupsTab("snapshots");
                      setPageView("backups");
                      if (activeClient) void refreshBackups(activeClient);
                    }}
                  >
                    <CloudIcon />
                    <span>Cloud WTF Backups</span>
                  </button>
                </div>
                <div className="modal-footer">
                  <button
                    className="danger"
                    onClick={() => void handleLogoutBnet()}
                  >
                    Sign Out
                  </button>
                  <div className="spacer" />
                  <button
                    type="button"
                    onClick={async () => {
                      const url = await api
                        .getAuthenticatedWebUrl("/")
                        .catch(
                          () =>
                            authStatus.serverUrl ||
                            "https://lite-forge.app",
                        );
                      await api.openExternal(url);
                    }}
                  >
                    <ExternalLinkIcon />
                    <span>Open Web App</span>
                  </button>
                  <button onClick={() => setShowBnetLoginModal(false)}>
                    Done
                  </button>
                </div>
              </div>
            ) : (
              <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
                <p className="meta" style={{ margin: 0, lineHeight: 1.5 }}>
                  Sign in via the LiteForge server page with Blizzard Battle.net
                  to link your BattleTag across <strong>Leveling Packs</strong>,{" "}
                  <strong>Addon Packs</strong>, <strong>Market Uploads</strong>,
                  and <strong>Combat Logs</strong>. Your browser will return to
                  LiteForge automatically.
                </p>

                {bnetError && (
                  <div className="banner error" style={{ margin: 0 }}>
                    <span>{bnetError}</span>
                  </div>
                )}

                {bnetOAuthPending ? (
                  <div className="bnet-pending-box">
                    <div style={{ fontWeight: 600, fontSize: "13px" }}>
                      Waiting for Battle.net sign-in in your browser...
                    </div>
                    <div className="meta">
                      Complete sign-in on the LiteForge login page and it will
                      redirect straight back to LiteForge (
                      <code>{bnetOAuthPending.callbackUrl}</code>).
                    </div>
                    <div style={{ display: "flex", gap: "8px", marginTop: "6px" }}>
                      <button
                        type="button"
                        onClick={() =>
                          api.openExternal(bnetOAuthPending.authorizeUrl)
                        }
                      >
                        <ExternalLinkIcon />
                        <span>Re-open Login Page</span>
                      </button>
                      <button
                        type="button"
                        className="ghost"
                        onClick={() => {
                          void api.cancelBnetOAuthLogin().catch(() => {});
                          setBnetOAuthPending(null);
                        }}
                      >
                        Cancel
                      </button>
                    </div>
                  </div>
                ) : (
                  <div className="modal-footer">
                    <div className="spacer" />
                    <button
                      type="button"
                      onClick={() => setShowBnetLoginModal(false)}
                    >
                      Cancel
                    </button>
                    <button
                      type="button"
                      className="primary"
                      disabled={bnetStarting}
                      onClick={() => void handleStartBnetLogin()}
                    >
                      <UserIcon />
                      <span>
                        {bnetStarting
                          ? "Opening Login Page..."
                          : "Sign in with Battle.net"}
                      </span>
                    </button>
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      )}

      {/* Publish Addon Pack to Community Server Modal */}
      {publishAddonDraft && (
        <div
          className="modal-backdrop"
          onClick={() => setPublishAddonDraft(null)}
        >
          <div
            className="modal"
            style={{ maxWidth: "520px", width: "92vw" }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-head">
              <div>
                <h3 style={{ margin: 0 }}>
                  {publishAddonDraft.serverPackId
                    ? "Update Addon Pack on Server"
                    : "Upload Addon Pack to Server"}
                </h3>
                <div className="meta" style={{ marginTop: "2px" }}>
                  Your BattleTag is never shown publicly on uploaded packs •{" "}
                  {plural(publishAddonDraft.addons.length, "addon")}
                </div>
              </div>
              <button
                className="modal-close"
                onClick={() => setPublishAddonDraft(null)}
              >
                ✕
              </button>
            </div>

            <form onSubmit={(e) => void handlePublishAddonPackSubmit(e)}>
              <div className="field">
                <label>Pack Name</label>
                <input
                  type="text"
                  required
                  value={publishAddonDraft.name}
                  onChange={(e) =>
                    setPublishAddonDraft({
                      ...publishAddonDraft,
                      name: e.currentTarget.value,
                    })
                  }
                />
              </div>
              <div className="field">
                <label>Short Tagline</label>
                <input
                  type="text"
                  placeholder="e.g. Clean WoW Forever raid & leveling UI essentials"
                  value={publishAddonDraft.tagline}
                  onChange={(e) =>
                    setPublishAddonDraft({
                      ...publishAddonDraft,
                      tagline: e.currentTarget.value,
                    })
                  }
                />
              </div>
              <div className="field">
                <label>Description / Setup Notes (optional)</label>
                <textarea
                  rows={3}
                  placeholder="Optional notes on included addons, slash commands, or intended role..."
                  value={publishAddonDraft.description}
                  onChange={(e) =>
                    setPublishAddonDraft({
                      ...publishAddonDraft,
                      description: e.currentTarget.value,
                    })
                  }
                />
              </div>
              <div style={{ display: "grid", gridTemplateColumns: "140px 1fr", gap: "10px" }}>
                <div className="field">
                  <label>Version</label>
                  <input
                    type="text"
                    placeholder="1.0.0"
                    value={publishAddonDraft.version}
                    onChange={(e) =>
                      setPublishAddonDraft({
                        ...publishAddonDraft,
                        version: e.currentTarget.value,
                      })
                    }
                  />
                </div>
                <div className="field">
                  <label>Tags (comma-separated)</label>
                  <input
                    type="text"
                    placeholder="raiding, leveling, forever, minimal"
                    value={publishAddonDraft.tagsInput}
                    onChange={(e) =>
                      setPublishAddonDraft({
                        ...publishAddonDraft,
                        tagsInput: e.currentTarget.value,
                      })
                    }
                  />
                </div>
              </div>

              <div className="modal-footer">
                <div className="spacer" />
                <button
                  type="button"
                  onClick={() => setPublishAddonDraft(null)}
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  className="primary"
                  disabled={
                    publishingAddonPack || !publishAddonDraft.name.trim()
                  }
                >
                  <UploadIcon />
                  <span>
                    {publishingAddonPack
                      ? "Uploading..."
                      : publishAddonDraft.serverPackId
                        ? "Push Pack Update"
                        : "Upload Pack"}
                  </span>
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
}
