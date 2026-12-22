import { Command } from "cmdk";
import { useEffect, useState } from "react";
import { SearchIcon } from "@liteforge/ui/components/icons";
import { sharedClient } from "@liteforge/ui/lib/client";
import { buildCodexPath, flavorToSlug, GAME_FLAVORS, getFlavorInfo } from "@liteforge/ui/lib/flavors";
import { sanitizeSearchText } from "@liteforge/ui/lib/safe-url";
import type { CodexSearchHit } from "@liteforge/ui/lib/types";
import { qualityHex } from "@liteforge/ui/components/ui";
import { WowIcon } from "@liteforge/ui/components/wow-tooltip";

export function parseCommandSearchPrefix(raw: string): {
  kind: "all" | "item" | "spell" | "quest" | "npc" | "object" | "area" | "guide";
  term: string;
} {
  const clean = sanitizeSearchText(raw, 120);
  const m = clean.match(/^(item|quest|spell|npc|object|area|zone|guide):\s*(.*)$/i);
  if (!m) {
    return { kind: "all", term: clean };
  }
  const rawKind = m[1].toLowerCase();
  return {
    kind: (rawKind === "zone" ? "area" : rawKind) as
      | "item"
      | "spell"
      | "quest"
      | "npc"
      | "object"
      | "area"
      | "guide",
    term: sanitizeSearchText(m[2], 120),
  };
}

interface PalettePage {
  id: string;
  label: string;
  description: string;
  keywords: string;
  path: (flSlug: string) => string;
}

const PALETTE_PAGES: PalettePage[] = [
  { id: "news", label: "Blue Tracker / News", description: "Official Blizzard posts & patch updates", keywords: "home news blue posts patches", path: (f) => `/${f}` },
  { id: "codex", label: "Codex Database & AH", description: "Search items, quests, NPCs, spells, objects & live AH prices", keywords: "db wowhead database items quests npcs spells market ah gold prices", path: (f) => `/${f}/codex` },
  { id: "lists", label: "My Lists", description: "Saved Codex item watchlists with live Auction House trends", keywords: "lists market ah watchlists prices auction economy", path: (f) => `/${f}/lists` },
  { id: "characters", label: "My Characters", description: "Your Battle.net & Companion synced character roster", keywords: "my characters roster synced bnet alts", path: (f) => `/${f}/characters` },
  { id: "guilds", label: "Guild Rankings & LFG", description: "Progression leaderboard, public rosters & players LFG", keywords: "guild rankings roster lfg recruitment", path: (f) => `/${f}/guilds` },
  { id: "raids", label: "Public Raid Finder", description: "Browse open PUG raids & soft-reserve signups", keywords: "pug raid finder sr signup calendar", path: (f) => `/${f}/raids` },
  { id: "logs", label: "Combat Logs & Rankings", description: "Uploaded raid parses, boss replays & speedruns", keywords: "wcl parses dps hps replays", path: (f) => `/${f}/logs` },
  { id: "armory", label: "Character Armory", description: "Synced gear, talents, boss kills & builds", keywords: "armory gear talents character", path: (f) => `/${f}/armory` },
  { id: "raid-planner", label: "Raid Planner", description: "Standalone comp, dual-spec & boss overlay planner", keywords: "comp roster planner groups dual spec", path: (f) => `/${f}/raid-planner` },
  { id: "planner", label: "Gear & Talent Planner", description: "Armory gear sets & talent builds", keywords: "talent gear bis planner", path: (f) => `/${f}/armory/planner` },
  { id: "guides", label: "Class & Leveling Guides", description: "Specs, rotations & dungeon/raid guides", keywords: "guides builds rotation leveling", path: (f) => `/${f}/guides` },
  { id: "maps", label: "Zones, Dungeons & Maps", description: "Codex zones, dungeon maps, NPCs, bosses & herbs", keywords: "atlas minimap zones dungeons maps", path: (f) => `/${f}/codex?kind=area` },
  { id: "addons", label: "Addon Directory", description: "Mirrored addon index & project pages", keywords: "addons curseforge plugins", path: (f) => `/${f}/addons` },
  { id: "packs", label: "Leveling & Addon Packs", description: "Community-shared routes & addon stacks", keywords: "packs stacks share", path: (f) => `/${f}/packs` },
  { id: "downloads", label: "Downloads (LiteForge Desktop)", description: "Install LiteForge Desktop for Windows, macOS & Linux", keywords: "download desktop app client installer windows macos linux companion", path: () => `/downloads` },
];

