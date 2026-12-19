import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { api } from "./api";
import {
  CheckIcon,
  CopyIcon,
  DownloadIcon,
  ExternalLinkIcon,
  FlameIcon,
  HelpCircleIcon,
  MapIcon,
  RefreshIcon,
  SearchIcon,
  TrashIcon,
  UndoIcon,
} from "./icons";
import type {
  GuideAudience,
  GuideCharacterRecord,
  GuideDataset,
  GuideLocation,
  GuidePath,
  GuideQuestObjective,
  GuideRouteSettings,
  GuideStatePayload,
  GuideStep,
  WowClient,
} from "./types";

interface GuideViewProps {
  activeClient: WowClient;
  onInstallCompanion: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
}

const RACES = ["tauren", "orc", "troll", "undead"] as const;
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
const STARTS = ["tauren", "durotar"] as const;

const RACE_CLASSES: Record<string, readonly string[]> = {
  tauren: ["druid", "hunter", "shaman", "warrior"],
  orc: ["hunter", "mage", "rogue", "shaman", "warlock", "warrior"],
  troll: ["hunter", "mage", "priest", "rogue", "shaman", "warlock", "warrior"],
  undead: ["mage", "paladin", "priest", "rogue", "warlock", "warrior"],
};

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

function classAvailableForRace(race?: string, cls?: string): boolean {
  if (!race || !cls) return false;
  return RACE_CLASSES[race]?.includes(cls) ?? false;
}

function isRouteReady(s?: GuideRouteSettings | null): s is GuideRouteSettings {
  return (
    !!s &&
    classAvailableForRace(s.race, s.class) &&
    (s.start === "tauren" || s.start === "durotar")
  );
}

