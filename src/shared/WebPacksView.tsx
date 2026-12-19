import { useEffect, useState } from "react";
import {
  DownloadIcon,
  PackageIcon,
  RefreshIcon,
  SearchIcon,
  ShieldIcon,
} from "../icons";
import { sharedClient } from "./client";
import { getFlavorInfo, normalizeGameFlavor } from "./flavors";
import type {
  LiteForgeGuild,
  SharedAuthUser,
  WebCommunityPackSummary,
} from "./types";
import { FactionBadge } from "./ui";

export function WebPacksView(props: {
  activeFlavor?: string;
  authUser?: SharedAuthUser | null;
  initialPacks?: WebCommunityPackSummary[];
  onOpenGuildsModal?: () => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}) {
  const [kind, setKind] = useState<string>("all");
  const [scope, setScope] = useState<"public" | "guild" | "mine">("public");
  const [guilds, setGuilds] = useState<LiteForgeGuild[]>([]);
  const [selectedGuildId, setSelectedGuildId] = useState<number | null>(null);
  const flavor = normalizeGameFlavor(props.activeFlavor || "forever");
  const [showAllFlavors, setShowAllFlavors] = useState(false);
  const [query, setQuery] = useState<string>("");
  const [packs, setPacks] = useState<WebCommunityPackSummary[]>(
    () => props.initialPacks ?? [],
  );
  const [loading, setLoading] = useState(!props.initialPacks);

  useEffect(() => {
    setShowAllFlavors(false);
  }, [flavor]);

  useEffect(() => {
    if (!props.authUser) {
      setGuilds([]);
      return;
    }
    void sharedClient
      .listMyGuilds()
      .then(setGuilds)
      .catch(() => {});
  }, [props.authUser?.id]);

  useEffect(() => {
    if (
      props.initialPacks &&
      scope === "public" &&
      kind === "all" &&
      !showAllFlavors &&
      query === ""
    ) {
      setPacks(props.initialPacks);
      setLoading(false);
      return;
    }
    let cancelled = false;
    setLoading(true);
    const t = setTimeout(() => {
      void sharedClient
        .listCommunityPacks({
          kind,
          flavor: showAllFlavors ? "all" : flavor,
          q: query,
          scope,
          guildId: scope === "guild" ? selectedGuildId : null,
          sort: "popular",
        })
        .then((res) => {
          if (!cancelled) setPacks(res.packs);
        })
        .catch((err) => {
          if (!cancelled) props.showToast?.(String(err), true);
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 120);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [kind, scope, selectedGuildId, flavor, showAllFlavors, query, props.initialPacks]);

  async function handleDownloadJson(p: WebCommunityPackSummary) {
    try {
      const detail = await sharedClient.getCommunityPackDetail(p.id);
      const blob = new Blob([JSON.stringify(detail.payload, null, 2)], {
        type: "application/json",
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${p.slug || p.id}.json`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 4000);
      props.showToast?.(`Downloaded ${p.name} JSON pack.`);
    } catch (err) {
      props.showToast?.(String(err), true);
    }
  }

  return (
    <div className="lf-codex-wrap">
      <div className="stage-header has-tabs">
        <div className="stage-title-row">
          <div>
            <h2 style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <PackageIcon />
              <span>Leveling Routes &amp; Addon Packs</span>
              <span className="lf-codex-chip forever">
                {showAllFlavors ? "All Releases" : getFlavorInfo(flavor).label}
              </span>
            </h2>
            <p className="stage-sub">
              Public community packs, private personal backups, and mandatory
              guild raid stacks.
            </p>
          </div>
          <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
            {props.onOpenGuildsModal && (
              <button
                type="button"
                className="lf-mini-btn"
                onClick={props.onOpenGuildsModal}
              >
                <ShieldIcon />
                <span>My Guilds</span>
              </button>
            )}
            <button
              type="button"
              className="lf-mini-btn"
              onClick={() => setShowAllFlavors((v) => !v)}
            >
              {showAllFlavors
                ? `Filter: ${getFlavorInfo(flavor).shortLabel}`
                : "Show All Releases"}
            </button>
          </div>
        </div>

        <div className="lf-codex-toolbar">
          <div className="lf-kind-pills">
            <button
              type="button"
              className={scope === "public" ? "active" : ""}
              onClick={() => setScope("public")}
            >
              Public
            </button>
            <button
              type="button"
              className={scope === "guild" ? "active" : ""}
              onClick={() => {
                if (!props.authUser) {
                  props.showToast?.("Sign in with Battle.net to view Guild packs.", true);
                  return;
                }
                setScope("guild");
              }}
            >
              Guild Packs
            </button>
            <button
              type="button"
              className={scope === "mine" ? "active" : ""}
              onClick={() => {
                if (!props.authUser) {
                  props.showToast?.("Sign in with Battle.net to view your packs.", true);
                  return;
                }
                setScope("mine");
              }}
            >
              My Packs
            </button>
          </div>

          {scope === "guild" && guilds.length > 1 && (
            <select
              className="lf-select"
              value={selectedGuildId ? String(selectedGuildId) : ""}
              onChange={(e) =>
                setSelectedGuildId(
                  e.currentTarget.value ? Number(e.currentTarget.value) : null,
                )
              }
            >
              <option value="">All My Guilds</option>
              {guilds.map((g) => (
                <option key={g.id} value={String(g.id)}>
                  &lt;{g.name}&gt;
                </option>
              ))}
            </select>
          )}

          <div className="lf-kind-pills">
            <button
              type="button"
              className={kind === "all" ? "active" : ""}
              onClick={() => setKind("all")}
            >
              All Types
            </button>
            <button
              type="button"
              className={kind === "leveling" ? "active" : ""}
              onClick={() => setKind("leveling")}
            >
              Leveling Guides
            </button>
            <button
              type="button"
              className={kind === "addon" ? "active" : ""}
              onClick={() => setKind("addon")}
            >
              Addon Stacks
            </button>
          </div>

          <div className="search-box" style={{ flex: 1, minWidth: "220px" }}>
            <SearchIcon />
            <input
              type="text"
              placeholder="Search packs by name, class, raid, or author..."
              value={query}
              onChange={(e) => setQuery(e.currentTarget.value)}
            />
          </div>
        </div>
      </div>

      <div className="stage-body lf-codex-body">
        {loading ? (
          <div className="empty-state">
            <RefreshIcon />
            <p>Loading packs...</p>
          </div>
        ) : packs.length === 0 ? (
          <div className="empty-state">
            <PackageIcon />
            <p>
              {scope === "guild"
                ? "No guild packs shared with your guild yet."
                : scope === "mine"
                  ? "You haven’t published any packs yet."
                  : "No packs match your current filter."}
            </p>
          </div>
        ) : (
          <div className="lf-zone-grid">
            {packs.map((p) => (
              <div
                key={p.id}
                className="lf-zone-card"
                style={{
                  display: "flex",
                  flexDirection: "column",
                  justifyContent: "space-between",
                  gap: "10px",
                }}
              >
                <div>
                  <div
                    className="lf-zone-card-top"
                    style={{ marginBottom: "6px", flexWrap: "wrap", gap: "4px" }}
                  >
                    <span className="lf-codex-chip">
                      {p.kind === "addon" ? "Addon Pack" : "Leveling Guide"}
                    </span>
                    <span className="lf-codex-chip forever">
                      {getFlavorInfo(p.flavor).shortLabel}
                    </span>
                    {p.visibility === "guild" && (
                      <span className="lf-codex-chip" style={{ color: "#60a5fa" }}>
                        Guild{p.guildName ? `: <${p.guildName}>` : ""}
                      </span>
                    )}
                    {p.visibility === "private" && (
                      <span className="lf-codex-chip" style={{ color: "#fbbf24" }}>
                        Private
                      </span>
                    )}
                    <FactionBadge faction={p.faction} />
                  </div>
                  <strong style={{ fontSize: "14.5px", display: "block" }}>
                    {p.name}
                  </strong>
                  {p.tagline && (
                    <div
                      className="meta"
                      style={{ marginTop: "3px", color: "#d4d4d8" }}
                    >
                      {p.tagline}
                    </div>
                  )}
                  <div className="meta" style={{ marginTop: "6px" }}>
                    by <strong>{p.authorName}</strong> · v{p.version} ·{" "}
                    {p.itemCount} {p.kind === "addon" ? "addons" : "steps"} ·{" "}
                    {p.downloads.toLocaleString()} downloads
                  </div>
                </div>

                <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
                  <button
                    type="button"
                    className="lf-mini-btn"
                    onClick={() => void handleDownloadJson(p)}
                  >
                    <DownloadIcon />
                    <span>Download JSON</span>
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
