import { useEffect, useMemo, useState } from "react";
import { loadWebAuthSession, sharedClient } from "../lib/client";
import type { ArmoryCharacterDetail, ArmoryEquippedItem, SharedAuthUser } from "../lib/types";
import { qualityHex, wowClassColor } from "./ui";

const EQUIP_LOC_TO_SLOTS: Record<string, number[]> = {
  INVTYPE_HEAD: [1],
  INVTYPE_NECK: [2],
  INVTYPE_SHOULDER: [3],
  INVTYPE_CLOAK: [15],
  INVTYPE_CHEST: [5],
  INVTYPE_ROBE: [5],
  INVTYPE_WRIST: [9],
  INVTYPE_HAND: [10],
  INVTYPE_WAIST: [6],
  INVTYPE_LEGS: [7],
  INVTYPE_FEET: [8],
  INVTYPE_FINGER: [11, 12],
  INVTYPE_TRINKET: [13, 14],
  INVTYPE_WEAPON: [16, 17],
  INVTYPE_2HWEAPON: [16],
  INVTYPE_WEAPONMAINHAND: [16],
  INVTYPE_WEAPONOFFHAND: [17],
  INVTYPE_SHIELD: [17],
  INVTYPE_HOLDABLE: [17],
  INVTYPE_RANGED: [18],
  INVTYPE_RANGEDRIGHT: [18],
  INVTYPE_THROWN: [18],
  INVTYPE_RELIC: [18],
};

function parseStatMap(lines?: string[]): Record<string, number> {
  const out: Record<string, number> = {};
  if (!lines) return out;
  for (const raw of lines) {
    const clean = raw.replace(/\s+/g, " ").trim();
    const m = clean.match(/^\+(\d+)\s+(Strength|Agility|Stamina|Intellect|Spirit|Armor|Attack Power|Spell Power|Healing|Defense|Crit|Hit)$/i);
    if (m) {
      const val = Number(m[1]);
      const key = m[2].replace(/\b\w/g, (c) => c.toUpperCase());
      out[key] = (out[key] || 0) + val;
    }
  }
  return out;
}

export interface CodexUpgradeCardProps {
  flavor: string;
  itemId: number;
  itemName: string;
  itemLevel: number;
  equipLoc?: string;
  tooltipLines?: string[];
  authUser?: SharedAuthUser | null;
  onCopyWish?: (msg: string) => void;
}

