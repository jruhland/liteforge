import { useEffect, useMemo, useState } from "react";
import { resolveApiBase } from "../lib/client";
import type {
  LogReplayActorSample,
  LogReplayBounds,
  LogReplayFrame,
} from "../lib/types";

const CLASS_HEX: Record<string, string> = {
  warrior: "#c69b6d",
  paladin: "#f48cba",
  hunter: "#aad372",
  rogue: "#fff468",
  priest: "#ffffff",
  shaman: "#0070dd",
  mage: "#3fc7eb",
  warlock: "#8788ee",
  druid: "#ff7c0a",
  deathknight: "#c41e3a",
  monk: "#00ff98",
  demonhunter: "#a330c9",
  evoker: "#33937f",
};

function actorColor(s: LogReplayActorSample): string {
  if (s.isBoss) return "#ef4444";
  const key = (s.className || "").toLowerCase().replace(/\s+/g, "");
  return CLASS_HEX[key] || "#93c5fd";
}

function fmtTime(ms: number): string {
  const sec = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

export interface FightReplayViewerProps {
  zoneName: string;
  bossName: string;
  bounds?: LogReplayBounds | null;
  frames?: LogReplayFrame[];
}

export function FightReplayViewer({
  zoneName,
  bossName,
  bounds,
  frames,
}: FightReplayViewerProps) {
  const safeFrames = frames ?? [];
  const [mode, setMode] = useState<"room" | "dungeon">("room");
  const [frameIdx, setFrameIdx] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState<1 | 2 | 4>(1);
  const [showTrails, setShowTrails] = useState(true);
  const [showMapArt, setShowMapArt] = useState(true);
  const [showPins, setShowPins] = useState(true);
  const [mapArtError, setMapArtError] = useState(false);
  const [floors, setFloors] = useState<Array<{ floor: number; uiMapId: number; label: string }>>([]);
  const [mapPins, setMapPins] = useState<
    Array<{ npcId: number; name: string; kind: string; x: number; y: number; maxLevel: number }>
  >([]);
  const [activeFloor, setActiveFloor] = useState(0);
  const [hovered, setHovered] = useState<LogReplayActorSample | null>(null);

  useEffect(() => {
    setActiveFloor(0);
    setMapArtError(false);
    const params = new URLSearchParams();
    if (zoneName) params.set("zone", zoneName);
    if (bounds?.uiMapId && bounds.uiMapId > 0) {
      params.set("ui_map_id", String(bounds.uiMapId));
    }
    if (!params.toString()) {
      setFloors([]);
      setMapPins([]);
      return;
    }
    let cancelled = false;
    void fetch(`${resolveApiBase()}/api/v1/db/zone-map/floors?${params.toString()}`)
      .then((r) => (r.ok ? r.json() : null))
      .then((data: { floors?: Array<{ floor: number; uiMapId: number; label: string }> } | null) => {
        if (!cancelled) {
          setFloors(Array.isArray(data?.floors) ? data!.floors : []);
        }
      })
      .catch(() => {
        if (!cancelled) setFloors([]);
      });
    if (zoneName) {
      void fetch(
        `${resolveApiBase()}/api/v1/db/zone-map/pins?zone=${encodeURIComponent(zoneName)}`,
      )
        .then((r) => (r.ok ? r.json() : null))
        .then(
          (
            data: {
              pins?: Array<{
                npcId: number;
                name: string;
                kind: string;
                x: number;
                y: number;
                maxLevel: number;
              }>;
            } | null,
          ) => {
            if (!cancelled) {
              setMapPins(Array.isArray(data?.pins) ? data!.pins : []);
            }
          },
        )
        .catch(() => {
          if (!cancelled) setMapPins([]);
        });
    } else {
      setMapPins([]);
    }
    return () => {
      cancelled = true;
    };
  }, [zoneName, bounds?.uiMapId]);

  useEffect(() => {
    setFrameIdx(0);
    setPlaying(false);
  }, [safeFrames.length, bossName]);

  useEffect(() => {
    if (!playing || safeFrames.length <= 1) return;
    const intervalMs = Math.max(120, Math.round(700 / speed));
    const t = setInterval(() => {
      setFrameIdx((prev) => {
        if (prev + 1 >= safeFrames.length) {
          setPlaying(false);
          return prev;
        }
        return prev + 1;
      });
    }, intervalMs);
    return () => clearInterval(t);
  }, [playing, speed, safeFrames.length]);

  const W = 760;
  const H = 430;
  const PAD = 38;

  const project = useMemo(() => {
    if (!bounds) {
      return (x: number, y: number) => ({ px: x, py: y });
    }
    const spanX = Math.max(10, bounds.maxX - bounds.minX);
    const spanY = Math.max(10, bounds.maxY - bounds.minY);
    const padFactor = mode === "dungeon" ? 0.14 : 0.08;
    const minX = bounds.minX - spanX * padFactor;
    const maxX = bounds.maxX + spanX * padFactor;
    const minY = bounds.minY - spanY * padFactor;
    const maxY = bounds.maxY + spanY * padFactor;
    const fullX = Math.max(1, maxX - minX);
    const fullY = Math.max(1, maxY - minY);
    return (x: number, y: number) => ({
      px: PAD + ((x - minX) / fullX) * (W - PAD * 2),
      py: PAD + (1 - (y - minY) / fullY) * (H - PAD * 2),
    });
  }, [bounds, mode]);

  const centroidPath = useMemo(() => {
    const pts: string[] = [];
    for (let i = 0; i <= Math.min(frameIdx, safeFrames.length - 1); i++) {
      const f = safeFrames[i];
      const pl = f.samples.filter((s) => !s.isBoss);
      if (pl.length === 0) continue;
      const cx = pl.reduce((acc, s) => acc + s.x, 0) / pl.length;
      const cy = pl.reduce((acc, s) => acc + s.y, 0) / pl.length;
      const { px, py } = project(cx, cy);
      pts.push(`${px.toFixed(1)},${py.toFixed(1)}`);
    }
    return pts.join(" ");
  }, [safeFrames, frameIdx, project]);

  const actorTrails = useMemo(() => {
    if (!showTrails) return [] as Array<{ key: string; color: string; points: string; isBoss: boolean }>;
    const start = mode === "dungeon" ? 0 : Math.max(0, frameIdx - 12);
    const map = new Map<string, { color: string; pts: string[]; isBoss: boolean }>();
    for (let i = start; i <= Math.min(frameIdx, safeFrames.length - 1); i++) {
      for (const s of safeFrames[i].samples) {
        const key = `${s.isBoss ? "B" : "P"}:${s.actorName}`;
        const entry = map.get(key) ?? {
          color: actorColor(s),
          pts: [],
          isBoss: s.isBoss,
        };
        const { px, py } = project(s.x, s.y);
        entry.pts.push(`${px.toFixed(1)},${py.toFixed(1)}`);
        map.set(key, entry);
      }
    }
    return Array.from(map.entries())
      .filter(([, v]) => v.pts.length >= 2)
      .map(([key, v]) => ({ key, color: v.color, points: v.pts.join(" "), isBoss: v.isBoss }));
  }, [safeFrames, frameIdx, showTrails, mode, project]);

  // Detect player death/wipe positions from HP transitions across frames
  const deathMarkers = useMemo(() => {
    const lastAlive = new Set<string>();
    const seenDead = new Set<string>();
    const out: Array<{ name: string; x: number; y: number; tMs: number }> = [];
    for (let i = 0; i <= Math.min(frameIdx, safeFrames.length - 1); i++) {
      const f = safeFrames[i];
      for (const s of f.samples) {
        if (s.isBoss) continue;
        if (s.hpPct > 0) {
          lastAlive.add(s.actorName);
        } else if (lastAlive.has(s.actorName) && !seenDead.has(s.actorName)) {
          seenDead.add(s.actorName);
          out.push({ name: s.actorName, x: s.x, y: s.y, tMs: f.offsetMs });
        }
      }
    }
    return out;
  }, [safeFrames, frameIdx]);

  if (!bounds || safeFrames.length === 0) {
    return (
      <div className="lf-section-card">
        <h3 style={{ marginTop: 0 }}>Encounter Replay &amp; Dungeon Run Line</h3>
        <p className="meta">
          No unit coordinates were recorded in this combat log. To enable boss
          room replays and dungeon run lines on future uploads, turn on{" "}
          <strong>System → Network → Advanced Combat Logging</strong> in WoW.
        </p>
      </div>
    );
  }

  const currentFrame = safeFrames[Math.min(frameIdx, safeFrames.length - 1)];
  const mapParams = new URLSearchParams();
  if (zoneName) mapParams.set("zone", zoneName);
  if (bounds?.uiMapId && bounds.uiMapId > 0) {
    mapParams.set("ui_map_id", String(bounds.uiMapId));
  }
  mapParams.set("floor", String(activeFloor));
  const mapArtUrl = `${resolveApiBase()}/api/v1/db/zone-map?${mapParams.toString()}`;

  return (
    <div className="lf-section-card">
      <div className="lf-guides-row-head" style={{ marginBottom: 10 }}>
        <div>
          <h3 style={{ margin: 0 }}>
            {mode === "room" ? "Boss Room Replay" : "Dungeon Run Line"} —{" "}
            {bossName}
          </h3>
          <span className="meta">
            {zoneName} · Map #{bounds.uiMapId} · {safeFrames.length} sampled
            frames (2s cadence)
          </span>
        </div>
        <div className="lf-guides-spec-tabs">
          <button
            type="button"
            className={`lf-mini-btn ${mode === "room" ? "active" : ""}`}
            onClick={() => setMode("room")}
          >
            Boss Room
          </button>
          <button
            type="button"
            className={`lf-mini-btn ${mode === "dungeon" ? "active" : ""}`}
            onClick={() => setMode("dungeon")}
          >
            Dungeon Run Line
          </button>
          <button
            type="button"
            className={`lf-mini-btn ${showTrails ? "active" : ""}`}
            onClick={() => setShowTrails((v) => !v)}
          >
            Trails
          </button>
          {mode === "dungeon" && (
            <button
              type="button"
              className={`lf-mini-btn ${showMapArt ? "active" : ""}`}
              onClick={() => setShowMapArt((v) => !v)}
            >
              Minimap
            </button>
          )}
          {mode === "dungeon" && mapPins.length > 0 && (
            <button
              type="button"
              className={`lf-mini-btn ${showPins ? "active" : ""}`}
              onClick={() => setShowPins((v) => !v)}
            >
              Pins ({mapPins.length})
            </button>
          )}
          {mode === "dungeon" && showMapArt && floors.length > 1 && (
            <div style={{ display: "inline-flex", gap: 4, flexWrap: "wrap" }}>
              {floors.map((fl) => (
                <button
                  key={`${fl.uiMapId}:${fl.floor}`}
                  type="button"
                  className={`lf-mini-btn ${activeFloor === fl.floor ? "active" : ""}`}
                  onClick={() => {
                    setActiveFloor(fl.floor);
                    setMapArtError(false);
                  }}
                >
                  {fl.label}
                </button>
              ))}
            </div>
          )}
        </div>
      </div>

      <div
        style={{
          position: "relative",
          borderRadius: 10,
          overflow: "hidden",
          border: "1px solid var(--border)",
          background: "#0c0f15",
        }}
      >
        <svg
          viewBox={`0 0 ${W} ${H}`}
          style={{ width: "100%", height: "auto", display: "block" }}
        >
          {/* Optional Dungeon / Zone Minimap underlay */}
          {mode === "dungeon" && showMapArt && !mapArtError && (
            <image
              href={mapArtUrl}
              x={0}
              y={0}
              width={W}
              height={H}
              preserveAspectRatio="xMidYMid slice"
              opacity={0.38}
              onError={() => setMapArtError(true)}
            />
          )}

          {/* Minimal Blueprint Arena Grid */}
          {[0.2, 0.4, 0.6, 0.8].map((t) => (
            <g key={t} opacity={0.14}>
              <line x1={W * t} y1={0} x2={W * t} y2={H} stroke="#94a3b8" strokeWidth={1} />
              <line x1={0} y1={H * t} x2={W} y2={H * t} stroke="#94a3b8" strokeWidth={1} />
            </g>
          ))}

          {/* Group Centroid Run Line (Dungeon Mode) */}
          {mode === "dungeon" && centroidPath && (
            <polyline
              points={centroidPath}
              fill="none"
              stroke="#f5d78e"
              strokeWidth={3}
              strokeDasharray="6 4"
              strokeLinecap="round"
              strokeLinejoin="round"
              opacity={0.9}
            />
          )}

          {/* Codex Boss / Rare Pins (Dungeon Mode) */}
          {mode === "dungeon" && showPins && mapPins.map((pin) => {
            const px = (pin.x / 100) * W;
            const py = (pin.y / 100) * H;
            const fill =
              pin.kind === "boss"
                ? "#ef4444"
                : pin.kind === "rare"
                  ? "#f59e0b"
                  : "#38bdf8";
            return (
              <g key={`pin:${pin.npcId}`}>
                <circle
                  cx={px}
                  cy={py}
                  r={pin.kind === "boss" ? 6 : 4.5}
                  fill={fill}
                  fillOpacity={0.85}
                  stroke="#0c0f15"
                  strokeWidth={1.5}
                >
                  <title>
                    {pin.name} ({pin.kind}
                    {pin.maxLevel > 0 ? ` · Lv ${pin.maxLevel}` : ""})
                  </title>
                </circle>
              </g>
            );
          })}

          {/* Player Death / Wipe Markers */}
          {deathMarkers.map((dm) => {
            const { px, py } = project(dm.x, dm.y);
            return (
              <g key={`death:${dm.name}:${dm.tMs}`}>
                <line
                  x1={px - 6}
                  y1={py - 6}
                  x2={px + 6}
                  y2={py + 6}
                  stroke="#ef4444"
                  strokeWidth={2.5}
                  strokeLinecap="round"
                />
                <line
                  x1={px + 6}
                  y1={py - 6}
                  x2={px - 6}
                  y2={py + 6}
                  stroke="#ef4444"
                  strokeWidth={2.5}
                  strokeLinecap="round"
                />
                <title>
                  {dm.name} died at {fmtTime(dm.tMs)}
                </title>
              </g>
            );
          })}

          {/* Individual Movement Trails */}
          {actorTrails.map((tr) => (
            <polyline
              key={tr.key}
              points={tr.points}
              fill="none"
              stroke={tr.color}
              strokeWidth={tr.isBoss ? 2.4 : 1.3}
              strokeOpacity={tr.isBoss ? 0.65 : 0.32}
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          ))}

          {/* Active Frame Unit Dots */}
          {currentFrame.samples.map((s, idx) => {
            const { px, py } = project(s.x, s.y);
            const color = actorColor(s);
            const r = s.isBoss ? 11 : s.role === "tank" ? 7.5 : 6;
            const ringColor =
              s.role === "tank"
                ? "#f59e0b"
                : s.role === "healer"
                  ? "#34d399"
                  : color;
            return (
              <g
                key={`${s.actorName}-${idx}`}
                style={{ cursor: "pointer" }}
                onMouseEnter={() => setHovered(s)}
                onMouseLeave={() => setHovered(null)}
              >
                {s.isBoss && (
                  <circle
                    cx={px}
                    cy={py}
                    r={r + 5}
                    fill="none"
                    stroke="#ef4444"
                    strokeWidth={1.5}
                    opacity={0.5}
                  />
                )}
                <circle
                  cx={px}
                  cy={py}
                  r={r}
                  fill={color}
                  stroke={ringColor}
                  strokeWidth={s.isBoss || s.role === "tank" || s.role === "healer" ? 2.2 : 1.2}
                />
                {s.isBoss && (
                  <text
                    x={px}
                    y={py + r + 13}
                    textAnchor="middle"
                    fontSize={11}
                    fill="#fca5a5"
                    fontWeight={700}
                  >
                    {s.actorName}
                  </text>
                )}
              </g>
            );
          })}
        </svg>

        {hovered && (
          <div
            style={{
              position: "absolute",
              top: 10,
              right: 12,
              padding: "6px 10px",
              borderRadius: 8,
              background: "rgba(12, 15, 22, 0.92)",
              border: `1px solid ${actorColor(hovered)}`,
              fontSize: 12,
              pointerEvents: "none",
            }}
          >
            <strong style={{ color: actorColor(hovered) }}>
              {hovered.actorName}
            </strong>
            <div className="meta">
              {hovered.isBoss ? "Boss" : hovered.className || hovered.role} ·{" "}
              {hovered.hpPct}% HP · ({hovered.x.toFixed(0)},{" "}
              {hovered.y.toFixed(0)})
            </div>
          </div>
        )}
      </div>

      {/* Playback Controls */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 10,
          marginTop: 10,
          flexWrap: "wrap",
        }}
      >
        <button
          type="button"
          className="lf-mini-btn active"
          onClick={() => {
            if (frameIdx + 1 >= safeFrames.length) setFrameIdx(0);
            setPlaying((p) => !p);
          }}
        >
          {playing ? "Pause" : "Play"}
        </button>
        {([1, 2, 4] as const).map((sp) => (
          <button
            key={sp}
            type="button"
            className={`lf-mini-btn ${speed === sp ? "active" : ""}`}
            onClick={() => setSpeed(sp)}
          >
            {sp}×
          </button>
        ))}
        <input
          type="range"
          min={0}
          max={Math.max(0, safeFrames.length - 1)}
          value={frameIdx}
          onChange={(e) => {
            setPlaying(false);
            setFrameIdx(Number(e.target.value));
          }}
          style={{ flex: 1, minWidth: 160, accentColor: "#f59e0b" }}
          aria-label="Replay timeline scrubber"
        />
        <span className="meta">
          <strong>{fmtTime(currentFrame.offsetMs)}</strong> /{" "}
          {fmtTime(safeFrames[safeFrames.length - 1].offsetMs)}
        </span>
      </div>
    </div>
  );
}
