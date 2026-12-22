import {
  useEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { CopperPrice } from "./market-helpers";
import { resolveApiBase, sharedClient } from "../lib/client";
import type { CodexItemDetail, CodexSpellDetail } from "../lib/types";
import {
  cleanWowTooltipLines,
  CrowdsourcedBadge,
  equipLocLabel,
  ForeverCustomBadge,
  qualityHex,
  wowClassColor,
} from "./ui";

// ============================================================================
// Canonical WoW Icon Slug Normalizer & Beveled Game Icon Frame (`WowIcon`)
// ============================================================================

export function normalizeWowIconSlug(raw?: string | null): string {
  if (!raw) return "";
  let s = raw.trim().replace(/\\/g, "/");
  if (!s) return "";
  const slashIdx = s.lastIndexOf("/");
  if (slashIdx >= 0) s = s.slice(slashIdx + 1);
  s = s.replace(/\.(blp|tga|jpg|jpeg|png)$/i, "").trim().toLowerCase();
  // Pure numeric fileDataIDs without string icon slugs fall back until hydrated
  if (!s || /^\d+$/.test(s)) return "";
  return s.replace(/[^a-z0-9_-]/g, "");
}

export function buildWowIconUrls(rawIcon?: string | null): string[] {
  const trimmed = (rawIcon ?? "").trim();
  if (!trimmed || trimmed === "0") return [];
  if (/^https?:\/\//i.test(trimmed)) {
    return [trimmed];
  }
  if (/^\d+$/.test(trimmed)) {
    return [`${resolveApiBase()}/api/v1/db/icon/${trimmed}`];
  }
  const slug = normalizeWowIconSlug(trimmed);
  if (!slug) return [];
  return [
    `https://render.worldofwarcraft.com/us/icons/56/${slug}.jpg`,
    `${resolveApiBase()}/api/v1/db/icon/${slug}`,
    `https://wow.zamimg.com/images/wow/icons/large/${slug}.jpg`,
  ];
}

export interface WowIconProps {
  icon?: string | null;
  quality?: number | null;
  isSpell?: boolean;
  size?: number;
  alt?: string;
  className?: string;
}

export function WowIcon({
  icon,
  quality,
  isSpell = false,
  size = 28,
  alt = "",
  className = "",
}: WowIconProps) {
  const urls = buildWowIconUrls(icon);
  const [urlIdx, setUrlIdx] = useState(0);

  useEffect(() => {
    setUrlIdx(0);
  }, [icon]);

  const borderColor = isSpell
    ? "rgba(63, 199, 235, 0.55)"
    : quality != null
      ? `${qualityHex(quality)}88`
      : "rgba(212, 168, 83, 0.4)";

  const activeUrl = urls[urlIdx] || null;
  const radius = size <= 20 ? 3 : size <= 30 ? 4 : 5;

  return (
    <span
      className={`lf-wow-icon-frame ${className}`.trim()}
      style={{
        width: `${size}px`,
        height: `${size}px`,
        borderRadius: `${radius}px`,
        borderColor,
      }}
      aria-hidden={alt ? undefined : true}
    >
      {activeUrl ? (
        <img
          src={activeUrl}
          alt={alt}
          width={size}
          height={size}
          loading="lazy"
          decoding="async"
          onError={() => setUrlIdx((prev) => prev + 1)}
        />
      ) : (
        <span className="lf-wow-icon-fallback">
          {isSpell ? "✦" : "◆"}
        </span>
      )}
    </span>
  );
}

// ============================================================================
// Session-Cached Item & Spell Tooltip Store (Zero Duplicate Network Fetches)
// ============================================================================

const itemCache = new Map<string, CodexItemDetail | null>();
const itemInflight = new Map<string, Promise<CodexItemDetail | null>>();
const spellCache = new Map<string, CodexSpellDetail | null>();
const spellInflight = new Map<string, Promise<CodexSpellDetail | null>>();

export function primeCachedCodexItem(detail: CodexItemDetail) {
  if (!detail?.id) return;
  itemCache.set(`${detail.flavor || "forever"}:${detail.id}`, detail);
}

export function getCachedCodexItemSync(
  itemId: number,
  flavor = "forever",
): CodexItemDetail | null | undefined {
  return itemCache.get(`${flavor || "forever"}:${itemId}`);
}

export function fetchCachedCodexItem(
  itemId: number,
  flavor = "forever",
): Promise<CodexItemDetail | null> {
  const fl = flavor || "forever";
  const key = `${fl}:${itemId}`;
  if (itemCache.has(key)) {
    return Promise.resolve(itemCache.get(key) ?? null);
  }
  const existing = itemInflight.get(key);
  if (existing) return existing;

  const p = sharedClient
    .getCodexItem(itemId, fl)
    .then((res) => {
      itemCache.set(key, res);
      itemInflight.delete(key);
      return res;
    })
    .catch(() => {
      itemCache.set(key, null);
      itemInflight.delete(key);
      return null;
    });
  itemInflight.set(key, p);
  return p;
}

export function getCachedCodexSpellSync(
  spellId: number,
  flavor = "forever",
): CodexSpellDetail | null | undefined {
  return spellCache.get(`${flavor || "forever"}:${spellId}`);
}

export function fetchCachedCodexSpell(
  spellId: number,
  flavor = "forever",
): Promise<CodexSpellDetail | null> {
  const fl = flavor || "forever";
  const key = `${fl}:${spellId}`;
  if (spellCache.has(key)) {
    return Promise.resolve(spellCache.get(key) ?? null);
  }
  const existing = spellInflight.get(key);
  if (existing) return existing;

  const p = sharedClient
    .getCodexSpell(spellId, fl)
    .then((res) => {
      spellCache.set(key, res);
      spellInflight.delete(key);
      return res;
    })
    .catch(() => {
      spellCache.set(key, null);
      spellInflight.delete(key);
      return null;
    });
  spellInflight.set(key, p);
  return p;
}

// ============================================================================
// Floating Cursor-Tracking In-Game WoW Tooltip Portal (`WowItemTrigger`)
// ============================================================================

function clampTooltipCoords(clientX: number, clientY: number) {
  if (typeof window === "undefined") return { left: clientX + 18, top: clientY + 14 };
  const estW = 348;
  const estH = 260;
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  let left = clientX + 18;
  let top = clientY + 16;
  if (left + estW > vw - 12) {
    left = Math.max(12, clientX - estW - 14);
  }
  if (top + estH > vh - 12) {
    top = Math.max(12, vh - estH - 14);
  }
  return { left, top };
}

export interface WowItemSummarySeed {
  name?: string;
  quality?: number;
  icon?: string;
  itemLevel?: number;
  reqLevel?: number;
  typeLabel?: string;
  subtypeLabel?: string;
  equipLoc?: string;
  sellCopper?: number;
  marketCopper?: number | null;
}

export interface WowItemTriggerProps {
  itemId: number;
  flavor?: string;
  seed?: WowItemSummarySeed;
  showIcon?: boolean;
  iconSize?: number;
  className?: string;
  children?: ReactNode;
  onResolved?: (detail: CodexItemDetail) => void;
}

export function WowItemTrigger({
  itemId,
  flavor = "forever",
  seed,
  showIcon = false,
  iconSize = 24,
  className = "",
  children,
  onResolved,
}: WowItemTriggerProps) {
  const [hovered, setHovered] = useState(false);
  const [pos, setPos] = useState({ left: 0, top: 0 });
  const [detail, setDetail] = useState<CodexItemDetail | null>(() => {
    const cached = getCachedCodexItemSync(itemId, flavor);
    return cached ?? null;
  });
  const [loading, setLoading] = useState(false);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    const cached = getCachedCodexItemSync(itemId, flavor);
    if (cached !== undefined) {
      setDetail(cached);
    } else if (!seed?.icon || !seed?.name || seed.name.startsWith("Item #")) {
      // Eagerly resolve icon & name when seed is missing them (e.g. inline [item=19019] comment chips or uncached rows)
      void fetchCachedCodexItem(itemId, flavor).then((d) => {
        if (mountedRef.current && d) {
          setDetail(d);
          onResolved?.(d);
        }
      });
    }
    return () => {
      mountedRef.current = false;
    };
  }, [itemId, flavor]);

  function handlePointerEnter(e: MouseEvent) {
    if (typeof window !== "undefined" && window.innerWidth <= 768) return;
    setPos(clampTooltipCoords(e.clientX, e.clientY));
    setHovered(true);
    const cached = getCachedCodexItemSync(itemId, flavor);
    if (cached !== undefined) {
      setDetail(cached);
      return;
    }
    setLoading(true);
    void fetchCachedCodexItem(itemId, flavor).then((d) => {
      if (!mountedRef.current) return;
      setDetail(d);
      setLoading(false);
      if (d) onResolved?.(d);
    });
  }

  function handlePointerMove(e: MouseEvent) {
    if (!hovered) return;
    setPos(clampTooltipCoords(e.clientX, e.clientY));
  }

  function handlePointerLeave() {
    setHovered(false);
  }

  const effName =
    detail?.name ||
    (seed?.name && !seed.name.startsWith("Item #") ? seed.name : null) ||
    seed?.name ||
    `Item #${itemId}`;
  const effQuality = detail?.quality ?? seed?.quality ?? 1;
  const effIcon = detail?.icon || seed?.icon || "";
  const effIlvl = detail?.itemLevel ?? seed?.itemLevel ?? 0;
  const effRlvl = detail?.reqLevel ?? seed?.reqLevel ?? 0;
  const effType = detail?.typeLabel || seed?.typeLabel || "";
  const effSub = detail?.subtypeLabel || seed?.subtypeLabel || "";
  const effEquip = detail?.equipLoc || seed?.equipLoc || "";
  const effSell = detail?.sellCopper ?? seed?.sellCopper ?? 0;
  const effMarket =
    seed?.marketCopper ?? detail?.market?.latestCopper ?? null;
  const qCol = qualityHex(effQuality);
  const slot = equipLocLabel(effEquip);
  const lines = cleanWowTooltipLines(detail?.tooltipLines, effName);

  return (
    <>
      <span
        className={`lf-wow-trigger ${className}`.trim()}
        onMouseEnter={handlePointerEnter}
        onMouseMove={handlePointerMove}
        onMouseLeave={handlePointerLeave}
      >
        {showIcon && (
          <WowIcon icon={effIcon} quality={effQuality} size={iconSize} alt="" />
        )}
        {children ?? (
          <span className="lf-wow-trigger-name" style={{ color: qCol }}>
            {effName}
          </span>
        )}
      </span>

      {hovered &&
        typeof document !== "undefined" &&
        createPortal(
          <div
            className="lf-wow-float-portal"
            style={{ left: `${pos.left}px`, top: `${pos.top}px` }}
          >
            <div className="lf-wow-float-dock">
              <WowIcon icon={effIcon} quality={effQuality} size={40} alt="" />
              <div
                className="lf-wow-tooltip lf-wow-float-box"
                style={{
                  borderColor: `${qCol}88`,
                  boxShadow: `0 18px 44px rgba(0, 0, 0, 0.88), inset 0 0 0 1px ${qCol}24`,
                }}
              >
                <div className="lf-wow-tooltip-head">
                  <div className="lf-wow-tooltip-title" style={{ color: qCol }}>
                    {effName}
                  </div>
                  <div className="lf-wow-tooltip-badges">
                    {effIlvl > 0 && (
                      <span className="lf-wow-ilvl">Item Level {effIlvl}</span>
                    )}
                    {detail?.isCustomForever && <ForeverCustomBadge />}
                    {detail?.crowdsourced && <CrowdsourcedBadge />}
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
                      const isGoldQuote =
                        ln.startsWith('"') && ln.endsWith('"');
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
                    {(slot || effSub || effType) && (
                      <div className="lf-wow-line">
                        <span>{slot || effType}</span>
                        {effSub && effSub !== (slot || effType) && (
                          <span>{effSub}</span>
                        )}
                      </div>
                    )}
                    {effRlvl > 0 && (
                      <div className="lf-wow-line">
                        <span>Requires Level {effRlvl}</span>
                      </div>
                    )}
                    {loading && (
                      <div className="lf-wow-line muted">
                        <span>Loading in-game tooltip…</span>
                      </div>
                    )}
                  </div>
                )}

                {(effSell > 0 || (effMarket && effMarket > 0)) && (
                  <div className="lf-wow-price-footer">
                    {effSell > 0 && (
                      <div className="lf-wow-sell-row">
                        <span>Sell Price:</span>
                        <CopperPrice copper={effSell} />
                      </div>
                    )}
                    {effMarket != null && effMarket > 0 && (
                      <div className="lf-wow-sell-row ah-row">
                        <span>AH Buyout:</span>
                        <CopperPrice copper={effMarket} />
                      </div>
                    )}
                  </div>
                )}
              </div>
            </div>
          </div>,
          document.body,
        )}
    </>
  );
}

