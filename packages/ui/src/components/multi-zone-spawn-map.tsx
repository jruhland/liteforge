import { useEffect, useMemo, useState, type MouseEvent } from "react";
import { resolveApiBase } from "../lib/client";
import { buildCodexPath } from "../lib/flavors";
import type { CodexZoneMapPin } from "../lib/types";
import { ZoneMinimap } from "./zone-minimap";

export interface ZoneSpawnGroup {
  zoneName: string;
  areaId?: number | null;
  pins: CodexZoneMapPin[];
}

export interface MultiZoneSpawnMapProps {
  flavor: string;
  kind: "item" | "object" | "npc";
  id: number;
  entityName: string;
  /** Optional local fallback pins grouped by zoneName (merged with Postgres spawns). */
  fallbackPinsByZone?: Record<string, CodexZoneMapPin[]>;
  title?: string;
  onSelectEntity?: (ent: {
    kind: "item" | "spell" | "quest" | "npc" | "object" | "area";
    id: number;
  }) => void;
  onCopyWay?: (msg: string) => void;
}

export function MultiZoneSpawnMap(props: MultiZoneSpawnMapProps) {
  const [remoteZones, setRemoteZones] = useState<ZoneSpawnGroup[]>([]);
  const [selectedZoneName, setSelectedZoneName] = useState<string>("");

  useEffect(() => {
    if (!props.id || props.id <= 0) {
      setRemoteZones([]);
      return;
    }
    let cancelled = false;
    void fetch(
      `${resolveApiBase()}/api/v1/db/spawns/${encodeURIComponent(props.kind)}/${props.id}?flavor=${encodeURIComponent(props.flavor)}`,
    )
      .then((r) => (r.ok ? r.json() : null))
      .then((d: { zones?: ZoneSpawnGroup[] } | null) => {
        if (!cancelled && Array.isArray(d?.zones)) {
          setRemoteZones(d!.zones);
        }
      })
      .catch(() => {
        if (!cancelled) setRemoteZones([]);
      });
    return () => {
      cancelled = true;
    };
  }, [props.flavor, props.kind, props.id]);

  const zones = useMemo<ZoneSpawnGroup[]>(() => {
    const map = new Map<string, ZoneSpawnGroup>();
    const addPin = (zoneName: string, pin: CodexZoneMapPin, areaId?: number | null) => {
      const clean = (zoneName || "").trim();
      if (!clean || !(pin.x > 0 && pin.y > 0)) return;
      const key = clean.toLowerCase();
      let g = map.get(key);
      if (!g) {
        g = { zoneName: clean, areaId: areaId ?? null, pins: [] };
        map.set(key, g);
      } else if (!g.areaId && areaId) {
        g.areaId = areaId;
      }
      const dup = g.pins.some(
        (p) =>
          p.kind === pin.kind &&
          p.id === pin.id &&
          Math.abs(p.x - pin.x) < 0.25 &&
          Math.abs(p.y - pin.y) < 0.25,
      );
      if (!dup) g.pins.push(pin);
    };

    for (const rz of remoteZones) {
      for (const pin of rz.pins || []) {
        addPin(rz.zoneName, pin, rz.areaId);
      }
    }
    if (props.fallbackPinsByZone) {
      for (const [zName, pins] of Object.entries(props.fallbackPinsByZone)) {
        for (const pin of pins) {
          addPin(zName, pin);
        }
      }
    }

    return Array.from(map.values()).sort(
      (a, b) =>
        b.pins.length - a.pins.length || a.zoneName.localeCompare(b.zoneName),
    );
  }, [remoteZones, props.fallbackPinsByZone]);

  const currentZone =
    zones.find((z) => z.zoneName === selectedZoneName) ?? zones[0] ?? null;

  if (!currentZone) return null;

  const handleAreaLinkClick = (
    e: MouseEvent<HTMLAnchorElement>,
    areaId: number,
  ) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) {
      return;
    }
    if (props.onSelectEntity) {
      e.preventDefault();
      props.onSelectEntity({ kind: "area", id: areaId });
    }
  };

  return (
    <div className="lf-section-card" style={{ marginTop: 12 }}>
      <div
        className="lf-guides-row-head"
        style={{ marginBottom: 10, flexWrap: "wrap", gap: 8 }}
      >
        <div>
          <h3 style={{ margin: 0 }}>
            {props.title ??
              (props.kind === "item"
                ? `Where to Find ${props.entityName}`
                : `${props.entityName} Locations`)}
          </h3>
          <span className="meta" style={{ fontSize: "0.82rem" }}>
            {zones.length === 1
              ? `Found in ${zones[0].zoneName} (${zones[0].pins.length} ${zones[0].pins.length === 1 ? "location" : "locations"})`
              : `Found across ${zones.length} zones — pick a map below`}
          </span>
        </div>

        {currentZone.areaId ? (
          <a
            href={buildCodexPath(props.flavor, {
              kind: "area",
              id: currentZone.areaId,
            })}
            className="lf-mini-btn"
            style={{ textDecoration: "none" }}
            onClick={(e) => handleAreaLinkClick(e, currentZone.areaId!)}
          >
            Open {currentZone.zoneName} Zone →
          </a>
        ) : null}
      </div>

      {zones.length > 1 && (
        <div
          className="lf-guides-spec-tabs"
          style={{ flexWrap: "wrap", marginBottom: 10 }}
          role="tablist"
          aria-label="Spawn zone maps"
        >
          {zones.map((z) => (
            <button
              key={z.zoneName}
              type="button"
              role="tab"
              aria-selected={currentZone.zoneName === z.zoneName}
              className={`lf-mini-btn ${currentZone.zoneName === z.zoneName ? "active" : ""}`}
              onClick={() => setSelectedZoneName(z.zoneName)}
            >
              {z.zoneName} ({z.pins.length})
            </button>
          ))}
        </div>
      )}

      <ZoneMinimap
        zoneName={currentZone.zoneName}
        pins={currentZone.pins}
        showFilterBar={currentZone.pins.length > 6}
        onSelectEntity={(ent) => props.onSelectEntity?.(ent)}
        onCopyWay={props.onCopyWay}
      />
    </div>
  );
}
