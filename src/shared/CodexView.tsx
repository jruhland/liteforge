import { useEffect, useMemo, useRef, useState } from "react";
import {
  CopyIcon,
  GlobeIcon,
  GridIcon,
  ListIcon,
  RefreshIcon,
  SearchIcon,
  ShareIcon,
  UploadIcon,
  UserIcon,
} from "../icons";
import { CandlestickChart, CopperPrice } from "../marketHelpers";
import type { OhlcCandle } from "../types";
import { CodexCommentsSection, hashZoneEntityId } from "./CodexComments";
import {
  CodexItemListSaveCard,
  CodexLandingLists,
  CodexListFilterPanel,
} from "./CodexListMarketPanel";
import { resolveRelatedGuides, type CodexGuideMatchInput } from "./guideLinks";
import {
  DEFAULT_GAME_REGION,
  DEFAULT_MARKET_DAYS,
  getClientMarketDays,
  MARKET_DAYS_OPTIONS,
  setClientMarketDays,
  type GameRegion,
  type MarketDays,
} from "./preferences";
import {
  DEFAULT_SERVER_BASE,
  isTauriDesktop,
  loadWebAuthSession,
  sharedClient,
  resolveApiBase,
} from "./client";
import {
  buildCodexPath,
  getFlavorInfo,
  normalizeGameFlavor,
} from "./flavors";
import type {
  CodexAreaDetail,
  CodexAreaSummary,
  CodexEntityKind,
  CodexFactionEntry,
  CodexItemDetail,
  CodexNpcDetail,
  CodexObjectDetail,
  CodexQuestDetail,
  CodexSearchHit,
  CodexSpellDetail,
  CodexStats,
  CodexSyncSummary,
  CodexZoneMapPin,
  CodexZoneOverview,
  CodexZoneSummary,
  SharedAuthUser,
} from "./types";
import {
  CrowdsourcedBadge,
  FactionBadge,
  ForeverCustomBadge,
  qualityHex,
  SpellTooltipCard,
  WowTooltipCard,
  ZoneMapPinCard,
} from "./ui";
import {
  primeCachedCodexItem,
  WowItemTrigger,
  WowSpellTrigger,
} from "./WowTooltip";
import { CodexAreaDetailView } from "./CodexAreaDetailView";
import { CodexGraphTabs } from "./CodexGraphTabs";
import { CodexUpgradeCard } from "./CodexUpgradeCard";
import { MultiZoneSpawnMap } from "./MultiZoneSpawnMap";
import { ZoneMinimap } from "./ZoneMinimap";

export interface SelectedCodexEntity {
  kind: "item" | "spell" | "quest" | "npc" | "object" | "area";
  id: number;
}

function RelatedGuidesStrip(input: CodexGuideMatchInput) {
  const staticLinks = useMemo(
    () => resolveRelatedGuides(input),
    [input.flavor, input.kind, input.id, input.name, input.classHint, (input.zoneNames || []).join("|"), (input.npcNames || []).join("|")],
  );
  const [communityLinks, setCommunityLinks] = useState<
    Array<{ id: string; title: string; subtitle: string; category: string; href: string; reason: string }>
  >([]);

  useEffect(() => {
    if (!input.id || input.id <= 0 || input.kind === "all") {
      setCommunityLinks([]);
      return;
    }
    let cancelled = false;
    sharedClient
      .listGuidesForEntity({
        flavor: input.flavor,
        kind: input.kind,
        id: input.id,
      })
      .then((res) => {
        if (cancelled) return;
        const flSlug = input.flavor === "forever" ? "forever" : input.flavor;
        const mapped = (res.guides || []).map((g) => ({
          id: `comm:${g.slug}`,
          title: g.title,
          subtitle: g.summary || `by ${g.authorName}`,
          category: g.visibility === "guild" ? "Guild" : g.visibility === "private" ? "Private" : g.category,
          href: `/${flSlug}/guides?tab=community&guide=${encodeURIComponent(g.slug)}`,
          reason: `Linked from community guide by ${g.authorName}`,
        }));
        setCommunityLinks(mapped);
      })
      .catch(() => {
        if (!cancelled) setCommunityLinks([]);
      });
    return () => {
      cancelled = true;
    };
  }, [input.flavor, input.kind, input.id]);

  const links = [...communityLinks, ...staticLinks];
  if (links.length === 0) return null;
  return (
    <div className="lf-codex-section" style={{ marginTop: 14 }}>
      <h3 style={{ marginBottom: 8 }}>Related Guides</h3>
      <div className="lf-crafter-grid">
        {links.map((g) => (
          <a
            key={g.id}
            href={g.href}
            className="lf-crafter-card"
            style={{ textDecoration: "none" }}
            title={g.reason}
          >
            <div className="lf-crafter-card-top">
              <strong>{g.title}</strong>
              <span className="lf-crafter-skill">
                {g.category === "raid" ? "Raid" : g.category === "dungeon" ? "Dungeon" : g.category === "class" ? "Class" : g.category}
              </span>
            </div>
            <div className="lf-crafter-card-sub">
              <span>{g.subtitle}</span>
            </div>
          </a>
        ))}
      </div>
    </div>
  );
}

function DropConfidenceBadge(_props: {
  label?: string;
  ciLow?: number | null;
  ciHigh?: number | null;
  samples: number;
}) {
  return null;
}

function QuestOnlyDropBadge() {
  return (
    <span
      className="lf-quest-only-pill"
      title="Quest-only item — drop rate is measured strictly against on-quest kills/opens so non-quest kills do not dilute it."
    >
      Quest Only
    </span>
  );
}

function buildWayMacroString(
  entityName: string,
  fallbackZone: string,
  spawns: Array<{ zoneName?: string; x: number; y: number }>,
): string {
  const valid = spawns
    .filter((s) => s.x > 0 && s.y > 0)
    .slice(0, 6);
  if (valid.length === 0) return "";
  return valid
    .map((s) => {
      const z = (s.zoneName || fallbackZone || "").trim();
      return z
        ? `/way ${z} ${s.x.toFixed(1)} ${s.y.toFixed(1)} ${entityName}`
        : `/way ${s.x.toFixed(1)} ${s.y.toFixed(1)} ${entityName}`;
    })
    .join("\n");
}

export interface CodexSsrInitialData {
  flavor: string;
  stats?: CodexStats | null;
  zones?: CodexZoneSummary[];
  results?: CodexSearchHit[];
  itemDetail?: CodexItemDetail | null;
  spellDetail?: CodexSpellDetail | null;
  questDetail?: CodexQuestDetail | null;
  npcDetail?: CodexNpcDetail | null;
  objectDetail?: CodexObjectDetail | null;
  areaDetail?: CodexAreaDetail | null;
  detailError?: string | null;
}

