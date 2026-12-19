import { useEffect, useMemo, useRef, useState, type ChangeEvent, type FormEvent } from "react";
import { api } from "./api";
import {
  CheckIcon,
  CopyIcon,
  DownloadIcon,
  ExternalLinkIcon,
  FlameIcon,
  GlobeIcon,
  HelpCircleIcon,
  MapIcon,
  PackageIcon,
  RefreshIcon,
  SearchIcon,
  ShareIcon,
  TrashIcon,
  UndoIcon,
  UploadIcon,
  UserIcon,
} from "./icons";
import type {
  CommunityPackSummary,
  GuideAudience,
  GuideCharacterRecord,
  GuideClassPlan,
  GuideDataset,
  GuideLevelTraining,
  GuideLocation,
  GuidePath,
  GuideQuestObjective,
  GuideRouteSettings,
  GuideSpecPlan,
  GuideStatePayload,
  GuideStep,
  GuideTalentBracket,
  LevelingPacksState,
  LevelingPackSummary,
  LiteForgeAuthStatus,
  WowClient,
} from "./types";

interface GuideViewProps {
  activeClient: WowClient;
  authStatus: LiteForgeAuthStatus | null;
  onRequestLogin: (afterLogin?: () => void) => void;
  onInstallCompanion: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
}

const HORDE_RACES = ["tauren", "orc", "troll", "undead", "skyborne"] as const;
const ALLIANCE_RACES = ["human", "dwarf", "nightelf", "gnome", "skyborne"] as const;
const ALL_RACES = [
  "tauren",
  "orc",
  "troll",
  "undead",
  "skyborne",
  "human",
  "dwarf",
  "nightelf",
  "gnome",
] as const;
const CLASSES = [
  "druid",
  "hunter",
  "mage",
  "paladin",
  "priest",
  "rogue",
  "shaman",
  "warlock",
  "warrior",
] as const;
const HORDE_STARTS = ["tauren", "durotar"] as const;
const ALLIANCE_STARTS = ["elwynn", "dunmorogh", "teldrassil"] as const;

const RACE_CLASSES: Record<string, readonly string[]> = {
  tauren: ["druid", "hunter", "shaman", "warrior"],
  orc: ["hunter", "mage", "rogue", "shaman", "warlock", "warrior"],
  troll: ["hunter", "mage", "priest", "rogue", "shaman", "warlock", "warrior"],
  undead: ["mage", "paladin", "priest", "rogue", "warlock", "warrior"],
  skyborne: ["druid", "hunter", "mage", "rogue", "shaman", "warrior"],
  human: ["hunter", "mage", "paladin", "priest", "rogue", "warlock", "warrior"],
  dwarf: [
    "hunter",
    "mage",
    "paladin",
    "priest",
    "rogue",
    "shaman",
    "warlock",
    "warrior",
  ],
  nightelf: ["druid", "hunter", "mage", "priest", "rogue", "warrior"],
  gnome: ["hunter", "mage", "priest", "rogue", "warlock", "warrior"],
};

function isAllianceRace(race?: string, packFaction?: string): boolean {
  if (!race) return false;
  if (race === "skyborne") {
    return (packFaction ?? "").toLowerCase() === "alliance";
  }
  return ["human", "dwarf", "nightelf", "gnome"].includes(race);
}

function defaultStartForRace(race: string, packFaction?: string): string {
  if (race === "tauren") return "tauren";
  if (race === "skyborne") {
    return (packFaction ?? "").toLowerCase() === "alliance" ? "elwynn" : "tauren";
  }
  if (race === "human") return "elwynn";
  if (race === "dwarf" || race === "gnome") return "dunmorogh";
  if (race === "nightelf") return "teldrassil";
  return "durotar";
}

function startRouteLabel(start: string): string {
  switch (start) {
    case "tauren":
      return "Mulgore";
    case "durotar":
      return "Durotar";
    case "elwynn":
      return "Elwynn Forest";
    case "dunmorogh":
      return "Dun Morogh";
    case "teldrassil":
      return "Teldrassil";
    default:
      return choiceLabel(start);
  }
}

const DEFAULT_CLASS_SPECS: Record<string, string> = {
  druid: "feral",
  hunter: "bm",
  mage: "frost",
  paladin: "ret",
  priest: "shadow",
  rogue: "combat",
  shaman: "enhancement",
  warlock: "affliction",
  warrior: "arms",
};

function normalizeSpecForClass(cls?: string, spec?: string): string {
  const c = (cls ?? "").toLowerCase();
  const s = (spec ?? "").toLowerCase();
  if (c === "warrior") return s === "prot" ? "prot" : "arms";
  if (c === "paladin") return s === "prot" ? "prot" : "ret";
  return DEFAULT_CLASS_SPECS[c] ?? "";
}

function parseStepTrainLevel(step: GuideStep): number | null {
  if (step.category !== "train") return null;
  const m = step.text.match(/train level (\d+)/i) ?? step.section.match(/level (\d+)/i);
  if (!m) return null;
  const n = Number(m[1]);
  return n >= 2 && n <= 60 ? n : null;
}

const CATEGORY_META: Record<
  string,
  { label: string; short: string; color: string }
> = {
  accept: { label: "Accept quest", short: "Accept", color: "#eab308" },
  objectives: {
    label: "Quest objectives",
    short: "Objectives",
    color: "#f97316",
  },
  "turn-in": { label: "Turn in quest", short: "Turn in", color: "#22c55e" },
  travel: { label: "Travel", short: "Travel", color: "#38bdf8" },
  train: { label: "Train and learn", short: "Train", color: "#a855f7" },
  supplies: {
    label: "Supplies and inventory",
    short: "Supplies",
    color: "#14b8a6",
  },
  note: { label: "Route note", short: "Note", color: "#94a3b8" },
};

const OBJECTIVE_ACTIONS: Record<string, { label: string; desc: string }> = {
  progress: {
    label: "PROGRESS",
    desc: "Optional progress along the way. Continue even if incomplete.",
  },
  partial: {
    label: "PARTIALLY COMPLETE",
    desc: "Finish every listed objective now; other objectives come later.",
  },
  complete: {
    label: "COMPLETE",
    desc: "Finish the remaining quest objectives before moving on.",
  },
  start: {
    label: "START",
    desc: "Start the quest or its preparation as instructed.",
  },
  follow: {
    label: "FOLLOW",
    desc: "Follow the listed quest instruction.",
  },
};

type CompletedFilterMode = "recent-5" | "recent-10" | "recent-15" | "hidden" | "all";

function choiceLabel(val: string): string {
  if (!val) return "";
  if (val === "nightelf") return "Night Elf";
  return val.charAt(0).toUpperCase() + val.slice(1);
}

function guideClassColor(cls?: string | null): string {
  switch ((cls ?? "").replace(/\s+/g, "").toUpperCase()) {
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
      return "#d4a853";
  }
}

function classAvailableForRace(
  race?: string,
  cls?: string,
  packFaction?: string,
): boolean {
  if (!race || !cls) return false;
  if (race === "skyborne") {
    const fac = (packFaction ?? "").toLowerCase();
    if (fac === "horde" && cls === "mage") return false;
    if (fac === "alliance" && cls === "shaman") return false;
  }
  return RACE_CLASSES[race]?.includes(cls) ?? false;
}

function isRouteReady(s?: GuideRouteSettings | null): s is GuideRouteSettings {
  if (!s || !classAvailableForRace(s.race, s.class)) return false;
  if (isAllianceRace(s.race) || (s.race === "skyborne" && s.class === "mage")) {
    return !!s.start && s.start.trim().length > 0;
  }
  return (
    s.start === "tauren" ||
    s.start === "durotar" ||
    (s.race === "skyborne" && !!s.start && s.start.trim().length > 0)
  );
}

function routeLeg(settings: GuideRouteSettings): string {
  if (settings.start === "tauren") return "mulgore";
  if (settings.start === "durotar") return "durotar";
  return settings.start || "durotar";
}

function matchesAudience(
  audience: GuideAudience | undefined,
  settings: GuideRouteSettings | null | undefined,
): boolean {
  if (!audience) return true;
  if (!isRouteReady(settings)) return false;
  if (audience.anyOf && audience.anyOf.length > 0) {
    return audience.anyOf.some((rule) => matchesAudience(rule, settings));
  }
  const effSpec = normalizeSpecForClass(settings.class, settings.spec);
  return (
    (!audience.starts || audience.starts.includes(settings.start)) &&
    (!audience.legs || audience.legs.includes(routeLeg(settings))) &&
    (!audience.races || audience.races.includes(settings.race)) &&
    (!audience.classes || audience.classes.includes(settings.class)) &&
    (!audience.specs || audience.specs.includes(effSpec)) &&
    (!audience.excludeClasses || !audience.excludeClasses.includes(settings.class))
  );
}

function computeApplicableSteps(
  settings: GuideRouteSettings | null | undefined,
  steps: GuideStep[],
): GuideStep[] {
  if (!isRouteReady(settings)) return [];
  const selected = steps.filter((st) => matchesAudience(st.audience, settings));

  const placements = new Map<string, string>();
  for (const step of selected) {
    const rule = step.orderAfter?.find((r) =>
      matchesAudience(r.audience, settings),
    );
    if (rule) placements.set(step.id, rule.stepId);
  }

  const placed = new Set<string>();
  const visiting = new Set<string>();
  function place(id: string) {
    if (placed.has(id) || !placements.has(id) || visiting.has(id)) return;
    visiting.add(id);
    const anchor = placements.get(id)!;
    place(anchor);
    const sIdx = selected.findIndex((s) => s.id === id);
    if (sIdx >= 0 && selected.some((s) => s.id === anchor)) {
      const [st] = selected.splice(sIdx, 1);
      const aIdx = selected.findIndex((s) => s.id === anchor);
      selected.splice(aIdx + 1, 0, st);
    }
    visiting.delete(id);
    placed.add(id);
  }
  for (const id of placements.keys()) place(id);

  for (const step of selected.filter((s) => s.orderBefore)) {
    const anchor = step.orderBefore!;
    if (step.id === anchor || !selected.some((a) => a.id === anchor)) continue;
    const sIdx = selected.indexOf(step);
    if (sIdx >= 0) {
      selected.splice(sIdx, 1);
      const aIdx = selected.findIndex((a) => a.id === anchor);
      selected.splice(aIdx, 0, step);
    }
  }
  return selected;
}

function getStepStatus(
  progress: Record<string, string> | undefined,
  step: GuideStep,
): string | null {
  const p = progress ?? {};
  if (Object.prototype.hasOwnProperty.call(p, step.id)) {
    return p[step.id] || null;
  }
  if (
    step.questTracking &&
    step.orderBefore &&
    (p[step.orderBefore] === "done" || p[step.orderBefore] === "skipped")
  ) {
    return p[step.orderBefore];
  }
  if (!step.completionFrom?.length) return null;
  const statuses = step.completionFrom.map((id) => p[id]);
  if (statuses.some((st) => !st)) return null;
  if (statuses.includes("deferred")) return "deferred";
  return statuses.every((st) => st === "done") ? "done" : "skipped";
}

function resolveStepText(
  step: GuideStep,
  settings: GuideRouteSettings | null | undefined,
): string {
  if (!isRouteReady(settings)) return step.text;
  return (
    step.textVariants?.find((v) => matchesAudience(v.audience, settings))
      ?.text ?? step.text
  );
}

function formatLocationText(loc: GuideLocation): string {
  const fmt = (n: number) => Number(n).toFixed(1).replace(/\.0$/, "");
  let text = loc.zone;
  if (loc.coordinates && loc.coordinates.length >= 2) {
    text += ` (${loc.coordinates.slice(0, 2).map(fmt).join(", ")})`;
  } else if (loc.area && loc.area.length >= 4) {
    const [x1, y1, x2, y2] = loc.area.map(fmt);
    text += ` (${x1}–${x2}, ${y1}–${y2})`;
  }
  if (loc.note) text += ` — ${loc.note}`;
  return text;
}

function getRouteWarnings(settings: GuideRouteSettings | null | undefined): string[] {
  if (!isRouteReady(settings)) return [];
  const { race, class: cls, start } = settings;
  if (isAllianceRace(race)) return [];
  const mulgore = start === "tauren";
  const warnings: string[] = [];
  if ((race === "tauren" && mulgore) || ((race === "orc" || race === "troll") && !mulgore)) {
    return [];
  }
  if ((race === "tauren" && !mulgore) || ((race === "orc" || race === "troll") && mulgore)) {
    warnings.push(
      "This route adds travel after your native starting area. Levels 1–6 still follow your race's opening quests.",
    );
  }
  if (cls === "hunter" && (race === "tauren") !== mulgore) {
    warnings.push(
      race === "tauren"
        ? "At level 10, return to Bloodhoof Village for Tauren pet taming and Thunder Bluff pet training, then rejoin Durotar."
        : "At level 10, return to Razor Hill for Orc/Troll pet taming and Orgrimmar pet training, then rejoin Mulgore.",
    );
  }
  if (cls === "druid" && !mulgore) {
    warnings.push(
      "Durotar has no Druid trainer. Level 8 training waits until the level 10 Thunder Bluff & Bear Form trip.",
    );
  }
  if (mulgore && ["mage", "priest", "rogue"].includes(cls)) {
    warnings.push(
      "Bloodhoof Village has no trainer for your class. Level 8 training waits until the level 10 Thunder Bluff visit.",
    );
  }
  if (mulgore && cls === "warlock") {
    warnings.push(
      "Mulgore Warlocks postpone level 8 training until the level 10 Orgrimmar trip (including Skull Rock & Voidwalker).",
    );
  }
  if (mulgore && cls === "warrior") {
    warnings.push(
      "Defensive Stance at level 10 requires an excursion to Far Watch Post and Thunder Ridge in Durotar.",
    );
  }
  if (mulgore && cls === "shaman") {
    warnings.push(
      "The level 10 Fire Totem chain requires a Barrens & Durotar excursion before returning to Mulgore.",
    );
  }
  if (cls === "priest" && race === "troll" && mulgore) {
    warnings.push(
      "Hex of Weakness requires an additional level 10 visit to Orgrimmar before returning to Mulgore.",
    );
  }
  if (cls === "paladin") {
    warnings.push(
      "Paladins keep a Brill hearth for level 10 training and return to Eastern Kingdoms at level 12 for Redemption.",
    );
  }
  return warnings;
}

function buildTrackerCommand(
  step: GuideStep,
  settings: GuideRouteSettings | null | undefined,
): { quests: { id: number; name: string }[]; command: string } | null {
  if (!step.questTracking || !isRouteReady(settings)) return null;
  const variant = step.questTracking.variants.find((v) =>
    matchesAudience(v.audience, settings),
  );
  if (!variant || !variant.quests.length) return null;
  const ids = variant.quests.map((q) => q.id);
  const command = `/run local q=C_QuestLog for i=q.GetNumQuestWatches(),1,-1 do q.RemoveQuestWatch(q.GetQuestIDForQuestWatchIndex(i)) end for _,id in ipairs({${ids.join(",")}}) do if q.IsOnQuest(id) then q.AddQuestWatch(id) end end`;
  return { quests: variant.quests, command };
}

function formatTimeAgo(unixSec: number): string {
  if (!unixSec) return "never";
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSec);
  if (diff < 60) return "just now";
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}

