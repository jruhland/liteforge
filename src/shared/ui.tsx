import { useState } from "react";
import { CopyIcon, MapIcon, PinIcon } from "../icons";
import { CopperPrice } from "../marketHelpers";
import type { CodexSpawnPin } from "./types";

export function qualityHex(quality?: number | null): string {
  switch (quality ?? 1) {
    case 0:
      return "#9d9d9d"; // Poor
    case 1:
      return "#e8ecf4"; // Common
    case 2:
      return "#1eff00"; // Uncommon
    case 3:
      return "#3b9eff"; // Rare
    case 4:
      return "#c266ff"; // Epic
    case 5:
      return "#ff8000"; // Legendary
    case 6:
      return "#e6cc80"; // Artifact
    default:
      return "#e8ecf4";
  }
}

export function qualityLabel(quality?: number | null): string {
  switch (quality ?? 1) {
    case 0:
      return "Poor";
    case 1:
      return "Common";
    case 2:
      return "Uncommon";
    case 3:
      return "Rare";
    case 4:
      return "Epic";
    case 5:
      return "Legendary";
    default:
      return "Common";
  }
}

export function equipLocLabel(loc?: string | null): string {
  switch ((loc ?? "").toUpperCase()) {
    case "INVTYPE_HEAD":
      return "Head";
    case "INVTYPE_NECK":
      return "Neck";
    case "INVTYPE_SHOULDER":
      return "Shoulder";
    case "INVTYPE_CLOAK":
      return "Back";
    case "INVTYPE_CHEST":
    case "INVTYPE_ROBE":
      return "Chest";
    case "INVTYPE_WRIST":
      return "Wrist";
    case "INVTYPE_HAND":
      return "Hands";
    case "INVTYPE_WAIST":
      return "Waist";
    case "INVTYPE_LEGS":
      return "Legs";
    case "INVTYPE_FEET":
      return "Feet";
    case "INVTYPE_FINGER":
      return "Finger";
    case "INVTYPE_TRINKET":
      return "Trinket";
    case "INVTYPE_WEAPON":
      return "One-Hand";
    case "INVTYPE_2HWEAPON":
      return "Two-Hand";
    case "INVTYPE_WEAPONMAINHAND":
      return "Main Hand";
    case "INVTYPE_WEAPONOFFHAND":
      return "Off Hand";
    case "INVTYPE_SHIELD":
    case "INVTYPE_HOLDABLE":
      return "Off Hand";
    case "INVTYPE_RANGED":
    case "INVTYPE_RANGEDRIGHT":
    case "INVTYPE_THROWN":
      return "Ranged";
    case "INVTYPE_BAG":
      return "Bag";
    default:
      return "";
  }
}