export interface CodexViewProps {
  defaultFlavor?: string;
  initialQuery?: string;
  initialKind?: CodexEntityKind;
  initialIncludeUnverified?: boolean;
  onToggleIncludeUnverified?: (next: boolean) => void;
  /** Rich cards vs simple list view for search results and saved lists. */
  viewMode?: "cards" | "list";
  onViewModeChange?: (next: "cards" | "list") => void;
  /** Saved Codex list ID acting as a saved filter with live AH market data. */
  activeListId?: string | null;
  onSelectList?: (listId: string | null) => void;
  activeRegion?: GameRegion;
  marketDays?: MarketDays;
  initialRealm?: string;
  onChangeMarketDays?: (days: MarketDays) => void;
  onChangeMarketRealm?: (realm: string) => void;
  /** When true (Web routes), rely on the single global top-bar Omnibar instead of rendering a duplicate Codex search bar. */
  useGlobalSearchBar?: boolean;
  onFocusGlobalSearch?: (prefill?: string) => void;
  onSearchQueryChange?: (q: string, kind?: CodexEntityKind) => void;
  initialData?: CodexSsrInitialData;
  /** Passed on Desktop so passive LiteForgeCompanionDB.codex observations sync automatically. */
  activeDesktopClient?: unknown | null;
  companionInstalled?: boolean;
  externalSyncSummary?: CodexSyncSummary | null;
  onInstallCompanion?: () => void;
  onOpenCompanionHub?: () => void;
  authUser?: SharedAuthUser | null;
  onRequestLogin?: (afterLogin?: () => void) => void;
  selectedEntity?: SelectedCodexEntity | null;
  onSelectEntity?: (entity: SelectedCodexEntity | null) => void;
  onJumpToMarket?: (itemName: string, itemId?: number) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

export function CodexView(props: CodexViewProps) {
  const [flavor, setFlavor] = useState<string>(() =>
    normalizeGameFlavor(props.defaultFlavor || "forever"),
  );
  const [query, setQuery] = useState(props.initialQuery || "");

  useEffect(() => {
    if (props.initialQuery !== undefined) {
      setQuery(props.initialQuery);
    }
  }, [props.initialQuery]);
  const [kindFilter, setKindFilter] = useState<CodexEntityKind>(
    props.initialKind ?? "all",
  );
  const [includeUnverified, setIncludeUnverified] = useState<boolean>(
    props.initialIncludeUnverified ?? true,
  );
  useEffect(() => {
    if (props.initialIncludeUnverified !== undefined) {
      setIncludeUnverified(Boolean(props.initialIncludeUnverified));
    }
  }, [props.initialIncludeUnverified]);
  const handleToggleIncludeUnverified = (next: boolean) => {
    setIncludeUnverified(next);
    props.onToggleIncludeUnverified?.(next);
  };
  const [internalViewMode, setInternalViewMode] = useState<"cards" | "list">(
    props.viewMode ?? "list",
  );
  const viewMode: "cards" | "list" = props.viewMode ?? internalViewMode;
  useEffect(() => {
    if (props.viewMode) setInternalViewMode(props.viewMode);
  }, [props.viewMode]);
  const handleChangeViewMode = (next: "cards" | "list") => {
    setInternalViewMode(next);
    props.onViewModeChange?.(next);
  };

  const [internalListId, setInternalListId] = useState<string | null>(
    props.activeListId ?? null,
  );
  const activeListId =
    props.activeListId !== undefined ? props.activeListId : internalListId;
  useEffect(() => {
    if (props.activeListId !== undefined) {
      setInternalListId(props.activeListId ?? null);
    }
  }, [props.activeListId]);
  const handleSelectList = (next: string | null) => {
    setInternalListId(next);
    props.onSelectList?.(next);
  };

  const [internalMarketDays, setInternalMarketDays] = useState<MarketDays>(
    () => props.marketDays ?? getClientMarketDays() ?? DEFAULT_MARKET_DAYS,
  );
  const effectiveMarketDays: MarketDays =
    props.marketDays ?? internalMarketDays;
  useEffect(() => {
    if (props.marketDays) setInternalMarketDays(props.marketDays);
  }, [props.marketDays]);
  const handleChangeMarketDays = (next: MarketDays) => {
    setInternalMarketDays(next);
    setClientMarketDays(next);
    props.onChangeMarketDays?.(next);
  };

  const effectiveRegion: GameRegion =
    props.activeRegion ?? DEFAULT_GAME_REGION;

  const [codexUiConfig, setCodexUiConfig] = useState<{
    quickSearches: Array<{ label: string; q: string; kind: CodexEntityKind }>;
    categories: Array<{ kind: CodexEntityKind; label: string; desc: string }>;
  } | null>(null);

  useEffect(() => {
    let cancelled = false;
    void fetch(
      `${resolveApiBase()}/api/v1/config/codex?flavor=${encodeURIComponent(flavor)}`,
    )
      .then((r) => (r.ok ? r.json() : null))
      .then(
        (
          d: {
            quickSearches?: Array<{ label: string; q: string; kind: CodexEntityKind }>;
            categories?: Array<{ kind: CodexEntityKind; label: string; desc: string }>;
          } | null,
        ) => {
          if (!cancelled && d) {
            setCodexUiConfig({
              quickSearches: Array.isArray(d.quickSearches) ? d.quickSearches : [],
              categories: Array.isArray(d.categories) ? d.categories : [],
            });
          }
        },
      )
      .catch(() => {
        if (!cancelled) setCodexUiConfig(null);
      });
    return () => {
      cancelled = true;
    };
  }, [flavor]);

  const [factionsMode, setFactionsMode] = useState(false);
  const [factions, setFactions] = useState<CodexFactionEntry[]>([]);
  const [factionsLoading, setFactionsLoading] = useState(false);
  const [areasList, setAreasList] = useState<CodexAreaSummary[]>([]);
  const [areasLoading, setAreasLoading] = useState(false);

  useEffect(() => {
    if (kindFilter !== "area" || factionsMode) return;
    let cancelled = false;
    setAreasLoading(true);
    const targetFlavor = flavor === "all" ? "forever" : flavor;
    sharedClient
      .listCodexAreas({ flavor: targetFlavor, q: query, limit: 200 })
      .then((res) => {
        if (!cancelled) setAreasList(res.areas || []);
      })
      .catch(() => {
        if (!cancelled) setAreasList([]);
      })
      .finally(() => {
        if (!cancelled) setAreasLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [kindFilter, factionsMode, flavor, query]);

  useEffect(() => {
    if (!factionsMode) return;
    let cancelled = false;
    setFactionsLoading(true);
    sharedClient
      .listCodexFactions({ flavor, q: query, limit: 150 })
      .then((res) => {
        if (!cancelled) setFactions(res.factions || []);
      })
      .catch(() => {
        if (!cancelled) setFactions([]);
      })
      .finally(() => {
        if (!cancelled) setFactionsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [factionsMode, flavor, query]);

  useEffect(() => {
    if (props.initialKind) {
      setKindFilter(props.initialKind);
    }
  }, [props.initialKind]);
  const [lootSort, setLootSort] = useState<"drop" | "value" | "quality" | "name">("drop");
  const [compareItems, setCompareItems] = useState<CodexItemDetail[]>([]);
  const [compareOpen, setCompareOpen] = useState(false);

  const toggleCompareItem = (it: CodexItemDetail) => {
    setCompareItems((prev) => {
      if (prev.some((x) => x.id === it.id)) {
        return prev.filter((x) => x.id !== it.id);
      }
      const next = [...prev, it].slice(-3);
      return next;
    });
    setCompareOpen(true);
  };
  const [zoneFilter, setZoneFilter] = useState("");
  const [zoneOverview, setZoneOverview] = useState<CodexZoneOverview | null>(
    null,
  );
  const [zones, setZones] = useState<CodexZoneSummary[]>(
    () => props.initialData?.zones ?? [],
  );
  const [results, setResults] = useState<CodexSearchHit[]>(
    () => props.initialData?.results ?? [],
  );
  const [loadingList, setLoadingList] = useState(false);
  const [syncingDesktop, setSyncingDesktop] = useState(false);
  const [syncState, setSyncState] = useState<CodexSyncSummary | null>(null);

  const effectiveUser =
    props.authUser !== undefined
      ? props.authUser
      : loadWebAuthSession()?.user ?? null;

  const pendingLocalCount =
    (syncState?.pendingItems ?? 0) +
    (syncState?.pendingQuests ?? 0) +
    (syncState?.pendingNpcs ?? 0) +
    (syncState?.pendingObjects ?? 0) +
    (syncState?.pendingSpells ?? 0);

  const [internalSelected, setInternalSelected] =
    useState<SelectedCodexEntity | null>(props.selectedEntity ?? null);
  const selected =
    props.selectedEntity !== undefined ? props.selectedEntity : internalSelected;

  const [loadingDetail, setLoadingDetail] = useState(false);
  const [detailError, setDetailError] = useState<string | null>(
    () => props.initialData?.detailError ?? null,
  );
  const [itemDetail, setItemDetail] = useState<CodexItemDetail | null>(
    () => props.initialData?.itemDetail ?? null,
  );
  const [spellDetail, setSpellDetail] = useState<CodexSpellDetail | null>(
    () => props.initialData?.spellDetail ?? null,
  );
  const [questDetail, setQuestDetail] = useState<CodexQuestDetail | null>(
    () => props.initialData?.questDetail ?? null,
  );
  const [npcDetail, setNpcDetail] = useState<CodexNpcDetail | null>(
    () => props.initialData?.npcDetail ?? null,
  );
  const [objectDetail, setObjectDetail] = useState<CodexObjectDetail | null>(
    () => props.initialData?.objectDetail ?? null,
  );
  const [areaDetail, setAreaDetail] = useState<CodexAreaDetail | null>(
    () => props.initialData?.areaDetail ?? null,
  );

  const autoSyncedKeyRef = useRef<string>("");
  const searchInputRef = useRef<HTMLInputElement | null>(null);

  function notify(msg: string, isErr = false) {
    props.showToast?.(msg, isErr);
  }

  function selectEntity(next: SelectedCodexEntity | null) {
    setInternalSelected(next);
    props.onSelectEntity?.(next);
  }

  useEffect(() => {
    const next = normalizeGameFlavor(props.defaultFlavor || "forever");
    if (next !== flavor) {
      setFlavor(next);
      setZoneFilter("");
    }
  }, [props.defaultFlavor]);

  async function refreshOverview(targetFlavor = flavor) {
    try {
      const zs = await sharedClient.listCodexZones(targetFlavor);
      setZones(zs);
    } catch {
      // Keep UI responsive offline
    }
  }

  useEffect(() => {
    const needsZones =
      kindFilter === "quest" ||
      kindFilter === "npc" ||
      kindFilter === "object" ||
      Boolean(zoneFilter);
    if (!needsZones) return;
    if (
      props.initialData?.zones &&
      props.initialData.zones.length > 0 &&
      normalizeGameFlavor(props.initialData.flavor) === flavor
    ) {
      setZones(props.initialData.zones);
      return;
    }
    void refreshOverview(flavor);
  }, [flavor, kindFilter, zoneFilter, props.initialData]);

  // Passive auto-harvest & catch-up sync on Desktop when entering Codex or signing into Battle.net
  useEffect(() => {
    const c = props.activeDesktopClient;
    if (!isTauriDesktop() || !c) return;
    const syncKey = `${String((c as { id?: string })?.id ?? "client")}:${effectiveUser?.id ?? "anon"}`;
    if (autoSyncedKeyRef.current === syncKey) return;
    autoSyncedKeyRef.current = syncKey;
    void sharedClient
      .syncPassiveCodexFromClient(c)
      .then((res) => {
        setSyncState(res);
        if (
          res.uploadedItems > 0 ||
          res.uploadedQuests > 0 ||
          res.uploadedNpcs > 0 ||
          res.uploadedDropSamples > 0
        ) {
          notify(
            `Synced ${res.uploadedItems} items, ${res.uploadedQuests} quests & ${res.uploadedDropSamples} loot samples to LiteForge DB.`,
          );
          void refreshOverview(flavor);
        }
      })
      .catch(() => {});
  }, [props.activeDesktopClient, effectiveUser?.id]);

  useEffect(() => {
    if (!props.externalSyncSummary) return;
    setSyncState(props.externalSyncSummary);
    const upTotal =
      props.externalSyncSummary.uploadedItems +
      props.externalSyncSummary.uploadedQuests +
      props.externalSyncSummary.uploadedNpcs +
      (props.externalSyncSummary.uploadedObjects ?? 0) +
      (props.externalSyncSummary.uploadedSpells ?? 0) +
      props.externalSyncSummary.uploadedDropSamples;
    if (upTotal > 0) {
      void refreshOverview(flavor);
    }
  }, [props.externalSyncSummary]);

  // Debounced search — never query or list entries until a search query or zone filter is active
  useEffect(() => {
    if (!query.trim() && !zoneFilter) {
      setResults([]);
      setLoadingList(false);
      return;
    }
    if (
      props.initialData?.results &&
      props.initialData.results.length > 0 &&
      normalizeGameFlavor(props.initialData.flavor) === flavor &&
      query.trim() === (props.initialQuery || "").trim() &&
      kindFilter === (props.initialKind || "all") &&
      includeUnverified === Boolean(props.initialIncludeUnverified) &&
      zoneFilter === ""
    ) {
      setResults(props.initialData.results);
      setLoadingList(false);
      return;
    }
    let cancelled = false;
    setLoadingList(true);
    const timer = setTimeout(() => {
      void sharedClient
        .searchCodex({
          q: query,
          kind: kindFilter,
          flavor,
          zone: zoneFilter,
          limit: 60,
          includeUnverified,
        })
        .then((resp) => {
          if (!cancelled) setResults(resp.results);
        })
        .catch((err) => {
          if (!cancelled) notify(String(err), true);
        })
        .finally(() => {
          if (!cancelled) setLoadingList(false);
        });
    }, query.trim() ? 140 : 10);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [query, kindFilter, flavor, zoneFilter, includeUnverified]);

  // Entity detail loader
  useEffect(() => {
    if (!selected) {
      setItemDetail(null);
      setSpellDetail(null);
      setQuestDetail(null);
      setNpcDetail(null);
      setObjectDetail(null);
      setAreaDetail(null);
      setDetailError(null);
      return;
    }
    if (
      props.initialData &&
      normalizeGameFlavor(props.initialData.flavor) === flavor &&
      ((selected.kind === "item" && props.initialData.itemDetail?.id === selected.id) ||
        (selected.kind === "spell" && props.initialData.spellDetail?.id === selected.id) ||
        (selected.kind === "quest" && props.initialData.questDetail?.id === selected.id) ||
        (selected.kind === "npc" && props.initialData.npcDetail?.id === selected.id) ||
        (selected.kind === "object" && props.initialData.objectDetail?.id === selected.id) ||
        (selected.kind === "area" && props.initialData.areaDetail?.id === selected.id))
    ) {
      setItemDetail(selected.kind === "item" ? (props.initialData.itemDetail ?? null) : null);
      setSpellDetail(selected.kind === "spell" ? (props.initialData.spellDetail ?? null) : null);
      setQuestDetail(selected.kind === "quest" ? (props.initialData.questDetail ?? null) : null);
      setNpcDetail(selected.kind === "npc" ? (props.initialData.npcDetail ?? null) : null);
      setObjectDetail(selected.kind === "object" ? (props.initialData.objectDetail ?? null) : null);
      setAreaDetail(selected.kind === "area" ? (props.initialData.areaDetail ?? null) : null);
      setDetailError(props.initialData.detailError ?? null);
      setLoadingDetail(false);
      return;
    }
    let cancelled = false;
    setDetailError(null);
    setItemDetail(null);
    setSpellDetail(null);
    setQuestDetail(null);
    setNpcDetail(null);
    setObjectDetail(null);
    setAreaDetail(null);

    const targetFlavor = flavor === "all" ? "forever" : flavor;
    const load = async () => {
      try {
        if (selected.kind === "item") {
          const d = await sharedClient.getCodexItem(selected.id, targetFlavor);
          primeCachedCodexItem(d);
          if (!cancelled) setItemDetail(d);
        } else if (selected.kind === "spell") {
          const d = await sharedClient.getCodexSpell(selected.id, targetFlavor);
          if (!cancelled) setSpellDetail(d);
        } else if (selected.kind === "quest") {
          const d = await sharedClient.getCodexQuest(selected.id, targetFlavor);
          if (!cancelled) setQuestDetail(d);
        } else if (selected.kind === "npc") {
          const d = await sharedClient.getCodexNpc(selected.id, targetFlavor);
          if (!cancelled) setNpcDetail(d);
        } else if (selected.kind === "object") {
          const d = await sharedClient.getCodexObject(selected.id, targetFlavor);
          if (!cancelled) setObjectDetail(d);
        } else if (selected.kind === "area") {
          const d = await sharedClient.getCodexArea(selected.id, targetFlavor);
          if (!cancelled) setAreaDetail(d);
        }
      } catch (err) {
        if (!cancelled) setDetailError(String(err));
      } finally {
        if (!cancelled) setLoadingDetail(false);
      }
    };
    void load();
    return () => {
      cancelled = true;
    };
  }, [selected?.kind, selected?.id, flavor]);

  useEffect(() => {
    if (!zoneFilter.trim() || selected) {
      setZoneOverview(null);
      return;
    }
    let cancelled = false;
    const targetFlavor = flavor === "all" ? "forever" : flavor;
    void sharedClient
      .getCodexZoneOverview(zoneFilter, targetFlavor)
      .then((ov) => {
        if (!cancelled) setZoneOverview(ov);
      })
      .catch(() => {
        if (!cancelled) setZoneOverview(null);
      });
    return () => {
      cancelled = true;
    };
  }, [zoneFilter, flavor, Boolean(selected)]);

  function openZoneMinimap(zoneName: string) {
    if (!zoneName.trim()) return;
    if (kindFilter === "item" || kindFilter === "spell") {
      setKindFilter("all");
    }
    setZoneFilter(zoneName.trim());
    selectEntity(null);
  }

  const itemMarketCandles: OhlcCandle[] = useMemo(() => {
    const raw = itemDetail?.market?.candles ?? [];
    const sliced =
      raw.length > effectiveMarketDays
        ? raw.slice(-effectiveMarketDays)
        : raw;
    return sliced.map(([day, low, high, close], idx, arr) => ({
      day,
      open: idx > 0 ? arr[idx - 1][3] : close,
      high,
      low,
      close,
      qty:
        idx === arr.length - 1 ? (itemDetail?.market?.qty ?? null) : null,
      samples: 1,
    }));
  }, [itemDetail?.market, effectiveMarketDays]);

  async function handleManualDesktopSync() {
    if (!props.activeDesktopClient) return;
    setSyncingDesktop(true);
    try {
      const res = await sharedClient.syncPassiveCodexFromClient(
        props.activeDesktopClient,
      );
      setSyncState(res);
      if (res.requiresAuth || !effectiveUser) {
        const queued =
          (res.pendingItems ?? 0) +
          (res.pendingQuests ?? 0) +
          (res.pendingNpcs ?? 0) +
          (res.pendingObjects ?? 0) +
          (res.pendingSpells ?? 0);
        notify(
          queued > 0
            ? `Saved ${queued.toLocaleString()} Companion discoveries locally on disk — sign in with Battle.net to sync them to LiteForge Codex.`
            : "Sign in with Battle.net to sync Companion discoveries to LiteForge Codex.",
        );
        props.onRequestLogin?.(() => {
          void handleManualDesktopSync();
        });
        return;
      }
      if (
        res.uploadedItems === 0 &&
        res.uploadedQuests === 0 &&
        res.uploadedNpcs === 0 &&
        res.uploadedDropSamples === 0
      ) {
        notify(
          `Codex is up to date (${res.localItemsTracked} items, ${res.localQuestsTracked} quests & ${res.localNpcsTracked} NPCs tracked locally).`,
        );
      } else {
        notify(
          `Uploaded ${res.uploadedItems} items, ${res.uploadedQuests} quests, ${res.uploadedNpcs} NPCs & ${res.uploadedDropSamples} drop samples!`,
        );
        await refreshOverview(flavor);
      }
    } catch (err) {
      notify(String(err), true);
    } finally {
      setSyncingDesktop(false);
    }
  }

  function copyPermalink(kind: string, id: number) {
    const base =
      !isTauriDesktop() && typeof window !== "undefined"
        ? window.location.origin
        : DEFAULT_SERVER_BASE;
    const url = `${base}${buildCodexPath(flavor, { kind, id })}`;
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(url);
    }
    notify(`Copied permalink: ${url}`);
  }

  const featuredZones = useMemo(() => zones.slice(0, 14), [zones]);

  const hideCodexHeader = Boolean(props.useGlobalSearchBar && selected);

  return (
    <div className="lf-codex-wrap">
      {/* Header (hidden on web entity detail pages so the global Omnibar is the single search bar) */}
      {!hideCodexHeader && (
      <div className="stage-header has-tabs">
        <div className="stage-title-row">
          <div>
            <h2 style={{ display: "flex", alignItems: "center", gap: "8px", margin: 0 }}>
              <span>{getFlavorInfo(flavor).label} Codex</span>
            </h2>
            <p className="stage-sub" style={{ marginTop: "4px" }}>
              Items, spells, quests, NPC loot tables, object nodes, and community notes.
            </p>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: "8px", flexWrap: "wrap" }}>
            {isTauriDesktop() &&
              Boolean(props.activeDesktopClient) &&
              props.companionInstalled !== undefined &&
              (!props.companionInstalled ? (
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => props.onInstallCompanion?.()}
                  title="Install the modular LiteForge Companion WoW addon (includes Codex Collector, Leveling Guide HUD & Cooldowns)"
                >
                  <RefreshIcon />
                  <span>Install Companion Addon</span>
                </button>
              ) : props.onOpenCompanionHub ? (
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => props.onOpenCompanionHub?.()}
                  title="Open LiteForge Companion Hub"
                >
                  <span>● Companion Active</span>
                </button>
              ) : null)}
            {isTauriDesktop() && Boolean(props.activeDesktopClient) && (
              <button
                type="button"
                className="primary"
                disabled={syncingDesktop}
                onClick={() => void handleManualDesktopSync()}
                title={
                  effectiveUser
                    ? "Upload newly observed items, quests, NPCs & loot drop counts from LiteForgeCompanion"
                    : "Companion discoveries are spooled locally on disk until you sign in with Battle.net"
                }
              >
                {effectiveUser ? <UploadIcon /> : <UserIcon />}
                <span>
                  {syncingDesktop
                    ? "Syncing..."
                    : effectiveUser
                      ? pendingLocalCount > 0
                        ? `Sync Discoveries (${pendingLocalCount.toLocaleString()})`
                        : "Sync Discoveries"
                      : pendingLocalCount > 0
                        ? `Sign in to Sync (${pendingLocalCount.toLocaleString()} local)`
                        : "Sign in to Sync"}
                </span>
              </button>
            )}
          </div>
        </div>

        {/* Search & Kind Tabs */}
        <div className="lf-codex-toolbar">
          {!props.useGlobalSearchBar && (
            <div className="search-box" style={{ flex: "1", minWidth: "240px" }}>
              <SearchIcon />
              <input
                ref={searchInputRef}
                type="text"
                placeholder="Search item names, tooltip stats (+hit, spell power), spells, quests, NPCs, nodes, or #ID..."
                value={query}
                onChange={(e) => {
                  setQuery(e.currentTarget.value);
                  if (selected) selectEntity(null);
                }}
              />
              {(query || zoneFilter) && (
                <button
                  type="button"
                  className="clear-btn"
                  onClick={() => {
                    setQuery("");
                    setZoneFilter("");
                  }}
                >
                  ×
                </button>
              )}
            </div>
          )}

          <div className="lf-kind-pills">
            {(
              [
                ["all", "All"],
                ["item", "Items"],
                ["spell", "Spells"],
                ["quest", "Quests"],
                ["npc", "NPCs"],
                ["object", "Objects"],
                ["area", "Zones"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                type="button"
                key={k}
                className={!factionsMode && kindFilter === k ? "active" : ""}
                onClick={() => {
                  setFactionsMode(false);
                  setKindFilter(k);
                  if ((k === "item" || k === "spell") && zoneFilter) {
                    setZoneFilter("");
                  }
                  props.onSearchQueryChange?.(query, k);
                  if (selected) selectEntity(null);
                }}
              >
                {lbl}
              </button>
            ))}
            <button
              type="button"
              className={factionsMode ? "active" : ""}
              onClick={() => {
                setFactionsMode(true);
                if (selected) selectEntity(null);
              }}
            >
              Factions
            </button>
          </div>
        </div>

        {factionsMode ? (
          <div style={{ padding: "12px 0" }}>
            {factionsLoading ? (
              <div className="lf-armory-empty">Loading factions…</div>
            ) : factions.length === 0 ? (
              <div className="lf-armory-empty">
                No factions recorded yet for this edition. Sync a character with{" "}
                <strong>LiteForgeCompanion_Armory</strong> enabled to populate
                reputations automatically.
              </div>
            ) : (
              <div className="lf-crafter-grid">
                {factions.map((f) => (
                  <div key={f.slug} className="lf-crafter-card" style={{ cursor: "default" }}>
                    <div className="lf-crafter-card-top">
                      <strong>{f.name}</strong>
                      <span className="lf-crafter-skill">
                        {f.sampleCount.toLocaleString()} seen
                      </span>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        ) : null}

        {!factionsMode && kindFilter === "area" && !selected ? (
          <div style={{ padding: "12px 0" }}>
            {areasLoading ? (
              <div className="lf-armory-empty">Loading zones &amp; dungeons…</div>
            ) : areasList.length === 0 ? (
              <div className="lf-armory-empty">
                No zones or dungeons matched that search.
              </div>
            ) : (
              <div className="lf-crafter-grid">
                {areasList.map((a) => (
                  <a
                    key={a.areaId}
                    href={buildCodexPath(flavor, { kind: "area", id: a.areaId })}
                    className="lf-crafter-card"
                    style={{ textDecoration: "none" }}
                    onClick={(e) => {
                      if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) {
                        return;
                      }
                      e.preventDefault();
                      selectEntity({ kind: "area", id: a.areaId });
                    }}
                  >
                    <div className="lf-crafter-card-top">
                      <strong>{a.name}</strong>
                      {a.explorationLevel > 0 && (
                        <span className="lf-crafter-skill">
                          Lv {a.explorationLevel}
                        </span>
                      )}
                    </div>
                    <div className="lf-crafter-card-sub">
                      <span>{a.parentName || `Area #${a.areaId}`}</span>
                    </div>
                  </a>
                ))}
              </div>
            )}
          </div>
        ) : null}

        {!query.trim() && !zoneFilter && (codexUiConfig?.quickSearches?.length ?? 0) > 0 && (
          <div className="lf-codex-trending-row">
            <span>Popular:</span>
            {codexUiConfig!.quickSearches.map((tag) => (
              <button
                key={`${tag.kind}:${tag.q}`}
                type="button"
                className="lf-codex-trending-pill"
                onClick={() => {
                  setFactionsMode(false);
                  setKindFilter(tag.kind);
                  setQuery(tag.q);
                  props.onSearchQueryChange?.(tag.q, tag.kind);
                }}
              >
                {tag.label}
              </button>
            ))}
          </div>
        )}

        {/* Zone Quick-Filter Strip — only where zones matter (Quests / NPCs / Objects) */}
        {featuredZones.length > 0 &&
          (kindFilter === "quest" ||
            kindFilter === "npc" ||
            kindFilter === "object") && (
          <div className="lf-zone-pills-row">
            <span className="lf-zone-pills-label">Zones:</span>
            <button
              type="button"
              className={`lf-zone-pill ${zoneFilter === "" ? "active" : ""}`}
              onClick={() => {
                setZoneFilter("");
                if (selected) selectEntity(null);
              }}
            >
              All Zones
            </button>
            {featuredZones.map((z) => (
              <button
                type="button"
                key={z.zoneName}
                className={`lf-zone-pill ${zoneFilter === z.zoneName ? "active" : ""} ${z.isCustomForever ? "forever" : ""}`}
                onClick={() => {
                  setZoneFilter(zoneFilter === z.zoneName ? "" : z.zoneName);
                  if (selected) selectEntity(null);
                }}
              >
                {z.zoneName}
                {z.maxLevel > 0 && (
                  <span className="lf-zone-pill-lvl">
                    {z.minLevel > 0 && z.minLevel !== z.maxLevel
                      ? `${z.minLevel}–${z.maxLevel}`
                      : z.maxLevel}
                  </span>
                )}
              </button>
            ))}
          </div>
        )}
      </div>
      )}

      {/* Main Content Body */}
      <div className="stage-body lf-codex-body">
        {selected ? (
          <div className="lf-codex-detail-pane">
            <div className="lf-codex-breadcrumb">
              <button
                type="button"
                className="lf-mini-btn"
                onClick={() => selectEntity(null)}
              >
                ← Back to Results
              </button>
              <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
                <span className="meta">
                  {selected.kind.toUpperCase()} #{selected.id}
                </span>
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => copyPermalink(selected.kind, selected.id)}
                >
                  <ShareIcon />
                  <span>Copy Web Link</span>
                </button>
              </div>
            </div>

            {loadingDetail ? (
              <div className="empty-state">
                <RefreshIcon />
                <p>Loading {selected.kind} #{selected.id}...</p>
              </div>
            ) : detailError ? (
              <div className="empty-state">
                <p>{detailError}</p>
                <button type="button" onClick={() => selectEntity(null)}>
                  Back to Search
                </button>
              </div>
            ) : itemDetail ? (
              <div className="lf-entity-grid">
                <div className="lf-entity-main">
                  {!itemDetail.crowdsourced && (
                    <div
                      className="meta"
                      style={{
                        marginBottom: 10,
                        padding: "8px 12px",
                        borderRadius: 8,
                        background: "rgba(245, 158, 11, 0.08)",
                        border: "1px solid rgba(245, 158, 11, 0.24)",
                        color: "#fcd34d",
                        fontSize: "0.82rem",
                      }}
                    >
                      Datamined from game client files — not yet confirmed in-game by a player.
                    </div>
                  )}
                  <WowTooltipCard
                    name={itemDetail.name}
                    quality={itemDetail.quality}
                    itemLevel={itemDetail.itemLevel}
                    reqLevel={itemDetail.reqLevel}
                    typeLabel={itemDetail.typeLabel}
                    subtypeLabel={itemDetail.subtypeLabel}
                    equipLoc={itemDetail.equipLoc}
                    icon={itemDetail.icon}
                    sellCopper={itemDetail.sellCopper}
                    tooltipLines={itemDetail.tooltipLines}
                    isCustomForever={itemDetail.isCustomForever}
                    crowdsourced={itemDetail.crowdsourced}
                  />

                  <CodexUpgradeCard
                    flavor={flavor}
                    itemId={itemDetail.id}
                    itemName={itemDetail.name}
                    itemLevel={itemDetail.itemLevel}
                    equipLoc={itemDetail.equipLoc}
                    tooltipLines={itemDetail.tooltipLines}
                    authUser={effectiveUser}
                    onCopyWish={(msg) => props.showToast?.(msg)}
                  />

                  <CodexGraphTabs
                    flavor={itemDetail.flavor || flavor}
                    kind="item"
                    id={itemDetail.id}
                    itemDetail={itemDetail}
                    onSelectEntity={(ent) => selectEntity(ent)}
                  />

                  <MultiZoneSpawnMap
                    flavor={itemDetail.flavor || flavor}
                    kind="item"
                    id={itemDetail.id}
                    entityName={itemDetail.name}
                    fallbackPinsByZone={(() => {
                      const byZone: Record<string, CodexZoneMapPin[]> = {};
                      const pushPin = (z: string, pin: CodexZoneMapPin) => {
                        if (!z || !(pin.x > 0 && pin.y > 0)) return;
                        (byZone[z] ??= []).push(pin);
                      };
                      for (const o of itemDetail.containedIn ?? []) {
                        pushPin(o.zoneName, {
                          kind: "object",
                          id: o.objectId,
                          name: o.objectName,
                          subName: o.objectType || "Node",
                          category: "object",
                          rank: 0,
                          faction: "",
                          minLevel: 0,
                          maxLevel: 0,
                          x: o.x,
                          y: o.y,
                          seenCount: o.dropCount || 1,
                        });
                      }
                      for (const d of itemDetail.droppedBy ?? []) {
                        pushPin(d.zoneName, {
                          kind: "npc",
                          id: d.npcId,
                          name: d.npcName,
                          subName: "",
                          category: d.rank >= 3 ? "boss" : d.rank === 2 || d.rank === 4 ? "rare" : "npc",
                          rank: d.rank,
                          faction: "",
                          minLevel: d.minLevel,
                          maxLevel: d.maxLevel,
                          x: d.x,
                          y: d.y,
                          seenCount: d.dropCount || 1,
                        });
                      }
                      for (const v of itemDetail.soldBy ?? []) {
                        pushPin(v.zoneName, {
                          kind: "npc",
                          id: v.npcId,
                          name: v.npcName,
                          subName: v.subName || "Vendor",
                          category: "vendor",
                          rank: 0,
                          faction: v.faction,
                          minLevel: 0,
                          maxLevel: 0,
                          x: v.x,
                          y: v.y,
                          seenCount: 1,
                        });
                      }
                      return byZone;
                    })()}
                    onSelectEntity={(ent) => selectEntity(ent)}
                    onCopyWay={(cmd) => notify(`Copied: ${cmd}`)}
                  />

                  <RelatedGuidesStrip
                    flavor={itemDetail.flavor}
                    kind="item"
                    id={itemDetail.id}
                    name={itemDetail.name}
                    zoneNames={[
                      ...(itemDetail.droppedBy || []).map((d) => d.zoneName || ""),
                      ...(itemDetail.soldBy || []).map((v) => v.zoneName || ""),
                    ]}
                    npcNames={(itemDetail.droppedBy || []).map((d) => d.npcName || "")}
                  />

                  {itemDetail.revisions && itemDetail.revisions.length > 0 && (
                    <div className="lf-section-card">
                      <h4>
                        Patch History ({itemDetail.revisions.length})
                      </h4>
                      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                        {itemDetail.revisions.map((rev) => (
                          <div key={rev.versionNum} className="lf-atlas-item-card">
                            <div className="lf-guides-row-head">
                              <strong>
                                v{rev.versionNum} — Patch {rev.patchTag || "unknown"}
                              </strong>
                              <span className="meta">
                                {new Date(rev.observedAt * 1000).toLocaleDateString()}
                              </span>
                            </div>
                            <div className="meta">
                              iLvl {rev.itemLevel} · Changed:{" "}
                              <strong>{rev.changedFields.join(", ")}</strong>
                            </div>
                          </div>
                        ))}
                      </div>
                    </div>
                  )}
                  <div id="codex-comments">
                    <CodexCommentsSection
                      flavor={itemDetail.flavor}
                      kind="item"
                      entityId={itemDetail.id}
                      entityName={itemDetail.name}
                      initialComments={itemDetail.comments}
                      authUser={props.authUser}
                      onRequestLogin={props.onRequestLogin}
                      onSelectEntity={(ent) => selectEntity(ent)}
                      notify={notify}
                    />
                  </div>
                </div>

                {/* Right Sidebar: Quick Facts + Market Price + Starts Quest + Links */}
                <div className="lf-entity-side">
                  <div className="lf-section-card">
                    <h4>Quick Facts</h4>
                    <div
                      style={{
                        display: "flex",
                        flexDirection: "column",
                        gap: 6,
                        fontSize: "0.86rem",
                      }}
                    >
                      {itemDetail.itemLevel > 0 && (
                        <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                          <span className="meta">Item Level</span>
                          <strong>{itemDetail.itemLevel}</strong>
                        </div>
                      )}
                      {itemDetail.reqLevel > 0 && (
                        <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                          <span className="meta">Requires Level</span>
                          <strong>{itemDetail.reqLevel}</strong>
                        </div>
                      )}
                      {(itemDetail.subtypeLabel || itemDetail.typeLabel) && (
                        <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                          <span className="meta">Type</span>
                          <span>
                            {[itemDetail.typeLabel, itemDetail.subtypeLabel]
                              .filter(Boolean)
                              .join(" · ")}
                          </span>
                        </div>
                      )}
                      {itemDetail.equipLoc && (
                        <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                          <span className="meta">Slot</span>
                          <span>{itemDetail.equipLoc.replace(/^INVTYPE_/, "").replace(/_/g, " ")}</span>
                        </div>
                      )}
                      {itemDetail.sellCopper > 0 && (
                        <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                          <span className="meta">Sell Price</span>
                          <CopperPrice copper={itemDetail.sellCopper} />
                        </div>
                      )}
                      <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                        <span className="meta">Item ID</span>
                        <button
                          type="button"
                          className="lf-text-link"
                          style={{ fontFamily: "monospace", fontSize: "0.84rem" }}
                          onClick={() => {
                            if (typeof navigator !== "undefined" && navigator.clipboard) {
                              void navigator.clipboard.writeText(String(itemDetail.id));
                            }
                            notify(`Copied item ID ${itemDetail.id}`);
                          }}
                          title="Click to copy item ID"
                        >
                          #{itemDetail.id}
                        </button>
                      </div>
                      {itemDetail.revisions && itemDetail.revisions.length > 0 && (
                        <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                          <span className="meta">Patch</span>
                          <span>{itemDetail.revisions[0].patchTag || "Current"}</span>
                        </div>
                      )}
                    </div>
                    <div style={{ display: "flex", gap: 6, marginTop: 10 }}>
                      <a
                        href="#codex-comments"
                        className="lf-mini-btn"
                        style={{ flex: 1, justifyContent: "center", textDecoration: "none" }}
                      >
                        Comments ({itemDetail.comments?.length ?? 0})
                      </a>
                    </div>
                  </div>

                  <div className="lf-section-card">
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                        marginBottom: 8,
                      }}
                    >
                      <h4 style={{ margin: 0 }}>Auction House Market</h4>
                      <div
                        className="lf-kind-pills"
                        role="group"
                        aria-label="Market timeframe"
                      >
                        {MARKET_DAYS_OPTIONS.map((d) => (
                          <button
                            key={d}
                            type="button"
                            className={effectiveMarketDays === d ? "active" : ""}
                            style={{ padding: "2px 7px", fontSize: "0.74rem" }}
                            onClick={() => handleChangeMarketDays(d)}
                          >
                            {d}d
                          </button>
                        ))}
                      </div>
                    </div>
                    {itemDetail.market ? (
                      <div className="lf-market-mini">
                        <div className="lf-market-price-big">
                          <CopperPrice copper={itemDetail.market.latestCopper} />
                        </div>
                        <div className="meta">
                          Realm: <strong>{itemDetail.market.realm}</strong> •{" "}
                          {itemDetail.market.day}
                          {itemDetail.market.qty != null
                            ? ` • ${itemDetail.market.qty.toLocaleString()} listed`
                            : ""}
                        </div>
                        <div className="meta" style={{ marginTop: "4px" }}>
                          {effectiveMarketDays}d Range:{" "}
                          <CopperPrice
                            copper={
                              itemMarketCandles.length > 0
                                ? Math.min(...itemMarketCandles.map((c) => c.low))
                                : itemDetail.market.lowCopper
                            }
                          />{" "}
                          –{" "}
                          <CopperPrice
                            copper={
                              itemMarketCandles.length > 0
                                ? Math.max(...itemMarketCandles.map((c) => c.high))
                                : itemDetail.market.highCopper
                            }
                          />
                        </div>
                        {itemMarketCandles.length >= 2 && (
                          <div style={{ marginTop: "10px" }}>
                            <CandlestickChart candles={itemMarketCandles} />
                          </div>
                        )}
                        {(itemDetail.market.realms?.length ?? 0) > 1 && (
                          <div
                            style={{
                              marginTop: "10px",
                              borderTop: "1px solid var(--web-border, rgba(255,255,255,0.08))",
                              paddingTop: "8px",
                            }}
                          >
                            <div
                              className="meta"
                              style={{ fontWeight: 700, marginBottom: "4px" }}
                            >
                              Realm Breakdown
                            </div>
                            {itemDetail.market.realms!.slice(0, 6).map((rm) => (
                              <div
                                key={`${rm.realm}:${rm.ruleset}`}
                                style={{
                                  display: "flex",
                                  justifyContent: "space-between",
                                  fontSize: "12px",
                                  padding: "2px 0",
                                }}
                              >
                                <span className="meta">{rm.realm}</span>
                                <CopperPrice copper={rm.latestCopper} />
                              </div>
                            ))}
                          </div>
                        )}
                      </div>
                    ) : (
                      <p className="meta">
                        No recent Auction House scans uploaded for this item
                        (likely Bind on Pickup or unauctioned).
                      </p>
                    )}
                    <button
                      type="button"
                      className={`lf-mini-btn ${compareItems.some((c) => c.id === itemDetail.id) ? "active" : ""}`}
                      style={{ marginTop: "10px", width: "100%", justifyContent: "center" }}
                      onClick={() => toggleCompareItem(itemDetail)}
                    >
                      <span>
                        {compareItems.some((c) => c.id === itemDetail.id)
                          ? "Remove from Compare"
                          : "+ Pin to Compare (max 3)"}
                      </span>
                    </button>
                  </div>

                  <CodexItemListSaveCard
                    flavor={itemDetail.flavor || flavor}
                    itemId={itemDetail.id}
                    itemName={itemDetail.name}
                    notify={notify}
                  />

                  {itemDetail.startsQuest && (
                    <div className="lf-section-card">
                      <h4>Starts Quest</h4>
                      <a
                        href={buildCodexPath(itemDetail.flavor || flavor, {
                          kind: "quest",
                          id: itemDetail.startsQuest!.id,
                        })}
                        className="lf-link-row"
                        style={{ textDecoration: "none" }}
                        onClick={(e) => {
                          if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
                          e.preventDefault();
                          selectEntity({
                            kind: "quest",
                            id: itemDetail.startsQuest!.id,
                          });
                        }}
                      >
                        <strong>{itemDetail.startsQuest.name}</strong>
                        <span className="meta">
                          Lv {itemDetail.startsQuest.questLevel}
                        </span>
                      </a>
                    </div>
                  )}

                  <div className="lf-section-card">
                    <h4>In-Game Macros</h4>
                    <button
                      type="button"
                      className="lf-mini-btn"
                      style={{ width: "100%" }}
                      onClick={() => {
                        const script = `/run DEFAULT_CHAT_FRAME:AddMessage("\\124cffffffff\\124Hitem:${itemDetail.id}:0:0:0\\124h[${itemDetail.name}]\\124h\\124r")`;
                        if (
                          typeof navigator !== "undefined" &&
                          navigator.clipboard
                        ) {
                          void navigator.clipboard.writeText(script);
                        }
                        notify("Copied in-game chat item link command!");
                      }}
                    >
                      <CopyIcon />
                      <span>Copy In-Game Item Link</span>
                    </button>
                  </div>
                </div>
              </div>
            ) : spellDetail ? (
              <div className="lf-entity-grid">
                <div className="lf-entity-main">
                  {spellDetail.crowdsourced === false && (
                    <div
                      className="meta"
                      style={{
                        marginBottom: 10,
                        padding: "8px 12px",
                        borderRadius: 8,
                        background: "rgba(245, 158, 11, 0.08)",
                        border: "1px solid rgba(245, 158, 11, 0.24)",
                        color: "#fcd34d",
                        fontSize: "0.82rem",
                      }}
                    >
                      Datamined from game client files — not yet confirmed in-game by a player.
                    </div>
                  )}
                  <SpellTooltipCard
                    name={spellDetail.name}
                    rankText={spellDetail.rankText}
                    school={spellDetail.school}
                    className={spellDetail.className}
                    icon={spellDetail.icon}
                    reqLevel={spellDetail.reqLevel}
                    costText={spellDetail.costText}
                    rangeText={spellDetail.rangeText}
                    castTimeText={spellDetail.castTimeText}
                    cooldownText={spellDetail.cooldownText}
                    tooltipLines={spellDetail.tooltipLines}
                    isCustomForever={spellDetail.isCustomForever}
                  />
                  {spellDetail.ranks && spellDetail.ranks.length > 1 && (
                    <div className="lf-section-card">
                      <h4>Rank Progression ({spellDetail.ranks.length} ranks)</h4>
                      <table className="lf-data-table">
                        <thead>
                          <tr>
                            <th>Rank</th>
                            <th>Req Lvl</th>
                            <th>Cost</th>
                            <th>Cast</th>
                            <th>Cooldown</th>
                            <th>Range</th>
                          </tr>
                        </thead>
                        <tbody>
                          {spellDetail.ranks.map((rk) => (
                            <tr
                              key={rk.id}
                              style={
                                rk.isCurrent
                                  ? { background: "rgba(197, 155, 69, 0.14)" }
                                  : undefined
                              }
                            >
                              <td>
                                <a
                                  href={buildCodexPath(spellDetail.flavor || flavor, {
                                    kind: "spell",
                                    id: rk.id,
                                  })}
                                  className="lf-text-link"
                                  onClick={(e) => {
                                    if (
                                      e.metaKey ||
                                      e.ctrlKey ||
                                      e.shiftKey ||
                                      e.altKey ||
                                      e.button !== 0
                                    ) {
                                      return;
                                    }
                                    e.preventDefault();
                                    selectEntity({ kind: "spell", id: rk.id });
                                  }}
                                >
                                  {rk.rankText || `Rank (${rk.id})`}
                                  {rk.isCurrent ? " • current" : ""}
                                </a>
                              </td>
                              <td>{rk.reqLevel > 0 ? rk.reqLevel : "—"}</td>
                              <td className="meta">{rk.costText || "—"}</td>
                              <td className="meta">{rk.castTimeText || "—"}</td>
                              <td className="meta">{rk.cooldownText || "—"}</td>
                              <td className="meta">{rk.rangeText || "—"}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                  {spellDetail.craftedRecipe && (
                    <div className="lf-section-card">
                      <h4>
                        Crafts Item ({spellDetail.craftedRecipe.profession || "Profession"})
                      </h4>
                      <div className="lf-recipe-card">
                        <div className="lf-recipe-head">
                          {spellDetail.craftedRecipe.outputItemId > 0 ? (
                            <button
                              type="button"
                              className="lf-link-row"
                              style={{ padding: 0, border: "none", background: "transparent" }}
                              onClick={() =>
                                selectEntity({
                                  kind: "item",
                                  id: spellDetail.craftedRecipe!.outputItemId,
                                })
                              }
                            >
                              <WowItemTrigger
                                flavor={flavor}
                                itemId={spellDetail.craftedRecipe.outputItemId}
                                showIcon
                                iconSize={22}
                                seed={{
                                  name:
                                    spellDetail.craftedRecipe.outputName ||
                                    spellDetail.craftedRecipe.name,
                                  quality: spellDetail.craftedRecipe.outputQuality,
                                  icon: spellDetail.craftedRecipe.outputIcon,
                                }}
                              >
                                <strong
                                  style={{
                                    color: qualityHex(
                                      spellDetail.craftedRecipe.outputQuality,
                                    ),
                                  }}
                                >
                                  {spellDetail.craftedRecipe.outputName ||
                                    spellDetail.craftedRecipe.name}
                                  {spellDetail.craftedRecipe.outputCount > 1
                                    ? ` ×${spellDetail.craftedRecipe.outputCount}`
                                    : ""}
                                </strong>
                              </WowItemTrigger>
                            </button>
                          ) : (
                            <strong>{spellDetail.craftedRecipe.name}</strong>
                          )}
                        </div>
                        {spellDetail.craftedRecipe.reagents.length > 0 && (
                          <div className="lf-recipe-reagents">
                            {spellDetail.craftedRecipe.reagents.map((rg) => (
                              <button
                                key={rg.itemId}
                                type="button"
                                className="lf-recipe-reagent-chip"
                                onClick={() =>
                                  selectEntity({ kind: "item", id: rg.itemId })
                                }
                              >
                                <WowItemTrigger
                                  flavor={flavor}
                                  itemId={rg.itemId}
                                  showIcon
                                  iconSize={16}
                                  seed={{
                                    name: rg.name,
                                    quality: rg.quality,
                                    icon: rg.icon,
                                  }}
                                >
                                  <span>
                                    {rg.count}× {rg.name}
                                  </span>
                                </WowItemTrigger>
                              </button>
                            ))}
                          </div>
                        )}
                      </div>
                    </div>
                  )}
                  <CodexGraphTabs
                    flavor={spellDetail.flavor}
                    kind="spell"
                    id={spellDetail.id}
                    onSelectEntity={(ent) => selectEntity(ent)}
                  />

                  <RelatedGuidesStrip
                    flavor={spellDetail.flavor}
                    kind="spell"
                    id={spellDetail.id}
                    name={spellDetail.name}
                    classHint={spellDetail.className}
                  />

                  <CodexCommentsSection
                    flavor={spellDetail.flavor}
                    kind="spell"
                    entityId={spellDetail.id}
                    entityName={spellDetail.name}
                    initialComments={spellDetail.comments}
                    authUser={props.authUser}
                    onRequestLogin={props.onRequestLogin}
                    onSelectEntity={(ent) => selectEntity(ent)}
                    notify={notify}
                  />
                </div>
                <div className="lf-entity-side">
                  <div className="lf-section-card">
                    <h4>Spell Metadata</h4>
                    <div className="meta" style={{ lineHeight: 1.6 }}>
                      <div>
                        Spell ID: <strong>#{spellDetail.id}</strong>
                      </div>
                      {spellDetail.className && (
                        <div>
                          Class: <strong>{spellDetail.className}</strong>
                        </div>
                      )}
                      {spellDetail.rankText && (
                        <div>
                          Rank: <strong>{spellDetail.rankText}</strong>
                        </div>
                      )}
                      <div>
                        Observed Samples:{" "}
                        <strong>{spellDetail.sampleCount}</strong>
                      </div>
                    </div>
                    <button
                      type="button"
                      className="lf-mini-btn"
                      style={{ width: "100%", marginTop: "10px" }}
                      onClick={() => {
                        const macro = `/cast ${spellDetail.name}${spellDetail.rankText ? `(${spellDetail.rankText})` : ""}`;
                        if (
                          typeof navigator !== "undefined" &&
                          navigator.clipboard
                        ) {
                          void navigator.clipboard.writeText(macro);
                        }
                        notify(`Copied macro: ${macro}`);
                      }}
                    >
                      <CopyIcon />
                      <span>Copy /cast Macro</span>
                    </button>
                  </div>
                </div>
              </div>
            ) : questDetail ? (
              <div className="lf-entity-grid">
                <div className="lf-entity-main">
                  <div className="lf-section-card">
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "8px",
                        flexWrap: "wrap",
                      }}
                    >
                      <h2 style={{ margin: 0 }}>{questDetail.name}</h2>
                      {questDetail.isCustomForever && <ForeverCustomBadge />}
                      {questDetail.crowdsourced && <CrowdsourcedBadge />}
                      <FactionBadge faction={questDetail.faction} />
                    </div>
                    <div className="lf-quest-meta-row">
                      {questDetail.questLevel > 0 && (
                        <span>
                          Level <strong>{questDetail.questLevel}</strong>
                        </span>
                      )}
                      {questDetail.reqLevel > 0 && (
                        <span>
                          Requires Level <strong>{questDetail.reqLevel}</strong>
                        </span>
                      )}
                      {questDetail.zoneName && (
                        <span>
                          Zone:{" "}
                          <button
                            type="button"
                            className="lf-inline-zone-link"
                            onClick={() =>
                              openZoneMinimap(questDetail.zoneName)
                            }
                          >
                            {questDetail.zoneName}
                          </button>
                        </span>
                      )}
                      {questDetail.classNames.length > 0 && (
                        <span>
                          Class:{" "}
                          <strong>{questDetail.classNames.join(", ")}</strong>
                        </span>
                      )}
                      {questDetail.xpReward > 0 && (
                        <span className="gold-accent">
                          <strong>
                            {questDetail.xpReward.toLocaleString()} XP
                          </strong>
                        </span>
                      )}
                      {questDetail.moneyCopper > 0 && (
                        <span>
                          Reward:{" "}
                          <CopperPrice copper={questDetail.moneyCopper} />
                        </span>
                      )}
                    </div>

                    {(questDetail.objectives ||
                      (questDetail.objectiveLinks?.length ?? 0) > 0) && (
                      <div className="lf-quest-text-block">
                        <h4>Objectives</h4>
                        {questDetail.objectives ? <p>{questDetail.objectives}</p> : null}
                        {(questDetail.objectiveLinks?.length ?? 0) > 0 && (
                          <div
                            style={{
                              display: "flex",
                              flexWrap: "wrap",
                              gap: 8,
                              marginTop: 8,
                            }}
                          >
                            {questDetail.objectiveLinks!.map((lnk) => {
                              const href = buildCodexPath(flavor, {
                                kind: lnk.kind,
                                id: lnk.id,
                              });
                              const onNav = (
                                e: React.MouseEvent<HTMLAnchorElement>,
                              ) => {
                                if (
                                  e.metaKey ||
                                  e.ctrlKey ||
                                  e.shiftKey ||
                                  e.altKey ||
                                  e.button !== 0
                                ) {
                                  return;
                                }
                                e.preventDefault();
                                selectEntity({ kind: lnk.kind, id: lnk.id });
                              };
                              return (
                                <a
                                  key={`${lnk.kind}:${lnk.id}`}
                                  href={href}
                                  onClick={onNav}
                                  className="lf-mini-btn"
                                  style={{
                                    textDecoration: "none",
                                    display: "inline-flex",
                                    alignItems: "center",
                                    gap: 6,
                                  }}
                                >
                                  {lnk.kind === "item" ? (
                                    <WowItemTrigger
                                      itemId={lnk.id}
                                      flavor={flavor}
                                      showIcon
                                      iconSize={18}
                                      seed={{
                                        name: lnk.name,
                                        quality: lnk.quality ?? 1,
                                        icon: lnk.icon,
                                      }}
                                    >
                                      <strong
                                        style={{
                                          color: qualityHex(lnk.quality ?? 1),
                                        }}
                                      >
                                        {lnk.count ? `${lnk.count}× ` : ""}
                                        {lnk.name}
                                      </strong>
                                    </WowItemTrigger>
                                  ) : (
                                    <>
                                      <span className={`lf-kind-tag ${lnk.kind}`}>
                                        {lnk.kind.toUpperCase()}
                                      </span>
                                      <strong>
                                        {lnk.count ? `${lnk.count}× ` : ""}
                                        {lnk.name}
                                      </strong>
                                    </>
                                  )}
                                </a>
                              );
                            })}
                          </div>
                        )}
                      </div>
                    )}

                    {questDetail.description && (
                      <div className="lf-quest-text-block">
                        <h4>Description</h4>
                        <p>{questDetail.description}</p>
                      </div>
                    )}

                    {(questDetail.choiceItems.length > 0 ||
                      questDetail.rewardItems.length > 0) && (
                      <div className="lf-quest-rewards-block">
                        {questDetail.choiceItems.length > 0 && (
                          <div>
                            <h4>Choose One of:</h4>
                            <div className="lf-item-pill-grid">
                              {questDetail.choiceItems.map((it) => (
                                <button
                                  type="button"
                                  key={it.id}
                                  className="lf-item-pill"
                                  onClick={() =>
                                    selectEntity({ kind: "item", id: it.id })
                                  }
                                >
                                  <WowItemTrigger
                                    itemId={it.id}
                                    flavor={questDetail.flavor}
                                    showIcon
                                    iconSize={32}
                                    seed={it}
                                  >
                                    <div style={{ textAlign: "left", minWidth: 0 }}>
                                      <div
                                        style={{
                                          color: qualityHex(it.quality),
                                          fontWeight: 600,
                                        }}
                                      >
                                        {it.name}
                                      </div>
                                      <div className="meta">
                                        {it.subtypeLabel || it.typeLabel}
                                        {it.itemLevel > 0
                                          ? ` · iLvl ${it.itemLevel}`
                                          : ""}
                                      </div>
                                    </div>
                                  </WowItemTrigger>
                                </button>
                              ))}
                            </div>
                          </div>
                        )}
                        {questDetail.rewardItems.length > 0 && (
                          <div style={{ marginTop: "12px" }}>
                            <h4>Rewards:</h4>
                            <div className="lf-item-pill-grid">
                              {questDetail.rewardItems.map((it) => (
                                <button
                                  type="button"
                                  key={it.id}
                                  className="lf-item-pill"
                                  onClick={() =>
                                    selectEntity({ kind: "item", id: it.id })
                                  }
                                >
                                  <WowItemTrigger
                                    itemId={it.id}
                                    flavor={questDetail.flavor}
                                    showIcon
                                    iconSize={32}
                                    seed={it}
                                  >
                                    <div style={{ textAlign: "left", minWidth: 0 }}>
                                      <div
                                        style={{
                                          color: qualityHex(it.quality),
                                          fontWeight: 600,
                                        }}
                                      >
                                        {it.name}
                                      </div>
                                      <div className="meta">
                                        {it.subtypeLabel || it.typeLabel}
                                        {it.itemLevel > 0
                                          ? ` · iLvl ${it.itemLevel}`
                                          : ""}
                                      </div>
                                    </div>
                                  </WowItemTrigger>
                                </button>
                              ))}
                            </div>
                          </div>
                        )}
                      </div>
                    )}
                  </div>

                  {questDetail.startNpcs[0] && (
                    <ZoneMapPinCard
                      zoneName={
                        questDetail.startNpcs[0].zoneName || questDetail.zoneName
                      }
                      x={questDetail.startNpcs[0].x}
                      y={questDetail.startNpcs[0].y}
                      label={questDetail.startNpcs[0].name}
                      onCopyWay={(cmd) => notify(`Copied: ${cmd}`)}
                    />
                  )}

                  <CodexGraphTabs
                    flavor={questDetail.flavor}
                    kind="quest"
                    id={questDetail.id}
                    onSelectEntity={(ent) => selectEntity(ent)}
                  />

                  <RelatedGuidesStrip
                    flavor={questDetail.flavor}
                    kind="quest"
                    id={questDetail.id}
                    name={questDetail.name}
                    zoneNames={[questDetail.zoneName || ""]}
                    npcNames={[
                      ...(questDetail.startNpcs || []).map((n) => n.name || ""),
                      ...(questDetail.endNpcs || []).map((n) => n.name || ""),
                    ]}
                  />

                  <CodexCommentsSection
                    flavor={questDetail.flavor}
                    kind="quest"
                    entityId={questDetail.id}
                    entityName={questDetail.name}
                    initialComments={questDetail.comments}
                    authUser={props.authUser}
                    onRequestLogin={props.onRequestLogin}
                    onSelectEntity={(ent) => selectEntity(ent)}
                    notify={notify}
                  />
                </div>

                <div className="lf-entity-side">
                  <div className="lf-section-card">
                    <h4>Quest Givers &amp; Turn-In</h4>
                    {questDetail.startNpcs.length > 0 && (
                      <div style={{ marginBottom: "10px" }}>
                        <div className="meta" style={{ marginBottom: "4px" }}>
                          Starts at:
                        </div>
                        {questDetail.startNpcs.map((n) => (
                          <button
                            type="button"
                            key={n.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "npc", id: n.id })
                            }
                          >
                            <strong>{n.name}</strong>
                            <span className="meta">
                              {n.zoneName}
                              {n.x > 0
                                ? ` (${n.x.toFixed(1)}, ${n.y.toFixed(1)})`
                                : ""}
                            </span>
                          </button>
                        ))}
                      </div>
                    )}
                    {questDetail.endNpcs.length > 0 && (
                      <div>
                        <div className="meta" style={{ marginBottom: "4px" }}>
                          Ends at:
                        </div>
                        {questDetail.endNpcs.map((n) => (
                          <button
                            type="button"
                            key={n.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "npc", id: n.id })
                            }
                          >
                            <strong>{n.name}</strong>
                            <span className="meta">
                              {n.zoneName}
                              {n.x > 0
                                ? ` (${n.x.toFixed(1)}, ${n.y.toFixed(1)})`
                                : ""}
                            </span>
                          </button>
                        ))}
                      </div>
                    )}
                  </div>

                  {((questDetail.chain?.length ?? 0) > 1 ||
                    questDetail.preQuests.length > 0 ||
                    questDetail.nextQuest) && (
                    <div className="lf-section-card">
                      <div className="lf-quest-chain-head">
                        <h4 style={{ margin: 0 }}>Quest Chain</h4>
                        {(questDetail.chainTotalXp ?? 0) > 0 ||
                        (questDetail.chainTotalCopper ?? 0) > 0 ? (
                          <div className="lf-quest-chain-totals">
                            {(questDetail.chainTotalXp ?? 0) > 0 && (
                              <span>
                                Total:{" "}
                                <strong>
                                  {questDetail.chainTotalXp!.toLocaleString()} XP
                                </strong>
                              </span>
                            )}
                            {(questDetail.chainTotalCopper ?? 0) > 0 && (
                              <CopperPrice copper={questDetail.chainTotalCopper!} />
                            )}
                          </div>
                        ) : null}
                      </div>
                      {(questDetail.chain?.length ?? 0) > 1 ? (
                        <div className="lf-quest-chain-timeline">
                          {questDetail.chain!.map((step, idx) => (
                            <button
                              type="button"
                              key={step.id}
                              className={`lf-quest-chain-step ${step.isCurrent ? "current" : ""}`}
                              onClick={() => {
                                if (!step.isCurrent) {
                                  selectEntity({ kind: "quest", id: step.id });
                                }
                              }}
                            >
                              <span className="lf-chain-num">{idx + 1}</span>
                              <div className="lf-chain-body">
                                <div className="lf-chain-title">
                                  {step.name}
                                  {step.isCurrent && (
                                    <span className="lf-pinned-pill" style={{ marginLeft: 6 }}>
                                      Current
                                    </span>
                                  )}
                                </div>
                                <div className="lf-chain-meta">
                                  {step.questLevel > 0 && <span>Lv {step.questLevel}</span>}
                                  {step.xpReward > 0 && (
                                    <span>{step.xpReward.toLocaleString()} XP</span>
                                  )}
                                  {step.moneyCopper > 0 && (
                                    <CopperPrice copper={step.moneyCopper} />
                                  )}
                                </div>
                              </div>
                            </button>
                          ))}
                        </div>
                      ) : (
                        <div className="lf-link-stack">
                          {questDetail.preQuests.map((pq) => (
                            <button
                              type="button"
                              key={pq.id}
                              className="lf-link-row"
                              onClick={() =>
                                selectEntity({ kind: "quest", id: pq.id })
                              }
                            >
                              <span>← {pq.name}</span>
                              <span className="meta">Prereq</span>
                            </button>
                          ))}
                          <div className="lf-link-row current">
                            <strong>● {questDetail.name}</strong>
                            <span className="meta">#{questDetail.id}</span>
                          </div>
                          {questDetail.nextQuest && (
                            <button
                              type="button"
                              className="lf-link-row"
                              onClick={() =>
                                selectEntity({
                                  kind: "quest",
                                  id: questDetail.nextQuest!.id,
                                })
                              }
                            >
                              <span>→ {questDetail.nextQuest.name}</span>
                              <span className="meta">Follow-up</span>
                            </button>
                          )}
                        </div>
                      )}
                    </div>
                  )}
                </div>
              </div>
            ) : npcDetail ? (
              <div className="lf-entity-grid">
                <div className="lf-entity-main">
                  <div className="lf-section-card">
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "8px",
                        flexWrap: "wrap",
                      }}
                    >
                      <h2 style={{ margin: 0 }}>{npcDetail.name}</h2>
                      {npcDetail.subName && (
                        <span className="meta" style={{ fontSize: "14px" }}>
                          &lt;{npcDetail.subName}&gt;
                        </span>
                      )}
                      {npcDetail.rank >= 3 ? (
                        <span className="lf-codex-chip boss">Boss</span>
                      ) : npcDetail.rank === 1 ? (
                        <span className="lf-codex-chip elite">Elite</span>
                      ) : npcDetail.rank === 2 || npcDetail.rank === 4 ? (
                        <span className="lf-codex-chip rare">Rare</span>
                      ) : null}
                      {npcDetail.isCustomForever && <ForeverCustomBadge />}
                      {npcDetail.crowdsourced && <CrowdsourcedBadge />}
                      <FactionBadge faction={npcDetail.faction} />
                    </div>
                    <div className="lf-quest-meta-row">
                      {npcDetail.maxLevel > 0 && (
                        <span>
                          Level{" "}
                          <strong>
                            {npcDetail.minLevel > 0 &&
                            npcDetail.minLevel !== npcDetail.maxLevel
                              ? `${npcDetail.minLevel}–${npcDetail.maxLevel}`
                              : npcDetail.maxLevel}
                          </strong>
                        </span>
                      )}
                      <span>
                        Classification: <strong>{npcDetail.classification}</strong>
                      </span>
                      {npcDetail.creatureType && (
                        <span>
                          Type: <strong>{npcDetail.creatureType}</strong>
                        </span>
                      )}
                      {(npcDetail.maxHealth ?? 0) > 0 && (
                        <span>
                          Health:{" "}
                          <strong>
                            {npcDetail.maxHealth!.toLocaleString()}
                          </strong>
                        </span>
                      )}
                      {npcDetail.zoneName && (
                        <span>
                          Zone:{" "}
                          <button
                            type="button"
                            className="lf-inline-zone-link"
                            onClick={() => openZoneMinimap(npcDetail.zoneName)}
                          >
                            {npcDetail.zoneName}
                          </button>
                        </span>
                      )}
                      {(npcDetail.avgValueCopper ?? 0) > 0 && (
                        <span>
                          Est. Value / Kill:{" "}
                          <CopperPrice copper={npcDetail.avgValueCopper!} />
                        </span>
                      )}
                      {(() => {
                        const macro = buildWayMacroString(
                          npcDetail.name,
                          npcDetail.zoneName,
                          npcDetail.spawns && npcDetail.spawns.length > 0
                            ? npcDetail.spawns
                            : [{ zoneName: npcDetail.zoneName, x: npcDetail.x, y: npcDetail.y }],
                        );
                        if (!macro) return null;
                        return (
                          <button
                            type="button"
                            className="lf-codex-trending-pill"
                            onClick={() => {
                              void navigator.clipboard?.writeText(macro);
                              notify(`Copied /way macro for ${npcDetail.name}`);
                            }}
                          >
                            Copy /way Macro
                          </button>
                        );
                      })()}
                      {npcDetail.killSamples > 0 && (
                        <span className="gold-accent">
                          <strong>
                            {npcDetail.killSamples.toLocaleString()}
                          </strong>{" "}
                          Looted Kills Sampled
                        </span>
                      )}
                    </div>
                  </div>

                  <MultiZoneSpawnMap
                    flavor={npcDetail.flavor || flavor}
                    kind="npc"
                    id={npcDetail.id}
                    entityName={npcDetail.name}
                    fallbackPinsByZone={(() => {
                      const byZone: Record<string, CodexZoneMapPin[]> = {};
                      const raw =
                        npcDetail.spawns && npcDetail.spawns.length > 0
                          ? npcDetail.spawns
                          : npcDetail.x > 0 && npcDetail.y > 0
                            ? [{ zoneName: npcDetail.zoneName, x: npcDetail.x, y: npcDetail.y, seenCount: 1 }]
                            : [];
                      for (const sp of raw) {
                        const z = (sp.zoneName || npcDetail.zoneName || "").trim();
                        if (!z || !(sp.x > 0 && sp.y > 0)) continue;
                        (byZone[z] ??= []).push({
                          kind: "npc",
                          id: npcDetail.id,
                          name: npcDetail.name,
                          subName: npcDetail.subName || "",
                          category: npcDetail.rank >= 3 ? "boss" : npcDetail.rank === 2 || npcDetail.rank === 4 ? "rare" : "npc",
                          rank: npcDetail.rank,
                          faction: npcDetail.faction,
                          minLevel: npcDetail.minLevel,
                          maxLevel: npcDetail.maxLevel,
                          x: sp.x,
                          y: sp.y,
                          seenCount: sp.seenCount || 1,
                        });
                      }
                      return byZone;
                    })()}
                    onSelectEntity={(ent) => selectEntity(ent)}
                    onCopyWay={(cmd) => notify(`Copied: ${cmd}`)}
                  />

                  {npcDetail.loot.length > 0 && (
                    <div className="lf-section-card">
                      <div className="lf-quest-chain-head" style={{ marginBottom: 10 }}>
                        <h3 style={{ margin: 0 }}>Loot Table ({npcDetail.loot.length})</h3>
                        <div className="lf-ed-tabs">
                          {(
                            [
                              ["drop", "Drop %"],
                              ["value", "AH Value"],
                              ["quality", "Quality"],
                              ["name", "Name"],
                            ] as const
                          ).map(([key, lbl]) => (
                            <button
                              key={key}
                              type="button"
                              className={`lf-ed-tab ${lootSort === key ? "active" : ""}`}
                              onClick={() => setLootSort(key)}
                            >
                              {lbl}
                            </button>
                          ))}
                        </div>
                      </div>
                      <table className="lf-data-table">
                        <thead>
                          <tr>
                            <th>Item</th>
                            <th>Type</th>
                            <th>iLvl</th>
                            <th style={{ textAlign: "right" }}>AH Value</th>
                            <th style={{ textAlign: "right" }}>Drop Rate</th>
                          </tr>
                        </thead>
                        <tbody>
                          {[...npcDetail.loot]
                            .sort((a, b) => {
                              if (lootSort === "value") {
                                return (b.marketCopper ?? b.sellCopper ?? 0) - (a.marketCopper ?? a.sellCopper ?? 0);
                              }
                              if (lootSort === "quality") {
                                return b.quality - a.quality || (b.dropPct ?? 0) - (a.dropPct ?? 0);
                              }
                              if (lootSort === "name") {
                                return a.itemName.localeCompare(b.itemName);
                              }
                              return (b.dropPct ?? -1) - (a.dropPct ?? -1) || b.dropCount - a.dropCount;
                            })
                            .map((l) => (
                            <tr
                              key={l.itemId}
                              className="clickable"
                              onClick={() =>
                                selectEntity({ kind: "item", id: l.itemId })
                              }
                            >
                              <td>
                                <WowItemTrigger
                                  itemId={l.itemId}
                                  flavor={npcDetail.flavor}
                                  showIcon
                                  iconSize={26}
                                  seed={{
                                    name: l.itemName,
                                    quality: l.quality,
                                    icon: l.icon,
                                    itemLevel: l.itemLevel,
                                    reqLevel: l.reqLevel,
                                    typeLabel: l.typeLabel,
                                    subtypeLabel: l.subtypeLabel,
                                    marketCopper: l.marketCopper,
                                  }}
                                >
                                  <strong
                                    style={{ color: qualityHex(l.quality) }}
                                  >
                                    {l.itemName}
                                  </strong>
                                </WowItemTrigger>
                              </td>
                              <td className="meta">
                                {l.subtypeLabel || l.typeLabel}
                              </td>
                              <td>{l.itemLevel || "—"}</td>
                              <td style={{ textAlign: "right" }}>
                                {l.marketCopper ? (
                                  <CopperPrice copper={l.marketCopper} />
                                ) : (
                                  <span className="meta">—</span>
                                )}
                              </td>
                              <td style={{ textAlign: "right" }}>
                                {l.dropPct != null ? (
                                  <div style={{ display: "inline-flex", flexDirection: "column", alignItems: "flex-end", gap: 3 }}>
                                    <span className="gold-accent">
                                      <strong>{l.dropPct.toFixed(1)}%</strong>{" "}
                                      <span className="meta">
                                        (
                                        {l.isQuestOnly && (l.questKillSamples ?? 0) > 0
                                          ? `${l.questDropCount ?? l.dropCount}/${l.questKillSamples}`
                                          : `${l.dropCount}/${l.killSamples}`}
                                        )
                                      </span>
                                    </span>
                                    <span style={{ display: "inline-flex", gap: 4, flexWrap: "wrap", justifyContent: "flex-end" }}>
                                      {l.isQuestOnly && <QuestOnlyDropBadge />}
                                      <DropConfidenceBadge
                                        label={l.confidenceLabel}
                                        ciLow={l.dropPctCiLow}
                                        ciHigh={l.dropPctCiHigh}
                                        samples={l.isQuestOnly && (l.questKillSamples ?? 0) > 0 ? l.questKillSamples! : l.killSamples}
                                      />
                                    </span>
                                  </div>
                                ) : (
                                  <span className="meta">
                                    Drops
                                    {l.isQuestOnly && (
                                      <>
                                        {" "}
                                        <QuestOnlyDropBadge />
                                      </>
                                    )}
                                  </span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}

                  {npcDetail.vendorItems.length > 0 && (
                    <div className="lf-section-card">
                      <h3>Sells ({npcDetail.vendorItems.length})</h3>
                      <table className="lf-data-table">
                        <thead>
                          <tr>
                            <th>Item</th>
                            <th>Type</th>
                            <th style={{ textAlign: "right" }}>AH Value</th>
                            <th style={{ textAlign: "right" }}>Vendor Price</th>
                          </tr>
                        </thead>
                        <tbody>
                          {npcDetail.vendorItems.map((v) => (
                            <tr
                              key={v.itemId}
                              className="clickable"
                              onClick={() =>
                                selectEntity({ kind: "item", id: v.itemId })
                              }
                            >
                              <td>
                                <WowItemTrigger
                                  itemId={v.itemId}
                                  flavor={npcDetail.flavor}
                                  showIcon
                                  iconSize={26}
                                  seed={{
                                    name: v.itemName,
                                    quality: v.quality,
                                    icon: v.icon,
                                    itemLevel: v.itemLevel,
                                    reqLevel: v.reqLevel,
                                    typeLabel: v.typeLabel,
                                    marketCopper: v.marketCopper,
                                  }}
                                >
                                  <strong
                                    style={{ color: qualityHex(v.quality) }}
                                  >
                                    {v.itemName}
                                  </strong>
                                </WowItemTrigger>
                              </td>
                              <td className="meta">{v.typeLabel}</td>
                              <td style={{ textAlign: "right" }}>
                                {v.marketCopper ? (
                                  <CopperPrice copper={v.marketCopper} />
                                ) : (
                                  <span className="meta">—</span>
                                )}
                              </td>
                              <td style={{ textAlign: "right" }}>
                                {v.priceCopper > 0 ? (
                                  <CopperPrice copper={v.priceCopper} />
                                ) : (
                                  <span className="meta">Sold</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}

                  <CodexGraphTabs
                    flavor={npcDetail.flavor}
                    kind="npc"
                    id={npcDetail.id}
                    onSelectEntity={(ent) => selectEntity(ent)}
                  />

                  <RelatedGuidesStrip
                    flavor={npcDetail.flavor}
                    kind="npc"
                    id={npcDetail.id}
                    name={npcDetail.name}
                    zoneNames={[npcDetail.zoneName || ""]}
                  />

                  <CodexCommentsSection
                    flavor={npcDetail.flavor}
                    kind="npc"
                    entityId={npcDetail.id}
                    entityName={npcDetail.name}
                    initialComments={npcDetail.comments}
                    authUser={props.authUser}
                    onRequestLogin={props.onRequestLogin}
                    onSelectEntity={(ent) => selectEntity(ent)}
                    notify={notify}
                  />
                </div>

                <div className="lf-entity-side">
                  {npcDetail.startsQuests.length > 0 && (
                    <div className="lf-section-card">
                      <h4>Starts Quests ({npcDetail.startsQuests.length})</h4>
                      <div className="lf-link-stack">
                        {npcDetail.startsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>! {q.name}</span>
                            <span className="meta">
                              Lv {q.questLevel || q.reqLevel}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {npcDetail.endsQuests.length > 0 && (
                    <div className="lf-section-card">
                      <h4>Ends Quests ({npcDetail.endsQuests.length})</h4>
                      <div className="lf-link-stack">
                        {npcDetail.endsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>? {q.name}</span>
                            <span className="meta">
                              Lv {q.questLevel || q.reqLevel}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              </div>
            ) : objectDetail ? (
              <div className="lf-entity-grid">
                <div className="lf-entity-main">
                  <div className="lf-section-card">
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "8px",
                        flexWrap: "wrap",
                      }}
                    >
                      <h2 style={{ margin: 0 }}>{objectDetail.name}</h2>
                      {objectDetail.objectType && (
                        <span className="lf-codex-chip neutral">
                          {objectDetail.objectType.toUpperCase()}
                        </span>
                      )}
                      {objectDetail.isCustomForever && <ForeverCustomBadge />}
                      <CrowdsourcedBadge />
                    </div>
                    <div className="lf-quest-meta-row">
                      <span>World Object #{objectDetail.id}</span>
                      {objectDetail.zoneName && (
                        <span>
                          Zone: <strong>{objectDetail.zoneName}</strong>
                        </span>
                      )}
                      {(objectDetail.openSamples ?? 0) > 0 && (
                        <span className="gold-accent">
                          <strong>
                            {objectDetail.openSamples!.toLocaleString()}
                          </strong>{" "}
                          Loots / Gathers Sampled
                        </span>
                      )}
                    </div>
                  </div>
                  <MultiZoneSpawnMap
                    flavor={objectDetail.flavor || flavor}
                    kind="object"
                    id={objectDetail.id}
                    entityName={objectDetail.name}
                    fallbackPinsByZone={(() => {
                      const byZone: Record<string, CodexZoneMapPin[]> = {};
                      const raw =
                        objectDetail.spawns && objectDetail.spawns.length > 0
                          ? objectDetail.spawns
                          : objectDetail.x > 0 && objectDetail.y > 0
                            ? [{ zoneName: objectDetail.zoneName, x: objectDetail.x, y: objectDetail.y, seenCount: 1 }]
                            : [];
                      for (const sp of raw) {
                        const z = (sp.zoneName || objectDetail.zoneName || "").trim();
                        if (!z || !(sp.x > 0 && sp.y > 0)) continue;
                        (byZone[z] ??= []).push({
                          kind: "object",
                          id: objectDetail.id,
                          name: objectDetail.name,
                          subName: objectDetail.objectType || "Node",
                          category: "object",
                          rank: 0,
                          faction: "",
                          minLevel: 0,
                          maxLevel: 0,
                          x: sp.x,
                          y: sp.y,
                          seenCount: sp.seenCount || 1,
                        });
                      }
                      return byZone;
                    })()}
                    onSelectEntity={(ent) => selectEntity(ent)}
                    onCopyWay={(cmd) => notify(`Copied: ${cmd}`)}
                  />
                  {(objectDetail.loot?.length ?? 0) > 0 && (
                    <div className="lf-section-card">
                      <h3>
                        Contained Loot ({objectDetail.loot!.length})
                      </h3>
                      <table className="lf-data-table">
                        <thead>
                          <tr>
                            <th>Item</th>
                            <th>Type</th>
                            <th style={{ textAlign: "right" }}>AH Value</th>
                            <th style={{ textAlign: "right" }}>Drop Rate</th>
                          </tr>
                        </thead>
                        <tbody>
                          {objectDetail.loot!.map((l) => (
                            <tr
                              key={l.itemId}
                              className="clickable"
                              onClick={() =>
                                selectEntity({ kind: "item", id: l.itemId })
                              }
                            >
                              <td>
                                <WowItemTrigger
                                  itemId={l.itemId}
                                  flavor={objectDetail.flavor}
                                  showIcon
                                  iconSize={26}
                                  seed={{
                                    name: l.itemName,
                                    quality: l.quality,
                                    icon: l.icon,
                                    itemLevel: l.itemLevel,
                                    reqLevel: l.reqLevel,
                                    typeLabel: l.typeLabel,
                                    subtypeLabel: l.subtypeLabel,
                                    marketCopper: l.marketCopper,
                                  }}
                                >
                                  <strong
                                    style={{ color: qualityHex(l.quality) }}
                                  >
                                    {l.itemName}
                                  </strong>
                                </WowItemTrigger>
                              </td>
                              <td className="meta">
                                {l.subtypeLabel || l.typeLabel}
                              </td>
                              <td style={{ textAlign: "right" }}>
                                {l.marketCopper ? (
                                  <CopperPrice copper={l.marketCopper} />
                                ) : (
                                  <span className="meta">—</span>
                                )}
                              </td>
                              <td style={{ textAlign: "right" }}>
                                {l.dropPct != null ? (
                                  <span className="gold-accent">
                                    <strong>{l.dropPct.toFixed(1)}%</strong>{" "}
                                    <span className="meta">
                                      ({l.dropCount}/{l.killSamples})
                                    </span>
                                  </span>
                                ) : (
                                  <span className="meta">Observed</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                  <CodexGraphTabs
                    flavor={objectDetail.flavor}
                    kind="object"
                    id={objectDetail.id}
                    onSelectEntity={(ent) => selectEntity(ent)}
                  />

                  <RelatedGuidesStrip
                    flavor={objectDetail.flavor}
                    kind="object"
                    id={objectDetail.id}
                    name={objectDetail.name}
                    zoneNames={[objectDetail.zoneName || ""]}
                  />

                  <CodexCommentsSection
                    flavor={objectDetail.flavor}
                    kind="object"
                    entityId={objectDetail.id}
                    entityName={objectDetail.name}
                    initialComments={objectDetail.comments}
                    authUser={props.authUser}
                    onRequestLogin={props.onRequestLogin}
                    onSelectEntity={(ent) => selectEntity(ent)}
                    notify={notify}
                  />
                </div>
                <div className="lf-entity-side">
                  {objectDetail.startsQuests.length > 0 && (
                    <div className="lf-section-card">
                      <h4>Starts Quests</h4>
                      <div className="lf-link-stack">
                        {objectDetail.startsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>! {q.name}</span>
                            <span className="meta">Lv {q.questLevel}</span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                  {objectDetail.endsQuests.length > 0 && (
                    <div className="lf-section-card">
                      <h4>Ends Quests</h4>
                      <div className="lf-link-stack">
                        {objectDetail.endsQuests.map((q) => (
                          <button
                            type="button"
                            key={q.id}
                            className="lf-link-row"
                            onClick={() =>
                              selectEntity({ kind: "quest", id: q.id })
                            }
                          >
                            <span>? {q.name}</span>
                            <span className="meta">Lv {q.questLevel}</span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              </div>
            ) : areaDetail ? (
              <CodexAreaDetailView
                area={areaDetail}
                authUser={props.authUser}
                onRequestLogin={props.onRequestLogin}
                onSelectEntity={(ent) => selectEntity(ent)}
                notify={notify}
              />
            ) : null}
          </div>
        ) : kindFilter === "area" || factionsMode ? null : !query.trim() && !zoneFilter ? (
          activeListId ? (
            <CodexListFilterPanel
              flavor={flavor}
              listId={activeListId}
              region={effectiveRegion}
              days={effectiveMarketDays}
              initialRealm={props.initialRealm}
              viewMode={viewMode}
              onChangeViewMode={handleChangeViewMode}
              onChangeDays={handleChangeMarketDays}
              onChangeRealm={props.onChangeMarketRealm}
              onExitList={() => handleSelectList(null)}
              onSelectItem={(itemId) =>
                selectEntity({ kind: "item", id: itemId })
              }
              notify={notify}
            />
          ) : (
            <CodexLandingLists
              flavor={flavor}
              onSelectList={(id) => handleSelectList(id)}
              notify={notify}
            />
          )
        ) : loadingList ? (
          <div className="empty-state">
            <RefreshIcon />
            <p>Searching LiteForge Codex...</p>
          </div>
        ) : results.length === 0 ? (
          <div className="empty-state">
            <GlobeIcon />
            <p>
              No {includeUnverified ? "matching" : "in-game verified"} entries found for{" "}
              <strong>{query || zoneFilter}</strong> in{" "}
              <strong>{flavor}</strong>.
            </p>
            <p className="meta" style={{ maxWidth: "520px" }}>
              {includeUnverified
                ? "Try a broader name, a numeric WoW ID, or switch the category tab above."
                : "LiteForge hides unverified client-datamined items & spells by default so results only reflect what exists live in-game."}
            </p>
            {!includeUnverified &&
              (kindFilter === "all" || kindFilter === "item" || kindFilter === "spell") && (
                <button
                  type="button"
                  className="lf-mini-btn"
                  style={{ marginTop: 10 }}
                  onClick={() => handleToggleIncludeUnverified(true)}
                >
                  Include unverified datamined entries
                </button>
              )}
          </div>
        ) : (
          <div className="lf-codex-results-wrap">
            {zoneFilter && (
              <div style={{ marginBottom: "18px" }}>
                <ZoneMinimap
                  zoneName={zoneOverview?.zoneName || zoneFilter}
                  pins={zoneOverview?.pins ?? []}
                  showFilterBar
                  onSelectEntity={(ent) => selectEntity(ent)}
                  onCopyWay={(cmd) => notify(`Copied: ${cmd}`)}
                />

                {(zoneOverview?.notableDrops?.length ?? 0) > 0 && (
                  <div
                    className="lf-section-card"
                    style={{ marginTop: "12px" }}
                  >
                    <h4 style={{ margin: "0 0 10px" }}>
                      Notable Drops in {zoneOverview!.zoneName}
                    </h4>
                    <div className="lf-item-pill-grid">
                      {zoneOverview!.notableDrops.slice(0, 12).map((it) => (
                        <button
                          key={it.id}
                          type="button"
                          className="lf-item-pill"
                          onClick={() =>
                            selectEntity({ kind: "item", id: it.id })
                          }
                        >
                          <WowItemTrigger
                            itemId={it.id}
                            flavor={flavor}
                            showIcon
                            iconSize={28}
                            seed={it}
                          >
                            <div style={{ textAlign: "left", minWidth: 0 }}>
                              <div
                                style={{
                                  color: qualityHex(it.quality),
                                  fontWeight: 600,
                                }}
                              >
                                {it.name}
                              </div>
                              <div className="meta">
                                {it.subtypeLabel || it.typeLabel}
                                {it.itemLevel > 0
                                  ? ` · iLvl ${it.itemLevel}`
                                  : ""}
                              </div>
                            </div>
                          </WowItemTrigger>
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}

            <div
              className="lf-results-caption"
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 12,
                flexWrap: "wrap",
              }}
            >
              <span>
                {query.trim() || zoneFilter
                  ? `Showing ${results.length} ${includeUnverified ? "" : "in-game verified "}matches${zoneFilter ? ` in ${zoneFilter}` : ""}`
                  : `Indexed Entries (${results.length})`}
              </span>
              <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                {(kindFilter === "all" || kindFilter === "item" || kindFilter === "spell") && (
                  <label
                    style={{
                      display: "inline-flex",
                      alignItems: "center",
                      gap: 6,
                      fontSize: "0.8rem",
                      color: "var(--lf-ink-muted, #94a3b8)",
                      cursor: "pointer",
                      userSelect: "none",
                    }}
                  >
                    <input
                      type="checkbox"
                      checked={includeUnverified}
                      onChange={(e) =>
                        handleToggleIncludeUnverified(e.currentTarget.checked)
                      }
                    />
                    <span>Include unverified datamined</span>
                  </label>
                )}
                <div className="lf-view-toggle" role="group" aria-label="View mode">
                  <button
                    type="button"
                    className={`lf-view-toggle-btn ${viewMode === "cards" ? "active" : ""}`}
                    aria-label="Rich card view"
                    title="Rich card view"
                    onClick={() => handleChangeViewMode("cards")}
                  >
                    <GridIcon />
                  </button>
                  <button
                    type="button"
                    className={`lf-view-toggle-btn ${viewMode === "list" ? "active" : ""}`}
                    aria-label="Simple list view"
                    title="Simple list view"
                    onClick={() => handleChangeViewMode("list")}
                  >
                    <ListIcon />
                  </button>
                </div>
              </div>
            </div>

            {viewMode === "cards" ? (
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "repeat(auto-fill, minmax(290px, 1fr))",
                  gap: 10,
                }}
              >
                {results.map((hit) => {
                  const href = buildCodexPath(hit.flavor || flavor, {
                    kind: hit.kind,
                    id: hit.id,
                  });
                  const handleAnchorClick = (
                    e: React.MouseEvent<HTMLAnchorElement>,
                  ) => {
                    if (
                      e.metaKey ||
                      e.ctrlKey ||
                      e.shiftKey ||
                      e.altKey ||
                      e.button !== 0
                    ) {
                      return;
                    }
                    e.preventDefault();
                    selectEntity({ kind: hit.kind, id: hit.id });
                  };
                  return (
                    <div
                      key={`${hit.kind}:${hit.id}`}
                      className="lf-section-card"
                      style={{
                        margin: 0,
                        cursor: "pointer",
                        display: "flex",
                        flexDirection: "column",
                        gap: 8,
                        opacity:
                          !hit.crowdsourced &&
                          (hit.kind === "item" || hit.kind === "spell")
                            ? 0.74
                            : 1,
                      }}
                      onClick={(e) => {
                        if ((e.target as HTMLElement)?.closest("a, button")) return;
                        selectEntity({ kind: hit.kind, id: hit.id });
                      }}
                    >
                      <div
                        style={{
                          display: "flex",
                          alignItems: "flex-start",
                          justifyContent: "space-between",
                          gap: 8,
                        }}
                      >
                        <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
                          {hit.kind === "item" ? (
                            <WowItemTrigger
                              itemId={hit.id}
                              flavor={hit.flavor || flavor}
                              showIcon
                              iconSize={34}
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
                              <a
                                href={href}
                                onClick={handleAnchorClick}
                                style={{
                                  color: qualityHex(hit.quality),
                                  fontWeight: 700,
                                  textDecoration: "none",
                                }}
                              >
                                {hit.name}
                              </a>
                            </WowItemTrigger>
                          ) : hit.kind === "spell" ? (
                            <WowSpellTrigger
                              spellId={hit.id}
                              flavor={hit.flavor || flavor}
                              showIcon
                              iconSize={34}
                              seedName={hit.name}
                              seedIcon={hit.icon}
                            >
                              <a
                                href={href}
                                onClick={handleAnchorClick}
                                style={{
                                  color: "#7ccdff",
                                  fontWeight: 700,
                                  textDecoration: "none",
                                }}
                              >
                                {hit.name}
                              </a>
                            </WowSpellTrigger>
                          ) : (
                            <a
                              href={href}
                              onClick={handleAnchorClick}
                              style={{
                                color: "#eef2f9",
                                fontWeight: 700,
                                textDecoration: "none",
                              }}
                            >
                              {hit.name}
                            </a>
                          )}
                        </div>
                        <span className={`lf-kind-tag ${hit.kind}`}>
                          {hit.kind.toUpperCase()}
                        </span>
                      </div>

                      <div
                        className="meta"
                        style={{
                          display: "flex",
                          alignItems: "center",
                          gap: 6,
                          flexWrap: "wrap",
                          fontSize: "0.82rem",
                        }}
                      >
                        <span>#{hit.id}</span>
                        {hit.subtitle && <span>· {hit.subtitle}</span>}
                        {hit.zone && !hit.subtitle.includes(hit.zone) && (
                          <button
                            type="button"
                            className="lf-inline-zone-link"
                            onClick={(e) => {
                              e.stopPropagation();
                              openZoneMinimap(hit.zone);
                            }}
                          >
                            · {hit.zone}
                          </button>
                        )}
                      </div>

                      {hit.matchedLine && (
                        <div
                          className="meta"
                          style={{ color: "#5eead4", fontSize: "12px" }}
                        >
                          Matched: &ldquo;{hit.matchedLine}&rdquo;
                        </div>
                      )}

                      <div
                        style={{
                          marginTop: "auto",
                          paddingTop: 6,
                          borderTop: "1px solid rgba(255,255,255,0.06)",
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 8,
                          flexWrap: "wrap",
                        }}
                      >
                        <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                          {hit.level > 0 && (
                            <span className="meta" style={{ fontSize: "0.8rem" }}>
                              {hit.kind === "item"
                                ? `iLvl ${hit.level}`
                                : `Lv ${hit.level}`}
                            </span>
                          )}
                          {hit.isCustomForever && <ForeverCustomBadge />}
                          {hit.crowdsourced && <CrowdsourcedBadge />}
                          <FactionBadge faction={hit.faction} />
                        </div>
                        {hit.marketCopper ? (
                          <CopperPrice copper={hit.marketCopper} />
                        ) : null}
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : (
            <table className="lf-data-table">
              <thead>
                <tr>
                  <th style={{ width: "84px" }}>Type</th>
                  <th>Name</th>
                  <th>Category / Zone</th>
                  <th style={{ width: "130px", textAlign: "right" }}>
                    AH / Level
                  </th>
                </tr>
              </thead>
              <tbody>
                {results.map((hit) => {
                  const href = buildCodexPath(hit.flavor || flavor, {
                    kind: hit.kind,
                    id: hit.id,
                  });
                  const handleAnchorClick = (
                    e: React.MouseEvent<HTMLAnchorElement>,
                  ) => {
                    if (
                      e.metaKey ||
                      e.ctrlKey ||
                      e.shiftKey ||
                      e.altKey ||
                      e.button !== 0
                    ) {
                      return;
                    }
                    e.preventDefault();
                    selectEntity({ kind: hit.kind, id: hit.id });
                  };
                  return (
                    <tr
                      key={`${hit.kind}:${hit.id}`}
                      className="clickable"
                      style={
                        !hit.crowdsourced &&
                        (hit.kind === "item" || hit.kind === "spell")
                          ? { opacity: 0.72 }
                          : undefined
                      }
                      onClick={(e) => {
                        const target = e.target as HTMLElement | null;
                        if (target?.closest("a, button")) return;
                        selectEntity({ kind: hit.kind, id: hit.id });
                      }}
                    >
                      <td>
                        <span className={`lf-kind-tag ${hit.kind}`}>
                          {hit.kind.toUpperCase()}
                        </span>
                      </td>
                      <td>
                        <div
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: "7px",
                            flexWrap: "wrap",
                          }}
                        >
                          {hit.kind === "item" ? (
                            <WowItemTrigger
                              itemId={hit.id}
                              flavor={hit.flavor || flavor}
                              showIcon
                              iconSize={26}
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
                              <a
                                href={href}
                                onClick={handleAnchorClick}
                                style={{
                                  color: qualityHex(hit.quality),
                                  fontWeight: 700,
                                  textDecoration: "none",
                                }}
                              >
                                {hit.name}
                              </a>
                            </WowItemTrigger>
                          ) : hit.kind === "spell" ? (
                            <WowSpellTrigger
                              spellId={hit.id}
                              flavor={hit.flavor || flavor}
                              showIcon
                              iconSize={26}
                              seedName={hit.name}
                              seedIcon={hit.icon}
                            >
                              <a
                                href={href}
                                onClick={handleAnchorClick}
                                style={{
                                  color: "#7ccdff",
                                  fontWeight: 700,
                                  textDecoration: "none",
                                }}
                              >
                                {hit.name}
                              </a>
                            </WowSpellTrigger>
                          ) : (
                            <a
                              href={href}
                              onClick={handleAnchorClick}
                              style={{
                                color: "#eef2f9",
                                fontWeight: 700,
                                textDecoration: "none",
                              }}
                            >
                              {hit.name}
                            </a>
                          )}
                          <span className="meta">#{hit.id}</span>
                          {!hit.crowdsourced &&
                            (hit.kind === "item" || hit.kind === "spell") && (
                              <span
                                className="meta"
                                style={{
                                  fontSize: "0.7rem",
                                  padding: "1px 6px",
                                  borderRadius: 4,
                                  border: "1px solid rgba(245, 158, 11, 0.3)",
                                  color: "#fbbf24",
                                }}
                                title="Present in client files, not yet confirmed in-game by a player"
                              >
                                Datamined
                              </span>
                            )}
                          {hit.isCustomForever && <ForeverCustomBadge />}
                          {hit.crowdsourced && <CrowdsourcedBadge />}
                          <FactionBadge faction={hit.faction} />
                        </div>
                        {hit.matchedLine && (
                          <div
                            className="meta"
                            style={{
                              marginTop: "3px",
                              color: "#5eead4",
                            fontSize: "12px",
                          }}
                        >
                          Matched: &ldquo;{hit.matchedLine}&rdquo;
                        </div>
                      )}
                    </td>
                    <td className="meta">
                      {hit.subtitle}
                      {hit.zone && !hit.subtitle.includes(hit.zone) ? (
                        <>
                          {" · "}
                          <button
                            type="button"
                            className="lf-inline-zone-link"
                            onClick={(e) => {
                              e.stopPropagation();
                              openZoneMinimap(hit.zone);
                            }}
                          >
                            {hit.zone}
                          </button>
                        </>
                      ) : null}
                    </td>
                    <td style={{ textAlign: "right" }}>
                      <div
                        style={{
                          display: "flex",
                          flexDirection: "column",
                          alignItems: "flex-end",
                          gap: "2px",
                        }}
                      >
                        {hit.marketCopper ? (
                          <span
                            title="Latest Auction House Buyout — click to open in Market"
                            onClick={(e) => {
                              if (props.onJumpToMarket) {
                                e.stopPropagation();
                                props.onJumpToMarket(hit.name, hit.id);
                              }
                            }}
                          >
                            <CopperPrice copper={hit.marketCopper} />
                          </span>
                        ) : null}
                        {hit.level > 0 ? (
                          <span className="meta">
                            {hit.kind === "item"
                              ? `iLvl ${hit.level}`
                              : `Lv ${hit.level}`}
                          </span>
                        ) : !hit.marketCopper ? (
                          <span className="meta">—</span>
                        ) : null}
                      </div>
                    </td>
                  </tr>
                  );
                })}
              </tbody>
            </table>
            )}

            {zoneFilter && (
              <CodexCommentsSection
                flavor={flavor}
                kind="zone"
                entityId={hashZoneEntityId(zoneFilter)}
                entityName={zoneFilter}
                loadOnMount
                authUser={props.authUser}
                onRequestLogin={props.onRequestLogin}
                onSelectEntity={(ent) => selectEntity(ent)}
                notify={notify}
              />
            )}
          </div>
        )}
      </div>

      {compareItems.length > 0 && (
        <div className={`lf-compare-drawer ${compareOpen ? "open" : ""}`}>
          <div className="lf-compare-bar">
            <button
              type="button"
              className="lf-compare-toggle"
              onClick={() => setCompareOpen((v) => !v)}
            >
              <strong>Compare ({compareItems.length}/3)</strong>
              <span className="meta">
                {compareOpen ? "Hide ▾" : "Show Side-by-Side ▴"}
              </span>
            </button>
            <button
              type="button"
              className="lf-mini-btn"
              onClick={() => {
                setCompareItems([]);
                setCompareOpen(false);
              }}
            >
              Clear
            </button>
          </div>
          {compareOpen && (
            <div className="lf-compare-grid">
              {compareItems.map((ci) => {
                const topDrop = ci.droppedBy?.[0];
                const marketCopper = ci.market?.latestCopper ?? null;
                return (
                  <div key={ci.id} className="lf-compare-col">
                    <div className="lf-compare-col-head">
                      <button
                        type="button"
                        style={{
                          padding: 0,
                          border: "none",
                          background: "transparent",
                          cursor: "pointer",
                          display: "flex",
                          alignItems: "center",
                          gap: 6,
                          flex: 1,
                          minWidth: 0,
                          textAlign: "left",
                        }}
                        onClick={() => selectEntity({ kind: "item", id: ci.id })}
                      >
                        <WowItemTrigger
                          flavor={flavor}
                          itemId={ci.id}
                          showIcon
                          iconSize={24}
                          seed={{
                            name: ci.name,
                            quality: ci.quality,
                            icon: ci.icon,
                          }}
                        >
                          <strong
                            style={{
                              color: qualityHex(ci.quality),
                              fontWeight: 700,
                              textAlign: "left",
                            }}
                          >
                            {ci.name}
                          </strong>
                        </WowItemTrigger>
                      </button>
                      <button
                        type="button"
                        className="lf-compare-remove"
                        aria-label={`Remove ${ci.name}`}
                        onClick={() =>
                          setCompareItems((prev) => prev.filter((x) => x.id !== ci.id))
                        }
                      >
                        ×
                      </button>
                    </div>
                    <div className="lf-compare-rows meta">
                      <div>
                        <span>Slot / Type</span>
                        <strong>{ci.subtypeLabel || ci.typeLabel || "—"}</strong>
                      </div>
                      <div>
                        <span>iLvl / Req</span>
                        <strong>
                          {ci.itemLevel || "—"} / {ci.reqLevel || "—"}
                        </strong>
                      </div>
                      <div>
                        <span>AH Min</span>
                        <strong>
                          {marketCopper != null ? (
                            <CopperPrice copper={marketCopper} />
                          ) : (
                            "—"
                          )}
                        </strong>
                      </div>
                      <div>
                        <span>Vendor</span>
                        <strong>
                          {ci.sellCopper > 0 ? (
                            <CopperPrice copper={ci.sellCopper} />
                          ) : (
                            "—"
                          )}
                        </strong>
                      </div>
                      <div>
                        <span>Top Drop</span>
                        <strong>
                          {topDrop
                            ? `${topDrop.npcName}${topDrop.dropPct != null ? ` (${topDrop.dropPct.toFixed(1)}%)` : ""}`
                            : "—"}
                        </strong>
                      </div>
                    </div>
                    {ci.tooltipLines && ci.tooltipLines.length > 0 && (
                      <div className="lf-compare-stats">
                        {ci.tooltipLines
                          .filter((ln) => /^(\+|Equip:|Use:|Armor|\d+ - \d+ Damage|Speed)/i.test(ln.trim()))
                          .slice(0, 6)
                          .map((ln, idx) => (
                            <div key={idx}>{ln}</div>
                          ))}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
