import { useState } from "react";
import type { CooldownProfit, MarketPricePoint, OhlcCandle } from "../lib/types";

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
    <span className="price-num">
      {prefix && <span>{prefix}</span>}
      {g > 0 && <span className="gold-c">{g.toLocaleString()}g</span>}
      {g > 0 && s > 0 && " "}
      {s > 0 && <span className="silver-c">{s}s</span>}
      {g === 0 && s > 0 && c > 0 && " "}
      {g === 0 && (s === 0 || c > 0) && <span className="copper-c">{c}c</span>}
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
      <span className="meta" style={{ fontSize: "11px" }}>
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
      className="sparkline-svg"
      width={w}
      height={h}
      viewBox={`0 0 ${w} ${h}`}
      aria-hidden="true"
    >
      <polyline
        fill="none"
        stroke={stroke}
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
        points={coords.join(" ")}
      />
      <circle cx={last[0]} cy={last[1]} r="2.2" fill={stroke} />
    </svg>
  );
}

export function CandlestickChart({ candles }: { candles: OhlcCandle[] }) {
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);

  if (!candles || candles.length === 0) {
    return (
      <div className="meta" style={{ padding: "36px 16px", textAlign: "center" }}>
        No candlestick history available yet for this item.
      </div>
    );
  }

  const w = 640;
  const h = 230;
  const padL = 62;
  const padR = 16;
  const padT = 14;
  const padB = 28;
  const plotW = w - padL - padR;
  const plotH = h - padT - padB;

  const minP = Math.min(...candles.map((c) => c.low));
  const maxP = Math.max(...candles.map((c) => c.high));
  const span = maxP - minP || Math.max(1, Math.round(maxP * 0.05));
  const yMin = Math.max(0, minP - span * 0.08);
  const yMax = maxP + span * 0.08;
  const ySpan = yMax - yMin || 1;

  const toY = (val: number) => padT + plotH - ((val - yMin) / ySpan) * plotH;
  const step = plotW / Math.max(1, candles.length);
  const bodyW = Math.max(3, Math.min(14, step * 0.62));

  const gridTicks = [0, 0.25, 0.5, 0.75, 1].map((t) => ({
    y: padT + plotH * (1 - t),
    val: yMin + ySpan * t,
  }));

  const activeCandle =
    hoverIdx !== null ? candles[hoverIdx] : candles[candles.length - 1];

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          flexWrap: "wrap",
          gap: "10px",
          fontSize: "12px",
          padding: "6px 10px",
          background: "#0d0d10",
          border: "1px solid var(--border)",
          borderRadius: "8px",
        }}
      >
        <strong style={{ color: "var(--text)" }}>{activeCandle.day}</strong>
        <span>
          O: <CopperPrice copper={activeCandle.open} />
        </span>
        <span>
          H: <CopperPrice copper={activeCandle.high} />
        </span>
        <span>
          L: <CopperPrice copper={activeCandle.low} />
        </span>
        <span>
          C: <CopperPrice copper={activeCandle.close} />
        </span>
        <span className="meta">
          {activeCandle.samples} sample{activeCandle.samples === 1 ? "" : "s"}
          {activeCandle.qty != null ? ` • ${activeCandle.qty} posted` : ""}
        </span>
      </div>

      <svg
        width="100%"
        viewBox={`0 0 ${w} ${h}`}
        style={{
          display: "block",
          background: "#0b0b0e",
          border: "1px solid var(--border)",
          borderRadius: "10px",
        }}
        onMouseLeave={() => setHoverIdx(null)}
      >
        {/* Horizontal price gridlines */}
        {gridTicks.map((t, i) => (
          <g key={i}>
            <line
              x1={padL}
              y1={t.y}
              x2={w - padR}
              y2={t.y}
              stroke="rgba(255,255,255,0.06)"
              strokeWidth="1"
            />
            <text
              x={padL - 8}
              y={t.y + 3.5}
              text-anchor="end"
              fill="#71717a"
              font-size="10"
              font-family="ui-monospace, SFMono-Regular, Menlo, monospace"
            >
              {formatCopperText(t.val)}
            </text>
          </g>
        ))}

        {/* OHLC Candlesticks */}
        {candles.map((c, i) => {
          const cx = padL + step * i + step / 2;
          const yHigh = toY(c.high);
          const yLow = toY(c.low);
          const yOpen = toY(c.open);
          const yClose = toY(c.close);
          const isUp = c.close >= c.open;
          const color = isUp ? "#34d399" : "#fb7185";
          const bodyTop = Math.min(yOpen, yClose);
          const bodyHeight = Math.max(2, Math.abs(yClose - yOpen));
          const isHovered = hoverIdx === i;

          return (
            <g
              key={c.day}
              onMouseEnter={() => setHoverIdx(i)}
              style={{ cursor: "crosshair" }}
            >
              {isHovered && (
                <rect
                  x={cx - step / 2}
                  y={padT}
                  width={step}
                  height={plotH}
                  fill="rgba(99,102,241,0.09)"
                />
              )}
              <line
                x1={cx}
                y1={yHigh}
                x2={cx}
                y2={yLow}
                stroke={color}
                strokeWidth="1.5"
              />
              <rect
                x={cx - bodyW / 2}
                y={bodyTop}
                width={bodyW}
                height={bodyHeight}
                rx="1.5"
                fill={color}
                opacity={isHovered ? 1 : 0.9}
              />
              {/* Transparent wider hit target */}
              <rect
                x={cx - step / 2}
                y={padT}
                width={step}
                height={plotH}
                fill="transparent"
              />
            </g>
          );
        })}

        {/* Date axis labels (first, middle, last) */}
        {[0, Math.floor(candles.length / 2), candles.length - 1]
          .filter((idx, pos, arr) => arr.indexOf(idx) === pos)
          .map((idx) => {
            const cx = padL + step * idx + step / 2;
            return (
              <text
                key={idx}
                x={cx}
                y={h - 8}
                text-anchor="middle"
                fill="#71717a"
                font-size="10"
                font-family="ui-monospace, SFMono-Regular, Menlo, monospace"
              >
                {candles[idx].day.slice(5)}
              </text>
            );
          })}
      </svg>
    </div>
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
