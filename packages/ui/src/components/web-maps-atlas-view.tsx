import { useEffect, useMemo, useState } from "react";
import { getFlavorInfo } from "../lib/flavors";
import { sharedClient } from "../lib/client";
import type { CodexZoneOverview, CodexZoneSummary } from "../lib/types";
import { qualityHex } from "./ui";
import { WowItemTrigger } from "./wow-tooltip";
import { ZoneMinimap } from "./zone-minimap";

const LEVEL_BANDS: Array<{ id: string; label: string; min: number; max: number }> = [
  { id: "all", label: "All Levels", min: 0, max: 999 },
  { id: "1-20", label: "1–20", min: 1, max: 20 },
  { id: "21-40", label: "21–40", min: 21, max: 40 },
  { id: "41-55", label: "41–55", min: 41, max: 55 },
  { id: "56-60", label: "56–60", min: 56, max: 60 },
];

export interface WebMapsAtlasViewProps {
  flavor: string;
  initialZones: CodexZoneSummary[];
  initialZoneName?: string;
  initialOverview?: CodexZoneOverview | null;
  onSelectEntity: (ent: { kind: "item" | "spell" | "quest" | "npc" | "object"; id: number }) => void;
}

export function WebMapsAtlasView({
  flavor,
  initialZones,
  initialZoneName,
  initialOverview,
  onSelectEntity,
}: WebMapsAtlasViewProps) {
  const flInfo = getFlavorInfo(flavor);
  const [zoneQuery, setZoneQuery] = useState("");
  const [levelBand, setLevelBand] = useState("all");
  const [selectedZone, setSelectedZone] = useState<string>(
    () => initialZoneName || initialOverview?.zoneName || initialZones[0]?.zoneName || "",
  );
  const [overview, setOverview] = useState<CodexZoneOverview | null>(
    () => initialOverview ?? null,
  );
  const [loading, setLoading] = useState(false);
  const [panelTab, setPanelTab] = useState<"rares" | "drops" | "npcs" | "quests" | "objects">("rares");
  const [itemFilter, setItemFilter] = useState("");

  useEffect(() => {
    if (!selectedZone) {
      setOverview(null);
      return;
    }
    if (
      overview &&
      overview.flavor === flavor &&
      overview.zoneName.toLowerCase() === selectedZone.toLowerCase()
    ) {
      return;
    }
    let cancelled = false;
    setLoading(true);
    void sharedClient
      .getCodexZoneOverview(selectedZone, flavor)
      .then((res) => {
        if (!cancelled) setOverview(res);
      })
      .catch(() => {
        if (!cancelled) setOverview(null);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedZone, flavor]);

  const filteredZones = useMemo(() => {
    const q = zoneQuery.trim().toLowerCase();
    const band = LEVEL_BANDS.find((b) => b.id === levelBand) ?? LEVEL_BANDS[0];
    return initialZones.filter((z) => {
      if (q && !z.zoneName.toLowerCase().includes(q)) return false;
      if (band.id !== "all") {
        const zMin = z.minLevel || 0;
        const zMax = z.maxLevel || zMin;
        if (zMax === 0) return false;
        if (zMax < band.min || zMin > band.max) return false;
      }
      return true;
    });
  }, [initialZones, zoneQuery, levelBand]);

  const rareAndBossPins = useMemo(() => {
    const q = itemFilter.trim().toLowerCase();
    return (overview?.pins ?? []).filter((p) => {
      const cat = (p.category || "").toLowerCase();
      const isRare = cat === "rare" || cat === "boss" || cat === "elite";
      if (!isRare) return false;
      if (q && !p.name.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [overview, itemFilter]);

  const filteredDrops = useMemo(() => {
    const q = itemFilter.trim().toLowerCase();
    return (overview?.notableDrops ?? []).filter(
      (it) => !q || it.name.toLowerCase().includes(q),
    );
  }, [overview, itemFilter]);

  const filteredNpcs = useMemo(() => {
    const q = itemFilter.trim().toLowerCase();
    return (overview?.npcs ?? []).filter(
      (n) => !q || n.name.toLowerCase().includes(q),
    );
  }, [overview, itemFilter]);

  const filteredQuests = useMemo(() => {
    const q = itemFilter.trim().toLowerCase();
    return (overview?.quests ?? []).filter(
      (qr) => !q || qr.name.toLowerCase().includes(q),
    );
  }, [overview, itemFilter]);

  const filteredObjects = useMemo(() => {
    const q = itemFilter.trim().toLowerCase();
    return (overview?.objects ?? []).filter(
      (o) => !q || o.name.toLowerCase().includes(q),
    );
  }, [overview, itemFilter]);

  return (
    <div className="lf-atlas-shell">
      <div className="lf-atlas-head">
        <div>
          <span className="lf-guides-kicker">
            {flInfo.label} · Interactive World Atlas
          </span>
          <h1>Zone Maps &amp; Rare Finder</h1>
          <p className="meta">
            Explore observed spawn coordinates, rares, bosses, quests, world
            objects, and notable drops across {initialZones.length} indexed
            zones.
          </p>
        </div>
        <div className="lf-guides-spec-tabs">
          {LEVEL_BANDS.map((b) => (
            <button
              key={b.id}
              type="button"
              className={`lf-guides-class-pill ${levelBand === b.id ? "active" : ""}`}
              onClick={() => setLevelBand(b.id)}
            >
              {b.label}
            </button>
          ))}
        </div>
      </div>

      <div className="lf-atlas-grid">
        {/* Zone Directory */}
        <aside className="lf-section-card lf-atlas-sidebar">
          <input
            type="search"
            className="lf-input"
            placeholder="Filter zones…"
            value={zoneQuery}
            onChange={(e) => setZoneQuery(e.target.value)}
          />
          <div className="lf-atlas-zone-list">
            {filteredZones.length === 0 ? (
              <p className="meta" style={{ padding: "8px 4px" }}>
                No zones match that filter yet.
              </p>
            ) : (
              filteredZones.map((z) => (
                <button
                  key={z.zoneName}
                  type="button"
                  className={`lf-atlas-zone-row ${selectedZone.toLowerCase() === z.zoneName.toLowerCase() ? "active" : ""}`}
                  onClick={() => setSelectedZone(z.zoneName)}
                >
                  <div className="lf-atlas-zone-name">
                    <strong>{z.zoneName}</strong>
                    {z.isCustomForever && (
                      <span className="lf-atlas-custom-pill">Forever</span>
                    )}
                  </div>
                  <div className="meta lf-atlas-zone-meta">
                    <span>
                      {z.minLevel > 0
                        ? z.maxLevel > z.minLevel
                          ? `Lv ${z.minLevel}–${z.maxLevel}`
                          : `Lv ${z.minLevel}`
                        : "—"}
                    </span>
                    <span>
                      {z.npcCount} NPCs · {z.questCount} Q
                    </span>
                  </div>
                </button>
              ))
            )}
          </div>
        </aside>

        {/* Map Canvas + Rare/Drop Finder */}
        <main className="lf-atlas-main">
          {!selectedZone ? (
            <div className="lf-section-card">
              <p className="meta">
                No zone data has been ingested for {flInfo.label} yet. Play with
                LiteForge Companion to populate coordinates and drops.
              </p>
            </div>
          ) : (
            <>
              <div className="lf-section-card">
                <div className="lf-guides-row-head" style={{ marginBottom: 10 }}>
                  <div>
                    <h2 style={{ margin: 0 }}>{selectedZone}</h2>
                    {overview && (
                      <span className="meta">
                        {overview.pins.length} map pins · {overview.npcs.length}{" "}
                        NPCs · {overview.quests.length} quests ·{" "}
                        {overview.notableDrops.length} notable drops
                      </span>
                    )}
                  </div>
                  {loading && <span className="meta">Loading map…</span>}
                </div>
                <ZoneMinimap
                  zoneName={selectedZone}
                  pins={overview?.pins ?? []}
                  showFilterBar
                  onSelectEntity={(ent) =>
                    onSelectEntity({
                      kind: ent.kind,
                      id: ent.id,
                    })
                  }
                />
              </div>

              <div className="lf-section-card">
                <div className="lf-guides-row-head" style={{ marginBottom: 10 }}>
                  <div className="lf-guides-spec-tabs">
                    {(
                      [
                        ["rares", `Rares & Bosses (${rareAndBossPins.length})`],
                        ["drops", `Notable Drops (${overview?.notableDrops.length ?? 0})`],
                        ["npcs", `NPCs (${overview?.npcs.length ?? 0})`],
                        ["quests", `Quests (${overview?.quests.length ?? 0})`],
                        ["objects", `Objects (${overview?.objects.length ?? 0})`],
                      ] as const
                    ).map(([id, label]) => (
                      <button
                        key={id}
                        type="button"
                        className={`lf-mini-btn ${panelTab === id ? "active" : ""}`}
                        onClick={() => setPanelTab(id)}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                  <input
                    type="search"
                    className="lf-input"
                    style={{ maxWidth: 220 }}
                    placeholder="Filter results…"
                    value={itemFilter}
                    onChange={(e) => setItemFilter(e.target.value)}
                  />
                </div>

                {panelTab === "rares" && (
                  rareAndBossPins.length === 0 ? (
                    <p className="meta">No rare or boss spawns recorded in {selectedZone} yet.</p>
                  ) : (
                    <div className="lf-atlas-list-grid">
                      {rareAndBossPins.map((p, idx) => (
                        <button
                          key={`${p.kind}-${p.id}-${idx}`}
                          type="button"
                          className="lf-atlas-item-card"
                          onClick={() =>
                            onSelectEntity({
                              kind: p.kind as "npc" | "object" | "quest",
                              id: p.id,
                            })
                          }
                        >
                          <div className="lf-guides-row-head">
                            <strong>{p.name}</strong>
                            <span className="lf-atlas-custom-pill">
                              {p.category}
                            </span>
                          </div>
                          <span className="meta">
                            ({p.x.toFixed(1)}, {p.y.toFixed(1)})
                            {p.maxLevel > 0 ? ` · Lv ${p.maxLevel}` : p.minLevel > 0 ? ` · Lv ${p.minLevel}` : ""}
                          </span>
                        </button>
                      ))}
                    </div>
                  )
                )}

                {panelTab === "drops" && (
                  filteredDrops.length === 0 ? (
                    <p className="meta">No notable drops recorded in {selectedZone} yet.</p>
                  ) : (
                    <div className="lf-atlas-list-grid">
                      {filteredDrops.map((it) => (
                        <button
                          key={it.id}
                          type="button"
                          className="lf-atlas-item-card"
                          onClick={() => onSelectEntity({ kind: "item", id: it.id })}
                        >
                          <WowItemTrigger
                            flavor={flavor}
                            itemId={it.id}
                            showIcon
                            iconSize={22}
                            seed={{ name: it.name, quality: it.quality, icon: it.icon }}
                          >
                            <strong style={{ color: qualityHex(it.quality) }}>
                              {it.name}
                            </strong>
                          </WowItemTrigger>
                        </button>
                      ))}
                    </div>
                  )
                )}

                {panelTab === "npcs" && (
                  filteredNpcs.length === 0 ? (
                    <p className="meta">No NPCs recorded in {selectedZone} yet.</p>
                  ) : (
                    <div className="lf-atlas-list-grid">
                      {filteredNpcs.slice(0, 60).map((n) => (
                        <button
                          key={n.id}
                          type="button"
                          className="lf-atlas-item-card"
                          onClick={() => onSelectEntity({ kind: "npc", id: n.id })}
                        >
                          <strong>{n.name}</strong>
                          <span className="meta">
                            {n.minLevel > 0 ? `Lv ${n.minLevel}` : "—"}
                            {n.subName ? ` · ${n.subName}` : ""}
                          </span>
                        </button>
                      ))}
                    </div>
                  )
                )}

                {panelTab === "quests" && (
                  filteredQuests.length === 0 ? (
                    <p className="meta">No quests recorded in {selectedZone} yet.</p>
                  ) : (
                    <div className="lf-atlas-list-grid">
                      {filteredQuests.slice(0, 60).map((q) => (
                        <button
                          key={q.id}
                          type="button"
                          className="lf-atlas-item-card"
                          onClick={() => onSelectEntity({ kind: "quest", id: q.id })}
                        >
                          <strong>{q.name}</strong>
                          <span className="meta">
                            Lv {q.questLevel || q.reqLevel || "?"}
                          </span>
                        </button>
                      ))}
                    </div>
                  )
                )}

                {panelTab === "objects" && (
                  filteredObjects.length === 0 ? (
                    <p className="meta">No objects recorded in {selectedZone} yet.</p>
                  ) : (
                    <div className="lf-atlas-list-grid">
                      {filteredObjects.slice(0, 60).map((o) => (
                        <button
                          key={o.id}
                          type="button"
                          className="lf-atlas-item-card"
                          onClick={() => onSelectEntity({ kind: "object", id: o.id })}
                        >
                          <strong>{o.name}</strong>
                          <span className="meta">
                            {o.x > 0 && o.y > 0
                              ? `(${o.x.toFixed(1)}, ${o.y.toFixed(1)})`
                              : o.objectType || "Object"}
                          </span>
                        </button>
                      ))}
                    </div>
                  )
                )}
              </div>
            </>
          )}
        </main>
      </div>
    </div>
  );
}