export function CommandPalette(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  initialQuery?: string;
  activeFlavor: string;
  onNavigatePath: (path: string) => void;
  onSelectFlavor: (flavorId: string) => void;
  onOpenGuildsModal?: () => void;
  onOpenWtfBackups?: () => void;
}) {
  const { open, onOpenChange, initialQuery, activeFlavor } = props;
  const [search, setSearch] = useState("");
  const [hits, setHits] = useState<CodexSearchHit[]>([]);
  const [loading, setLoading] = useState(false);

  const flInfo = getFlavorInfo(activeFlavor);
  const flSlug = flavorToSlug(activeFlavor);
  const parsedSearch = parseCommandSearchPrefix(search);

  // Global Cmd+K / Ctrl+K, `/`, and Escape shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        onOpenChange(!open);
        return;
      }
      if (
        e.key === "/" &&
        !open &&
        !e.metaKey &&
        !e.ctrlKey &&
        !e.altKey
      ) {
        const active = document.activeElement as HTMLElement | null;
        const tag = active?.tagName;
        if (
          tag !== "INPUT" &&
          tag !== "TEXTAREA" &&
          tag !== "SELECT" &&
          !active?.isContentEditable
        ) {
          e.preventDefault();
          onOpenChange(true);
        }
        return;
      }
      if (e.key === "Escape" && open) {
        e.preventDefault();
        onOpenChange(false);
      }
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [open, onOpenChange]);

  // Seed or reset search when opened/closed
  useEffect(() => {
    if (open) {
      if (initialQuery) {
        setSearch(initialQuery);
      }
    } else {
      setSearch("");
      setHits([]);
      setLoading(false);
    }
  }, [open, initialQuery]);

  // Debounced live Codex search (supports item:, quest:, spell:, npc:, object:, guide: prefixes)
  useEffect(() => {
    const parsed = parseCommandSearchPrefix(search);
    if (!open || parsed.kind === "guide" || parsed.term.length < 2) {
      setHits([]);
      setLoading(false);
      return;
    }
    const codexKind = parsed.kind;
    let cancelled = false;
    setLoading(true);
    const t = setTimeout(() => {
      void sharedClient
        .searchCodex({
          flavor: activeFlavor,
          q: parsed.term,
          kind: codexKind,
          limit: 8,
        })
        .then((res) => {
          if (!cancelled) setHits(res.results ?? []);
        })
        .catch(() => {
          if (!cancelled) setHits([]);
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 130);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [open, search, activeFlavor]);

  if (!open) return null;

  const go = (path: string) => {
    onOpenChange(false);
    props.onNavigatePath(path);
  };

  const fullSearchPath = () => {
    if (parsedSearch.kind === "guide") {
      return `/${flSlug}/guides`;
    }
    const qs = new URLSearchParams();
    if (parsedSearch.term) qs.set("q", parsedSearch.term);
    if (parsedSearch.kind !== "all") qs.set("kind", parsedSearch.kind);
    const queryStr = qs.toString();
    return queryStr ? `/${flSlug}/codex?${queryStr}` : `/${flSlug}/codex`;
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Command palette"
      onClick={() => onOpenChange(false)}
      style={{
        position: "fixed",
        inset: 0,
        zIndex: 200,
        background: "rgba(5, 8, 16, 0.72)",
        backdropFilter: "blur(6px)",
        display: "flex",
        alignItems: "flex-start",
        justifyContent: "center",
        padding: "12vh 16px 24px",
      }}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={{
          width: "100%",
          maxWidth: 620,
          borderRadius: 14,
          overflow: "hidden",
          background: "#0b1020",
          border: "1px solid rgba(212, 168, 83, 0.35)",
          boxShadow: "0 24px 64px rgba(0, 0, 0, 0.65)",
        }}
      >
        <Command label="LiteForge Command Menu" shouldFilter={true}>
          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: 10,
              padding: "12px 14px",
              borderBottom: "1px solid rgba(148, 163, 184, 0.16)",
            }}
          >
            <SearchIcon />
            <Command.Input
              autoFocus
              value={search}
              onValueChange={setSearch}
              placeholder={`Search ${flInfo.shortLabel} (item:, quest:, spell:, npc:, guide:) or jump to a page…`}
              style={{
                flex: 1,
                background: "transparent",
                border: "none",
                outline: "none",
                color: "#f1f5f9",
                fontSize: "0.95rem",
              }}
            />
            <kbd
              style={{
                fontSize: "0.7rem",
                padding: "2px 6px",
                borderRadius: 4,
                border: "1px solid rgba(148, 163, 184, 0.25)",
                color: "#94a3b8",
              }}
            >
              Esc
            </kbd>
          </div>

          <Command.List
            style={{
              maxHeight: "56vh",
              overflowY: "auto",
              padding: 8,
            }}
          >
            <Command.Empty
              style={{
                padding: "20px 12px",
                textAlign: "center",
                color: "#94a3b8",
                fontSize: "0.86rem",
              }}
            >
              {loading ? "Searching Codex…" : "No matching pages or Codex entries."}
            </Command.Empty>

            {hits.length > 0 ? (
              <Command.Group
                heading={`${flInfo.shortLabel} Codex Results`}
                style={{ marginBottom: 8 }}
              >
                {hits.map((hit) => {
                  const href = buildCodexPath(hit.flavor || activeFlavor, { kind: hit.kind, id: hit.id });
                  return (
                    <Command.Item
                      key={`${hit.kind}:${hit.id}`}
                      value={`${hit.name} ${hit.kind} ${hit.id} ${hit.zone || ""} ${search}`}
                      onSelect={() => go(href)}
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 10,
                        padding: "8px 10px",
                        borderRadius: 8,
                        cursor: "pointer",
                      }}
                    >
                      <span style={{ display: "flex", alignItems: "center", gap: 9, minWidth: 0 }}>
                        {hit.kind === "item" || hit.kind === "spell" ? (
                          <WowIcon
                            icon={hit.icon}
                            quality={hit.quality}
                            isSpell={hit.kind === "spell"}
                            size={24}
                          />
                        ) : (
                          <span className={`lf-kind-tag ${hit.kind}`}>
                            {hit.kind.toUpperCase()}
                          </span>
                        )}
                        <span style={{ minWidth: 0 }}>
                          <span
                            style={{
                              display: "block",
                              fontWeight: 600,
                              fontSize: "0.88rem",
                              color:
                                hit.kind === "item"
                                  ? qualityHex(hit.quality)
                                  : hit.kind === "spell"
                                    ? "#7ccdff"
                                    : "#f1f5f9",
                              whiteSpace: "nowrap",
                              overflow: "hidden",
                              textOverflow: "ellipsis",
                            }}
                          >
                            {hit.name}
                          </span>
                          <span className="meta" style={{ fontSize: "0.74rem" }}>
                            {hit.subtitle || hit.kind}
                            {hit.zone ? ` · ${hit.zone}` : ""}
                          </span>
                        </span>
                      </span>
                      <span className="meta" style={{ fontSize: "0.72rem", flexShrink: 0, textTransform: "capitalize" }}>
                        {hit.kind === "area" ? "Zone" : hit.kind}
                      </span>
                    </Command.Item>
                  );
                })}
              </Command.Group>
            ) : null}

            {parsedSearch.term.length >= 2 || parsedSearch.kind === "guide" ? (
              <Command.Group heading="Search Codex" style={{ marginBottom: 8 }}>
                <Command.Item
                  value={`search full codex ${search}`}
                  onSelect={() => go(fullSearchPath())}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    padding: "8px 10px",
                    borderRadius: 8,
                    cursor: "pointer",
                  }}
                >
                  <span style={{ fontSize: "0.88rem", color: "#e5c171", fontWeight: 600 }}>
                    {parsedSearch.kind === "guide"
                      ? `Browse ${flInfo.shortLabel} Guides`
                      : `Search all ${flInfo.shortLabel} Codex${parsedSearch.kind !== "all" ? ` (${parsedSearch.kind}s)` : ""} for “${parsedSearch.term}”`}
                  </span>
                  <span className="meta" style={{ fontSize: "0.74rem" }}>Enter →</span>
                </Command.Item>
              </Command.Group>
            ) : null}

            <Command.Group heading="Pages" style={{ marginBottom: 8 }}>
              {PALETTE_PAGES.map((p) => (
                <Command.Item
                  key={p.id}
                  value={`${p.label} ${p.description} ${p.keywords}`}
                  onSelect={() => go(p.path(flSlug))}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 12,
                    padding: "8px 10px",
                    borderRadius: 8,
                    cursor: "pointer",
                  }}
                >
                  <span style={{ fontWeight: 600, fontSize: "0.88rem", color: "#f1f5f9" }}>
                    {p.label}
                  </span>
                  <span className="meta" style={{ fontSize: "0.74rem", textAlign: "right" }}>
                    {p.description}
                  </span>
                </Command.Item>
              ))}
            </Command.Group>

            <Command.Group heading="Switch Game Edition" style={{ marginBottom: 8 }}>
              {GAME_FLAVORS.map((f) => (
                <Command.Item
                  key={f.id}
                  value={`switch game edition flavor ${f.label} ${f.shortLabel} ${f.id}`}
                  onSelect={() => {
                    onOpenChange(false);
                    props.onSelectFlavor(f.id);
                  }}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    padding: "7px 10px",
                    borderRadius: 8,
                    cursor: "pointer",
                  }}
                >
                  <span style={{ fontSize: "0.86rem", color: f.id === activeFlavor ? "#e5c171" : "#cbd5e1", fontWeight: f.id === activeFlavor ? 700 : 500 }}>
                    {f.label}
                  </span>
                  {f.id === activeFlavor ? (
                    <span style={{ fontSize: "0.72rem", color: "#e5c171" }}>Active</span>
                  ) : null}
                </Command.Item>
              ))}
            </Command.Group>

            {(props.onOpenGuildsModal || props.onOpenWtfBackups) ? (
              <Command.Group heading="Account & Tools">
                {props.onOpenGuildsModal ? (
                  <Command.Item
                    value="my guilds invite share private"
                    onSelect={() => {
                      onOpenChange(false);
                      props.onOpenGuildsModal?.();
                    }}
                    style={{
                      padding: "7px 10px",
                      borderRadius: 8,
                      cursor: "pointer",
                      fontSize: "0.86rem",
                      color: "#cbd5e1",
                    }}
                  >
                    My Guilds &amp; Invite Codes
                  </Command.Item>
                ) : null}
                {props.onOpenWtfBackups ? (
                  <Command.Item
                    value="wtf backups cloud settings macros"
                    onSelect={() => {
                      onOpenChange(false);
                      props.onOpenWtfBackups?.();
                    }}
                    style={{
                      padding: "7px 10px",
                      borderRadius: 8,
                      cursor: "pointer",
                      fontSize: "0.86rem",
                      color: "#cbd5e1",
                    }}
                  >
                    Cloud WTF Backups
                  </Command.Item>
                ) : null}
              </Command.Group>
            ) : null}
          </Command.List>
        </Command>
      </div>
    </div>
  );
}
