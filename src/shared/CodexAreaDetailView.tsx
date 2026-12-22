import { useMemo, useState, type MouseEvent } from "react";
import { CodexCommentsSection, hashZoneEntityId } from "./CodexComments";
import { CodexGraphTabs } from "./CodexGraphTabs";
import { buildCodexPath } from "./flavors";
import { resolveRelatedGuides } from "./guideLinks";
import type { CodexAreaDetail, SharedAuthUser } from "./types";
import { ZoneMinimap } from "./ZoneMinimap";

type AreaTab = "npcs" | "objects" | "quests" | "subzones";

export function CodexAreaDetailView(props: {
  area: CodexAreaDetail;
  authUser?: SharedAuthUser | null;
  onRequestLogin?: (afterLogin?: () => void) => void;
  onSelectEntity: (ent: {
    kind: "item" | "spell" | "quest" | "npc" | "object" | "area";
    id: number;
  }) => void;
  notify: (msg: string, isErr?: boolean) => void;
}) {
  const { area } = props;
  const [filter, setFilter] = useState("");
  const defaultTab: AreaTab =
    area.npcs.length > 0
      ? "npcs"
      : area.objects.length > 0
        ? "objects"
        : area.quests.length > 0
          ? "quests"
          : "subzones";
  const [activeTab, setActiveTab] = useState<AreaTab>(defaultTab);

  const q = filter.trim().toLowerCase();
  const filteredNpcs = useMemo(
    () => area.npcs.filter((n) => !q || n.name.toLowerCase().includes(q)),
    [area.npcs, q],
  );
  const filteredObjects = useMemo(
    () => area.objects.filter((o) => !q || o.name.toLowerCase().includes(q)),
    [area.objects, q],
  );
  const filteredQuests = useMemo(
    () => area.quests.filter((qr) => !q || qr.name.toLowerCase().includes(q)),
    [area.quests, q],
  );
  const filteredSubzones = useMemo(
    () => area.subZones.filter((s) => !q || s.name.toLowerCase().includes(q)),
    [area.subZones, q],
  );
  const relatedGuides = useMemo(
    () =>
      resolveRelatedGuides({
        flavor: area.flavor,
        kind: "area",
        id: area.id,
        name: area.name,
        zoneNames: [area.name, area.parentName].filter(Boolean),
      }),
    [area.flavor, area.id, area.name, area.parentName],
  );

  const handleNav = (
    e: MouseEvent<HTMLAnchorElement>,
    kind: "npc" | "object" | "quest" | "area",
    id: number,
  ) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) {
      return;
    }
    e.preventDefault();
    props.onSelectEntity({ kind, id });
  };

  return (
    <div className="lf-entity-grid">
      <div className="lf-entity-main">
        {/* Header Card */}
        <div className="lf-section-card">
          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: 8,
              flexWrap: "wrap",
            }}
          >
            <h2 style={{ margin: 0 }}>{area.name}</h2>
            <span className="lf-codex-chip neutral">ZONE / AREA</span>
            {area.explorationLevel > 0 && (
              <span className="meta">Level {area.explorationLevel}</span>
            )}
          </div>
          <div className="lf-quest-meta-row" style={{ marginTop: 6 }}>
            <span>Area #{area.id}</span>
            {area.parentAreaId > 0 && area.parentName && (
              <span>
                Part of{" "}
                <a
                  href={buildCodexPath(area.flavor, {
                    kind: "area",
                    id: area.parentAreaId,
                  })}
                  className="lf-text-link"
                  onClick={(e) => handleNav(e, "area", area.parentAreaId)}
                >
                  <strong>{area.parentName}</strong>
                </a>
              </span>
            )}
            <span>
              {area.npcs.length} NPCs · {area.objects.length} Objects &amp; Herbs ·{" "}
              {area.quests.length} Quests
            </span>
          </div>
        </div>

        {/* Interactive Zone / Dungeon Map */}
        <div className="lf-section-card" style={{ marginTop: 12 }}>
          <ZoneMinimap
            zoneName={area.name}
            pins={area.pins}
            showFilterBar={true}
            onSelectEntity={(ent) => props.onSelectEntity(ent)}
            onCopyWay={(msg) => props.notify(msg)}
          />
        </div>

        {/* Entities in this Zone / Dungeon */}
        <div className="lf-section-card" style={{ marginTop: 12 }}>
          <div
            className="lf-guides-row-head"
            style={{ marginBottom: 10, flexWrap: "wrap", gap: 8 }}
          >
            <div className="lf-guides-spec-tabs" role="tablist">
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "npcs"}
                className={`lf-mini-btn ${activeTab === "npcs" ? "active" : ""}`}
                onClick={() => setActiveTab("npcs")}
              >
                NPCs &amp; Bosses ({area.npcs.length})
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "objects"}
                className={`lf-mini-btn ${activeTab === "objects" ? "active" : ""}`}
                onClick={() => setActiveTab("objects")}
              >
                Herbs &amp; Objects ({area.objects.length})
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "quests"}
                className={`lf-mini-btn ${activeTab === "quests" ? "active" : ""}`}
                onClick={() => setActiveTab("quests")}
              >
                Quests ({area.quests.length})
              </button>
              {area.subZones.length > 0 && (
                <button
                  type="button"
                  role="tab"
                  aria-selected={activeTab === "subzones"}
                  className={`lf-mini-btn ${activeTab === "subzones" ? "active" : ""}`}
                  onClick={() => setActiveTab("subzones")}
                >
                  Sub-Zones ({area.subZones.length})
                </button>
              )}
            </div>

            <input
              type="search"
              className="lf-input"
              aria-label={`Filter entries in ${area.name}`}
              placeholder={`Filter in ${area.name}…`}
              value={filter}
              onChange={(e) => setFilter(e.currentTarget.value)}
              style={{ width: 200, padding: "5px 10px", fontSize: "0.84rem" }}
            />
          </div>

          {activeTab === "npcs" ? (
            filteredNpcs.length === 0 ? (
              <p className="meta" style={{ margin: 0 }}>
                No NPCs indexed in {area.name} yet.
              </p>
            ) : (
              <table className="lf-data-table">
                <thead>
                  <tr>
                    <th>NPC</th>
                    <th>Sub-Zone</th>
                    <th>Level</th>
                    <th style={{ textAlign: "right" }}>Coords</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredNpcs.map((n) => (
                    <tr key={n.id}>
                      <td>
                        <a
                          href={buildCodexPath(area.flavor, {
                            kind: "npc",
                            id: n.id,
                          })}
                          className="lf-text-link"
                          onClick={(e) => handleNav(e, "npc", n.id)}
                        >
                          <strong>{n.name}</strong>
                        </a>
                        {n.rank >= 3 ? (
                          <span className="lf-codex-chip boss">Boss</span>
                        ) : n.rank === 1 ? (
                          <span className="lf-codex-chip elite">Elite</span>
                        ) : n.rank === 2 || n.rank === 4 ? (
                          <span className="lf-codex-chip rare">Rare</span>
                        ) : null}
                        {n.subName && (
                          <div className="meta">&lt;{n.subName}&gt;</div>
                        )}
                      </td>
                      <td className="meta">{n.zoneName || area.name}</td>
                      <td className="meta">
                        {n.maxLevel > 0
                          ? n.minLevel > 0 && n.minLevel !== n.maxLevel
                            ? `${n.minLevel}–${n.maxLevel}`
                            : n.maxLevel
                          : "—"}
                      </td>
                      <td style={{ textAlign: "right" }} className="meta">
                        {n.x > 0 && n.y > 0
                          ? `${n.x.toFixed(1)}, ${n.y.toFixed(1)}`
                          : "—"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )
          ) : activeTab === "objects" ? (
            filteredObjects.length === 0 ? (
              <p className="meta" style={{ margin: 0 }}>
                No herbs, veins, or objects indexed in {area.name} yet.
              </p>
            ) : (
              <table className="lf-data-table">
                <thead>
                  <tr>
                    <th>Object / Herb / Node</th>
                    <th>Type</th>
                    <th style={{ textAlign: "right" }}>Coords</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredObjects.map((o) => (
                    <tr key={o.id}>
                      <td>
                        <a
                          href={buildCodexPath(area.flavor, {
                            kind: "object",
                            id: o.id,
                          })}
                          className="lf-text-link"
                          onClick={(e) => handleNav(e, "object", o.id)}
                        >
                          <strong>{o.name}</strong>
                        </a>
                      </td>
                      <td>
                        {o.objectType ? (
                          <span className="lf-codex-chip neutral">
                            {o.objectType}
                          </span>
                        ) : (
                          <span className="meta">Object</span>
                        )}
                      </td>
                      <td style={{ textAlign: "right" }} className="meta">
                        {o.x > 0 && o.y > 0
                          ? `${o.x.toFixed(1)}, ${o.y.toFixed(1)}`
                          : "—"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )
          ) : activeTab === "quests" ? (
            filteredQuests.length === 0 ? (
              <p className="meta" style={{ margin: 0 }}>
                No quests indexed in {area.name} yet.
              </p>
            ) : (
              <table className="lf-data-table">
                <thead>
                  <tr>
                    <th>Quest</th>
                    <th>Zone</th>
                    <th style={{ textAlign: "right" }}>Level</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredQuests.map((qr) => (
                    <tr key={qr.id}>
                      <td>
                        <a
                          href={buildCodexPath(area.flavor, {
                            kind: "quest",
                            id: qr.id,
                          })}
                          className="lf-text-link"
                          onClick={(e) => handleNav(e, "quest", qr.id)}
                        >
                          <strong>{qr.name}</strong>
                        </a>
                      </td>
                      <td className="meta">{qr.zoneName || area.name}</td>
                      <td style={{ textAlign: "right" }} className="meta">
                        {qr.maxLevel > 0 ? `Lv ${qr.maxLevel}` : "—"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )
          ) : (
            <div className="lf-crafter-grid">
              {filteredSubzones.map((s) => (
                <a
                  key={s.id}
                  href={buildCodexPath(area.flavor, { kind: "area", id: s.id })}
                  className="lf-crafter-card"
                  style={{ textDecoration: "none" }}
                  onClick={(e) => handleNav(e, "area", s.id)}
                >
                  <div className="lf-crafter-card-top">
                    <strong>{s.name}</strong>
                    {s.explorationLevel > 0 && (
                      <span className="lf-crafter-skill">
                        Lv {s.explorationLevel}
                      </span>
                    )}
                  </div>
                </a>
              ))}
            </div>
          )}
        </div>

        <CodexGraphTabs
          flavor={area.flavor}
          kind="area"
          id={area.id}
          onSelectEntity={(ent) => props.onSelectEntity(ent)}
        />

        <CodexCommentsSection
          flavor={area.flavor}
          kind="zone"
          entityId={hashZoneEntityId(area.name)}
          entityName={area.name}
          authUser={props.authUser}
          onRequestLogin={props.onRequestLogin}
          onSelectEntity={(ent) => props.onSelectEntity(ent)}
          notify={props.notify}
        />
      </div>

      {/* Right Sidebar: Related Guides, Quick Facts & Sub-zones */}
      <div className="lf-entity-side">
        {relatedGuides.length > 0 && (
          <div className="lf-section-card">
            <h4>Guides</h4>
            <div className="lf-link-stack">
              {relatedGuides.map((g) => (
                <a
                  key={g.id}
                  href={g.href}
                  className="lf-link-row"
                  style={{ textDecoration: "none" }}
                >
                  <div>
                    <div style={{ fontWeight: 600 }}>{g.title}</div>
                    <div className="meta" style={{ fontSize: "0.76rem" }}>
                      {g.subtitle}
                    </div>
                  </div>
                  <span className="meta">→</span>
                </a>
              ))}
            </div>
          </div>
        )}

        <div className="lf-section-card">
          <h4>Quick Facts</h4>
          <div
            style={{
              display: "flex",
              flexDirection: "column",
              gap: 6,
              fontSize: "0.86rem",
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
              <span className="meta">Area ID</span>
              <span style={{ fontFamily: "monospace" }}>#{area.id}</span>
            </div>
            {area.explorationLevel > 0 && (
              <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                <span className="meta">Level</span>
                <strong>{area.explorationLevel}</strong>
              </div>
            )}
            <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
              <span className="meta">Map Pins</span>
              <strong>{area.pins.length}</strong>
            </div>
            <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
              <span className="meta">NPCs / Bosses</span>
              <strong>{area.npcs.length}</strong>
            </div>
            <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
              <span className="meta">Herbs &amp; Objects</span>
              <strong>{area.objects.length}</strong>
            </div>
            <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
              <span className="meta">Quests</span>
              <strong>{area.quests.length}</strong>
            </div>
          </div>
        </div>

        {area.subZones.length > 0 && (
          <div className="lf-section-card">
            <h4>Sub-Zones ({area.subZones.length})</h4>
            <div className="lf-link-stack">
              {area.subZones.slice(0, 15).map((s) => (
                <a
                  key={s.id}
                  href={buildCodexPath(area.flavor, { kind: "area", id: s.id })}
                  className="lf-link-row"
                  style={{ textDecoration: "none" }}
                  onClick={(e) => handleNav(e, "area", s.id)}
                >
                  <span>{s.name}</span>
                  {s.explorationLevel > 0 && (
                    <span className="meta">Lv {s.explorationLevel}</span>
                  )}
                </a>
              ))}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