export interface WowSpellTriggerProps {
  spellId: number;
  flavor?: string;
  seedName?: string;
  seedIcon?: string;
  showIcon?: boolean;
  iconSize?: number;
  className?: string;
  children?: ReactNode;
}

export function WowSpellTrigger({
  spellId,
  flavor = "forever",
  seedName,
  seedIcon,
  showIcon = false,
  iconSize = 22,
  className = "",
  children,
}: WowSpellTriggerProps) {
  const [hovered, setHovered] = useState(false);
  const [pos, setPos] = useState({ left: 0, top: 0 });
  const [detail, setDetail] = useState<CodexSpellDetail | null>(() => {
    const cached = getCachedCodexSpellSync(spellId, flavor);
    return cached ?? null;
  });
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    const cached = getCachedCodexSpellSync(spellId, flavor);
    if (cached !== undefined) {
      setDetail(cached);
    } else if (!seedIcon || !seedName) {
      void fetchCachedCodexSpell(spellId, flavor).then((d) => {
        if (mountedRef.current && d) setDetail(d);
      });
    }
    return () => {
      mountedRef.current = false;
    };
  }, [spellId, flavor]);

  function handleEnter(e: MouseEvent) {
    if (typeof window !== "undefined" && window.innerWidth <= 768) return;
    setPos(clampTooltipCoords(e.clientX, e.clientY));
    setHovered(true);
    if (getCachedCodexSpellSync(spellId, flavor) === undefined) {
      void fetchCachedCodexSpell(spellId, flavor).then((d) => {
        if (mountedRef.current) setDetail(d);
      });
    }
  }

  const effName = detail?.name || seedName || `Spell #${spellId}`;
  const effIcon = detail?.icon || seedIcon || "";
  const clsCol = detail?.className
    ? wowClassColor(detail.className)
    : "#3fc7eb";

  return (
    <>
      <span
        className={`lf-wow-trigger ${className}`.trim()}
        onMouseEnter={handleEnter}
        onMouseMove={(e) => {
          if (hovered) setPos(clampTooltipCoords(e.clientX, e.clientY));
        }}
        onMouseLeave={() => setHovered(false)}
      >
        {showIcon && (
          <WowIcon icon={effIcon} isSpell size={iconSize} alt="" />
        )}
        {children ?? (
          <span className="lf-wow-trigger-name" style={{ color: "#7ccdff" }}>
            {effName}
          </span>
        )}
      </span>

      {hovered &&
        typeof document !== "undefined" &&
        createPortal(
          <div
            className="lf-wow-float-portal"
            style={{ left: `${pos.left}px`, top: `${pos.top}px` }}
          >
            <div className="lf-wow-float-dock">
              <WowIcon icon={effIcon} isSpell size={40} alt="" />
              <div
                className="lf-wow-tooltip lf-wow-float-box"
                style={{
                  borderColor: `${clsCol}77`,
                  boxShadow: `0 18px 44px rgba(0, 0, 0, 0.88), inset 0 0 0 1px ${clsCol}24`,
                }}
              >
                <div className="lf-wow-tooltip-head">
                  <div
                    className="lf-wow-tooltip-title"
                    style={{ color: "#f2f1ed" }}
                  >
                    {effName}
                    {detail?.rankText && (
                      <span
                        className="meta"
                        style={{ marginLeft: "8px", fontSize: "12px" }}
                      >
                        {detail.rankText}
                      </span>
                    )}
                  </div>
                </div>
                <div className="lf-wow-tooltip-lines">
                  {(detail?.costText || detail?.rangeText) && (
                    <div className="lf-wow-line">
                      <span>{detail.costText || ""}</span>
                      {detail.rangeText && <span>{detail.rangeText}</span>}
                    </div>
                  )}
                  {(detail?.castTimeText || detail?.cooldownText) && (
                    <div className="lf-wow-line">
                      <span>{detail.castTimeText || "Instant"}</span>
                      {detail.cooldownText && (
                        <span>{detail.cooldownText}</span>
                      )}
                    </div>
                  )}
                  {cleanWowTooltipLines(detail?.tooltipLines, effName).map(
                    (ln, idx) => (
                      <div key={idx} className="lf-wow-line effect">
                        <span>{ln}</span>
                      </div>
                    ),
                  )}
                </div>
              </div>
            </div>
          </div>,
          document.body,
        )}
    </>
  );
}