function stepQuestIds(
  step: GuideStep,
  settings: GuideRouteSettings | null | undefined,
): number[] {
  const progOnly = new Set<number>();
  if (step.category === "objectives" && step.questObjectives?.length) {
    const nonProg = new Set<number>();
    for (const o of step.questObjectives) {
      if (!matchesAudience(o.audience, settings)) continue;
      if (o.questId && o.questId > 0) {
        if (o.action === "progress") progOnly.add(o.questId);
        else nonProg.add(o.questId);
      }
    }
    for (const q of nonProg) progOnly.delete(q);
  }
  const out: number[] = [];
  const add = (q?: number) => {
    if (q && q > 0 && !progOnly.has(q) && !out.includes(q)) out.push(q);
  };
  add(step.questId);
  step.questIds?.forEach(add);
  step.questObjectives?.forEach((o) => {
    if (o.action !== "progress" && matchesAudience(o.audience, settings)) {
      add(o.questId);
    }
  });
  return out;
}

export function GuideView({
  activeClient,
  authStatus,
  onRequestLogin,
  onInstallCompanion,
  showToast,
}: GuideViewProps) {
  const [dataset, setDataset] = useState<GuideDataset | null>(null);
  const [guideState, setGuideState] = useState<GuideStatePayload | null>(null);
  const [packsState, setPacksState] = useState<LevelingPacksState | null>(null);
  const [loading, setLoading] = useState(true);
  const [syncing, setSyncing] = useState(false);
  const [refreshingGuide, setRefreshingGuide] = useState(false);
  const [installingComp, setInstallingComp] = useState(false);

  const [packsModalOpen, setPacksModalOpen] = useState(false);
  const [packsTab, setPacksTab] = useState<"local" | "community">("local");
  const [pastePackOpen, setPastePackOpen] = useState(false);
  const [pastePackInput, setPastePackInput] = useState("");
  const [busyPackAction, setBusyPackAction] = useState<string | null>(null);
  const [publishPackDraft, setPublishPackDraft] = useState<{
    localPackId: string;
    name: string;
    tagline: string;
    description: string;
    flavor: string;
    faction: string;
    version: string;
    tagsInput: string;
    isUpdate: boolean;
  } | null>(null);
  const [publishingPack, setPublishingPack] = useState(false);

  const [communityPacks, setCommunityPacks] = useState<CommunityPackSummary[]>(
    [],
  );
  const [communityTotal, setCommunityTotal] = useState(0);
  const [loadingCommunity, setLoadingCommunity] = useState(false);
  const [communityQuery, setCommunityQuery] = useState("");
  const [communityFaction, setCommunityFaction] = useState<
    "all" | "horde" | "alliance"
  >("all");
  const [communityFlavorFilter, setCommunityFlavorFilter] = useState<
    "client" | "all"
  >("client");
  const [communitySort, setCommunitySort] = useState<
    "popular" | "recent" | "name"
  >("popular");
  const [communityMineOnly, setCommunityMineOnly] = useState(false);

  const [routePanelOpen, setRoutePanelOpen] = useState(false);
  const [buildPanelOpen, setBuildPanelOpen] = useState(false);
  const [buildTab, setBuildTab] = useState<"skills" | "talents" | "guide">("skills");
  const [showAllSkillLevels, setShowAllSkillLevels] = useState(false);
  const [deferredOpen, setDeferredOpen] = useState(false);
  const [helpOpen, setHelpOpen] = useState(false);
  const [helpTab, setHelpTab] = useState<"ingame" | "how" | "backup">("ingame");

  const [addingChar, setAddingChar] = useState(false);
  const [newCharName, setNewCharName] = useState("");
  const [renamingChar, setRenamingChar] = useState(false);
  const [renameDraft, setRenameDraft] = useState("");
  const [manualCatchUpLevel, setManualCatchUpLevel] = useState<string>("");
  const [catchingUpLevel, setCatchingUpLevel] = useState(false);

  const [completedFilter, setCompletedFilter] =
    useState<CompletedFilterMode>("recent-5");
  const [categoryFilter, setCategoryFilter] = useState<string>("all");
  const [chapterFilter, setChapterFilter] = useState<string>("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [rewindTargetId, setRewindTargetId] = useState<string>("");
  const [noteDrafts, setNoteDrafts] = useState<Record<string, string>>({});
  const [collapsedPaths, setCollapsedPaths] = useState<Record<string, boolean>>(
    {},
  );
  const [copiedStepId, setCopiedStepId] = useState<string | null>(null);

  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const packFileInputRef = useRef<HTMLInputElement | null>(null);
  const lastSeenByCharRef = useRef<Record<string, number>>({});
  const pollInFlightRef = useRef(false);

  function recordSeenTimestamps(st: GuideStatePayload) {
    const next: Record<string, number> = {};
    for (const c of st.characters) {
      next[c.id] = c.live?.lastSeen ?? 0;
    }
    lastSeenByCharRef.current = next;
  }

  async function reloadActiveGuideAndPacks() {
    const [ds, st, ps] = await Promise.all([
      api.getLevelingGuideDataset(),
      api.getGuideState(activeClient, null),
      api.listLevelingPacks(),
    ]);
    recordSeenTimestamps(st);
    setDataset(ds);
    setGuideState(st);
    setPacksState(ps);
    return { ds, st, ps };
  }

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    lastSeenByCharRef.current = {};
    Promise.all([
      api.getLevelingGuideDataset(),
      api.getGuideState(activeClient, null),
      api.listLevelingPacks().catch(() => null),
    ])
      .then(([ds, st, ps]) => {
        if (cancelled) return;
        recordSeenTimestamps(st);
        setDataset(ds);
        setGuideState(st);
        if (ps) setPacksState(ps);
        if (st.syncNote) showToast(st.syncNote);
      })
      .catch((err) => {
        if (!cancelled) showToast(String(err), true);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [activeClient.id, activeClient.addonsPath]);

  // Automatically poll Companion SavedVariables every 4s (and on window focus)
  // so /reload, quest turn-ins, or character switches in WoW update LiteForge hands-free.
  useEffect(() => {
    let disposed = false;

    const pollSavedVariables = async () => {
      if (disposed || pollInFlightRef.current) return;
      if (typeof document !== "undefined" && document.visibilityState === "hidden") {
        return;
      }
      pollInFlightRef.current = true;
      try {
        let st = await api.getGuideState(activeClient, null);
        if (disposed) return;

        // If a different addon-tracked character's lastSeen timestamp just advanced in WoW,
        // automatically follow that newly active character.
        const prevMap = lastSeenByCharRef.current;
        let newlyPlayedId: string | null = null;
        let newestSeen = 0;
        for (const c of st.characters) {
          const curSeen = c.live?.lastSeen ?? 0;
          const prevSeen = prevMap[c.id] ?? 0;
          if (curSeen > 0 && prevSeen > 0 && curSeen > prevSeen && curSeen > newestSeen) {
            newestSeen = curSeen;
            newlyPlayedId = c.id;
          }
        }
        recordSeenTimestamps(st);

        if (newlyPlayedId && newlyPlayedId !== st.lastCharacterId) {
          st = await api.selectGuideCharacter(activeClient, newlyPlayedId);
          if (disposed) return;
          recordSeenTimestamps(st);
        }

        setGuideState(st);
        if (st.syncNote) showToast(st.syncNote);
      } catch {
        // Ignore transient file read races while WoW is mid-write
      } finally {
        pollInFlightRef.current = false;
      }
    };

    const onFocus = () => void pollSavedVariables();
    window.addEventListener("focus", onFocus);
    const timer = window.setInterval(() => void pollSavedVariables(), 4000);
    return () => {
      disposed = true;
      window.removeEventListener("focus", onFocus);
      window.clearInterval(timer);
    };
  }, [activeClient]);

  const activeChar: GuideCharacterRecord | null = useMemo(() => {
    if (!guideState || !guideState.characters.length) return null;
    return (
      guideState.characters.find((c) => c.id === guideState.lastCharacterId) ??
      guideState.characters[0]
    );
  }, [guideState]);

  const ready = isRouteReady(activeChar?.settings);

  useEffect(() => {
    if (activeChar && !isRouteReady(activeChar.settings)) {
      setRoutePanelOpen(true);
    } else {
      setRoutePanelOpen(false);
    }
  }, [activeChar?.id, ready]);

  const applicableSteps = useMemo(() => {
    if (!dataset || !activeChar || !ready) return [];
    return computeApplicableSteps(activeChar.settings, dataset.steps);
  }, [dataset, activeChar?.settings, ready]);

  const stepNumberMap = useMemo(() => {
    const m = new Map<string, number>();
    applicableSteps.forEach((s, idx) => m.set(s.id, idx + 1));
    return m;
  }, [applicableSteps]);

  const classPlanByClass = useMemo(() => {
    const m = new Map<string, GuideClassPlan>();
    dataset?.classGuides?.forEach((cg) => m.set(cg.class.toLowerCase(), cg));
    return m;
  }, [dataset]);

  const activeClassName = useMemo(() => {
    return (
      activeChar?.settings?.class ||
      (activeChar?.live?.classFile && activeChar.live.classFile !== "UNKNOWN"
        ? activeChar.live.classFile.toLowerCase()
        : "")
    );
  }, [activeChar]);

  const activeClassPlan = useMemo(
    () => (activeClassName ? classPlanByClass.get(activeClassName) ?? null : null),
    [classPlanByClass, activeClassName],
  );

  const activeSpecId = useMemo(
    () => normalizeSpecForClass(activeClassName, activeChar?.settings?.spec),
    [activeClassName, activeChar?.settings?.spec],
  );

  const activeSpecPlan: GuideSpecPlan | null = useMemo(() => {
    if (!activeClassPlan) return null;
    return (
      activeClassPlan.specs.find((s) => s.id === activeSpecId) ??
      activeClassPlan.specs[0] ??
      null
    );
  }, [activeClassPlan, activeSpecId]);

  useEffect(() => {
    const liveLvl = activeChar?.live?.level ?? 0;
    if (liveLvl >= 2 && liveLvl <= 60) {
      setManualCatchUpLevel(String(liveLvl));
    } else if (!manualCatchUpLevel) {
      setManualCatchUpLevel("35");
    }
  }, [activeChar?.id, activeChar?.live?.level]);

  const pathById = useMemo(() => {
    const m = new Map<string, GuidePath>();
    dataset?.paths.forEach((p) => m.set(p.id, p));
    return m;
  }, [dataset]);

  const liveCompletedSet = useMemo(
    () => new Set(activeChar?.live?.completedQuestIds ?? []),
    [activeChar?.live],
  );

  const liveActiveMap = useMemo(() => {
    const m = new Map<number, { complete: boolean; text?: string }>();
    activeChar?.live?.activeQuests.forEach((aq) =>
      m.set(aq.questId, { complete: aq.complete, text: aq.objectivesText }),
    );
    return m;
  }, [activeChar?.live]);

  const summaryInfo = useMemo(() => {
    let done = 0;
    let skipped = 0;
    const deferred: GuideStep[] = [];
    let nextStep: GuideStep | null = null;
    const finishedIds: string[] = [];

    for (const st of applicableSteps) {
      const status = getStepStatus(activeChar?.progress, st);
      if (status === "done") {
        done++;
        finishedIds.push(st.id);
      } else if (status === "skipped") {
        skipped++;
        finishedIds.push(st.id);
      } else if (status === "deferred") {
        deferred.push(st);
      } else if (!nextStep) {
        nextStep = st;
      }
    }
    return {
      done,
      skipped,
      deferred,
      nextStep,
      finishedIds,
      total: applicableSteps.length,
    };
  }, [applicableSteps, activeChar?.progress]);

  useEffect(() => {
    if (summaryInfo.nextStep) {
      setRewindTargetId(summaryInfo.nextStep.id);
    } else if (applicableSteps.length > 0) {
      setRewindTargetId(applicableSteps[applicableSteps.length - 1].id);
    }
  }, [summaryInfo.nextStep?.id, activeChar?.id, applicableSteps.length]);

  const shownFinishedSet = useMemo(() => {
    if (completedFilter === "all") return new Set(summaryInfo.finishedIds);
    if (completedFilter === "hidden") return new Set<string>();
    const count =
      completedFilter === "recent-5"
        ? 5
        : completedFilter === "recent-10"
          ? 10
          : 15;
    return new Set(summaryInfo.finishedIds.slice(-count));
  }, [completedFilter, summaryInfo.finishedIds]);

  const visibleSteps = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return applicableSteps.filter((st) => {
      const status = getStepStatus(activeChar?.progress, st);
      if (status === "deferred") return false;
      if (!q && categoryFilter === "all" && chapterFilter === "all") {
        if (status && !shownFinishedSet.has(st.id)) return false;
      }
      if (chapterFilter !== "all" && st.chapter !== chapterFilter) {
        return false;
      }
      if (
        categoryFilter !== "all" &&
        st.category !== categoryFilter &&
        !st.secondaryCategories.includes(categoryFilter)
      ) {
        return false;
      }
      if (q) {
        const text = resolveStepText(st, activeChar?.settings).toLowerCase();
        const sec = st.section.toLowerCase();
        const locMatch = st.locations?.some(
          (l) =>
            l.name.toLowerCase().includes(q) || l.zone.toLowerCase().includes(q),
        );
        const objMatch = st.questObjectives?.some((o) =>
          o.quest.toLowerCase().includes(q),
        );
        if (!text.includes(q) && !sec.includes(q) && !locMatch && !objMatch) {
          return false;
        }
      }
      return true;
    });
  }, [
    applicableSteps,
    activeChar?.progress,
    activeChar?.settings,
    shownFinishedSet,
    categoryFilter,
    chapterFilter,
    searchQuery,
  ]);

  // Group contiguous dungeon/path blocks cleanly
  const groupedBlocks = useMemo(() => {
    const blocks: Array<
      | { kind: "single"; step: GuideStep }
      | { kind: "path"; path: GuidePath; steps: GuideStep[] }
    > = [];
    for (const st of visibleSteps) {
      const p = st.path ? pathById.get(st.path) : undefined;
      if (p) {
        const last = blocks[blocks.length - 1];
        if (last && last.kind === "path" && last.path.id === p.id) {
          last.steps.push(st);
        } else {
          blocks.push({ kind: "path", path: p, steps: [st] });
        }
      } else {
        blocks.push({ kind: "single", step: st });
      }
    }
    return blocks;
  }, [visibleSteps, pathById]);

  async function handleSyncFromWow(catchUp = true) {
    setSyncing(true);
    try {
      const st = await api.getGuideState(
        activeClient,
        catchUp ? activeChar?.id ?? null : null,
      );
      setGuideState(st);
      showToast(
        st.syncNote ??
          "Synced with LiteForge Companion SavedVariables & updated WoW sync file.",
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setSyncing(false);
    }
  }

  async function handleRefreshUpstreamGuide() {
    setRefreshingGuide(true);
    try {
      const ds = await api.refreshLevelingGuide(activeClient);
      setDataset(ds);
      const st = await api.getGuideState(activeClient, null);
      setGuideState(st);
      showToast(
        `Updated leveling guide from rizzydoors.com/guide (${ds.steps.length.toLocaleString()} steps).`,
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setRefreshingGuide(false);
    }
  }

  async function handleInstallOrUpgradeCompanion() {
    setInstallingComp(true);
    try {
      await onInstallCompanion();
      const st = await api.getGuideState(activeClient, activeChar?.id ?? null);
      setGuideState(st);
      showToast(
        "Installed LiteForge Companion with In-Game Leveling Guide HUD! Type /reload or /lfguide in WoW.",
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setInstallingComp(false);
    }
  }

  async function handleRouteField(
    field: "race" | "class" | "start" | "spec",
    val: string,
  ) {
    if (!activeChar) return;
    const prev = activeChar.settings ?? { race: "", class: "", start: "", spec: "" };
    const next: GuideRouteSettings = { ...prev, [field]: val };
    const packFac = activePackSummary?.faction ?? "horde";
    if (field === "race") {
      const nextIsAlli = isAllianceRace(val, packFac);
      const prevWasAlli = isAllianceRace(prev.race, packFac);
      if (!classAvailableForRace(val, next.class, packFac)) {
        next.class = "";
        next.start = "";
        next.spec = "";
      } else {
        if (!next.start || nextIsAlli !== prevWasAlli) {
          next.start = defaultStartForRace(val, packFac);
        }
        next.spec = normalizeSpecForClass(next.class, next.spec);
      }
    } else if (field === "class") {
      if (!next.start) {
        next.start = defaultStartForRace(next.race, packFac);
      }
      next.spec = normalizeSpecForClass(val, "");
    } else if (field === "start") {
      next.spec = normalizeSpecForClass(next.class, next.spec);
    }
    try {
      const st = await api.updateGuideRouteSettings(
        activeClient,
        activeChar.id,
        next,
      );
      setGuideState(st);
      if (field === "start" && isRouteReady(next)) {
        setRoutePanelOpen(false);
      }
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function handleLevelCatchUp(overrideLvl?: number) {
    if (!activeChar) return;
    setCatchingUpLevel(true);
    try {
      const st = await api.catchUpGuideByLevel(
        activeClient,
        activeChar.id,
        overrideLvl ?? null,
      );
      setGuideState(st);
      if (st.syncNote) showToast(st.syncNote);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setCatchingUpLevel(false);
    }
  }

  async function handleSetStepStatus(stepId: string, status: string | null) {
    if (!activeChar) return;
    try {
      const st = await api.setGuideStepStatus(
        activeClient,
        activeChar.id,
        stepId,
        status,
      );
      setGuideState(st);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function handleAddCharacter(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const trimmed = newCharName.trim();
    if (!trimmed) return;
    try {
      const st = await api.addGuideCharacter(activeClient, trimmed);
      setGuideState(st);
      setNewCharName("");
      setAddingChar(false);
      setRoutePanelOpen(true);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function handleRenameSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (!activeChar || !renameDraft.trim()) return;
    try {
      const st = await api.renameGuideCharacter(
        activeClient,
        activeChar.id,
        renameDraft.trim(),
      );
      setGuideState(st);
      setRenamingChar(false);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function handleDeleteCharacter() {
    if (!activeChar) return;
    if (
      !confirm(
        `Remove ${activeChar.name} and their saved leveling progress from LiteForge?`,
      )
    ) {
      return;
    }
    try {
      const st = await api.deleteGuideCharacter(activeClient, activeChar.id);
      setGuideState(st);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function handleSetActiveStep(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (!activeChar || !rewindTargetId) return;
    try {
      const st = await api.setGuideActiveStep(
        activeClient,
        activeChar.id,
        rewindTargetId,
      );
      setGuideState(st);
      showToast("Active step updated (Undo is available).");
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function handleExportBackup() {
    try {
      const json = await api.exportGuideBackup();
      const blob = new Blob([json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `wow-forever-progress-${new Date().toISOString().slice(0, 10)}.json`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 5000);
      showToast("Exported rizzydoors.com/guide compatible JSON backup.");
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function handleImportFile(e: ChangeEvent<HTMLInputElement>) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    try {
      const raw = await file.text();
      const st = await api.importGuideBackup(activeClient, raw);
      setGuideState(st);
      showToast("Imported guide progress backup.");
    } catch (err) {
      showToast(String(err), true);
    }
  }

  const activePackSummary: LevelingPackSummary | null = useMemo(() => {
    if (!packsState) return null;
    return (
      packsState.packs.find((p) => p.id === packsState.activePackId) ??
      packsState.packs.find((p) => p.isActive) ??
      packsState.packs[0] ??
      null
    );
  }, [packsState]);

  async function refreshCommunityLevelingPacks() {
    setLoadingCommunity(true);
    try {
      const res = await api.searchCommunityPacks({
        kind: "leveling",
        flavor:
          communityFlavorFilter === "client" ? activeClient.flavor : null,
        faction: communityFaction === "all" ? null : communityFaction,
        query: communityQuery.trim(),
        sort: communitySort,
        mineOnly: communityMineOnly,
      });
      setCommunityPacks(res.packs);
      setCommunityTotal(res.total);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setLoadingCommunity(false);
    }
  }

  useEffect(() => {
    if (!packsModalOpen || packsTab !== "community") return;
    const t = setTimeout(() => {
      void refreshCommunityLevelingPacks();
    }, 180);
    return () => clearTimeout(t);
  }, [
    packsModalOpen,
    packsTab,
    communityQuery,
    communityFaction,
    communityFlavorFilter,
    communitySort,
    communityMineOnly,
    activeClient.flavor,
    authStatus?.loggedIn,
  ]);

  function downloadJsonText(filename: string, jsonText: string) {
    const blob = new Blob([jsonText], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 5000);
  }

  function handleDownloadStarterTemplateJson() {
    const template = {
      format: "liteforge-leveling-pack",
      formatVersion: 1,
      meta: {
        id: `custom-${activeClient.flavor}-pack`,
        name: `My ${activeClient.name} Leveling Pack`,
        tagline: "Custom questing route with in-game LiteForge Companion HUD sync",
        description:
          "Edit chapters and steps in your favorite JSON editor, then import or upload under your Battle.net BattleTag.",
        flavor: activeClient.flavor,
        faction: "horde",
        version: "1.0.0",
        tags: [activeClient.flavor, "custom", "1-60"],
        author: authStatus?.user?.battletag ?? "Community Author",
      },
      dataset: {
        version: 1,
        generatedAt: new Date().toISOString(),
        chapters: [
          {
            id: "ch-opening",
            title: "Chapter 1: Opening Hub (Lv 1–12)",
            summary: "Starter zone loop and initial class training.",
          },
        ],
        paths: [],
        steps: [
          {
            id: "custom-0001",
            chapter: "ch-opening",
            section: "Valley of Trials (Lv 1–6)",
            category: "accept",
            secondaryCategories: [],
            conditions: [],
            text: "Accept Your Place In The World from Kaltunk.",
            questId: 4641,
            targetLevel: 1,
            locations: [
              {
                name: "Kaltunk",
                zone: "Durotar",
                coordinates: [43.3, 68.5],
                purpose: "Accept",
              },
            ],
          },
          {
            id: "custom-0002",
            chapter: "ch-opening",
            section: "Valley of Trials (Lv 1–6)",
            category: "turn-in",
            secondaryCategories: ["accept"],
            conditions: [],
            text: "Turn in Your Place In The World to Gornek and accept Cutting Teeth.",
            questIds: [4641],
            targetLevel: 1,
            locations: [
              {
                name: "Gornek",
                zone: "Durotar",
                coordinates: [42.1, 68.4],
                purpose: "Turn in",
              },
            ],
          },
          {
            id: "custom-0003",
            chapter: "ch-opening",
            section: "Valley of Trials (Lv 1–6)",
            category: "objectives",
            secondaryCategories: [],
            conditions: [],
            text: "Kill Mottled Boars around the compound to finish Cutting Teeth.",
            questId: 788,
            targetLevel: 2,
            questObjectives: [
              {
                quest: "Cutting Teeth",
                questId: 788,
                action: "complete",
                requirements: ["Slay 10 Mottled Boars"],
              },
            ],
          },
        ],
      },
    };
    downloadJsonText(
      "liteforge-leveling-pack-template.json",
      JSON.stringify(template, null, 2),
    );
    showToast("Downloaded starter Leveling Pack JSON template.");
  }

  async function handleExportPackJson(pack: LevelingPackSummary) {
    setBusyPackAction(`export:${pack.id}`);
    try {
      const json = await api.exportLevelingPackJson(pack.id);
      const safeName = pack.name
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-")
        .replace(/^-+|-+$/g, "");
      downloadJsonText(`${safeName || "leveling-pack"}-v${pack.version}.json`, json);
      showToast(`Exported "${pack.name}" as JSON.`);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyPackAction(null);
    }
  }

  async function handleCopyPackShareCode(pack: LevelingPackSummary) {
    setBusyPackAction(`share:${pack.id}`);
    try {
      const code = await api.encodeLevelingPackShareCode(pack.id);
      await navigator.clipboard.writeText(code);
      showToast(`Copied LFG1 share code for "${pack.name}" to clipboard.`);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyPackAction(null);
    }
  }

  async function handleActivateLevelingPack(pack: LevelingPackSummary) {
    if (pack.isActive) return;
    setBusyPackAction(`activate:${pack.id}`);
    try {
      await api.activateLevelingPack(activeClient, pack.id);
      await reloadActiveGuideAndPacks();
      showToast(
        `Activated "${pack.name}" (${pack.stepCount.toLocaleString()} steps) & synced to LiteForge Companion.`,
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyPackAction(null);
    }
  }

  async function handleImportPackRaw(raw: string, activate: boolean) {
    if (!raw.trim()) return;
    setBusyPackAction("import");
    try {
      const summary = await api.importLevelingPackInput(
        activeClient,
        raw,
        activate,
      );
      await reloadActiveGuideAndPacks();
      setPastePackInput("");
      setPastePackOpen(false);
      showToast(
        activate
          ? `Imported & activated "${summary.name}" (${summary.stepCount.toLocaleString()} steps) — synced to Companion!`
          : `Imported "${summary.name}" (${summary.stepCount.toLocaleString()} steps) to your pack library.`,
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyPackAction(null);
    }
  }

  async function handleImportPackFileChange(e: ChangeEvent<HTMLInputElement>) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    try {
      const raw = await file.text();
      await handleImportPackRaw(raw, true);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function handleDeleteLocalPack(pack: LevelingPackSummary) {
    if (pack.isBuiltin) return;
    if (!confirm(`Delete local leveling pack "${pack.name}"?`)) return;
    setBusyPackAction(`delete:${pack.id}`);
    try {
      await api.deleteLocalLevelingPack(activeClient, pack.id);
      await reloadActiveGuideAndPacks();
      showToast(`Deleted local pack "${pack.name}".`);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyPackAction(null);
    }
  }

  function requestOpenPublishPack(pack: LevelingPackSummary) {
    const isOwnUpdate =
      !!pack.serverId &&
      (!pack.author || pack.author === authStatus?.user?.battletag);
    const draft = {
      localPackId: pack.id,
      name: pack.isBuiltin ? `${pack.name} (Community Edition)` : pack.name,
      tagline: pack.tagline,
      description: pack.description,
      flavor: pack.flavor || activeClient.flavor,
      faction: pack.faction || "horde",
      version: pack.version || "1.0.0",
      tagsInput:
        pack.tags.length > 0
          ? pack.tags.join(", ")
          : `${activeClient.flavor}, ${pack.faction || "horde"}, leveling`,
      isUpdate: isOwnUpdate,
    };
    if (!authStatus?.loggedIn) {
      showToast("Sign in with Battle.net to upload leveling packs under your BattleTag.");
      onRequestLogin(() => setPublishPackDraft(draft));
      return;
    }
    setPublishPackDraft(draft);
  }

  async function handlePublishPackSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (!publishPackDraft || !publishPackDraft.name.trim()) return;
    setPublishingPack(true);
    try {
      const tags = publishPackDraft.tagsInput
        .split(",")
        .map((t) => t.trim())
        .filter(Boolean);
      const published = await api.publishLevelingPackToServer({
        localPackId: publishPackDraft.localPackId,
        name: publishPackDraft.name.trim(),
        tagline: publishPackDraft.tagline.trim(),
        description: publishPackDraft.description.trim(),
        flavor: publishPackDraft.flavor,
        faction: publishPackDraft.faction,
        version: publishPackDraft.version.trim() || "1.0.0",
        tags,
      });
      const ps = await api.listLevelingPacks();
      setPacksState(ps);
      setPublishPackDraft(null);
      showToast(
        `Published "${published.name}" (v${published.version}) under ${published.authorName}!`,
      );
      if (packsTab === "community") {
        void refreshCommunityLevelingPacks();
      }
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setPublishingPack(false);
    }
  }

  async function handlePullCommunityLevelingPack(
    cp: CommunityPackSummary,
    activate: boolean,
  ) {
    setBusyPackAction(`pull:${cp.id}`);
    try {
      const saved = await api.pullCommunityLevelingPack(
        activeClient,
        cp.id,
        activate,
      );
      await reloadActiveGuideAndPacks();
      setCommunityPacks((prev) =>
        prev.map((item) =>
          item.id === cp.id
            ? { ...item, downloads: item.downloads + 1 }
            : item,
        ),
      );
      showToast(
        activate
          ? `Pulled & activated "${saved.name}" by ${cp.authorName} — synced to LiteForge Companion!`
          : `Pulled "${saved.name}" by ${cp.authorName} to My Packs.`,
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyPackAction(null);
    }
  }

  async function handleDeleteCommunityLevelingPack(cp: CommunityPackSummary) {
    if (
      !confirm(
        `Delete "${cp.name}" from the community server? Existing local copies will stay intact.`,
      )
    ) {
      return;
    }
    setBusyPackAction(`del-srv:${cp.id}`);
    try {
      await api.deleteCommunityPack(cp.id);
      setCommunityPacks((prev) => prev.filter((item) => item.id !== cp.id));
      setCommunityTotal((t) => Math.max(0, t - 1));
      const ps = await api.listLevelingPacks().catch(() => null);
      if (ps) setPacksState(ps);
      showToast(`Deleted "${cp.name}" from community server.`);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyPackAction(null);
    }
  }

  function jumpToStepInList(stepId: string) {
    const el = document.getElementById(`lfg-step-${stepId}`);
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }

  async function copyTrackerMacro(stepId: string, command: string) {
    try {
      await navigator.clipboard.writeText(command);
      setCopiedStepId(stepId);
      setTimeout(() => {
        setCopiedStepId((cur) => (cur === stepId ? null : cur));
      }, 2200);
      showToast("Copied quest tracker command to clipboard.");
    } catch {
      showToast("Could not access clipboard.", true);
    }
  }

  function renderStepBody(step: GuideStep, isHero = false) {
    const settings = activeChar?.settings;
    const qids = stepQuestIds(step, settings);
    const visibleObjectives: GuideQuestObjective[] =
      step.showQuestObjectives === false
        ? []
        : (step.questObjectives ?? []).filter((o) =>
            matchesAudience(o.audience, settings),
          );
    const requiredObjs = visibleObjectives.filter(
      (o) => o.action !== "progress",
    );
    const optionalObjs = visibleObjectives.filter(
      (o) => o.action === "progress",
    );
    const matchingLocs = (step.locations ?? []).filter((l) =>
      matchesAudience(l.audience, settings),
    );
    const tracker = buildTrackerCommand(step, settings);
    const trainLvl = parseStepTrainLevel(step);
    const stepTraining: GuideLevelTraining | null =
      trainLvl && activeSpecPlan
        ? activeSpecPlan.training.find((t) => t.level === trainLvl) ?? null
        : null;
    const stepTalent: GuideTalentBracket | null =
      trainLvl && trainLvl >= 10 && activeSpecPlan
        ? activeSpecPlan.talents.find(
            (tb) => trainLvl >= tb.startLevel && trainLvl <= tb.endLevel,
          ) ?? null
        : null;

    return (
      <div className="lfg-step-details">
        {/* Opinionated Class & Spec Gold-Saver Skill Box on Training Steps */}
        {stepTraining && activeSpecPlan && (
          <div className={`lfg-train-plan-box prio-${stepTraining.priority}`}>
            <div className="lfg-train-plan-head">
              <span className={`lfg-train-verdict prio-${stepTraining.priority}`}>
                {stepTraining.priority === "skip-visit"
                  ? `⊘ SKIP TRAINER VISIT — SAVE MOUNT GOLD`
                  : stepTraining.priority === "essential"
                    ? `★ MUST TRAIN (${activeSpecPlan.shortName} Lv ${stepTraining.level})`
                    : `● TRAIN IF PASSING TOWN (${activeSpecPlan.shortName} Lv ${stepTraining.level})`}
              </span>
              <span className="meta">
                {choiceLabel(activeClassName)} · {activeSpecPlan.name}
              </span>
            </div>
            {stepTraining.train.length > 0 && (
              <div className="lfg-train-group">
                <strong className="train-lbl">Train:</strong>
                <div className="lfg-skill-chips">
                  {stepTraining.train.map((sk, si) => (
                    <span key={si} className="lfg-skill-chip train">
                      ✓ {sk}
                    </span>
                  ))}
                </div>
              </div>
            )}
            {stepTraining.skip.length > 0 && (
              <div className="lfg-train-group">
                <strong className="skip-lbl">Skip (Save Gold):</strong>
                <div className="lfg-skill-chips">
                  {stepTraining.skip.map((sk, si) => (
                    <span key={si} className="lfg-skill-chip skip">
                      ⊘ {sk}
                    </span>
                  ))}
                </div>
              </div>
            )}
            {stepTalent && (
              <div className="lfg-train-talent-line">
                <strong>Lv {trainLvl} Talent Point:</strong> {stepTalent.tree} —{" "}
                <span className="talent-hl">
                  {stepTalent.talent} ({stepTalent.points})
                </span>{" "}
                <span className="meta">— {stepTalent.note}</span>
              </div>
            )}
            {stepTraining.tip && (
              <div className="lfg-train-tip">💡 {stepTraining.tip}</div>
            )}
          </div>
        )}

        {/* Live Companion Quest Status Pills */}
        {qids.length > 0 && activeChar?.live && activeChar.live.lastSeen > 0 && (
          <div className="lfg-live-quest-pills">
            {qids.map((qid) => {
              const isTurnedIn = liveCompletedSet.has(qid);
              const inLog = liveActiveMap.get(qid);
              if (isTurnedIn) {
                return (
                  <span key={qid} className="lfg-qpill done">
                    ✓ Turned In (#{qid})
                  </span>
                );
              }
              if (inLog) {
                return (
                  <span
                    key={qid}
                    className={`lfg-qpill ${inLog.complete ? "ready" : "active"}`}
                  >
                    {inLog.complete ? "✓ Complete in Log" : "● In Quest Log"}
                    {inLog.text ? ` — ${inLog.text}` : ""}
                  </span>
                );
              }
              return null;
            })}
          </div>
        )}

        {step.cardDetails && step.cardDetails.length > 0 && (
          <ul className="lfg-bullet-list">
            {step.cardDetails.map((d, i) => (
              <li key={i}>
                {d.label ? <strong>{d.label}: </strong> : null}
                {d.text}
              </li>
            ))}
          </ul>
        )}

        {requiredObjs.length > 0 && (
          <div className="lfg-obj-group">
            {requiredObjs.map((obj, idx) => {
              const meta =
                OBJECTIVE_ACTIONS[obj.action] ?? OBJECTIVE_ACTIONS.complete;
              return (
                <div key={idx} className={`lfg-obj-box act-${obj.action}`}>
                  <div className="lfg-obj-title" title={meta.desc}>
                    <span className="lfg-obj-badge">{meta.label}</span>
                    {obj.sourceUrl ? (
                      <button
                        type="button"
                        className="lfg-inline-link"
                        onClick={() => void api.openExternal(obj.sourceUrl!)}
                      >
                        <span>{obj.quest}</span>
                        <ExternalLinkIcon />
                      </button>
                    ) : (
                      <strong>{obj.quest}</strong>
                    )}
                  </div>
                  {obj.instruction && (
                    <div className="lfg-obj-inst">
                      {obj.instruction.replace(
                        /^(PROGRESS|PARTIALLY COMPLETE|COMPLETE|START|FOLLOW):\s*/i,
                        "",
                      )}
                    </div>
                  )}
                  {obj.requirements.length > 0 && (
                    <ul className="lfg-bullet-list">
                      {obj.requirements.map((req, ri) => (
                        <li key={ri}>{req}</li>
                      ))}
                    </ul>
                  )}
                </div>
              );
            })}
          </div>
        )}

        {(step.incidentalText || optionalObjs.length > 0) && (
          <div className="lfg-obj-group optional">
            {step.incidentalText && (
              <div className="lfg-incidental">
                <strong>Along the way:</strong> {step.incidentalText}
              </div>
            )}
            {optionalObjs.map((obj, idx) => (
              <div key={idx} className="lfg-obj-box act-progress">
                <div className="lfg-obj-title">
                  <span className="lfg-obj-badge">ALONG THE WAY</span>
                  <strong>{obj.quest}</strong>
                </div>
                {obj.requirements.length > 0 && (
                  <ul className="lfg-bullet-list">
                    {obj.requirements.map((req, ri) => (
                      <li key={ri}>{req}</li>
                    ))}
                  </ul>
                )}
              </div>
            ))}
          </div>
        )}

        {step.playerNote && (
          <div className="lfg-player-note">
            <strong>Tip:</strong> {step.playerNote}
          </div>
        )}

        {tracker && (
          <div className="lfg-tracker-box">
            <div className="lfg-tracker-row">
              <span>
                Update tracked quests ({tracker.quests.length} quest
                {tracker.quests.length === 1 ? "" : "s"} for this leg — or click{" "}
                <strong>Sync Quest Tracker</strong> directly on the in-game HUD):
              </span>
              <button
                type="button"
                className="primary"
                onClick={() => void copyTrackerMacro(step.id, tracker.command)}
              >
                <CopyIcon />
                <span>
                  {copiedStepId === step.id
                    ? "Copied!"
                    : "Copy Tracker Script"}
                </span>
              </button>
            </div>
            <div className="lfg-tracker-quests">
              {tracker.quests.map((q) => (
                <span key={q.id} className="lfg-tag">
                  {q.name}
                </span>
              ))}
            </div>
          </div>
        )}

        {step.optionalInstructions && (
          <details className="lfg-expand">
            <summary>{step.optionalInstructions.title}</summary>
            <ol className="lfg-ordered-sub">
              {step.optionalInstructions.steps.map((inst, ii) => (
                <li key={ii}>{inst}</li>
              ))}
            </ol>
          </details>
        )}

        {(step.locationNote || matchingLocs.length > 0) && (
          <details className="lfg-expand" open={isHero}>
            <summary>
              {step.locationSummary ?? "Locations & Coordinates"} (
              {matchingLocs.length})
            </summary>
            <div className="lfg-locs-list">
              {step.locationNote && <p>{step.locationNote}</p>}
              {matchingLocs.map((loc, li) => (
                <div key={li} className="lfg-loc-row">
                  {loc.purpose && (
                    <span className="lfg-loc-purpose">{loc.purpose}:</span>
                  )}
                  {loc.sourceUrl ? (
                    <button
                      type="button"
                      className="lfg-inline-link"
                      onClick={() => void api.openExternal(loc.sourceUrl!)}
                    >
                      <span>{loc.name}</span>
                      <ExternalLinkIcon />
                    </button>
                  ) : (
                    <strong>{loc.name}</strong>
                  )}
                  <span className="meta">— {formatLocationText(loc)}</span>
                </div>
              ))}
            </div>
          </details>
        )}
      </div>
    );
  }

  function renderStepRow(step: GuideStep) {
    const num = stepNumberMap.get(step.id) ?? 0;
    const status = getStepStatus(activeChar?.progress, step);
    const isNext = summaryInfo.nextStep?.id === step.id;
    const catMeta = CATEGORY_META[step.category] ?? CATEGORY_META.note;
    const text = resolveStepText(step, activeChar?.settings);

    return (
      <div
        key={step.id}
        id={`lfg-step-${step.id}`}
        className={`lfg-step-card ${status === "done" ? "done" : ""} ${status === "skipped" ? "skipped" : ""} ${isNext ? "is-next" : ""}`}
      >
        <div className="lfg-step-top">
          <label className="lfg-step-check-wrap">
            <input
              type="checkbox"
              checked={status === "done"}
              onChange={(e) =>
                void handleSetStepStatus(
                  step.id,
                  (e.currentTarget as HTMLInputElement).checked ? "done" : null,
                )
              }
            />
            <div className="lfg-step-heading">
              <div className="lfg-step-badges">
                <span
                  className="lfg-cat-pill"
                  style={{
                    borderColor: `${catMeta.color}55`,
                    color: catMeta.color,
                  }}
                >
                  {catMeta.short}
                </span>
                {step.targetLevel && (
                  <span className="lfg-lvl-pill">Lv {step.targetLevel}</span>
                )}
                {step.essential && (
                  <span className="lfg-tag essential" title="Preserved during level catch-up">
                    ★ Essential
                  </span>
                )}
                {step.secondaryCategories.map((sc) => (
                  <span key={sc} className="lfg-tag">
                    + {CATEGORY_META[sc]?.short ?? sc}
                  </span>
                ))}
                {step.conditions.map((cond, ci) => (
                  <span key={ci} className="lfg-tag warn">
                    {cond}
                  </span>
                ))}
                {step.noteLabel && (
                  <span className="lfg-tag info">{step.noteLabel}</span>
                )}
                <span className="lfg-sec-label">{step.section}</span>
                {isNext && <span className="lfg-next-pill">WHAT'S NEXT</span>}
              </div>
              <div className="lfg-step-main-text">
                <span className="lfg-step-num">{num}.</span> {text}
              </div>
            </div>
          </label>

          <div className="lfg-step-actions">
            {status !== "done" && status !== "skipped" && (
              <button
                type="button"
                className="ghost-sm"
                onClick={() => void handleSetStepStatus(step.id, "deferred")}
              >
                Do later
              </button>
            )}
            {status !== "done" && (
              <button
                type="button"
                className="ghost-sm"
                onClick={() =>
                  void handleSetStepStatus(
                    step.id,
                    status === "skipped" ? null : "skipped",
                  )
                }
              >
                {status === "skipped" ? "Unskip" : "Skip"}
              </button>
            )}
          </div>
        </div>

        {status !== "done" && status !== "skipped" && renderStepBody(step, false)}
      </div>
    );
  }

  const warnings = getRouteWarnings(activeChar?.settings);
  const progressPct =
    summaryInfo.total > 0
      ? Math.round(
          ((summaryInfo.done + summaryInfo.skipped) / summaryInfo.total) * 100,
        )
      : 0;

  return (
    <>
      <div className="stage-header">
        <div className="stage-title-group">
          <div className="title-line" style={{ flexWrap: "wrap", gap: "8px" }}>
            <h1 className="stage-title">Leveling Guide</h1>
            {activePackSummary && (
              <button
                type="button"
                className="lfg-active-pack-chip"
                onClick={() => setPacksModalOpen(true)}
                title="Click to switch, build/export JSON, upload, or browse community Leveling Packs"
              >
                <PackageIcon />
                <span>{activePackSummary.name}</span>
                <span className="pill">v{activePackSummary.version}</span>
              </button>
            )}
          </div>
          <div className="stage-subtitle">
            {activePackSummary && !activePackSummary.isBuiltin
              ? `${activePackSummary.tagline || "Custom Leveling Pack"} • by ${activePackSummary.author} • Synced with `
              : "WoW Forever 1–60 Route & Class Skill Planner • Synced with "}
            <strong>{activeClient.name}</strong> &amp; In-Game HUD
          </div>
        </div>
        <div className="header-actions">
          {guideState && !guideState.companionGuideReady && (
            <button
              className="primary"
              disabled={installingComp}
              onClick={() => void handleInstallOrUpgradeCompanion()}
            >
              <FlameIcon />
              <span>
                {installingComp
                  ? "Installing…"
                  : guideState.companionInstalled
                    ? "Upgrade In-Game Guide"
                    : "Install In-Game Guide"}
              </span>
            </button>
          )}
          <button
            className={packsModalOpen ? "primary" : ""}
            onClick={() => setPacksModalOpen(true)}
            title="Build/export JSON leveling packs, upload under your Battle.net login, or search community packs"
          >
            <PackageIcon />
            <span>
              Leveling Packs
              {packsState && packsState.packs.length > 1
                ? ` (${packsState.packs.length})`
                : ""}
            </span>
          </button>
          <button
            disabled={syncing}
            onClick={() => void handleSyncFromWow(true)}
            title="Read SavedVariables from WoW, auto-detect your current quest frontier, and push desktop changes"
          >
            <RefreshIcon />
            <span>{syncing ? "Syncing…" : "Sync Companion"}</span>
          </button>
          {(!activePackSummary || activePackSummary.isBuiltin) && (
            <button
              disabled={refreshingGuide}
              onClick={() => void handleRefreshUpstreamGuide()}
              title="Fetch latest route data from rizzydoors.com/guide"
            >
              <DownloadIcon />
              <span>{refreshingGuide ? "Updating…" : "Update Guide"}</span>
            </button>
          )}
          <button
            onClick={() => setHelpOpen(true)}
            title="In-Game HUD & Leveling Guide Setup"
          >
            <HelpCircleIcon />
            <span>Guide (?)</span>
          </button>
        </div>
      </div>

      <div className="stage-content">
        {loading ? (
          <div className="empty-card">
            <MapIcon />
            <h4>Loading Leveling Guide…</h4>
          </div>
        ) : (
          <div className="lfg-container">
            {/* Companion Upgrade Callout if missing in-game guide data */}
            {guideState && !guideState.companionGuideReady && (
              <div className="lfg-companion-banner">
                <div>
                  <strong>Enable the In-Game Leveling Guide HUD & Auto-Sync</strong>
                  <p>
                    Install or upgrade <strong>LiteForge Companion</strong> into{" "}
                    <strong>{activeClient.name}</strong> to display a movable
                    in-game step HUD (<code>/lfguide</code>), track live quest
                    objectives, set 1-click waypoints, and auto-detect where
                    your character is in the route.
                  </p>
                </div>
                <button
                  className="primary"
                  disabled={installingComp}
                  onClick={() => void handleInstallOrUpgradeCompanion()}
                >
                  <FlameIcon />
                  <span>
                    {guideState.companionInstalled
                      ? "Upgrade Companion Addon"
                      : "Install Companion Addon"}
                  </span>
                </button>
              </div>
            )}

            {/* Addon-Tracked Character Select & Sync Control Panel */}
            <div className="lfg-panel">
              {(() => {
                const chars = guideState?.characters ?? [];
                const trackedChars = chars.filter(
                  (c) => c.live && c.live.lastSeen > 0,
                );
                const multiRealm =
                  new Set(
                    chars
                      .map((c) => c.live?.realm || c.realm || "")
                      .filter(Boolean),
                  ).size > 1;
                const newestCharId =
                  trackedChars.reduce<{ id: string | null; ts: number }>(
                    (best, c) => {
                      const ts = c.live?.lastSeen ?? 0;
                      return ts > best.ts ? { id: c.id, ts } : best;
                    },
                    { id: null, ts: 0 },
                  ).id ?? null;

                return (
                  <div className="lfg-tracked-bar">
                    <div className="lfg-tracked-head">
                      <span className="lfg-tracked-label">
                        {trackedChars.length > 0
                          ? `Tracked Characters (${trackedChars.length})`
                          : "Character Select"}
                      </span>
                      {chars.length > 0 ? (
                        <div className="lfg-char-pills">
                          {chars.map((c) => {
                            const isActive = activeChar?.id === c.id;
                            const isTracked = !!(c.live && c.live.lastSeen > 0);
                            const clsName =
                              c.settings?.class ||
                              (c.live?.classFile &&
                              c.live.classFile !== "UNKNOWN"
                                ? c.live.classFile.toLowerCase()
                                : "");
                            const color = guideClassColor(
                              c.live?.classFile || clsName,
                            );
                            const lvl =
                              c.live && c.live.level > 0
                                ? `Lv ${c.live.level}`
                                : "";
                            const cPlan = clsName
                              ? classPlanByClass.get(clsName)
                              : undefined;
                            const cSpecShort =
                              cPlan?.specs.find(
                                (sp) =>
                                  sp.id ===
                                  normalizeSpecForClass(
                                    clsName,
                                    c.settings?.spec,
                                  ),
                              )?.shortName ?? "";
                            const subParts = [
                              lvl,
                              c.settings?.race
                                ? choiceLabel(c.settings.race)
                                : "",
                              cSpecShort,
                              clsName ? choiceLabel(clsName) : "",
                            ].filter(Boolean);
                            const realmLabel =
                              multiRealm && (c.live?.realm || c.realm)
                                ? c.live?.realm || c.realm
                                : "";

                            return (
                              <button
                                type="button"
                                key={c.id}
                                className={`lfg-char-pill ${isActive ? "active" : ""}`}
                                onClick={async () => {
                                  if (isActive) return;
                                  const st = await api.selectGuideCharacter(
                                    activeClient,
                                    c.id,
                                  );
                                  recordSeenTimestamps(st);
                                  setGuideState(st);
                                }}
                                title={
                                  isTracked
                                    ? `${c.name}${c.live?.realm ? ` (${c.live.realm})` : ""} — Last synced ${formatTimeAgo(c.live!.lastSeen)}${c.live?.zone ? ` in ${c.live.zone}` : ""}`
                                    : `${c.name} (Manual / Imported)`
                                }
                              >
                                <span
                                  className="wcl-class-dot"
                                  style={{ background: color }}
                                />
                                <span
                                  className="lfg-char-pill-name"
                                  style={{ color }}
                                >
                                  {c.name}
                                </span>
                                {subParts.length > 0 && (
                                  <span className="lfg-char-pill-meta">
                                    {subParts.join(" ")}
                                  </span>
                                )}
                                {realmLabel && (
                                  <span className="lfg-char-pill-meta">
                                    • {realmLabel}
                                  </span>
                                )}
                                {!isTracked && (
                                  <span className="lfg-char-pill-meta">Manual</span>
                                )}
                                {c.id === newestCharId && (
                                  <span
                                    className="lfg-char-live-badge"
                                    title="Most recently active in WoW"
                                  >
                                    ●
                                  </span>
                                )}
                              </button>
                            );
                          })}
                        </div>
                      ) : (
                        <span className="lfg-tracked-empty">
                          {guideState?.companionInstalled
                            ? "Log into WoW on any character (and /reload or log out) so LiteForge Companion populates your characters here."
                            : "Install LiteForge Companion above to auto-populate your WoW characters and progress."}
                        </span>
                      )}
                    </div>
                  </div>
                );
              })()}

              <div className="lfg-char-toolbar">
                <div className="lfg-char-left">
                  <select
                    className="lfg-select"
                    value={activeChar?.id ?? ""}
                    disabled={!guideState?.characters.length}
                    onChange={async (e) => {
                      const id = (e.currentTarget as HTMLSelectElement).value;
                      if (!id) return;
                      const st = await api.selectGuideCharacter(
                        activeClient,
                        id,
                      );
                      recordSeenTimestamps(st);
                      setGuideState(st);
                    }}
                  >
                    {!guideState?.characters.length ? (
                      <option value="">
                        Waiting for Companion character sync…
                      </option>
                    ) : (
                      guideState.characters.map((c) => {
                        const lvl =
                          c.live && c.live.level > 0 ? `Lv ${c.live.level} ` : "";
                        const detCls =
                          c.settings?.class ||
                          (c.live?.classFile && c.live.classFile !== "UNKNOWN"
                            ? c.live.classFile.toLowerCase()
                            : "");
                        const rLabel = isRouteReady(c.settings)
                          ? `${choiceLabel(c.settings.race)} ${choiceLabel(c.settings.class)} · ${c.settings.start === "tauren" ? "Mulgore" : "Durotar"}`
                          : detCls
                            ? `${choiceLabel(detCls)} · Pick race`
                            : "Setup needed";
                        return (
                          <option key={c.id} value={c.id}>
                            {c.name} — {lvl}
                            {rLabel}
                          </option>
                        );
                      })
                    )}
                  </select>

                  {activeChar && (
                    <button
                      type="button"
                      className={routePanelOpen || !ready ? "primary" : ""}
                      onClick={() => setRoutePanelOpen((o) => !o)}
                    >
                      <span>
                        {ready
                          ? `${choiceLabel(activeChar.settings!.race)} ${activeSpecPlan ? `${activeSpecPlan.shortName} ` : ""}${choiceLabel(activeChar.settings!.class)} · ${startRouteLabel(activeChar.settings!.start)} ▾`
                          : "Configure Route ▾"}
                      </span>
                    </button>
                  )}

                  {activeChar && activeSpecPlan && (
                    <button
                      type="button"
                      className={buildPanelOpen ? "primary" : ""}
                      onClick={() => setBuildPanelOpen((o) => !o)}
                      title="View opinionated leveling spec, 10–60 talents, and 2–60 gold-saving skill training plan"
                    >
                      <span>
                        ⚔ Build & Skills ({activeSpecPlan.shortName}) ▾
                      </span>
                    </button>
                  )}

                  <button
                    type="button"
                    onClick={() => {
                      setAddingChar((a) => !a);
                      setRenamingChar(false);
                    }}
                    title="Manually add an offline planning character"
                  >
                    <span>+ Custom</span>
                  </button>

                  {activeChar && !activeChar.live && (
                    <button
                      type="button"
                      onClick={() => {
                        setRenameDraft(activeChar.name);
                        setRenamingChar((r) => !r);
                        setAddingChar(false);
                      }}
                    >
                      <span>Rename</span>
                    </button>
                  )}
                  {activeChar && (
                    <button
                      type="button"
                      onClick={() => void handleDeleteCharacter()}
                      title="Delete character progress"
                    >
                      <TrashIcon />
                    </button>
                  )}
                </div>

                <div className="lfg-char-right">
                  <input
                    ref={fileInputRef}
                    type="file"
                    accept=".json,application/json"
                    hidden
                    onChange={(e) => void handleImportFile(e)}
                  />
                  <button
                    type="button"
                    onClick={() => fileInputRef.current?.click()}
                    title="Import a JSON backup exported from rizzydoors.com/guide or LiteForge"
                  >
                    <span>Import JSON</span>
                  </button>
                  <button
                    type="button"
                    disabled={!guideState?.characters.length}
                    onClick={() => void handleExportBackup()}
                    title="Export a JSON backup compatible with rizzydoors.com/guide"
                  >
                    <span>Export JSON</span>
                  </button>
                </div>
              </div>

              {addingChar && (
                <form className="lfg-inline-form" onSubmit={handleAddCharacter}>
                  <input
                    type="text"
                    placeholder="Character name (e.g. Blackhearts)"
                    maxLength={48}
                    value={newCharName}
                    onChange={(e) =>
                      setNewCharName((e.currentTarget as HTMLInputElement).value)
                    }
                  />
                  <button type="submit" className="primary">
                    Add Character
                  </button>
                  <button type="button" onClick={() => setAddingChar(false)}>
                    Cancel
                  </button>
                </form>
              )}

              {renamingChar && activeChar && (
                <form className="lfg-inline-form" onSubmit={handleRenameSubmit}>
                  <input
                    type="text"
                    maxLength={48}
                    value={renameDraft}
                    onChange={(e) =>
                      setRenameDraft((e.currentTarget as HTMLInputElement).value)
                    }
                  />
                  <button type="submit" className="primary">
                    Save Name
                  </button>
                  <button type="button" onClick={() => setRenamingChar(false)}>
                    Cancel
                  </button>
                </form>
              )}

              {/* Live Companion Telemetry Strip */}
              {activeChar?.live && activeChar.live.lastSeen > 0 && (
                <div className="lfg-live-strip">
                  <span className="lfg-sync-dot">● Companion Synced</span>
                  <span>
                    Last seen <strong>{formatTimeAgo(activeChar.live.lastSeen)}</strong>
                  </span>
                  {activeChar.live.level > 0 && (
                    <span>
                      Level <strong>{activeChar.live.level}</strong>
                      {activeChar.live.xp != null &&
                      activeChar.live.xpMax &&
                      activeChar.live.xpMax > 0
                        ? ` (${Math.round((activeChar.live.xp / activeChar.live.xpMax) * 100)}% XP)`
                        : ""}
                    </span>
                  )}
                  {activeChar.live.zone && (
                    <span>
                      Zone:{" "}
                      <strong>
                        {activeChar.live.zone}
                        {activeChar.live.subZone
                          ? ` — ${activeChar.live.subZone}`
                          : ""}
                      </strong>
                      {activeChar.live.x != null && activeChar.live.y != null
                        ? ` (${activeChar.live.x.toFixed(1)}, ${activeChar.live.y.toFixed(1)})`
                        : ""}
                    </span>
                  )}
                  <span>
                    Quests:{" "}
                    <strong>
                      {activeChar.live.completedQuestIds.length} turned in
                    </strong>{" "}
                    •{" "}
                    <strong>
                      {activeChar.live.activeQuests.length} /{" "}
                      {activeClient.flavor === "forever"
                        ? 40
                        : activeClient.flavor === "classic"
                          ? 20
                          : 25}{" "}
                      in log
                    </strong>
                  </span>
                </div>
              )}

              {/* Collapsible Route Configuration Picker */}
              {activeChar && (routePanelOpen || !ready) && (
                <div className="lfg-route-setup">
                  {(() => {
                    const packFaction = (
                      activePackSummary?.faction ?? "horde"
                    ).toLowerCase();
                    const baseRaces: readonly string[] =
                      packFaction === "alliance"
                        ? ALLIANCE_RACES
                        : packFaction === "all"
                          ? ALL_RACES
                          : HORDE_RACES;
                    const knownCls =
                      activeChar.settings?.class ||
                      (activeChar.live?.classFile &&
                      activeChar.live.classFile !== "UNKNOWN"
                        ? activeChar.live.classFile.toLowerCase()
                        : "");
                    const filteredRaces =
                      !activeChar.settings?.race &&
                      knownCls &&
                      baseRaces.some((r) =>
                        classAvailableForRace(r, knownCls, packFaction),
                      )
                        ? baseRaces.filter((r) =>
                            classAvailableForRace(r, knownCls, packFaction),
                          )
                        : baseRaces;
                    return (
                      <div className="lfg-choice-group">
                        <span className="lfg-choice-label">
                          1. Race (Levels 1–12)
                          {!activeChar.settings?.race && knownCls
                            ? ` — Compatible with ${choiceLabel(knownCls)}`
                            : ""}
                        </span>
                        <div className="lfg-choice-row">
                          {filteredRaces.map((r) => (
                            <button
                              type="button"
                              key={r}
                              className={
                                activeChar.settings?.race === r ? "primary" : ""
                              }
                              onClick={() => void handleRouteField("race", r)}
                            >
                              {choiceLabel(r)}
                            </button>
                          ))}
                        </div>
                      </div>
                    );
                  })()}

                  {activeChar.settings?.race && (
                    <div className="lfg-choice-group">
                      <span className="lfg-choice-label">2. Class</span>
                      <div className="lfg-choice-row">
                        {CLASSES.filter((c) =>
                          classAvailableForRace(
                            activeChar.settings?.race,
                            c,
                            activePackSummary?.faction ?? "horde",
                          ),
                        ).map((c) => (
                          <button
                            type="button"
                            key={c}
                            className={
                              activeChar.settings?.class === c ? "primary" : ""
                            }
                            onClick={() => void handleRouteField("class", c)}
                          >
                            {choiceLabel(c)}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {classAvailableForRace(
                    activeChar.settings?.race,
                    activeChar.settings?.class,
                    activePackSummary?.faction ?? "horde",
                  ) && (
                    <div className="lfg-choice-group">
                      <span className="lfg-choice-label">
                        3. Continuation Route (Levels 6–30 Leg, then 30–60 Unified)
                      </span>
                      <div className="lfg-choice-row">
                        {(isAllianceRace(
                          activeChar.settings?.race,
                          activePackSummary?.faction ?? "horde",
                        )
                          ? ALLIANCE_STARTS
                          : HORDE_STARTS
                        ).map((s) => (
                          <button
                            type="button"
                            key={s}
                            className={
                              activeChar.settings?.start === s ? "primary" : ""
                            }
                            onClick={() => void handleRouteField("start", s)}
                          >
                            {`${startRouteLabel(s)} Route`}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {activeClassPlan && activeSpecPlan && (
                    <div className="lfg-choice-group">
                      <span className="lfg-choice-label">
                        4. Leveling Spec & Gold-Saver Skill Plan
                        {activeClassPlan.specs.length > 1
                          ? ` — Both ${activeClassPlan.specs.map((s) => s.shortName).join(" & ")} are viable in WoW Forever`
                          : " — Opinionated Meta Leveling Build"}
                      </span>
                      <div className="lfg-choice-row">
                        {activeClassPlan.specs.map((sp) => (
                          <button
                            type="button"
                            key={sp.id}
                            className={activeSpecId === sp.id ? "primary" : ""}
                            onClick={() => void handleRouteField("spec", sp.id)}
                          >
                            {sp.name}
                          </button>
                        ))}
                      </div>
                      <p className="meta" style={{ marginTop: "6px" }}>
                        <strong>{activeSpecPlan.roleTag}:</strong>{" "}
                        {activeSpecPlan.whyThisSpec}
                      </p>
                    </div>
                  )}

                  {warnings.length > 0 && (
                    <div className="lfg-route-warnings">
                      {warnings.map((w, i) => (
                        <p key={i}>⚠ {w}</p>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>

            {!activeChar ? (
              <div className="empty-card">
                <MapIcon />
                <h4>Log Into WoW to Sync Your Tracked Characters</h4>
                <p>
                  <strong>LiteForge Companion</strong> automatically tracks your
                  characters, class, level, and quest progress. Log into WoW on
                  any character and type <code>/reload</code> (or click{" "}
                  <strong>+ Custom</strong> above to plan a route offline).
                </p>
              </div>
            ) : !ready ? (
              <div className="empty-card">
                <MapIcon />
                <h4>Select Race, Class, and Route Above</h4>
                <p>
                  Choose your character's Race, Class, and level 6–30
                  continuation route (Mulgore or Durotar) to build your tailored
                  leveling route.
                </p>
              </div>
            ) : (
              <>
                {/* Compact Active Spec, Talent & Next Skill Strip + Full 1–60 Build Panel */}
                {activeSpecPlan && activeClassPlan && (() => {
                  const charLvl = activeChar.live?.level && activeChar.live.level > 0
                    ? activeChar.live.level
                    : summaryInfo.nextStep?.targetLevel ?? 1;
                  const curTalent =
                    activeSpecPlan.talents.find(
                      (tb) =>
                        Math.max(10, Math.min(60, charLvl)) >= tb.startLevel &&
                        Math.max(10, Math.min(60, charLvl)) <= tb.endLevel,
                    ) ?? null;
                  const nextEvenLvl = Math.min(
                    60,
                    Math.max(2, charLvl % 2 === 0 ? charLvl : charLvl + 1),
                  );
                  const nextSkillMilestone =
                    activeSpecPlan.training.find(
                      (t) => t.level === nextEvenLvl,
                    ) ?? null;

                  return (
                    <div className="lfg-panel lfg-build-panel">
                      <div className="lfg-build-summary-bar">
                        <div className="lfg-build-summary-left">
                          <span className="lfg-spec-badge">
                            ⚔ {choiceLabel(activeClassName)}:{" "}
                            {activeSpecPlan.name}
                          </span>
                          {activeClassPlan.specs.length > 1 && (
                            <div className="lfg-spec-inline-switch">
                              {activeClassPlan.specs.map((sp) => (
                                <button
                                  type="button"
                                  key={sp.id}
                                  className={
                                    activeSpecId === sp.id
                                      ? "primary"
                                      : "ghost-sm"
                                  }
                                  onClick={() =>
                                    void handleRouteField("spec", sp.id)
                                  }
                                >
                                  {sp.shortName}
                                </button>
                              ))}
                            </div>
                          )}
                          {curTalent && (
                            <span className="lfg-build-quick-chip talent">
                              <strong>
                                {charLvl >= 10
                                  ? `Lv ${Math.min(60, charLvl)} Talent:`
                                  : "Lv 10 First Talent:"}
                              </strong>{" "}
                              {curTalent.tree} — {curTalent.talent} (
                              {curTalent.points})
                            </span>
                          )}
                          {nextSkillMilestone && (
                            <span
                              className={`lfg-build-quick-chip prio-${nextSkillMilestone.priority}`}
                            >
                              <strong>Lv {nextEvenLvl} Skills:</strong>{" "}
                              {nextSkillMilestone.priority === "skip-visit"
                                ? "⊘ Skip Trainer Visit (Save Gold)"
                                : nextSkillMilestone.train.slice(0, 2).join(", ") +
                                  (nextSkillMilestone.train.length > 2
                                    ? ` +${nextSkillMilestone.train.length - 2}`
                                    : "")}
                            </span>
                          )}
                        </div>
                        <button
                          type="button"
                          className={buildPanelOpen ? "primary" : ""}
                          onClick={() => setBuildPanelOpen((o) => !o)}
                        >
                          <span>
                            {buildPanelOpen
                              ? "Hide 1–60 Class Plan ▴"
                              : "1–60 Skills & Talents ▾"}
                          </span>
                        </button>
                      </div>

                      {buildPanelOpen && (
                        <div className="lfg-build-drawer">
                          <div className="lfg-build-tabs-row">
                            <div className="tabs-row">
                              <button
                                type="button"
                                className={buildTab === "skills" ? "primary" : ""}
                                onClick={() => setBuildTab("skills")}
                              >
                                Gold-Saver Skills (Lv 2–60)
                              </button>
                              <button
                                type="button"
                                className={buildTab === "talents" ? "primary" : ""}
                                onClick={() => setBuildTab("talents")}
                              >
                                Talent Roadmap (Lv 10–60)
                              </button>
                              <button
                                type="button"
                                className={buildTab === "guide" ? "primary" : ""}
                                onClick={() => setBuildTab("guide")}
                              >
                                Rotation, Weapons & Gold Rules
                              </button>
                            </div>
                            {buildTab === "skills" && (
                              <button
                                type="button"
                                className="ghost-sm"
                                onClick={() =>
                                  setShowAllSkillLevels((v) => !v)
                                }
                              >
                                {showAllSkillLevels
                                  ? "Show Current & Upcoming Only"
                                  : "Show All Levels (2–60)"}
                              </button>
                            )}
                          </div>

                          {buildTab === "skills" && (
                            <div className="lfg-training-table">
                              {activeSpecPlan.training
                                .filter(
                                  (m) =>
                                    showAllSkillLevels ||
                                    m.level >= Math.max(2, charLvl - 2),
                                )
                                .map((m) => {
                                  const isCurrent = m.level === nextEvenLvl;
                                  return (
                                    <div
                                      key={m.level}
                                      className={`lfg-training-row prio-${m.priority} ${isCurrent ? "is-current" : ""}`}
                                    >
                                      <div className="lfg-training-lvl">
                                        <strong>Lv {m.level}</strong>
                                        <span
                                          className={`lfg-train-verdict prio-${m.priority}`}
                                        >
                                          {m.priority === "skip-visit"
                                            ? "⊘ Skip Visit"
                                            : m.priority === "essential"
                                              ? "★ Must Train"
                                              : "● If In Town"}
                                        </span>
                                      </div>
                                      <div className="lfg-training-cols">
                                        {m.train.length > 0 ? (
                                          <div className="lfg-skill-chips">
                                            {m.train.map((sk, i) => (
                                              <span
                                                key={i}
                                                className="lfg-skill-chip train"
                                              >
                                                ✓ {sk}
                                              </span>
                                            ))}
                                          </div>
                                        ) : (
                                          <div className="lfg-skip-visit-note">
                                            Save travel time & mount gold — no
                                            worthwhile {activeSpecPlan.shortName}{" "}
                                            upgrades unlock at Level {m.level}.
                                          </div>
                                        )}
                                        {m.skip.length > 0 && (
                                          <div className="lfg-skill-chips">
                                            {m.skip.map((sk, i) => (
                                              <span
                                                key={i}
                                                className="lfg-skill-chip skip"
                                              >
                                                ⊘ Skip: {sk}
                                              </span>
                                            ))}
                                          </div>
                                        )}
                                        {m.tip && (
                                          <div className="lfg-train-tip">
                                            💡 {m.tip}
                                          </div>
                                        )}
                                      </div>
                                    </div>
                                  );
                                })}
                            </div>
                          )}

                          {buildTab === "talents" && (
                            <div className="lfg-talents-list">
                              {activeSpecPlan.talents.map((tb, idx) => {
                                const isHere =
                                  charLvl >= tb.startLevel &&
                                  charLvl <= tb.endLevel;
                                const isPast = charLvl > tb.endLevel;
                                return (
                                  <div
                                    key={idx}
                                    className={`lfg-talent-row ${isHere ? "is-here" : ""} ${isPast ? "is-past" : ""}`}
                                  >
                                    <span className="lfg-talent-lvls">
                                      {tb.startLevel === tb.endLevel
                                        ? `Lv ${tb.startLevel}`
                                        : `Lv ${tb.startLevel}–${tb.endLevel}`}
                                    </span>
                                    <span className="lfg-talent-tree">
                                      {tb.tree}
                                    </span>
                                    <strong className="lfg-talent-name">
                                      {tb.talent} ({tb.points})
                                    </strong>
                                    {isHere && (
                                      <span className="lfg-next-pill">
                                        CURRENT POINT
                                      </span>
                                    )}
                                    <span className="meta">— {tb.note}</span>
                                  </div>
                                );
                              })}
                            </div>
                          )}

                          {buildTab === "guide" && (
                            <div className="lfg-spec-guide-cards">
                              <div className="lfg-spec-card">
                                <h4>
                                  Why {activeSpecPlan.name} ({activeSpecPlan.roleTag})
                                </h4>
                                <p>{activeSpecPlan.whyThisSpec}</p>
                              </div>
                              <div className="lfg-spec-card">
                                <h4>Leveling Rotation & Pull Rhythm</h4>
                                <p>{activeSpecPlan.rotationSummary}</p>
                              </div>
                              <div className="lfg-spec-card">
                                <h4>1–60 Weapon & Stat Progression</h4>
                                <p>{activeSpecPlan.weaponProgression}</p>
                              </div>
                              <div className="lfg-spec-card">
                                <h4>Mount Gold Optimization Rules</h4>
                                <ul className="lfg-bullet-list">
                                  {activeSpecPlan.goldRules.map((gr, gi) => (
                                    <li key={gi}>{gr}</li>
                                  ))}
                                </ul>
                              </div>
                            </div>
                          )}
                        </div>
                      )}
                    </div>
                  );
                })()}

                {/* Dynamic Level Catch-Up Banner when character outlevels current step (e.g. after dungeon runs) */}
                {activeChar.live &&
                  activeChar.live.level >= 3 &&
                  summaryInfo.nextStep?.targetLevel &&
                  activeChar.live.level >=
                    summaryInfo.nextStep.targetLevel + 2 && (
                    <div className="lfg-catchup-banner">
                      <div>
                        <strong>
                          ⚡ Level {activeChar.live.level} Detected on Level{" "}
                          {summaryInfo.nextStep.targetLevel} Route Steps
                        </strong>
                        <p>
                          Outleveled this bracket (e.g. from dungeon runs or
                          grinding)? Smart Catch-Up fast-forwards low-XP filler
                          steps while preserving{" "}
                          <strong>quests in your quest log</strong>,{" "}
                          <strong>flight paths</strong>,{" "}
                          <strong>class quests</strong>, and your{" "}
                          <strong>latest essential skill training</strong> (with
                          1-click Undo).
                        </p>
                      </div>
                      <button
                        type="button"
                        className="primary"
                        disabled={catchingUpLevel}
                        onClick={() => void handleLevelCatchUp()}
                      >
                        <span>
                          {catchingUpLevel
                            ? "Catching Up…"
                            : `⚡ Catch Up to Lv ${activeChar.live.level}`}
                        </span>
                      </button>
                    </div>
                  )}

                {/* WHAT'S NEXT Hero Spotlight Card */}
                {summaryInfo.nextStep ? (
                  <div className="lfg-hero-next">
                    <div className="lfg-hero-header">
                      <div className="lfg-step-badges">
                        <span className="lfg-next-pill">
                          WHERE YOU'RE AT — STEP #
                          {stepNumberMap.get(summaryInfo.nextStep.id)} OF{" "}
                          {summaryInfo.total}
                        </span>
                        {summaryInfo.nextStep.targetLevel && (
                          <span className="lfg-lvl-pill">
                            Lv {summaryInfo.nextStep.targetLevel}
                          </span>
                        )}
                        <span
                          className="lfg-cat-pill"
                          style={{
                            borderColor: `${(CATEGORY_META[summaryInfo.nextStep.category] ?? CATEGORY_META.note).color}66`,
                            color: (
                              CATEGORY_META[summaryInfo.nextStep.category] ??
                              CATEGORY_META.note
                            ).color,
                          }}
                        >
                          {
                            (
                              CATEGORY_META[summaryInfo.nextStep.category] ??
                              CATEGORY_META.note
                            ).label
                          }
                        </span>
                        {summaryInfo.nextStep.conditions.map((c, i) => (
                          <span key={i} className="lfg-tag warn">
                            {c}
                          </span>
                        ))}
                        <span className="lfg-sec-label">
                          {summaryInfo.nextStep.section}
                        </span>
                      </div>
                      <div className="lfg-hero-actions">
                        <button
                          type="button"
                          className="primary"
                          onClick={() =>
                            void handleSetStepStatus(
                              summaryInfo.nextStep!.id,
                              "done",
                            )
                          }
                        >
                          <CheckIcon />
                          <span>Mark Complete</span>
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            void handleSetStepStatus(
                              summaryInfo.nextStep!.id,
                              "deferred",
                            )
                          }
                        >
                          <span>Do Later</span>
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            void handleSetStepStatus(
                              summaryInfo.nextStep!.id,
                              "skipped",
                            )
                          }
                        >
                          <span>Skip</span>
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            jumpToStepInList(summaryInfo.nextStep!.id)
                          }
                        >
                          <span>Jump ↓</span>
                        </button>
                      </div>
                    </div>

                    <div className="lfg-hero-title">
                      {resolveStepText(
                        summaryInfo.nextStep,
                        activeChar.settings,
                      )}
                    </div>

                    {renderStepBody(summaryInfo.nextStep, true)}
                  </div>
                ) : (
                  <div className="lfg-hero-next finished">
                    <div className="lfg-hero-title">
                      🎉 All Main Route Steps Completed!
                    </div>
                    <p className="meta">
                      {summaryInfo.deferred.length > 0
                        ? `You still have ${summaryInfo.deferred.length} deferred step(s) in 'Do Later' below.`
                        : "You have completed or skipped every step in this route."}
                    </p>
                  </div>
                )}

                {/* Progress Bar, Undo/Redo, Set Active Step, & Do Later Drawer */}
                <div className="lfg-panel">
                  <div className="lfg-progress-row">
                    <div className="lfg-progress-stats">
                      <strong>{progressPct}% Complete</strong>
                      <span className="meta">
                        {summaryInfo.done} done • {summaryInfo.skipped} skipped
                        • {summaryInfo.deferred.length} do later •{" "}
                        {summaryInfo.total} total steps
                      </span>
                    </div>
                    <div className="lfg-progress-btns">
                      <button
                        type="button"
                        disabled={!activeChar.history.length}
                        onClick={async () => {
                          const st = await api.undoGuideProgress(
                            activeClient,
                            activeChar.id,
                          );
                          setGuideState(st);
                        }}
                      >
                        <UndoIcon />
                        <span>Undo</span>
                      </button>
                      <button
                        type="button"
                        disabled={!activeChar.redoHistory.length}
                        onClick={async () => {
                          const st = await api.redoGuideProgress(
                            activeClient,
                            activeChar.id,
                          );
                          setGuideState(st);
                        }}
                      >
                        <span>↷ Redo</span>
                      </button>
                      <button
                        type="button"
                        className={deferredOpen ? "primary" : ""}
                        onClick={() => setDeferredOpen((o) => !o)}
                      >
                        <span>Do Later ({summaryInfo.deferred.length})</span>
                      </button>
                    </div>
                  </div>

                  <div className="lfg-bar-track">
                    <div
                      className="lfg-bar-fill"
                      style={{ width: `${progressPct}%` }}
                    />
                  </div>

                  <form className="lfg-rewind-row" onSubmit={handleSetActiveStep}>
                    <select
                      className="lfg-select grow"
                      value={rewindTargetId}
                      onChange={(e) =>
                        setRewindTargetId(
                          (e.currentTarget as HTMLSelectElement).value,
                        )
                      }
                    >
                      {applicableSteps.map((st, idx) => (
                        <option key={st.id} value={st.id}>
                          {idx + 1}. {st.targetLevel ? `[Lv ${st.targetLevel}] ` : ""}
                          {resolveStepText(st, activeChar.settings)}
                        </option>
                      ))}
                    </select>
                    <button type="submit">
                      <span>Set Active Step</span>
                    </button>
                    <div className="lfg-manual-catchup">
                      <span className="meta">Catch Up Lv:</span>
                      <input
                        type="number"
                        min={2}
                        max={60}
                        value={manualCatchUpLevel}
                        onChange={(e) =>
                          setManualCatchUpLevel(
                            (e.currentTarget as HTMLInputElement).value,
                          )
                        }
                        title="Fast-forward route to match a character level (2–60) while keeping essential unlocks & active quests"
                      />
                      <button
                        type="button"
                        disabled={catchingUpLevel}
                        onClick={() => {
                          const n = Number(manualCatchUpLevel);
                          if (n >= 2 && n <= 60) {
                            void handleLevelCatchUp(n);
                          } else {
                            showToast("Enter a level between 2 and 60.", true);
                          }
                        }}
                      >
                        <span>⚡ Catch Up</span>
                      </button>
                    </div>
                  </form>

                  {/* Deferred / Do Later Drawer */}
                  {deferredOpen && (
                    <div className="lfg-deferred-drawer">
                      <h4>Do Later ({summaryInfo.deferred.length})</h4>
                      {summaryInfo.deferred.length === 0 ? (
                        <p className="meta">
                          Nothing set aside. Click <strong>Do Later</strong> on
                          any step to park it here while keeping the main route
                          moving.
                        </p>
                      ) : (
                        <div className="lfg-deferred-list">
                          {summaryInfo.deferred.map((st) => {
                            const draftKey = `${activeChar.id}:${st.id}`;
                            const noteVal =
                              noteDrafts[draftKey] ??
                              activeChar.stepNotes[st.id] ??
                              "";
                            return (
                              <div key={st.id} className="lfg-deferred-card">
                                <div className="lfg-deferred-head">
                                  <div>
                                    <strong>
                                      #{stepNumberMap.get(st.id)} ·{" "}
                                      {resolveStepText(st, activeChar.settings)}
                                    </strong>
                                    <div className="meta">{st.section}</div>
                                  </div>
                                  <div className="lfg-step-actions">
                                    <button
                                      type="button"
                                      className="primary"
                                      onClick={() =>
                                        void handleSetStepStatus(st.id, null)
                                      }
                                    >
                                      Resume
                                    </button>
                                    <button
                                      type="button"
                                      onClick={() =>
                                        void handleSetStepStatus(st.id, "done")
                                      }
                                    >
                                      Complete
                                    </button>
                                    <button
                                      type="button"
                                      onClick={() =>
                                        void handleSetStepStatus(
                                          st.id,
                                          "skipped",
                                        )
                                      }
                                    >
                                      Skip
                                    </button>
                                  </div>
                                </div>
                                <div className="lfg-deferred-note-row">
                                  <input
                                    type="text"
                                    placeholder="Personal note (e.g. Need group, return at 26)..."
                                    maxLength={500}
                                    value={noteVal}
                                    onChange={(e) => {
                                      const v = (
                                        e.currentTarget as HTMLInputElement
                                      ).value;
                                      setNoteDrafts((prev) => ({
                                        ...prev,
                                        [draftKey]: v,
                                      }));
                                    }}
                                  />
                                  <button
                                    type="button"
                                    onClick={async () => {
                                      const s = await api.setGuideStepNote(
                                        activeClient,
                                        activeChar.id,
                                        st.id,
                                        noteVal,
                                      );
                                      setGuideState(s);
                                      showToast("Saved deferred step note.");
                                    }}
                                  >
                                    Save Note
                                  </button>
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      )}
                    </div>
                  )}
                </div>

                {/* Filters & Search Toolbar */}
                <div className="lfg-filter-bar">
                  <div className="lfg-search-box">
                    <SearchIcon />
                    <input
                      type="text"
                      placeholder="Search steps, quests, NPCs, or zones…"
                      value={searchQuery}
                      onChange={(e) =>
                        setSearchQuery(
                          (e.currentTarget as HTMLInputElement).value,
                        )
                      }
                    />
                    {searchQuery && (
                      <button
                        type="button"
                        className="ghost-sm"
                        onClick={() => setSearchQuery("")}
                      >
                        Clear
                      </button>
                    )}
                  </div>

                  <div className="lfg-vis-pills">
                    <span className="meta">Completed:</span>
                    {(
                      [
                        ["hidden", "Hide"],
                        ["recent-5", "Last 5"],
                        ["recent-10", "Last 10"],
                        ["recent-15", "Last 15"],
                        ["all", "All"],
                      ] as const
                    ).map(([mode, lbl]) => (
                      <button
                        type="button"
                        key={mode}
                        className={completedFilter === mode ? "primary" : ""}
                        onClick={() => setCompletedFilter(mode)}
                      >
                        {lbl}
                      </button>
                    ))}
                  </div>
                </div>

                {dataset && dataset.chapters.length > 1 && (
                  <div className="lfg-cat-filter-row">
                    <button
                      type="button"
                      className={chapterFilter === "all" ? "primary" : ""}
                      onClick={() => setChapterFilter("all")}
                    >
                      All Brackets (1–60)
                    </button>
                    {dataset.chapters.map((ch) => {
                      const shortMap: Record<string, string> = {
                        opening: "1–22 Opening",
                        "level-30": "22–30",
                        "level-35": "30–35",
                        "level-40": "35–40",
                        "level-45": "40–45",
                        "level-50": "45–50",
                        "level-55": "50–55",
                        "level-60": "55–60 · Hyjal",
                      };
                      return (
                        <button
                          type="button"
                          key={ch.id}
                          className={chapterFilter === ch.id ? "primary" : ""}
                          onClick={() =>
                            setChapterFilter((cur) =>
                              cur === ch.id ? "all" : ch.id,
                            )
                          }
                          title={ch.title}
                        >
                          {shortMap[ch.id] ?? ch.title}
                        </button>
                      );
                    })}
                  </div>
                )}

                <div className="lfg-cat-filter-row">
                  <button
                    type="button"
                    className={categoryFilter === "all" ? "primary" : ""}
                    onClick={() => setCategoryFilter("all")}
                  >
                    All Categories
                  </button>
                  {Object.entries(CATEGORY_META).map(([id, meta]) => (
                    <button
                      type="button"
                      key={id}
                      className={categoryFilter === id ? "primary" : ""}
                      onClick={() =>
                        setCategoryFilter((cur) => (cur === id ? "all" : id))
                      }
                    >
                      {meta.short}
                    </button>
                  ))}
                </div>

                {/* Step List & Dungeon Path Groups */}
                <div className="lfg-steps-list">
                  {groupedBlocks.length === 0 ? (
                    <div className="empty-card">
                      <h4>No matching steps visible</h4>
                      <p>
                        Adjust your search query, category filter, or switch{" "}
                        <strong>Completed</strong> visibility to{" "}
                        <strong>All</strong>.
                      </p>
                    </div>
                  ) : (
                    groupedBlocks.map((block, bIdx) => {
                      if (block.kind === "single") {
                        return renderStepRow(block.step);
                      }
                      const p = block.path;
                      const isCollapsed = !!collapsedPaths[p.id];
                      const firstNum =
                        stepNumberMap.get(block.steps[0].id) ?? 0;
                      const lastNum =
                        stepNumberMap.get(
                          block.steps[block.steps.length - 1].id,
                        ) ?? 0;
                      const remaining = block.steps.filter((s) => {
                        const st = getStepStatus(activeChar.progress, s);
                        return !st || st === "deferred";
                      }).length;
                      return (
                        <div key={`${p.id}-${bIdx}`} className="lfg-path-group">
                          <div
                            className="lfg-path-header"
                            onClick={() =>
                              setCollapsedPaths((prev) => ({
                                ...prev,
                                [p.id]: !prev[p.id],
                              }))
                            }
                          >
                            <div>
                              <strong>
                                {isCollapsed ? "▸" : "▾"} {p.title}
                              </strong>
                              <span className="lfg-tag info">
                                Steps {firstNum}–{lastNum} · {remaining}{" "}
                                remaining
                              </span>
                            </div>
                            <div className="meta">{p.description}</div>
                          </div>
                          {!isCollapsed && (
                            <div className="lfg-path-steps">
                              {block.steps.map((st) => renderStepRow(st))}
                            </div>
                          )}
                        </div>
                      );
                    })
                  )}
                </div>
              </>
            )}
          </div>
        )}
      </div>

      {/* (?) In-Game HUD & Leveling Guide Help Modal */}
      {helpOpen && (
        <div
          className="modal-backdrop"
          onClick={(e) => {
            if (e.target === e.currentTarget) setHelpOpen(false);
          }}
        >
          <div className="modal-card wcl-help-modal">
            <div className="modal-header">
              <h3>Leveling Guide & In-Game Companion Sync</h3>
              <button type="button" onClick={() => setHelpOpen(false)}>
                Close
              </button>
            </div>
            <div className="tabs-row" style={{ marginBottom: "12px" }}>
              <button
                type="button"
                className={helpTab === "ingame" ? "primary" : ""}
                onClick={() => setHelpTab("ingame")}
              >
                1. In-Game HUD & Auto-Sync
              </button>
              <button
                type="button"
                className={helpTab === "how" ? "primary" : ""}
                onClick={() => setHelpTab("how")}
              >
                2. Using the Route
              </button>
              <button
                type="button"
                className={helpTab === "backup" ? "primary" : ""}
                onClick={() => setHelpTab("backup")}
              >
                3. Backups & Quest Tracker
              </button>
            </div>
            <div className="wcl-help-body">
              {helpTab === "ingame" && (
                <div className="wcl-help-section">
                  <h4>How LiteForge Companion Works In-Game</h4>
                  <ol className="wcl-ordered-steps">
                    <li>
                      <strong>Install / Upgrade Companion:</strong> Click{" "}
                      <strong>Install / Upgrade In-Game Guide</strong> in the
                      header so <code>LiteForgeCompanion</code> includes the
                      compiled route dataset.
                    </li>
                    <li>
                      <strong>Automatic Position & Quest Detection:</strong>{" "}
                      Inside WoW Forever, the Companion automatically detects
                      your character's <strong>Race</strong>,{" "}
                      <strong>Class</strong>, <strong>Level</strong>,{" "}
                      <strong>Zone & Coordinates</strong>, every{" "}
                      <strong>turned-in quest on the server</strong>, and{" "}
                      <strong>live quest objective counts</strong> in your quest
                      log—even if you started leveling before installing
                      LiteForge!
                    </li>
                    <li>
                      <strong>In-Game HUD & Commands:</strong> Left-click the
                      gold <strong>LF</strong> minimap button or type{" "}
                      <code>/lfguide</code> (or <code>/lc guide</code>) to
                      toggle the movable Leveling Guide HUD. Click{" "}
                      <strong>Build</strong> on the HUD to inspect your current
                      spec, talent point, and gold-saving skill list, or type{" "}
                      <code>/lc catchup</code> (or <code>/lc sync</code>) to
                      fast-forward after dungeon runs.
                    </li>
                    <li>
                      <strong>Two-Way Sync with Desktop:</strong> In-game, steps
                      auto-advance in real time as you accept, complete, and
                      turn in quests. WoW flushes <code>SavedVariables</code> to
                      disk whenever you <code>/reload</code> or log out; click{" "}
                      <strong>Sync Companion</strong> here to pull your latest
                      in-game state, or edit steps here and{" "}
                      <code>/reload</code> in WoW to pull desktop changes.
                    </li>
                  </ol>
                </div>
              )}
              {helpTab === "how" && (
                <div className="wcl-help-section">
                  <h4>Following the Route</h4>
                  <ol className="wcl-ordered-steps">
                    <li>
                      <strong>Race, Route & Leveling Spec (1–60):</strong> Your{" "}
                      <strong>Race</strong> determines your opening quests
                      (levels 1–6). Your <strong>Continuation Route</strong>{" "}
                      (Mulgore or Durotar) determines your 6–30 Kalimdor leg
                      before converging on the unified 30–60 route. Every class
                      includes an opinionated meta leveling spec (plus dual{" "}
                      <strong>Arms / Protection</strong> Warrior and{" "}
                      <strong>Retribution / Protection</strong> Paladin builds)
                      that tells you which skills to train vs. skip to afford
                      your Level 40 & 60 mounts on time.
                    </li>
                    <li>
                      <strong>Dynamic Level Catch-Up:</strong> If you grind out
                      2+ levels in a dungeon, click{" "}
                      <strong>⚡ Catch Up to Lv X</strong> (or let Auto-Sync
                      catch up at +3 levels) to skip outleveled filler while
                      preserving quests currently in your quest log, flight
                      paths, class quests, and your latest essential skill
                      training.
                    </li>
                    <li>
                      <strong>Objective Labels:</strong>{" "}
                      <strong>COMPLETE</strong> means finish all remaining
                      objectives now; <strong>PARTIALLY COMPLETE</strong> means
                      finish only the listed requirement now (rest comes later);{" "}
                      <strong>PROGRESS / Along the way</strong> is optional
                      grinding as you travel.
                    </li>
                    <li>
                      <strong>Do Later vs. Skip:</strong>{" "}
                      <strong>Do Later</strong> parks a single card (like an
                      elite or group quest) in your drawer with an optional note
                      so <strong>What's Next</strong> moves forward, and{" "}
                      <strong>Resume</strong> puts it back anytime.{" "}
                      <strong>Skip</strong> permanently bypasses optional work.
                    </li>
                  </ol>
                </div>
              )}
              {helpTab === "backup" && (
                <div className="wcl-help-section">
                  <h4>rizzydoors.com/guide Compatibility & Quest Tracker</h4>
                  <ol className="wcl-ordered-steps">
                    <li>
                      <strong>100% Backup Compatibility:</strong> Already have
                      progress saved on{" "}
                      <button
                        type="button"
                        className="lfg-inline-link"
                        onClick={() =>
                          void api.openExternal("https://rizzydoors.com/guide/")
                        }
                      >
                        <span>rizzydoors.com/guide</span>
                        <ExternalLinkIcon />
                      </button>
                      ? Click <strong>Export backup</strong> there and{" "}
                      <strong>Import JSON</strong> here (or vice versa!). If
                      your character name matches your WoW character, LiteForge
                      automatically links it to your Companion data.
                    </li>
                    <li>
                      <strong>1-Click Quest Tracker In-Game:</strong> On{" "}
                      <em>Update your quest tracker</em> steps, you can click{" "}
                      <strong>Sync Quest Tracker</strong> directly on the
                      in-game HUD (no copy-pasting needed!), or copy the{" "}
                      <code>/run</code> macro here on desktop.
                    </li>
                  </ol>
                </div>
              )}
            </div>
          </div>
        </div>
      )}

      {/* Leveling Packs Manager, JSON Builder & Community Directory Modal */}
      {packsModalOpen && (
        <div
          className="modal-backdrop"
          onClick={(e) => {
            if (e.target === e.currentTarget) setPacksModalOpen(false);
          }}
        >
          <div
            className="modal lfg-packs-modal"
            style={{ maxWidth: "920px", width: "94vw" }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-head">
              <div>
                <h3 style={{ margin: 0 }}>
                  Leveling Packs — JSON Builder &amp; Community Directory
                </h3>
                <div className="meta" style={{ marginTop: "2px" }}>
                  Build or customize JSON routes, sync any active pack directly
                  into <code>LiteForgeCompanion</code> in-game, and publish or
                  pull community packs under your Battle.net login
                </div>
              </div>
              <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
                <button
                  type="button"
                  onClick={() => onRequestLogin()}
                  title={
                    authStatus?.loggedIn
                      ? `Signed in as ${authStatus.user?.battletag}`
                      : "Sign in with Blizzard Battle.net"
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
                  className="modal-close"
                  onClick={() => setPacksModalOpen(false)}
                >
                  ✕
                </button>
              </div>
            </div>

            <div className="lfg-packs-toolbar">
              <div className="segmented">
                <button
                  type="button"
                  className={`seg-btn ${packsTab === "local" ? "active" : ""}`}
                  onClick={() => setPacksTab("local")}
                >
                  <PackageIcon />
                  <span>
                    My Packs &amp; JSON ({packsState?.packs.length ?? 1})
                  </span>
                </button>
                <button
                  type="button"
                  className={`seg-btn ${packsTab === "community" ? "active" : ""}`}
                  onClick={() => setPacksTab("community")}
                >
                  <GlobeIcon />
                  <span>Community Directory</span>
                </button>
              </div>

              {packsTab === "local" ? (
                <div className="lfg-packs-actions">
                  <input
                    ref={packFileInputRef}
                    type="file"
                    accept=".json,application/json"
                    hidden
                    onChange={(e) => void handleImportPackFileChange(e)}
                  />
                  <button
                    type="button"
                    onClick={handleDownloadStarterTemplateJson}
                    title="Download a clean, commented JSON template to build a new leveling pack from scratch"
                  >
                    <DownloadIcon />
                    <span>JSON Template</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => packFileInputRef.current?.click()}
                    disabled={busyPackAction === "import"}
                    title="Import a .json Leveling Pack file and activate it"
                  >
                    <UploadIcon />
                    <span>Import .json File</span>
                  </button>
                  <button
                    type="button"
                    className={pastePackOpen ? "primary" : ""}
                    onClick={() => setPastePackOpen((v) => !v)}
                  >
                    <ShareIcon />
                    <span>Paste JSON / Code</span>
                  </button>
                </div>
              ) : (
                <div className="lfg-packs-filters">
                  <div className="search-input-box compact">
                    <SearchIcon />
                    <input
                      type="text"
                      placeholder="Search leveling packs, BattleTag, faction, or tag..."
                      value={communityQuery}
                      onChange={(e) =>
                        setCommunityQuery(e.currentTarget.value)
                      }
                    />
                    {communityQuery && (
                      <button
                        type="button"
                        className="search-clear"
                        onClick={() => setCommunityQuery("")}
                      >
                        ✕
                      </button>
                    )}
                  </div>
                  <select
                    value={communityFaction}
                    onChange={(e) =>
                      setCommunityFaction(
                        e.currentTarget.value as "all" | "horde" | "alliance",
                      )
                    }
                    title="Filter by faction"
                  >
                    <option value="all">All Factions</option>
                    <option value="horde">Horde</option>
                    <option value="alliance">Alliance</option>
                  </select>
                  <select
                    value={communityFlavorFilter}
                    onChange={(e) =>
                      setCommunityFlavorFilter(
                        e.currentTarget.value as "client" | "all",
                      )
                    }
                    title="Filter by WoW flavor"
                  >
                    <option value="client">{activeClient.name}</option>
                    <option value="all">All Flavors</option>
                  </select>
                  <select
                    value={communitySort}
                    onChange={(e) =>
                      setCommunitySort(
                        e.currentTarget.value as "popular" | "recent" | "name",
                      )
                    }
                  >
                    <option value="popular">Most Popular</option>
                    <option value="recent">Recently Updated</option>
                    <option value="name">Name (A–Z)</option>
                  </select>
                  {authStatus?.loggedIn && (
                    <button
                      type="button"
                      className={communityMineOnly ? "active" : ""}
                      onClick={() => setCommunityMineOnly((v) => !v)}
                    >
                      My Uploads
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => void refreshCommunityLevelingPacks()}
                    disabled={loadingCommunity}
                    title="Refresh community directory"
                  >
                    <RefreshIcon />
                  </button>
                </div>
              )}
            </div>

            {packsTab === "local" && pastePackOpen && (
              <div className="lfg-paste-pack-box">
                <label>
                  Paste a Leveling Pack JSON document or an{" "}
                  <code>LFG1:...</code> share code:
                </label>
                <textarea
                  rows={4}
                  placeholder='Paste {"format":"liteforge-leveling-pack", ...} JSON or LFG1:... share code here...'
                  value={pastePackInput}
                  onChange={(e) => setPastePackInput(e.currentTarget.value)}
                />
                <div style={{ display: "flex", justifyContent: "flex-end", gap: "8px" }}>
                  <button
                    type="button"
                    onClick={() => setPastePackOpen(false)}
                  >
                    Cancel
                  </button>
                  <button
                    type="button"
                    disabled={
                      !pastePackInput.trim() || busyPackAction === "import"
                    }
                    onClick={() =>
                      void handleImportPackRaw(pastePackInput, false)
                    }
                  >
                    Save to Library
                  </button>
                  <button
                    type="button"
                    className="primary"
                    disabled={
                      !pastePackInput.trim() || busyPackAction === "import"
                    }
                    onClick={() =>
                      void handleImportPackRaw(pastePackInput, true)
                    }
                  >
                    {busyPackAction === "import"
                      ? "Importing..."
                      : "Import & Activate"}
                  </button>
                </div>
              </div>
            )}

            <div className="lfg-packs-body">
              {packsTab === "local" ? (
                <div className="lfg-pack-list">
                  {(packsState?.packs ?? []).map((pack) => {
                    const isOwnServer =
                      !!pack.serverId &&
                      (!pack.author ||
                        pack.author === authStatus?.user?.battletag);
                    return (
                      <div
                        key={pack.id}
                        className={`lfg-pack-card ${pack.isActive ? "is-active" : ""}`}
                      >
                        <div className="lfg-pack-card-main">
                          <div className="title-line" style={{ flexWrap: "wrap" }}>
                            <strong className="lfg-pack-name">{pack.name}</strong>
                            <span className="pill">v{pack.version}</span>
                            {pack.isActive && (
                              <span className="pill ok">● Active &amp; Synced</span>
                            )}
                            {pack.isBuiltin && (
                              <span className="pill">Official Built-in</span>
                            )}
                            {pack.serverId && (
                              <span className="pill gold">Server Linked</span>
                            )}
                            <span className="pill">{pack.faction}</span>
                            <span className="pill">
                              {pack.stepCount.toLocaleString()} steps ·{" "}
                              {pack.chapterCount} ch
                            </span>
                          </div>
                          {pack.tagline && (
                            <div className="lfg-pack-tagline">{pack.tagline}</div>
                          )}
                          {pack.description && (
                            <div className="meta" style={{ marginTop: "3px" }}>
                              {pack.description}
                            </div>
                          )}
                          <div className="community-pack-meta" style={{ marginTop: "6px" }}>
                            <span>
                              by <strong>{pack.author}</strong>
                            </span>
                            <span>•</span>
                            <span>{pack.flavor}</span>
                            {pack.tags.map((t) => (
                              <span className="pill" key={t}>
                                #{t}
                              </span>
                            ))}
                          </div>
                        </div>

                        <div className="lfg-pack-card-actions">
                          {pack.isActive ? (
                            <button type="button" disabled>
                              <CheckIcon />
                              <span>Active</span>
                            </button>
                          ) : (
                            <button
                              type="button"
                              className="primary"
                              disabled={
                                busyPackAction === `activate:${pack.id}`
                              }
                              onClick={() =>
                                void handleActivateLevelingPack(pack)
                              }
                              title="Activate this route on desktop and compile it into LiteForgeCompanion in-game"
                            >
                              <span>
                                {busyPackAction === `activate:${pack.id}`
                                  ? "Activating..."
                                  : "Activate"}
                              </span>
                            </button>
                          )}
                          <button
                            type="button"
                            disabled={busyPackAction === `export:${pack.id}`}
                            onClick={() => void handleExportPackJson(pack)}
                            title="Export full editable JSON file for this leveling pack"
                          >
                            <DownloadIcon />
                            <span>Export JSON</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => void handleCopyPackShareCode(pack)}
                            title="Copy compressed LFG1 share code to clipboard"
                          >
                            <CopyIcon />
                            <span>Share Code</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => requestOpenPublishPack(pack)}
                            title={
                              isOwnServer
                                ? "Push an updated version of this leveling pack to the community server"
                                : "Upload this leveling pack to the community server under your BattleTag"
                            }
                          >
                            <UploadIcon />
                            <span>
                              {isOwnServer ? "Update Server" : "Upload"}
                            </span>
                          </button>
                          {!pack.isBuiltin && (
                            <button
                              type="button"
                              className="ghost"
                              onClick={() => void handleDeleteLocalPack(pack)}
                              title="Delete local copy of this leveling pack"
                            >
                              <TrashIcon />
                            </button>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              ) : loadingCommunity && communityPacks.length === 0 ? (
                <div className="empty-card">
                  <GlobeIcon />
                  <h4>Loading community leveling packs...</h4>
                  <p>
                    Searching routes uploaded to the LiteForge community server.
                  </p>
                </div>
              ) : communityPacks.length === 0 ? (
                <div className="empty-card">
                  <GlobeIcon />
                  <h4>No community leveling packs found</h4>
                  <p>
                    {communityQuery ||
                    communityMineOnly ||
                    communityFaction !== "all"
                      ? "No packs matched your search filters. Try clearing your query or switching to All Factions / All Flavors."
                      : "Export any pack as JSON, customize your route, and click Upload on the My Packs & JSON tab to share the first community pack under your BattleTag!"}
                  </p>
                  <button
                    type="button"
                    className="primary"
                    onClick={() => setPacksTab("local")}
                  >
                    <UploadIcon />
                    <span>Open My Packs &amp; JSON Builder</span>
                  </button>
                </div>
              ) : (
                <>
                  <div className="sv-summary" style={{ marginBottom: "10px" }}>
                    <span>
                      Showing <strong>{communityPacks.length}</strong> of{" "}
                      <strong>{communityTotal}</strong> community leveling pack
                      {communityTotal === 1 ? "" : "s"}
                    </span>
                    <span className="meta">
                      Pull &amp; Activate compiles the pack directly into{" "}
                      <code>LiteForgeCompanion</code> (<code>/reload</code> in
                      WoW)
                    </span>
                  </div>
                  <div className="lfg-pack-list">
                    {communityPacks.map((cp) => {
                      const isPulling = busyPackAction === `pull:${cp.id}`;
                      const isDeleting = busyPackAction === `del-srv:${cp.id}`;
                      return (
                        <div
                          key={cp.id}
                          className={`lfg-pack-card ${cp.isOwner ? "is-owner" : ""}`}
                        >
                          <div className="lfg-pack-card-main">
                            <div className="title-line" style={{ flexWrap: "wrap" }}>
                              <strong className="lfg-pack-name">{cp.name}</strong>
                              <span className="pill">v{cp.version}</span>
                              {cp.isOwner && (
                                <span className="pill gold">Your Upload</span>
                              )}
                              <span className="pill">{cp.faction}</span>
                              <span className="pill">{cp.flavor}</span>
                              <span className="pill">
                                {cp.itemCount.toLocaleString()} steps
                              </span>
                            </div>
                            {cp.tagline && (
                              <div className="lfg-pack-tagline">{cp.tagline}</div>
                            )}
                            {cp.description && (
                              <div className="meta" style={{ marginTop: "3px" }}>
                                {cp.description}
                              </div>
                            )}
                            <div
                              className="community-pack-meta"
                              style={{ marginTop: "6px" }}
                            >
                              <span>
                                by <strong>{cp.authorName}</strong>
                              </span>
                              <span>•</span>
                              <span>
                                ↓ {cp.downloads.toLocaleString()} downloads
                              </span>
                              {cp.tags.map((t) => (
                                <span className="pill" key={t}>
                                  #{t}
                                </span>
                              ))}
                            </div>
                          </div>

                          <div className="lfg-pack-card-actions">
                            <button
                              type="button"
                              className="primary"
                              disabled={isPulling}
                              onClick={() =>
                                void handlePullCommunityLevelingPack(cp, true)
                              }
                            >
                              <DownloadIcon />
                              <span>
                                {isPulling ? "Pulling..." : "Pull & Activate"}
                              </span>
                            </button>
                            <button
                              type="button"
                              disabled={isPulling}
                              onClick={() =>
                                void handlePullCommunityLevelingPack(cp, false)
                              }
                            >
                              <span>Pull to Library</span>
                            </button>
                            {cp.isOwner && (
                              <button
                                type="button"
                                className="ghost"
                                disabled={isDeleting}
                                onClick={() =>
                                  void handleDeleteCommunityLevelingPack(cp)
                                }
                                title="Delete your pack from the community server"
                              >
                                <TrashIcon />
                              </button>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </>
              )}
            </div>

            <div className="modal-footer">
              <span className="meta">
                Per-character quest progress is saved separately for each
                leveling pack so you can switch freely without losing progress.
              </span>
              <div className="spacer" />
              <button onClick={() => setPacksModalOpen(false)}>Close</button>
            </div>
          </div>
        </div>
      )}

      {/* Upload / Update Leveling Pack to Community Server Modal */}
      {publishPackDraft && (
        <div
          className="modal-backdrop"
          onClick={() => setPublishPackDraft(null)}
        >
          <div
            className="modal"
            style={{ maxWidth: "540px", width: "92vw" }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-head">
              <div>
                <h3 style={{ margin: 0 }}>
                  {publishPackDraft.isUpdate
                    ? "Update Leveling Pack on Server"
                    : "Upload Leveling Pack to Server"}
                </h3>
                <div className="meta" style={{ marginTop: "2px" }}>
                  Publishing under{" "}
                  <strong>{authStatus?.user?.battletag ?? "BattleTag"}</strong>
                </div>
              </div>
              <button
                className="modal-close"
                onClick={() => setPublishPackDraft(null)}
              >
                ✕
              </button>
            </div>

            <form onSubmit={(e) => void handlePublishPackSubmit(e)}>
              <div className="field">
                <label>Pack Name</label>
                <input
                  type="text"
                  required
                  value={publishPackDraft.name}
                  onChange={(e) =>
                    setPublishPackDraft({
                      ...publishPackDraft,
                      name: e.currentTarget.value,
                    })
                  }
                />
              </div>
              <div className="field">
                <label>Tagline</label>
                <input
                  type="text"
                  placeholder="e.g. Alliance 1–60 Speedrun Route with early Lv 57 Mount Hyjal"
                  value={publishPackDraft.tagline}
                  onChange={(e) =>
                    setPublishPackDraft({
                      ...publishPackDraft,
                      tagline: e.currentTarget.value,
                    })
                  }
                />
              </div>
              <div className="field">
                <label>Description / Route Notes (optional)</label>
                <textarea
                  rows={3}
                  placeholder="Describe target classes, dungeon skips, gold-saving tips, or changelog..."
                  value={publishPackDraft.description}
                  onChange={(e) =>
                    setPublishPackDraft({
                      ...publishPackDraft,
                      description: e.currentTarget.value,
                    })
                  }
                />
              </div>
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "1fr 1fr 120px",
                  gap: "10px",
                }}
              >
                <div className="field">
                  <label>Faction</label>
                  <select
                    value={publishPackDraft.faction}
                    onChange={(e) =>
                      setPublishPackDraft({
                        ...publishPackDraft,
                        faction: e.currentTarget.value,
                      })
                    }
                  >
                    <option value="horde">Horde</option>
                    <option value="alliance">Alliance</option>
                    <option value="all">Both / Neutral</option>
                  </select>
                </div>
                <div className="field">
                  <label>WoW Flavor</label>
                  <select
                    value={publishPackDraft.flavor}
                    onChange={(e) =>
                      setPublishPackDraft({
                        ...publishPackDraft,
                        flavor: e.currentTarget.value,
                      })
                    }
                  >
                    <option value="forever">WoW Forever</option>
                    <option value="classic_era">Classic Era</option>
                    <option value="anniversary">Anniversary</option>
                    <option value="tbc">Burning Crusade</option>
                    <option value="wrath">Wrath Classic</option>
                    <option value="cata">Cataclysm Classic</option>
                    <option value="mists">Mists Classic</option>
                    <option value="retail">Retail</option>
                  </select>
                </div>
                <div className="field">
                  <label>Version</label>
                  <input
                    type="text"
                    placeholder="1.0.0"
                    value={publishPackDraft.version}
                    onChange={(e) =>
                      setPublishPackDraft({
                        ...publishPackDraft,
                        version: e.currentTarget.value,
                      })
                    }
                  />
                </div>
              </div>
              <div className="field">
                <label>Tags (comma-separated)</label>
                <input
                  type="text"
                  placeholder="1-60, hyjal, speedrun, solo, gold-saver"
                  value={publishPackDraft.tagsInput}
                  onChange={(e) =>
                    setPublishPackDraft({
                      ...publishPackDraft,
                      tagsInput: e.currentTarget.value,
                    })
                  }
                />
              </div>

              <div className="modal-footer">
                <div className="spacer" />
                <button
                  type="button"
                  onClick={() => setPublishPackDraft(null)}
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  className="primary"
                  disabled={publishingPack || !publishPackDraft.name.trim()}
                >
                  <UploadIcon />
                  <span>
                    {publishingPack
                      ? "Uploading..."
                      : publishPackDraft.isUpdate
                        ? "Push Pack Update"
                        : "Upload Leveling Pack"}
                  </span>
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </>
  );
}