export function wowClassColor(cls?: string | null): string {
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

export function parseBracketColor(pct: number): string {
  if (pct >= 100) return "#e5cc80"; // Gold 100
  if (pct >= 99) return "#e268a8"; // Pink 99
  if (pct >= 95) return "#ff8000"; // Orange 95-98
  if (pct >= 75) return "#a335ee"; // Purple 75-94
  if (pct >= 50) return "#0070ff"; // Blue 50-74
  if (pct >= 25) return "#1eff00"; // Green 25-49
  return "#8c96a8"; // Grey 0-24
}

export function ParsePercentileBadge({ pct }: { pct: number }) {
  const rounded = Math.max(0, Math.min(100, Math.round(pct)));
  const col = parseBracketColor(rounded);
  return (
    <span
      className="lf-parse-badge"
      style={{
        color: col,
        borderColor: `${col}55`,
        background: `${col}18`,
      }}
    >
      {rounded}
    </span>
  );
}

export function ForeverCustomBadge() {
  return <span className="lf-codex-chip forever">WoW Forever</span>;
}

export function CrowdsourcedBadge({ label = "Live Verified" }: { label?: string }) {
  return <span className="lf-codex-chip live">{label}</span>;
}

export function FactionBadge({ faction }: { faction?: string }) {
  if (!faction || faction === "Both" || faction === "Hostile") return null;
  const low = faction.toLowerCase();
  const cls = low.includes("horde")
    ? "horde"
    : low.includes("alliance")
      ? "alliance"
      : "neutral";
  return <span className={`lf-codex-chip ${cls}`}>{faction}</span>;
}

export function WowTooltipCard(props: {
  name: string;
  quality: number;
  itemLevel: number;
  reqLevel: number;
  typeLabel: string;
  subtypeLabel: string;
  equipLoc?: string;
  sellCopper?: number;
  tooltipLines?: string[];
  isCustomForever?: boolean;
  crowdsourced?: boolean;
}) {
  const qCol = qualityHex(props.quality);
  const slot = equipLocLabel(props.equipLoc);
  const lines = props.tooltipLines ?? [];

  return (
    <div
      className="lf-wow-tooltip"
      style={{
        borderColor: `${qCol}66`,
        boxShadow: `0 12px 32px rgba(0, 0, 0, 0.45), inset 0 0 0 1px ${qCol}22`,
      }}
    >
      <div className="lf-wow-tooltip-head">
        <div className="lf-wow-tooltip-title" style={{ color: qCol }}>
          {props.name}
        </div>
        <div className="lf-wow-tooltip-badges">
          {props.itemLevel > 0 && (
            <span className="lf-wow-ilvl">Item Level {props.itemLevel}</span>
          )}
          {props.isCustomForever && <ForeverCustomBadge />}
          {props.crowdsourced && <CrowdsourcedBadge />}
        </div>
      </div>

      {lines.length > 0 ? (
        <div className="lf-wow-tooltip-lines">
          {lines.map((ln, idx) => {
            const isEffect =
              ln.startsWith("Equip:") ||
              ln.startsWith("Use:") ||
              ln.startsWith("Chance on hit:") ||
              ln.startsWith("Set:");
            const isGoldQuote = ln.startsWith('"') && ln.endsWith('"');
            const parts = ln.split(/\s{3,}/);
            return (
              <div
                key={idx}
                className={`lf-wow-line ${isEffect ? "effect" : ""} ${isGoldQuote ? "flavor" : ""}`}
              >
                {parts.length === 2 ? (
                  <>
                    <span>{parts[0]}</span>
                    <span>{parts[1]}</span>
                  </>
                ) : (
                  <span>{ln}</span>
                )}
              </div>
            );
          })}
        </div>
      ) : (
        <div className="lf-wow-tooltip-lines">
          {(slot || props.subtypeLabel || props.typeLabel) && (
            <div className="lf-wow-line">
              <span>{slot || props.typeLabel}</span>
              {props.subtypeLabel && props.subtypeLabel !== (slot || props.typeLabel) && (
                <span>{props.subtypeLabel}</span>
              )}
            </div>
          )}
          {props.reqLevel > 0 && (
            <div className="lf-wow-line">
              <span>Requires Level {props.reqLevel}</span>
            </div>
          )}
          <div className="lf-wow-line muted">
            <span>
              Hover or loot this item with LiteForge Companion installed to
              crowdsource live stats &amp; tooltip lines.
            </span>
          </div>
        </div>
      )}

      {(props.sellCopper ?? 0) > 0 && (
        <div className="lf-wow-sell-row">
          <span>Sell Price:</span>
          <CopperPrice copper={props.sellCopper!} />
        </div>
      )}
    </div>
  );
}

export function SpellTooltipCard(props: {
  name: string;
  rankText?: string;
  school?: string;
  className?: string;
  reqLevel?: number;
  costText?: string;
  rangeText?: string;
  castTimeText?: string;
  cooldownText?: string;
  tooltipLines?: string[];
  isCustomForever?: boolean;
}) {
  const clsCol = props.className ? wowClassColor(props.className) : "#3fc7eb";
  const lines = props.tooltipLines ?? [];
  return (
    <div
      className="lf-wow-tooltip"
      style={{
        borderColor: `${clsCol}66`,
        boxShadow: `0 12px 32px rgba(0, 0, 0, 0.45), inset 0 0 0 1px ${clsCol}22`,
      }}
    >
      <div className="lf-wow-tooltip-head">
        <div className="lf-wow-tooltip-title" style={{ color: "#eef2f9" }}>
          {props.name}
          {props.rankText && (
            <span
              className="meta"
              style={{ marginLeft: "8px", fontSize: "13px", fontWeight: 500 }}
            >
              {props.rankText}
            </span>
          )}
        </div>
        <div className="lf-wow-tooltip-badges">
          {props.className && (
            <span
              className="lf-codex-chip"
              style={{
                color: clsCol,
                borderColor: `${clsCol}55`,
                background: `${clsCol}18`,
              }}
            >
              {props.className}
            </span>
          )}
          {props.school && (
            <span className="lf-codex-chip neutral">{props.school}</span>
          )}
          {props.isCustomForever && <ForeverCustomBadge />}
          <CrowdsourcedBadge />
        </div>
      </div>

      <div className="lf-wow-tooltip-lines">
        {(props.costText || props.rangeText) && (
          <div className="lf-wow-line">
            <span>{props.costText || ""}</span>
            {props.rangeText && <span>{props.rangeText}</span>}
          </div>
        )}
        {(props.castTimeText || props.cooldownText) && (
          <div className="lf-wow-line">
            <span>{props.castTimeText || "Instant"}</span>
            {props.cooldownText && <span>{props.cooldownText}</span>}
          </div>
        )}
        {(props.reqLevel ?? 0) > 0 && (
          <div className="lf-wow-line">
            <span>Requires Level {props.reqLevel}</span>
          </div>
        )}
        {lines.length > 0 ? (
          lines.map((ln, idx) => (
            <div key={idx} className="lf-wow-line effect">
              <span>{ln}</span>
            </div>
          ))
        ) : (
          <div className="lf-wow-line muted">
            <span>Spell observed passively by LiteForge Companion.</span>
          </div>
        )}
      </div>
    </div>
  );
}

export function ZoneMapPinCard(props: {
  zoneName: string;
  x: number;
  y: number;
  spawns?: CodexSpawnPin[];
  label: string;
  onCopyWay?: (cmd: string) => void;
}) {
  const allSpawns =
    props.spawns && props.spawns.length > 0
      ? props.spawns
      : props.zoneName && props.x > 0 && props.y > 0
        ? [{ zoneName: props.zoneName, x: props.x, y: props.y, seenCount: 1 }]
        : [];
  const zones = Array.from(
    new Set(
      [props.zoneName, ...allSpawns.map((s) => s.zoneName)].filter(Boolean),
    ),
  );
  const [activeZone, setActiveZone] = useState(zones[0] || props.zoneName);
  const currentZone = zones.includes(activeZone)
    ? activeZone
    : zones[0] || props.zoneName;
  if (!currentZone) return null;

  const zonePins = allSpawns.filter((s) => s.zoneName === currentZone);
  const primaryPin =
    zonePins[0] ||
    (props.x > 0 && props.y > 0
      ? { zoneName: currentZone, x: props.x, y: props.y, seenCount: 1 }
      : null);
  const hasCoords = Boolean(primaryPin && primaryPin.x > 0 && primaryPin.y > 0);
  const wayCmd = hasCoords
    ? (zonePins.length > 0 ? zonePins.slice(0, 8) : [primaryPin!])
        .map(
          (p) =>
            `/way ${currentZone} ${p.x.toFixed(1)} ${p.y.toFixed(1)} ${props.label}`,
        )
        .join("\n")
    : "";

  return (
    <div className="lf-zone-radar-card">
      <div className="lf-zone-radar-header">
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: "6px",
            flexWrap: "wrap",
          }}
        >
          <MapIcon />
          <strong>{currentZone}</strong>
          {primaryPin && (
            <span className="lf-zone-coords">
              ({primaryPin.x.toFixed(1)}, {primaryPin.y.toFixed(1)})
              {zonePins.length > 1 ? ` · ${zonePins.length} spawn pins` : ""}
            </span>
          )}
        </div>
        {hasCoords && (
          <button
            type="button"
            className="lf-mini-btn"
            onClick={() => {
              if (typeof navigator !== "undefined" && navigator.clipboard) {
                void navigator.clipboard.writeText(wayCmd);
              }
              props.onCopyWay?.(
                zonePins.length > 1
                  ? `${Math.min(8, zonePins.length)} /way pins for ${currentZone}`
                  : wayCmd,
              );
            }}
            title={wayCmd}
          >
            <CopyIcon />
            <span>
              {zonePins.length > 1 ? "Copy All /way" : "Copy /way"}
            </span>
          </button>
        )}
      </div>

      {zones.length > 1 && (
        <div
          className="lf-zone-pills-row"
          style={{ padding: "0 0 8px", border: "none" }}
        >
          {zones.map((z) => (
            <button
              type="button"
              key={z}
              className={`lf-zone-pill ${z === currentZone ? "active" : ""}`}
              onClick={() => setActiveZone(z)}
            >
              {z} (
              {allSpawns.filter((s) => s.zoneName === z).length || 1})
            </button>
          ))}
        </div>
      )}

      {hasCoords && (
        <div className="lf-zone-radar-canvas">
          <div className="lf-zone-grid-h" style={{ top: "25%" }} />
          <div className="lf-zone-grid-h" style={{ top: "50%" }} />
          <div className="lf-zone-grid-h" style={{ top: "75%" }} />
          <div className="lf-zone-grid-v" style={{ left: "25%" }} />
          <div className="lf-zone-grid-v" style={{ left: "50%" }} />
          <div className="lf-zone-grid-v" style={{ left: "75%" }} />
          {(zonePins.length > 0 ? zonePins : [primaryPin!]).map((pin, idx) => (
            <div
              key={`${pin.x}:${pin.y}:${idx}`}
              className="lf-zone-pin"
              style={{
                left: `${Math.max(4, Math.min(96, pin.x))}%`,
                top: `${Math.max(6, Math.min(94, pin.y))}%`,
                opacity: idx === 0 ? 1 : 0.85,
              }}
              title={`${props.label} (${pin.x.toFixed(1)}, ${pin.y.toFixed(1)}) — ${pin.seenCount} sighting${pin.seenCount === 1 ? "" : "s"}`}
            >
              <PinIcon />
              {idx === 0 && (
                <span className="lf-zone-pin-tag">{props.label}</span>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
