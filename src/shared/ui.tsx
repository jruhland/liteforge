import { CopyIcon, MapIcon, PinIcon } from "../icons";
import { CopperPrice } from "../marketHelpers";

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
      class="lf-parse-badge"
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
  return <span class="lf-codex-chip forever">WoW Forever</span>;
}

export function CrowdsourcedBadge({ label = "Live Verified" }: { label?: string }) {
  return <span class="lf-codex-chip live">{label}</span>;
}

export function FactionBadge({ faction }: { faction?: string }) {
  if (!faction || faction === "Both" || faction === "Hostile") return null;
  const low = faction.toLowerCase();
  const cls = low.includes("horde")
    ? "horde"
    : low.includes("alliance")
      ? "alliance"
      : "neutral";
  return <span class={`lf-codex-chip ${cls}`}>{faction}</span>;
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
      class="lf-wow-tooltip"
      style={{
        borderColor: `${qCol}66`,
        boxShadow: `0 12px 32px rgba(0, 0, 0, 0.45), inset 0 0 0 1px ${qCol}22`,
      }}
    >
      <div class="lf-wow-tooltip-head">
        <div class="lf-wow-tooltip-title" style={{ color: qCol }}>
          {props.name}
        </div>
        <div class="lf-wow-tooltip-badges">
          {props.itemLevel > 0 && (
            <span class="lf-wow-ilvl">Item Level {props.itemLevel}</span>
          )}
          {props.isCustomForever && <ForeverCustomBadge />}
          {props.crowdsourced && <CrowdsourcedBadge />}
        </div>
      </div>

      {lines.length > 0 ? (
        <div class="lf-wow-tooltip-lines">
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
                class={`lf-wow-line ${isEffect ? "effect" : ""} ${isGoldQuote ? "flavor" : ""}`}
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
        <div class="lf-wow-tooltip-lines">
          {(slot || props.subtypeLabel || props.typeLabel) && (
            <div class="lf-wow-line">
              <span>{slot || props.typeLabel}</span>
              {props.subtypeLabel && props.subtypeLabel !== (slot || props.typeLabel) && (
                <span>{props.subtypeLabel}</span>
              )}
            </div>
          )}
          {props.reqLevel > 0 && (
            <div class="lf-wow-line">
              <span>Requires Level {props.reqLevel}</span>
            </div>
          )}
          <div class="lf-wow-line muted">
            <span>
              Hover or loot this item with LiteForge Companion installed to
              crowdsource live stats &amp; tooltip lines.
            </span>
          </div>
        </div>
      )}

      {(props.sellCopper ?? 0) > 0 && (
        <div class="lf-wow-sell-row">
          <span>Sell Price:</span>
          <CopperPrice copper={props.sellCopper!} />
        </div>
      )}
    </div>
  );
}

export function ZoneMapPinCard(props: {
  zoneName: string;
  x: number;
  y: number;
  label: string;
  onCopyWay?: (cmd: string) => void;
}) {
  if (!props.zoneName) return null;
  const hasCoords = props.x > 0 && props.y > 0;
  const wayCmd = hasCoords
    ? `/way ${props.zoneName} ${props.x.toFixed(1)} ${props.y.toFixed(1)} ${props.label}`
    : "";

  return (
    <div class="lf-zone-radar-card">
      <div class="lf-zone-radar-header">
        <div style={{ display: "flex", alignItems: "center", gap: "6px" }}>
          <MapIcon />
          <strong>{props.zoneName}</strong>
          {hasCoords && (
            <span class="lf-zone-coords">
              ({props.x.toFixed(1)}, {props.y.toFixed(1)})
            </span>
          )}
        </div>
        {hasCoords && (
          <button
            type="button"
            class="lf-mini-btn"
            onClick={() => {
              if (typeof navigator !== "undefined" && navigator.clipboard) {
                void navigator.clipboard.writeText(wayCmd);
              }
              props.onCopyWay?.(wayCmd);
            }}
            title={wayCmd}
          >
            <CopyIcon />
            <span>Copy /way</span>
          </button>
        )}
      </div>

      {hasCoords && (
        <div class="lf-zone-radar-canvas">
          <div class="lf-zone-grid-h" style={{ top: "25%" }} />
          <div class="lf-zone-grid-h" style={{ top: "50%" }} />
          <div class="lf-zone-grid-h" style={{ top: "75%" }} />
          <div class="lf-zone-grid-v" style={{ left: "25%" }} />
          <div class="lf-zone-grid-v" style={{ left: "50%" }} />
          <div class="lf-zone-grid-v" style={{ left: "75%" }} />
          <div
            class="lf-zone-pin"
            style={{
              left: `${Math.max(4, Math.min(96, props.x))}%`,
              top: `${Math.max(6, Math.min(94, props.y))}%`,
            }}
            title={`${props.label} (${props.x.toFixed(1)}, ${props.y.toFixed(1)})`}
          >
            <PinIcon />
            <span class="lf-zone-pin-tag">{props.label}</span>
          </div>
        </div>
      )}
    </div>
  );
}
