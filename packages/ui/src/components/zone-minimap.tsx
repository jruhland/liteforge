import { useEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import { CopyIcon, MapIcon } from "./icons";
import { resolveApiBase } from "../lib/client";
import type { CodexSpawnPin, CodexZoneMapPin } from "../lib/types";

// ============================================================================
// WoW AreaTable Zone ID Dictionary -> Official 1002x668 (3:2) Zone Map Artwork
// ============================================================================

const ZONE_AREA_IDS: Record<string, number> = {
  // Eastern Kingdoms
  "dun morogh": 1,
  "badlands": 3,
  "blasted lands": 4,
  "swamp of sorrows": 8,
  "duskwood": 10,
  "wetlands": 11,
  "elwynn forest": 12,
  "hillsbrad foothills": 267,
  "western plaguelands": 28,
  "stranglethorn vale": 33,
  "northern stranglethorn": 33,
  "the cape of stranglethorn": 5287,
  "alterac mountains": 36,
  "loch modan": 38,
  "westfall": 40,
  "deadwind pass": 41,
  "redridge mountains": 44,
  "arathi highlands": 45,
  "burning steppes": 46,
  "the hinterlands": 47,
  "hinterlands": 47,
  "searing gorge": 51,
  "tirisfal glades": 85,
  "silverpine forest": 130,
  "eastern plaguelands": 139,
  "undercity": 1497,
  "stormwind city": 1519,
  "stormwind": 1519,
  "ironforge": 1537,
  "eversong woods": 3430,
  "ghostlands": 3433,
  "silvermoon city": 3487,
  "isle of quel'danas": 4080,

  // Kalimdor & Hyjal
  "durotar": 14,
  "dustwallow marsh": 15,
  "azshara": 16,
  "the barrens": 17,
  "northern barrens": 17,
  "southern barrens": 4709,
  "teldrassil": 141,
  "darkshore": 148,
  "mulgore": 215,
  "ashenvale": 331,
  "feralas": 357,
  "felwood": 361,
  "thousand needles": 400,
  "desolace": 405,
  "stonetalon mountains": 406,
  "tanaris": 440,
  "un'goro crater": 490,
  "ungoro crater": 490,
  "moonglade": 493,
  "hyjal": 616,
  "mount hyjal": 616,
  "hyjal summit": 616,
  "winterspring": 618,
  "silithus": 1377,
  "orgrimmar": 1637,
  "thunder bluff": 1638,
  "darnassus": 1657,
  "azuremyst isle": 3524,
  "bloodmyst isle": 3525,
  "the exodar": 3557,

  // Outland (TBC)
  "hellfire peninsula": 3483,
  "nagrand": 3518,
  "terokkar forest": 3519,
  "shadowmoon valley": 3520,
  "zangarmarsh": 3521,
  "blade's edge mountains": 3522,
  "netherstorm": 3523,
  "shattrath city": 3703,

  // Northrend & Pandaria
  "borean tundra": 3537,
  "howling fjord": 495,
  "dragonblight": 65,
  "grizzly hills": 394,
  "zul'drak": 66,
  "sholazar basin": 3711,
  "the storm peaks": 67,
  "icecrown": 210,
  "dalaran": 4395,
  "the jade forest": 5785,
  "valley of the four winds": 5805,
  "krasarang wilds": 6138,
  "kun-lai summit": 5841,
  "townlong steppes": 5881,
  "dread wastes": 6134,
  "vale of eternal blossoms": 5840,
};

export function resolveZoneMapImageUrls(zoneName: string, floor?: number): string[] {
  const clean = zoneName.trim();
  const norm = clean.toLowerCase();
  if (!norm) return [];
  const floorParam = floor !== undefined ? `&floor=${floor}` : "";
  const selfHosted = `${resolveApiBase()}/api/v1/db/zone-map?zone=${encodeURIComponent(clean)}${floorParam}`;
  let areaId = ZONE_AREA_IDS[norm];
  if (!areaId) {
    for (const [k, id] of Object.entries(ZONE_AREA_IDS)) {
      if (norm.includes(k) || k.includes(norm)) {
        areaId = id;
        break;
      }
    }
  }
  if (!areaId) return [selfHosted];
  // Prefer self-hosted CASC / crowdsourced custom Forever stitched map first, with CDN AreaTable fallbacks
  if (areaId === 616 || areaId >= 3400) {
    return [
      selfHosted,
      `https://wow.zamimg.com/images/wow/maps/enus/normal/${areaId}.jpg`,
      `https://wow.zamimg.com/images/wow/classic/maps/enus/normal/${areaId}.jpg`,
    ];
  }
  return [
    selfHosted,
    `https://wow.zamimg.com/images/wow/classic/maps/enus/normal/${areaId}.jpg`,
    `https://wow.zamimg.com/images/wow/maps/enus/normal/${areaId}.jpg`,
  ];
}

export type ZonePinFilter =
  | "all"
  | "quest"
  | "boss_rare"
  | "vendor"
  | "object"
  | "npc";

function pinSymbol(category: string): { glyph: string; cls: string; label: string } {
  switch (category) {
    case "quest":
      return { glyph: "!", cls: "is-quest", label: "Quest Giver" };
    case "boss":
      return { glyph: "☠", cls: "is-boss", label: "Boss" };
    case "rare":
      return { glyph: "★", cls: "is-rare", label: "Rare" };
    case "vendor":
      return { glyph: "$", cls: "is-vendor", label: "Vendor" };
    case "object":
      return { glyph: "◆", cls: "is-object", label: "World Object / Node" };
    default:
      return { glyph: "●", cls: "is-npc", label: "NPC" };
  }
}

export interface ZoneMinimapProps {
  zoneName: string;
  pins: CodexZoneMapPin[];
  /** Optional single-entity mode (used on NPC / Quest / Object detail pages). */
  singleLabel?: string;
  spawns?: CodexSpawnPin[];
  fallbackX?: number;
  fallbackY?: number;
  showFilterBar?: boolean;
  onSelectEntity?: (entity: { kind: "npc" | "object"; id: number }) => void;
  onCopyWay?: (msg: string) => void;
}

export function ZoneMinimap(props: ZoneMinimapProps) {
  const effectivePins: CodexZoneMapPin[] = useMemo(() => {
    if (props.pins && props.pins.length > 0) return props.pins;
    const rawSpawns =
      props.spawns && props.spawns.length > 0
        ? props.spawns
        : props.fallbackX && props.fallbackY && props.fallbackX > 0 && props.fallbackY > 0
          ? [
              {
                zoneName: props.zoneName,
                x: props.fallbackX,
                y: props.fallbackY,
                seenCount: 1,
              },
            ]
          : [];
    return rawSpawns.map((s, idx) => ({
      kind: "npc",
      id: idx + 1,
      name: props.singleLabel || props.zoneName,
      subName: "",
      category: idx === 0 ? "quest" : "npc",
      rank: 0,
      faction: "",
      minLevel: 0,
      maxLevel: 0,
      x: s.x,
      y: s.y,
      seenCount: s.seenCount,
    }));
  }, [
    props.pins,
    props.spawns,
    props.fallbackX,
    props.fallbackY,
    props.singleLabel,
    props.zoneName,
  ]);

  const availableZones = useMemo(() => {
    if (props.spawns && props.spawns.length > 0) {
      return Array.from(
        new Set(
          [props.zoneName, ...props.spawns.map((s) => s.zoneName)].filter(
            Boolean,
          ),
        ),
      );
    }
    return props.zoneName ? [props.zoneName] : [];
  }, [props.zoneName, props.spawns]);

  const [activeZone, setActiveZone] = useState(
    availableZones[0] || props.zoneName,
  );
  useEffect(() => {
    if (props.zoneName && !availableZones.includes(activeZone)) {
      setActiveZone(props.zoneName);
    } else if (props.zoneName && availableZones.length <= 1) {
      setActiveZone(props.zoneName);
    }
  }, [props.zoneName, availableZones]);

  const currentZone = availableZones.includes(activeZone)
    ? activeZone
    : availableZones[0] || props.zoneName;

  const [floors, setFloors] = useState<Array<{ floor: number; uiMapId: number; label: string }>>([]);
  const [activeFloor, setActiveFloor] = useState(0);

  useEffect(() => {
    setActiveFloor(0);
    if (!currentZone) {
      setFloors([]);
      return;
    }
    let cancelled = false;
    void fetch(
      `${resolveApiBase()}/api/v1/db/zone-map/floors?zone=${encodeURIComponent(currentZone)}`,
    )
      .then((r) => (r.ok ? r.json() : null))
      .then((data: { floors?: Array<{ floor: number; uiMapId: number; label: string }> } | null) => {
        if (!cancelled) {
          setFloors(Array.isArray(data?.floors) ? data!.floors : []);
        }
      })
      .catch(() => {
        if (!cancelled) setFloors([]);
      });
    return () => {
      cancelled = true;
    };
  }, [currentZone]);

  const mapUrls = useMemo(
    () => resolveZoneMapImageUrls(currentZone, floors.length > 1 ? activeFloor : undefined),
    [currentZone, floors.length, activeFloor],
  );
  const [imgIdx, setImgIdx] = useState(0);
  const [imgLoaded, setImgLoaded] = useState(false);
  const imgRef = useRef<HTMLImageElement | null>(null);
  useEffect(() => {
    setImgIdx(0);
  }, [currentZone, activeFloor]);

  const activeMapUrl = mapUrls[imgIdx] || null;
  useEffect(() => {
    if (!activeMapUrl) {
      setImgLoaded(true);
      return;
    }
    const el = imgRef.current;
    if (el && el.complete && el.naturalWidth > 0) {
      setImgLoaded(true);
    } else {
      setImgLoaded(false);
    }
  }, [activeMapUrl]);

  const [pinFilter, setPinFilter] = useState<ZonePinFilter>("all");
  const [cursorCoords, setCursorCoords] = useState<{ x: number; y: number } | null>(
    null,
  );
  const [hoveredPinIdx, setHoveredPinIdx] = useState<number | null>(null);

  const visiblePins = useMemo(() => {
    const zoneFiltered =
      props.spawns && props.spawns.length > 0
        ? props.spawns
            .filter((s) => s.zoneName === currentZone)
            .map((s, idx) => ({
              kind: "npc" as const,
              id: idx + 1,
              name: props.singleLabel || currentZone,
              subName: "",
              category: idx === 0 ? "quest" : "npc",
              rank: 0,
              faction: "",
              minLevel: 0,
              maxLevel: 0,
              x: s.x,
              y: s.y,
              seenCount: s.seenCount,
            }))
        : effectivePins;

    return zoneFiltered.filter((p) => {
      if (p.x <= 0 || p.y <= 0) return false;
      if (pinFilter === "all") return true;
      if (pinFilter === "boss_rare") {
        return p.category === "boss" || p.category === "rare" || p.rank >= 2;
      }
      return p.category === pinFilter;
    });
  }, [effectivePins, props.spawns, currentZone, pinFilter, props.singleLabel]);

  const counts = useMemo(() => {
    const c = { quest: 0, boss_rare: 0, vendor: 0, object: 0, npc: 0 };
    for (const p of effectivePins) {
      if (p.x <= 0 || p.y <= 0) continue;
      if (p.category === "quest") c.quest++;
      else if (p.category === "boss" || p.category === "rare" || p.rank >= 2)
        c.boss_rare++;
      else if (p.category === "vendor") c.vendor++;
      else if (p.category === "object") c.object++;
      else c.npc++;
    }
    return c;
  }, [effectivePins]);

  if (!currentZone) return null;

  const primaryPin = visiblePins[0] || null;
  const wayCmd = primaryPin
    ? visiblePins
        .slice(0, 8)
        .map(
          (p) =>
            `/way ${currentZone} ${p.x.toFixed(1)} ${p.y.toFixed(1)} ${p.name}`,
        )
        .join("\n")
    : "";

  function handleCanvasMove(e: MouseEvent<HTMLDivElement>) {
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const x = Math.max(
      0,
      Math.min(100, ((e.clientX - rect.left) / rect.width) * 100),
    );
    const y = Math.max(
      0,
      Math.min(100, ((e.clientY - rect.top) / rect.height) * 100),
    );
    setCursorCoords({ x, y });
  }

  function handleCanvasClick(e: MouseEvent<HTMLDivElement>) {
    if ((e.target as HTMLElement).closest(".lf-minimap-pin")) return;
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const x = Math.max(
      0,
      Math.min(100, ((e.clientX - rect.left) / rect.width) * 100),
    );
    const y = Math.max(
      0,
      Math.min(100, ((e.clientY - rect.top) / rect.height) * 100),
    );
    const cmd = `/way ${currentZone} ${x.toFixed(1)} ${y.toFixed(1)}`;
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(cmd);
    }
    props.onCopyWay?.(cmd);
  }

  const hoveredPin =
    hoveredPinIdx != null ? visiblePins[hoveredPinIdx] ?? null : null;

  return (
    <div className="lf-minimap-card">
      <div className="lf-minimap-head">
        <div className="lf-minimap-title-row">
          <MapIcon />
          <strong>{currentZone}</strong>
          <span className="lf-minimap-pin-count">
            {visiblePins.length} {visiblePins.length === 1 ? "pin" : "pins"}
          </span>
          {primaryPin && props.singleLabel && (
            <span className="lf-zone-coords">
              ({primaryPin.x.toFixed(1)}, {primaryPin.y.toFixed(1)})
            </span>
          )}
        </div>

        <div className="lf-minimap-head-right">
          {wayCmd && (
            <button
              type="button"
              className="lf-mini-btn"
              onClick={() => {
                if (typeof navigator !== "undefined" && navigator.clipboard) {
                  void navigator.clipboard.writeText(wayCmd);
                }
                props.onCopyWay?.(
                  visiblePins.length > 1
                    ? `${Math.min(8, visiblePins.length)} /way pins in ${currentZone}`
                    : wayCmd,
                );
              }}
              title={wayCmd}
            >
              <CopyIcon />
              <span>
                {visiblePins.length > 1 ? "Copy /way Pins" : "Copy /way"}
              </span>
            </button>
          )}
        </div>
      </div>

      {floors.length > 1 && (
        <div className="lf-minimap-filters" aria-label="Dungeon floors">
          {floors.map((fl) => (
            <button
              key={`${fl.uiMapId}:${fl.floor}`}
              type="button"
              className={`lf-mini-btn ${activeFloor === fl.floor ? "active" : ""}`}
              onClick={() => setActiveFloor(fl.floor)}
            >
              {fl.label}
            </button>
          ))}
        </div>
      )}

      {availableZones.length > 1 && (
        <div className="lf-minimap-filters">
          {availableZones.map((z) => (
            <button
              key={z}
              type="button"
              className={`lf-minimap-filter-btn ${z === currentZone ? "active" : ""}`}
              onClick={() => setActiveZone(z)}
            >
              {z}
            </button>
          ))}
        </div>
      )}

      {props.showFilterBar && effectivePins.length > 0 && (
        <div className="lf-minimap-filters">
          <button
            type="button"
            className={`lf-minimap-filter-btn ${pinFilter === "all" ? "active" : ""}`}
            onClick={() => setPinFilter("all")}
          >
            All ({effectivePins.length})
          </button>
          {counts.quest > 0 && (
            <button
              type="button"
              className={`lf-minimap-filter-btn quest ${pinFilter === "quest" ? "active" : ""}`}
              onClick={() => setPinFilter("quest")}
            >
              ! Quests ({counts.quest})
            </button>
          )}
          {counts.boss_rare > 0 && (
            <button
              type="button"
              className={`lf-minimap-filter-btn rare ${pinFilter === "boss_rare" ? "active" : ""}`}
              onClick={() => setPinFilter("boss_rare")}
            >
              ★ Rares &amp; Bosses ({counts.boss_rare})
            </button>
          )}
          {counts.vendor > 0 && (
            <button
              type="button"
              className={`lf-minimap-filter-btn vendor ${pinFilter === "vendor" ? "active" : ""}`}
              onClick={() => setPinFilter("vendor")}
            >
              $ Vendors ({counts.vendor})
            </button>
          )}
          {counts.object > 0 && (
            <button
              type="button"
              className={`lf-minimap-filter-btn obj ${pinFilter === "object" ? "active" : ""}`}
              onClick={() => setPinFilter("object")}
            >
              ◆ Nodes &amp; Chests ({counts.object})
            </button>
          )}
          {counts.npc > 0 && (
            <button
              type="button"
              className={`lf-minimap-filter-btn ${pinFilter === "npc" ? "active" : ""}`}
              onClick={() => setPinFilter("npc")}
            >
              ● NPCs ({counts.npc})
            </button>
          )}
        </div>
      )}

      <div
        className={`lf-minimap-viewport ${activeMapUrl ? "has-art" : "is-topo"}`}
        onMouseMove={handleCanvasMove}
        onMouseLeave={() => {
          setCursorCoords(null);
          setHoveredPinIdx(null);
        }}
        onClick={handleCanvasClick}
        title="Click anywhere on map to copy /way coordinates"
      >
        {activeMapUrl ? (
          <>
            {!imgLoaded && (
              <div
                className="lf-minimap-loading"
                role="status"
                aria-live="polite"
              >
                <span className="lf-minimap-spinner" aria-hidden="true" />
                <span>Loading {currentZone} map…</span>
              </div>
            )}
            <img
              ref={imgRef}
              src={activeMapUrl}
              alt={`${currentZone} zone map`}
              className={`lf-minimap-art${imgLoaded ? " is-loaded" : ""}`}
              loading="eager"
              decoding="async"
              onLoad={() => setImgLoaded(true)}
              onError={() => {
                setImgLoaded(false);
                setImgIdx((i) => i + 1);
              }}
            />
          </>
        ) : (
          <div className="lf-minimap-topo-bg" aria-hidden="true">
            <svg viewBox="0 0 600 400" preserveAspectRatio="none">
              <defs>
                <pattern
                  id="lfTopoGrid"
                  width="60"
                  height="40"
                  patternUnits="userSpaceOnUse"
                >
                  <path
                    d="M 60 0 L 0 0 0 40"
                    fill="none"
                    stroke="rgba(212,168,83,0.12)"
                    strokeWidth="1"
                  />
                </pattern>
              </defs>
              <rect width="600" height="400" fill="url(#lfTopoGrid)" />
              <ellipse
                cx="300"
                cy="200"
                rx="220"
                ry="135"
                fill="none"
                stroke="rgba(212,168,83,0.15)"
                strokeDasharray="4 4"
              />
              <ellipse
                cx="300"
                cy="200"
                rx="130"
                ry="80"
                fill="none"
                stroke="rgba(212,168,83,0.12)"
              />
            </svg>
            <span className="lf-minimap-zone-watermark">{currentZone}</span>
          </div>
        )}

        {/* Coordinate HUD */}
        <div className="lf-minimap-coord-hud">
          {cursorCoords
            ? `${cursorCoords.x.toFixed(1)}, ${cursorCoords.y.toFixed(1)}`
            : primaryPin
              ? `${primaryPin.x.toFixed(1)}, ${primaryPin.y.toFixed(1)}`
              : "0.0, 0.0"}
        </div>

        {/* Plotted Pins */}
        {visiblePins.map((pin, idx) => {
          const sym = pinSymbol(pin.category);
          const clickable = Boolean(
            props.onSelectEntity && !props.singleLabel && pin.id > 0,
          );
          return (
            <button
              key={`${pin.kind}:${pin.id}:${pin.x}:${pin.y}:${idx}`}
              type="button"
              className={`lf-minimap-pin ${sym.cls} ${clickable ? "is-clickable" : ""}`}
              style={{
                left: `${Math.max(2, Math.min(98, pin.x))}%`,
                top: `${Math.max(3, Math.min(97, pin.y))}%`,
              }}
              onMouseEnter={() => setHoveredPinIdx(idx)}
              onFocus={() => setHoveredPinIdx(idx)}
              onClick={(e) => {
                e.stopPropagation();
                if (clickable && props.onSelectEntity) {
                  props.onSelectEntity({ kind: pin.kind, id: pin.id });
                } else {
                  const cmd = `/way ${currentZone} ${pin.x.toFixed(1)} ${pin.y.toFixed(1)} ${pin.name}`;
                  if (
                    typeof navigator !== "undefined" &&
                    navigator.clipboard
                  ) {
                    void navigator.clipboard.writeText(cmd);
                  }
                  props.onCopyWay?.(cmd);
                }
              }}
              aria-label={`${pin.name} (${pin.x.toFixed(1)}, ${pin.y.toFixed(1)})`}
            >
              <span>{sym.glyph}</span>
            </button>
          );
        })}

        {/* Hover Pin Callout */}
        {hoveredPin && (
          <div
            className="lf-minimap-callout"
            style={{
              left: `${hoveredPin.x > 62 ? Math.max(8, hoveredPin.x - 32) : Math.min(68, hoveredPin.x + 3)}%`,
              top: `${hoveredPin.y > 72 ? Math.max(6, hoveredPin.y - 22) : Math.min(78, hoveredPin.y + 4)}%`,
            }}
          >
            <div className="lf-minimap-callout-title">{hoveredPin.name}</div>
            {hoveredPin.subName && (
              <div className="lf-minimap-callout-sub">
                &lt;{hoveredPin.subName}&gt;
              </div>
            )}
            <div className="lf-minimap-callout-meta">
              {pinSymbol(hoveredPin.category).label}
              {hoveredPin.maxLevel > 0
                ? ` · Lv ${hoveredPin.minLevel > 0 && hoveredPin.minLevel !== hoveredPin.maxLevel ? `${hoveredPin.minLevel}–${hoveredPin.maxLevel}` : hoveredPin.maxLevel}`
                : ""}
              {" · "}({hoveredPin.x.toFixed(1)}, {hoveredPin.y.toFixed(1)})
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