function routeLeg(settings: GuideRouteSettings): string {
  return settings.start === "tauren" ? "mulgore" : "durotar";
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
  return (
    (!audience.starts || audience.starts.includes(settings.start)) &&
    (!audience.legs || audience.legs.includes(routeLeg(settings))) &&
    (!audience.races || audience.races.includes(settings.race)) &&
    (!audience.classes || audience.classes.includes(settings.class)) &&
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
  onInstallCompanion,
  showToast,
}: GuideViewProps) {
  const [dataset, setDataset] = useState<GuideDataset | null>(null);
  const [guideState, setGuideState] = useState<GuideStatePayload | null>(null);
  const [loading, setLoading] = useState(true);
  const [syncing, setSyncing] = useState(false);
  const [refreshingGuide, setRefreshingGuide] = useState(false);
  const [installingComp, setInstallingComp] = useState(false);

  const [routePanelOpen, setRoutePanelOpen] = useState(false);
  const [deferredOpen, setDeferredOpen] = useState(false);
  const [helpOpen, setHelpOpen] = useState(false);
  const [helpTab, setHelpTab] = useState<"ingame" | "how" | "backup">("ingame");

  const [addingChar, setAddingChar] = useState(false);
  const [newCharName, setNewCharName] = useState("");
  const [renamingChar, setRenamingChar] = useState(false);
  const [renameDraft, setRenameDraft] = useState("");

  const [completedFilter, setCompletedFilter] =
    useState<CompletedFilterMode>("recent-5");
  const [categoryFilter, setCategoryFilter] = useState<string>("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [rewindTargetId, setRewindTargetId] = useState<string>("");
  const [noteDrafts, setNoteDrafts] = useState<Record<string, string>>({});
  const [collapsedPaths, setCollapsedPaths] = useState<Record<string, boolean>>(
    {},
  );
  const [copiedStepId, setCopiedStepId] = useState<string | null>(null);

  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const lastSeenByCharRef = useRef<Record<string, number>>({});
  const pollInFlightRef = useRef(false);

  function recordSeenTimestamps(st: GuideStatePayload) {
    const next: Record<string, number> = {};
    for (const c of st.characters) {
      next[c.id] = c.live?.lastSeen ?? 0;
    }
    lastSeenByCharRef.current = next;
  }

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    lastSeenByCharRef.current = {};
    Promise.all([
      api.getLevelingGuideDataset(),
      api.getGuideState(activeClient, null),
    ])
      .then(([ds, st]) => {
        if (cancelled) return;
        recordSeenTimestamps(st);
        setDataset(ds);
        setGuideState(st);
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
      if (!q && categoryFilter === "all") {
        if (status && !shownFinishedSet.has(st.id)) return false;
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
    field: "race" | "class" | "start",
    val: string,
  ) {
    if (!activeChar) return;
    const prev = activeChar.settings ?? { race: "", class: "", start: "" };
    const next: GuideRouteSettings = { ...prev, [field]: val };
    if (field === "race") {
      if (!classAvailableForRace(val, next.class)) {
        next.class = "";
        next.start = "";
      } else if (!next.start) {
        next.start = val === "tauren" ? "tauren" : "durotar";
      }
    } else if (field === "class") {
      if (!next.start) {
        next.start = next.race === "tauren" ? "tauren" : "durotar";
      }
    }
    try {
      const st = await api.updateGuideRouteSettings(
        activeClient,
        activeChar.id,
        next,
      );
      setGuideState(st);
      if (isRouteReady(next)) {
        setRoutePanelOpen(false);
      }
    } catch (err) {
      showToast(String(err), true);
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

  async function handleAddCharacter(e: Event) {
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

  async function handleRenameSubmit(e: Event) {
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

  async function handleSetActiveStep(e: Event) {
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

  async function handleImportFile(e: Event) {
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

    return (
      <div class="lfg-step-details">
        {/* Live Companion Quest Status Pills */}
        {qids.length > 0 && activeChar?.live && activeChar.live.lastSeen > 0 && (
          <div class="lfg-live-quest-pills">
            {qids.map((qid) => {
              const isTurnedIn = liveCompletedSet.has(qid);
              const inLog = liveActiveMap.get(qid);
              if (isTurnedIn) {
                return (
                  <span key={qid} class="lfg-qpill done">
                    ✓ Turned In (#{qid})
                  </span>
                );
              }
              if (inLog) {
                return (
                  <span
                    key={qid}
                    class={`lfg-qpill ${inLog.complete ? "ready" : "active"}`}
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
          <ul class="lfg-bullet-list">
            {step.cardDetails.map((d, i) => (
              <li key={i}>
                {d.label ? <strong>{d.label}: </strong> : null}
                {d.text}
              </li>
            ))}
          </ul>
        )}

        {requiredObjs.length > 0 && (
          <div class="lfg-obj-group">
            {requiredObjs.map((obj, idx) => {
              const meta =
                OBJECTIVE_ACTIONS[obj.action] ?? OBJECTIVE_ACTIONS.complete;
              return (
                <div key={idx} class={`lfg-obj-box act-${obj.action}`}>
                  <div class="lfg-obj-title" title={meta.desc}>
                    <span class="lfg-obj-badge">{meta.label}</span>
                    {obj.sourceUrl ? (
                      <button
                        type="button"
                        class="lfg-inline-link"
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
                    <div class="lfg-obj-inst">
                      {obj.instruction.replace(
                        /^(PROGRESS|PARTIALLY COMPLETE|COMPLETE|START|FOLLOW):\s*/i,
                        "",
                      )}
                    </div>
                  )}
                  {obj.requirements.length > 0 && (
                    <ul class="lfg-bullet-list">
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
          <div class="lfg-obj-group optional">
            {step.incidentalText && (
              <div class="lfg-incidental">
                <strong>Along the way:</strong> {step.incidentalText}
              </div>
            )}
            {optionalObjs.map((obj, idx) => (
              <div key={idx} class="lfg-obj-box act-progress">
                <div class="lfg-obj-title">
                  <span class="lfg-obj-badge">ALONG THE WAY</span>
                  <strong>{obj.quest}</strong>
                </div>
                {obj.requirements.length > 0 && (
                  <ul class="lfg-bullet-list">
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
          <div class="lfg-player-note">
            <strong>Tip:</strong> {step.playerNote}
          </div>
        )}

        {tracker && (
          <div class="lfg-tracker-box">
            <div class="lfg-tracker-row">
              <span>
                Update tracked quests ({tracker.quests.length} quest
                {tracker.quests.length === 1 ? "" : "s"} for this leg — or click{" "}
                <strong>Sync Quest Tracker</strong> directly on the in-game HUD):
              </span>
              <button
                type="button"
                class="primary"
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
            <div class="lfg-tracker-quests">
              {tracker.quests.map((q) => (
                <span key={q.id} class="lfg-tag">
                  {q.name}
                </span>
              ))}
            </div>
          </div>
        )}

        {step.optionalInstructions && (
          <details class="lfg-expand">
            <summary>{step.optionalInstructions.title}</summary>
            <ol class="lfg-ordered-sub">
              {step.optionalInstructions.steps.map((inst, ii) => (
                <li key={ii}>{inst}</li>
              ))}
            </ol>
          </details>
        )}

        {(step.locationNote || matchingLocs.length > 0) && (
          <details class="lfg-expand" open={isHero}>
            <summary>
              {step.locationSummary ?? "Locations & Coordinates"} (
              {matchingLocs.length})
            </summary>
            <div class="lfg-locs-list">
              {step.locationNote && <p>{step.locationNote}</p>}
              {matchingLocs.map((loc, li) => (
                <div key={li} class="lfg-loc-row">
                  {loc.purpose && (
                    <span class="lfg-loc-purpose">{loc.purpose}:</span>
                  )}
                  {loc.sourceUrl ? (
                    <button
                      type="button"
                      class="lfg-inline-link"
                      onClick={() => void api.openExternal(loc.sourceUrl!)}
                    >
                      <span>{loc.name}</span>
                      <ExternalLinkIcon />
                    </button>
                  ) : (
                    <strong>{loc.name}</strong>
                  )}
                  <span class="meta">— {formatLocationText(loc)}</span>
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
        class={`lfg-step-card ${status === "done" ? "done" : ""} ${status === "skipped" ? "skipped" : ""} ${isNext ? "is-next" : ""}`}
      >
        <div class="lfg-step-top">
          <label class="lfg-step-check-wrap">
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
            <div class="lfg-step-heading">
              <div class="lfg-step-badges">
                <span
                  class="lfg-cat-pill"
                  style={{
                    borderColor: `${catMeta.color}55`,
                    color: catMeta.color,
                  }}
                >
                  {catMeta.short}
                </span>
                {step.secondaryCategories.map((sc) => (
                  <span key={sc} class="lfg-tag">
                    + {CATEGORY_META[sc]?.short ?? sc}
                  </span>
                ))}
                {step.conditions.map((cond, ci) => (
                  <span key={ci} class="lfg-tag warn">
                    {cond}
                  </span>
                ))}
                {step.noteLabel && (
                  <span class="lfg-tag info">{step.noteLabel}</span>
                )}
                <span class="lfg-sec-label">{step.section}</span>
                {isNext && <span class="lfg-next-pill">WHAT'S NEXT</span>}
              </div>
              <div class="lfg-step-main-text">
                <span class="lfg-step-num">{num}.</span> {text}
              </div>
            </div>
          </label>

          <div class="lfg-step-actions">
            {status !== "done" && status !== "skipped" && (
              <button
                type="button"
                class="ghost-sm"
                onClick={() => void handleSetStepStatus(step.id, "deferred")}
              >
                Do later
              </button>
            )}
            {status !== "done" && (
              <button
                type="button"
                class="ghost-sm"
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
      <div class="stage-header">
        <div class="stage-title-group">
          <h1 class="stage-title">Leveling Guide</h1>
          <div class="stage-subtitle">
            WoW Forever 1–30 Route (rizzydoors.com/guide) • Synced with{" "}
            <strong>{activeClient.name}</strong> & In-Game HUD
          </div>
        </div>
        <div class="header-actions">
          {guideState && !guideState.companionGuideReady && (
            <button
              class="primary"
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
            disabled={syncing}
            onClick={() => void handleSyncFromWow(true)}
            title="Read SavedVariables from WoW, auto-detect your current quest frontier, and push desktop changes"
          >
            <RefreshIcon />
            <span>{syncing ? "Syncing…" : "Sync Companion"}</span>
          </button>
          <button
            disabled={refreshingGuide}
            onClick={() => void handleRefreshUpstreamGuide()}
            title="Fetch latest route data from rizzydoors.com/guide"
          >
            <DownloadIcon />
            <span>{refreshingGuide ? "Updating…" : "Update Guide"}</span>
          </button>
          <button
            onClick={() => setHelpOpen(true)}
            title="In-Game HUD & Leveling Guide Setup"
          >
            <HelpCircleIcon />
            <span>Guide (?)</span>
          </button>
        </div>
      </div>

      <div class="stage-content">
        {loading ? (
          <div class="empty-card">
            <MapIcon />
            <h4>Loading Leveling Guide…</h4>
          </div>
        ) : (
          <div class="lfg-container">
            {/* Companion Upgrade Callout if missing in-game guide data */}
            {guideState && !guideState.companionGuideReady && (
              <div class="lfg-companion-banner">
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
                  class="primary"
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
            <div class="lfg-panel">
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
                  <div class="lfg-tracked-bar">
                    <div class="lfg-tracked-head">
                      <span class="lfg-tracked-label">
                        {trackedChars.length > 0
                          ? `Tracked Characters (${trackedChars.length})`
                          : "Character Select"}
                      </span>
                      {chars.length > 0 ? (
                        <div class="lfg-char-pills">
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
                            const subParts = [
                              lvl,
                              c.settings?.race
                                ? choiceLabel(c.settings.race)
                                : "",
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
                                class={`lfg-char-pill ${isActive ? "active" : ""}`}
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
                                  class="wcl-class-dot"
                                  style={{ background: color }}
                                />
                                <span
                                  class="lfg-char-pill-name"
                                  style={{ color }}
                                >
                                  {c.name}
                                </span>
                                {subParts.length > 0 && (
                                  <span class="lfg-char-pill-meta">
                                    {subParts.join(" ")}
                                  </span>
                                )}
                                {realmLabel && (
                                  <span class="lfg-char-pill-meta">
                                    • {realmLabel}
                                  </span>
                                )}
                                {!isTracked && (
                                  <span class="lfg-char-pill-meta">Manual</span>
                                )}
                                {c.id === newestCharId && (
                                  <span
                                    class="lfg-char-live-badge"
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
                        <span class="lfg-tracked-empty">
                          {guideState?.companionInstalled
                            ? "Log into WoW on any character (and /reload or log out) so LiteForge Companion populates your characters here."
                            : "Install LiteForge Companion above to auto-populate your WoW characters and progress."}
                        </span>
                      )}
                    </div>
                  </div>
                );
              })()}

              <div class="lfg-char-toolbar">
                <div class="lfg-char-left">
                  <select
                    class="lfg-select"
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
                      class={routePanelOpen || !ready ? "primary" : ""}
                      onClick={() => setRoutePanelOpen((o) => !o)}
                    >
                      <span>
                        {ready
                          ? `${choiceLabel(activeChar.settings!.race)} ${choiceLabel(activeChar.settings!.class)} · ${activeChar.settings!.start === "tauren" ? "Mulgore" : "Durotar"} ▾`
                          : "Configure Route ▾"}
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

                <div class="lfg-char-right">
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
                <form class="lfg-inline-form" onSubmit={handleAddCharacter}>
                  <input
                    type="text"
                    placeholder="Character name (e.g. Blackhearts)"
                    maxLength={48}
                    value={newCharName}
                    onInput={(e) =>
                      setNewCharName((e.currentTarget as HTMLInputElement).value)
                    }
                  />
                  <button type="submit" class="primary">
                    Add Character
                  </button>
                  <button type="button" onClick={() => setAddingChar(false)}>
                    Cancel
                  </button>
                </form>
              )}

              {renamingChar && activeChar && (
                <form class="lfg-inline-form" onSubmit={handleRenameSubmit}>
                  <input
                    type="text"
                    maxLength={48}
                    value={renameDraft}
                    onInput={(e) =>
                      setRenameDraft((e.currentTarget as HTMLInputElement).value)
                    }
                  />
                  <button type="submit" class="primary">
                    Save Name
                  </button>
                  <button type="button" onClick={() => setRenamingChar(false)}>
                    Cancel
                  </button>
                </form>
              )}

              {/* Live Companion Telemetry Strip */}
              {activeChar?.live && activeChar.live.lastSeen > 0 && (
                <div class="lfg-live-strip">
                  <span class="lfg-sync-dot">● Companion Synced</span>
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
                      {activeChar.live.activeQuests.length} in log
                    </strong>
                  </span>
                </div>
              )}

              {/* Collapsible Route Configuration Picker */}
              {activeChar && (routePanelOpen || !ready) && (
                <div class="lfg-route-setup">
                  {(() => {
                    const knownCls =
                      activeChar.settings?.class ||
                      (activeChar.live?.classFile &&
                      activeChar.live.classFile !== "UNKNOWN"
                        ? activeChar.live.classFile.toLowerCase()
                        : "");
                    const filteredRaces =
                      !activeChar.settings?.race &&
                      knownCls &&
                      RACES.some((r) => classAvailableForRace(r, knownCls))
                        ? RACES.filter((r) => classAvailableForRace(r, knownCls))
                        : RACES;
                    return (
                      <div class="lfg-choice-group">
                        <span class="lfg-choice-label">
                          1. Race (Levels 1–6)
                          {!activeChar.settings?.race && knownCls
                            ? ` — Compatible with ${choiceLabel(knownCls)}`
                            : ""}
                        </span>
                        <div class="lfg-choice-row">
                          {filteredRaces.map((r) => (
                            <button
                              type="button"
                              key={r}
                              class={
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
                    <div class="lfg-choice-group">
                      <span class="lfg-choice-label">2. Class</span>
                      <div class="lfg-choice-row">
                        {CLASSES.filter((c) =>
                          classAvailableForRace(activeChar.settings?.race, c),
                        ).map((c) => (
                          <button
                            type="button"
                            key={c}
                            class={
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
                  ) && (
                    <div class="lfg-choice-group">
                      <span class="lfg-choice-label">
                        3. Continuation Route (Levels 6–30)
                      </span>
                      <div class="lfg-choice-row">
                        {STARTS.map((s) => (
                          <button
                            type="button"
                            key={s}
                            class={
                              activeChar.settings?.start === s ? "primary" : ""
                            }
                            onClick={() => void handleRouteField("start", s)}
                          >
                            {s === "tauren" ? "Mulgore Route" : "Durotar Route"}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {warnings.length > 0 && (
                    <div class="lfg-route-warnings">
                      {warnings.map((w, i) => (
                        <p key={i}>⚠ {w}</p>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>

            {!activeChar ? (
              <div class="empty-card">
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
              <div class="empty-card">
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
                {/* WHAT'S NEXT Hero Spotlight Card */}
                {summaryInfo.nextStep ? (
                  <div class="lfg-hero-next">
                    <div class="lfg-hero-header">
                      <div class="lfg-step-badges">
                        <span class="lfg-next-pill">
                          WHERE YOU'RE AT — STEP #
                          {stepNumberMap.get(summaryInfo.nextStep.id)} OF{" "}
                          {summaryInfo.total}
                        </span>
                        <span
                          class="lfg-cat-pill"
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
                          <span key={i} class="lfg-tag warn">
                            {c}
                          </span>
                        ))}
                        <span class="lfg-sec-label">
                          {summaryInfo.nextStep.section}
                        </span>
                      </div>
                      <div class="lfg-hero-actions">
                        <button
                          type="button"
                          class="primary"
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

                    <div class="lfg-hero-title">
                      {resolveStepText(
                        summaryInfo.nextStep,
                        activeChar.settings,
                      )}
                    </div>

                    {renderStepBody(summaryInfo.nextStep, true)}
                  </div>
                ) : (
                  <div class="lfg-hero-next finished">
                    <div class="lfg-hero-title">
                      🎉 All Main Route Steps Completed!
                    </div>
                    <p class="meta">
                      {summaryInfo.deferred.length > 0
                        ? `You still have ${summaryInfo.deferred.length} deferred step(s) in 'Do Later' below.`
                        : "You have completed or skipped every step in this route."}
                    </p>
                  </div>
                )}

                {/* Progress Bar, Undo/Redo, Set Active Step, & Do Later Drawer */}
                <div class="lfg-panel">
                  <div class="lfg-progress-row">
                    <div class="lfg-progress-stats">
                      <strong>{progressPct}% Complete</strong>
                      <span class="meta">
                        {summaryInfo.done} done • {summaryInfo.skipped} skipped
                        • {summaryInfo.deferred.length} do later •{" "}
                        {summaryInfo.total} total steps
                      </span>
                    </div>
                    <div class="lfg-progress-btns">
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
                        class={deferredOpen ? "primary" : ""}
                        onClick={() => setDeferredOpen((o) => !o)}
                      >
                        <span>Do Later ({summaryInfo.deferred.length})</span>
                      </button>
                    </div>
                  </div>

                  <div class="lfg-bar-track">
                    <div
                      class="lfg-bar-fill"
                      style={{ width: `${progressPct}%` }}
                    />
                  </div>

                  <form class="lfg-rewind-row" onSubmit={handleSetActiveStep}>
                    <select
                      class="lfg-select grow"
                      value={rewindTargetId}
                      onChange={(e) =>
                        setRewindTargetId(
                          (e.currentTarget as HTMLSelectElement).value,
                        )
                      }
                    >
                      {applicableSteps.map((st, idx) => (
                        <option key={st.id} value={st.id}>
                          {idx + 1}. {resolveStepText(st, activeChar.settings)}
                        </option>
                      ))}
                    </select>
                    <button type="submit">
                      <span>Set Active Step</span>
                    </button>
                  </form>

                  {/* Deferred / Do Later Drawer */}
                  {deferredOpen && (
                    <div class="lfg-deferred-drawer">
                      <h4>Do Later ({summaryInfo.deferred.length})</h4>
                      {summaryInfo.deferred.length === 0 ? (
                        <p class="meta">
                          Nothing set aside. Click <strong>Do Later</strong> on
                          any step to park it here while keeping the main route
                          moving.
                        </p>
                      ) : (
                        <div class="lfg-deferred-list">
                          {summaryInfo.deferred.map((st) => {
                            const draftKey = `${activeChar.id}:${st.id}`;
                            const noteVal =
                              noteDrafts[draftKey] ??
                              activeChar.stepNotes[st.id] ??
                              "";
                            return (
                              <div key={st.id} class="lfg-deferred-card">
                                <div class="lfg-deferred-head">
                                  <div>
                                    <strong>
                                      #{stepNumberMap.get(st.id)} ·{" "}
                                      {resolveStepText(st, activeChar.settings)}
                                    </strong>
                                    <div class="meta">{st.section}</div>
                                  </div>
                                  <div class="lfg-step-actions">
                                    <button
                                      type="button"
                                      class="primary"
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
                                <div class="lfg-deferred-note-row">
                                  <input
                                    type="text"
                                    placeholder="Personal note (e.g. Need group, return at 26)..."
                                    maxLength={500}
                                    value={noteVal}
                                    onInput={(e) => {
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
                <div class="lfg-filter-bar">
                  <div class="lfg-search-box">
                    <SearchIcon />
                    <input
                      type="text"
                      placeholder="Search steps, quests, NPCs, or zones…"
                      value={searchQuery}
                      onInput={(e) =>
                        setSearchQuery(
                          (e.currentTarget as HTMLInputElement).value,
                        )
                      }
                    />
                    {searchQuery && (
                      <button
                        type="button"
                        class="ghost-sm"
                        onClick={() => setSearchQuery("")}
                      >
                        Clear
                      </button>
                    )}
                  </div>

                  <div class="lfg-vis-pills">
                    <span class="meta">Completed:</span>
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
                        class={completedFilter === mode ? "primary" : ""}
                        onClick={() => setCompletedFilter(mode)}
                      >
                        {lbl}
                      </button>
                    ))}
                  </div>
                </div>

                <div class="lfg-cat-filter-row">
                  <button
                    type="button"
                    class={categoryFilter === "all" ? "primary" : ""}
                    onClick={() => setCategoryFilter("all")}
                  >
                    All Categories
                  </button>
                  {Object.entries(CATEGORY_META).map(([id, meta]) => (
                    <button
                      type="button"
                      key={id}
                      class={categoryFilter === id ? "primary" : ""}
                      onClick={() =>
                        setCategoryFilter((cur) => (cur === id ? "all" : id))
                      }
                    >
                      {meta.short}
                    </button>
                  ))}
                </div>

                {/* Step List & Dungeon Path Groups */}
                <div class="lfg-steps-list">
                  {groupedBlocks.length === 0 ? (
                    <div class="empty-card">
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
                        <div key={`${p.id}-${bIdx}`} class="lfg-path-group">
                          <div
                            class="lfg-path-header"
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
                              <span class="lfg-tag info">
                                Steps {firstNum}–{lastNum} · {remaining}{" "}
                                remaining
                              </span>
                            </div>
                            <div class="meta">{p.description}</div>
                          </div>
                          {!isCollapsed && (
                            <div class="lfg-path-steps">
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
          class="modal-backdrop"
          onClick={(e) => {
            if (e.target === e.currentTarget) setHelpOpen(false);
          }}
        >
          <div class="modal-card wcl-help-modal">
            <div class="modal-header">
              <h3>Leveling Guide & In-Game Companion Sync</h3>
              <button type="button" onClick={() => setHelpOpen(false)}>
                Close
              </button>
            </div>
            <div class="tabs-row" style={{ marginBottom: "12px" }}>
              <button
                type="button"
                class={helpTab === "ingame" ? "primary" : ""}
                onClick={() => setHelpTab("ingame")}
              >
                1. In-Game HUD & Auto-Sync
              </button>
              <button
                type="button"
                class={helpTab === "how" ? "primary" : ""}
                onClick={() => setHelpTab("how")}
              >
                2. Using the Route
              </button>
              <button
                type="button"
                class={helpTab === "backup" ? "primary" : ""}
                onClick={() => setHelpTab("backup")}
              >
                3. Backups & Quest Tracker
              </button>
            </div>
            <div class="wcl-help-body">
              {helpTab === "ingame" && (
                <div class="wcl-help-section">
                  <h4>How LiteForge Companion Works In-Game</h4>
                  <ol class="wcl-ordered-steps">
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
                      toggle the movable Leveling Guide HUD. Type{" "}
                      <code>/lc sync</code> to force a quest-log catch-up, or{" "}
                      <code>/lc resetpos</code> to reset HUD position.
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
                <div class="wcl-help-section">
                  <h4>Following the Route</h4>
                  <ol class="wcl-ordered-steps">
                    <li>
                      <strong>Race vs. Route:</strong> Your <strong>Race</strong>{" "}
                      determines your opening quests (levels 1–6). Your{" "}
                      <strong>Continuation Route</strong> (Mulgore or Durotar)
                      determines your route from level 6 through 30.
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
                <div class="wcl-help-section">
                  <h4>rizzydoors.com/guide Compatibility & Quest Tracker</h4>
                  <ol class="wcl-ordered-steps">
                    <li>
                      <strong>100% Backup Compatibility:</strong> Already have
                      progress saved on{" "}
                      <button
                        type="button"
                        class="lfg-inline-link"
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
    </>
  );
}
