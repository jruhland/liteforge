import type { CooldownProfit, MarketPricePoint } from "./types";

export interface RaidPresetItem {
  itemId: number;
  name: string;
  defaultQty: number;
}

export interface RaidRolePreset {
  id: "melee" | "caster" | "healer" | "tank";
  label: string;
  items: RaidPresetItem[];
}

export const RAID_ROLE_PRESETS: RaidRolePreset[] = [
  {
    id: "melee",
    label: "Melee DPS",
    items: [
      { itemId: 13452, name: "Elixir of the Mongoose", defaultQty: 4 },
      { itemId: 12451, name: "Juju Power", defaultQty: 4 },
      { itemId: 12460, name: "Juju Might", defaultQty: 4 },
      { itemId: 12820, name: "Winterfall Firewater", defaultQty: 4 },
      { itemId: 20452, name: "Smoked Desert Dumplings", defaultQty: 5 },
      { itemId: 18262, name: "Elemental Sharpening Stone", defaultQty: 2 },
      { itemId: 3387, name: "Limited Invulnerability Potion", defaultQty: 3 },
      { itemId: 5634, name: "Free Action Potion", defaultQty: 2 },
      { itemId: 13457, name: "Greater Fire Protection Potion", defaultQty: 2 },
      { itemId: 13458, name: "Greater Nature Protection Potion", defaultQty: 2 },
      { itemId: 13459, name: "Greater Shadow Protection Potion", defaultQty: 2 },
    ],
  },
  {
    id: "caster",
    label: "Caster DPS",
    items: [
      { itemId: 13512, name: "Flask of Supreme Power", defaultQty: 1 },
      { itemId: 13454, name: "Greater Arcane Elixir", defaultQty: 4 },
      { itemId: 20749, name: "Brilliant Wizard Oil", defaultQty: 1 },
      { itemId: 13444, name: "Major Mana Potion", defaultQty: 10 },
      { itemId: 20520, name: "Dark Rune", defaultQty: 5 },
      { itemId: 18254, name: "Runn Tum Tuber Surprise", defaultQty: 5 },
      { itemId: 20007, name: "Mageblood Potion", defaultQty: 2 },
      { itemId: 3387, name: "Limited Invulnerability Potion", defaultQty: 2 },
      { itemId: 13457, name: "Greater Fire Protection Potion", defaultQty: 2 },
      { itemId: 13459, name: "Greater Shadow Protection Potion", defaultQty: 2 },
    ],
  },
  {
    id: "healer",
    label: "Healer",
    items: [
      { itemId: 13511, name: "Flask of Distilled Wisdom", defaultQty: 1 },
      { itemId: 20007, name: "Mageblood Potion", defaultQty: 4 },
      { itemId: 13444, name: "Major Mana Potion", defaultQty: 15 },
      { itemId: 20520, name: "Dark Rune", defaultQty: 8 },
      { itemId: 20748, name: "Brilliant Mana Oil", defaultQty: 1 },
      { itemId: 13931, name: "Nightfin Soup", defaultQty: 6 },
      { itemId: 13457, name: "Greater Fire Protection Potion", defaultQty: 2 },
      { itemId: 13458, name: "Greater Nature Protection Potion", defaultQty: 2 },
      { itemId: 13459, name: "Greater Shadow Protection Potion", defaultQty: 2 },
    ],
  },
  {
    id: "tank",
    label: "Tank",
    items: [
      { itemId: 13510, name: "Flask of the Titans", defaultQty: 1 },
      { itemId: 13452, name: "Elixir of the Mongoose", defaultQty: 4 },
      { itemId: 9206, name: "Elixir of Giants", defaultQty: 4 },
      { itemId: 12820, name: "Winterfall Firewater", defaultQty: 4 },
      { itemId: 20452, name: "Smoked Desert Dumplings", defaultQty: 5 },
      { itemId: 12404, name: "Dense Sharpening Stone", defaultQty: 2 },
      { itemId: 13446, name: "Major Healing Potion", defaultQty: 5 },
      { itemId: 3387, name: "Limited Invulnerability Potion", defaultQty: 3 },
      { itemId: 13457, name: "Greater Fire Protection Potion", defaultQty: 3 },
      { itemId: 13458, name: "Greater Nature Protection Potion", defaultQty: 2 },
      { itemId: 13459, name: "Greater Shadow Protection Potion", defaultQty: 2 },
    ],
  },
];

export function formatCopperText(copper: number, showSign = false): string {
  const neg = copper < 0;
  const abs = Math.round(Math.abs(copper));
  const g = Math.floor(abs / 10000);
  const s = Math.floor((abs % 10000) / 100);
  const c = abs % 100;
  const prefix = neg ? "-" : showSign && abs > 0 ? "+" : "";
  if (g > 0) return s > 0 ? `${prefix}${g.toLocaleString()}g ${s}s` : `${prefix}${g.toLocaleString()}g`;
  if (s > 0) return c > 0 ? `${prefix}${s}s ${c}c` : `${prefix}${s}s`;
  return `${prefix}${c}c`;
}

export function CopperPrice({
  copper,
  showSign = false,
}: {
  copper: number;
  showSign?: boolean;
}) {
  const neg = copper < 0;
  const abs = Math.round(Math.abs(copper));
  const g = Math.floor(abs / 10000);
  const s = Math.floor((abs % 10000) / 100);
  const c = abs % 100;
  const prefix = neg ? "-" : showSign && abs > 0 ? "+" : "";

  return (
    <span class="price-num">
      {prefix && <span>{prefix}</span>}
      {g > 0 && <span class="gold-c">{g.toLocaleString()}g</span>}
      {g > 0 && s > 0 && " "}
      {s > 0 && <span class="silver-c">{s}s</span>}
      {g === 0 && s > 0 && c > 0 && " "}
      {g === 0 && (s === 0 || c > 0) && <span class="copper-c">{c}c</span>}
    </span>
  );
}

export function Sparkline({
  points,
  signal,
}: {
  points: MarketPricePoint[];
  signal: string;
}) {
  if (!points || points.length < 2) {
    return (
      <span class="meta" style={{ fontSize: "11px" }}>
        —
      </span>
    );
  }
  const w = 92;
  const h = 24;
  const vals = points.map((p) => p.copper);
  const min = Math.min(...vals);
  const max = Math.max(...vals);
  const span = max - min || 1;
  const coords = points.map((p, i) => {
    const x = (i / (points.length - 1)) * w;
    const y = h - 3 - ((p.copper - min) / span) * (h - 6);
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  });
  const stroke =
    signal === "buy"
      ? "#34d399"
      : signal === "sell"
        ? "#fb7185"
        : "#818cf8";
  const last = coords[coords.length - 1].split(",");

  return (
    <svg
      class="sparkline-svg"
      width={w}
      height={h}
      viewBox={`0 0 ${w} ${h}`}
      aria-hidden="true"
    >
      <polyline
        fill="none"
        stroke={stroke}
        stroke-width="1.6"
        stroke-linecap="round"
        stroke-linejoin="round"
        points={coords.join(" ")}
      />
      <circle cx={last[0]} cy={last[1]} r="2.2" fill={stroke} />
    </svg>
  );
}

export function matchCooldownProfit(
  cooldownName: string,
  profits: CooldownProfit[] | undefined,
): CooldownProfit | null {
  if (!profits || profits.length === 0) return null;
  const lower = cooldownName.toLowerCase();
  for (const p of profits) {
    if (lower.includes(p.matchKey)) {
      return p;
    }
  }
  return null;
}