export function CodexUpgradeCard(props: CodexUpgradeCardProps) {
  const slots = useMemo(() => {
    const key = (props.equipLoc || "").trim().toUpperCase();
    return EQUIP_LOC_TO_SLOTS[key] || [];
  }, [props.equipLoc]);

  const [chars, setChars] = useState<ArmoryCharacterDetail[]>([]);
  const [loaded, setLoaded] = useState(false);

  useEffect(() => {
    const isSignedIn =
      props.authUser !== undefined
        ? Boolean(props.authUser)
        : Boolean(loadWebAuthSession()?.user);
    if (slots.length === 0 || !isSignedIn) {
      setChars([]);
      setLoaded(true);
      return;
    }
    let cancelled = false;
    void sharedClient
      .getMyArmoryCharacters()
      .then(async (res) => {
        if (cancelled) return;
        const matching = (res.characters || [])
          .filter((c) => !props.flavor || c.flavor === props.flavor)
          .slice(0, 6);
        const details = await Promise.all(
          matching.map((c) =>
            sharedClient
              .getArmoryCharacter(c.realmSlug || c.realm, c.name, c.flavor)
              .catch(() => null),
          ),
        );
        if (!cancelled) {
          setChars(details.filter((d): d is ArmoryCharacterDetail => Boolean(d)));
          setLoaded(true);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setChars([]);
          setLoaded(true);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [props.flavor, slots.length, props.authUser?.id]);

  const candidateStats = useMemo(
    () => parseStatMap(props.tooltipLines),
    [props.tooltipLines],
  );

  if (slots.length === 0 || !loaded || chars.length === 0) return null;

  return (
    <div className="lf-section-card" style={{ marginTop: 12 }}>
      <div className="lf-guides-row-head" style={{ marginBottom: 8 }}>
        <h3 style={{ margin: 0 }}>Upgrade for My Characters</h3>
        <button
          type="button"
          className="lf-mini-btn"
          onClick={() => {
            const text = `${props.itemName} (Item #${props.itemId})`;
            if (typeof navigator !== "undefined" && navigator.clipboard) {
              void navigator.clipboard.writeText(text);
            }
            props.onCopyWish?.(`Copied ${props.itemName} for soft-reserve / wishlist`);
          }}
        >
          Copy for Soft-Reserve
        </button>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        {chars.map((ch) => {
          const equippedCandidates: ArmoryEquippedItem[] = slots
            .map((sl) => ch.equipment.find((e) => e.slot === sl))
            .filter((e): e is ArmoryEquippedItem => Boolean(e));
          // Pick the weakest equipped candidate when comparing dual-slot rings/trinkets
          equippedCandidates.sort((a, b) => (a.itemLevel || 0) - (b.itemLevel || 0));
          const current = equippedCandidates[0] || null;
          const isSameItem = current?.itemId === props.itemId;
          const ilvlDiff =
            props.itemLevel > 0 && current
              ? props.itemLevel - (current.itemLevel || 0)
              : props.itemLevel > 0
                ? props.itemLevel
                : 0;
          const verdict = isSameItem
            ? "Equipped"
            : !current
              ? "Empty Slot"
              : ilvlDiff > 0
                ? `+${ilvlDiff} ilvl`
                : ilvlDiff < 0
                  ? `${ilvlDiff} ilvl`
                  : "Even ilvl";
          const verdictColor = isSameItem
            ? "#94a3b8"
            : !current || ilvlDiff > 0
              ? "#4ade80"
              : ilvlDiff < 0
                ? "#f87171"
                : "#fbbf24";

          const currentStats = parseStatMap(current?.tooltipLines);
          const statKeys = Array.from(
            new Set([...Object.keys(candidateStats), ...Object.keys(currentStats)]),
          );
          const deltas = statKeys
            .map((k) => ({ key: k, diff: (candidateStats[k] || 0) - (currentStats[k] || 0) }))
            .filter((d) => d.diff !== 0)
            .slice(0, 4);

          return (
            <div
              key={`${ch.realm}:${ch.name}`}
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                gap: 10,
                padding: "8px 10px",
                borderRadius: 8,
                background: "rgba(15, 23, 42, 0.55)",
                border: "1px solid var(--border)",
                flexWrap: "wrap",
              }}
            >
              <div style={{ minWidth: 0 }}>
                <strong style={{ color: wowClassColor(ch.className) }}>
                  {ch.name}
                </strong>{" "}
                <span className="meta">
                  Lv {ch.level} {ch.specName || ch.className}
                </span>
                {current ? (
                  <div className="meta" style={{ fontSize: "0.82rem", marginTop: 2 }}>
                    vs.{" "}
                    <span style={{ color: qualityHex(current.quality) }}>
                      {current.name}
                    </span>{" "}
                    (iLvl {current.itemLevel || "?"})
                  </div>
                ) : (
                  <div className="meta" style={{ fontSize: "0.82rem", marginTop: 2 }}>
                    No item currently equipped in this slot
                  </div>
                )}
              </div>
              <div style={{ textAlign: "right" }}>
                <span
                  style={{
                    fontWeight: 700,
                    fontSize: "0.86rem",
                    color: verdictColor,
                  }}
                >
                  {verdict}
                </span>
                {deltas.length > 0 && !isSameItem && (
                  <div className="meta" style={{ fontSize: "0.78rem", marginTop: 2 }}>
                    {deltas.map((d) => (
                      <span
                        key={d.key}
                        style={{
                          marginLeft: 6,
                          color: d.diff > 0 ? "#86efac" : "#fca5a5",
                        }}
                      >
                        {d.diff > 0 ? `+${d.diff}` : d.diff} {d.key}
                      </span>
                    ))}
                  </div>
                )}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
