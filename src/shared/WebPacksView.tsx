import { useEffect, useState } from "preact/hooks";
import {
  CopyIcon,
  DownloadIcon,
  PackageIcon,
  RefreshIcon,
  SearchIcon,
} from "../icons";
import { sharedClient } from "./client";
import type { WebCommunityPackSummary } from "./types";
import { FactionBadge } from "./ui";

export function WebPacksView(props: {
  showToast?: (msg: string, isErr?: boolean) => void;
}) {
  const [kind, setKind] = useState<string>("all");
  const [flavor, setFlavor] = useState<string>("all");
  const [query, setQuery] = useState<string>("");
  const [packs, setPacks] = useState<WebCommunityPackSummary[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    const t = setTimeout(() => {
      void sharedClient
        .listCommunityPacks({
          kind,
          flavor,
          q: query,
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
  }, [kind, flavor, query]);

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
    <div class="lf-codex-wrap">
      <div class="stage-header has-tabs">
        <div class="stage-title-row">
          <div>
            <h2 style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <PackageIcon />
              <span>Community Leveling &amp; Addon Packs</span>
            </h2>
            <p class="stage-sub">
              Browse Battle.net-published WoW Forever leveling routes and
              curated addon stacks. Pull directly in LiteForge Desktop or
              download JSON.
            </p>
          </div>
          <select
            class="lf-select"
            value={flavor}
            onChange={(e) => setFlavor(e.currentTarget.value)}
          >
            <option value="all">All Flavors</option>
            <option value="forever">WoW Forever</option>
            <option value="classic_era">Classic Era</option>
            <option value="classic">MoP Classic</option>
            <option value="retail">Retail</option>
          </select>
        </div>

        <div class="lf-codex-toolbar">
          <div class="search-box" style={{ flex: 1 }}>
            <SearchIcon />
            <input
              type="text"
              placeholder="Search community packs by name, author BattleTag, or tag..."
              value={query}
              onInput={(e) => setQuery(e.currentTarget.value)}
            />
          </div>
          <div class="lf-kind-pills">
            {(
              [
                ["all", "All Packs"],
                ["leveling", "Leveling Guides"],
                ["addon", "Addon Packs"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                type="button"
                key={k}
                class={kind === k ? "active" : ""}
                onClick={() => setKind(k)}
              >
                {lbl}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div class="stage-body lf-codex-body">
        {loading ? (
          <div class="empty-state">
            <RefreshIcon />
            <p>Loading community packs...</p>
          </div>
        ) : packs.length === 0 ? (
          <div class="empty-state">
            <PackageIcon />
            <p>No community packs published matching this filter yet.</p>
            <p class="meta">
              Sign in with Battle.net inside LiteForge Desktop to publish your
              first Leveling Guide or Addon Pack!
            </p>
          </div>
        ) : (
          <div class="lf-pack-cards-grid">
            {packs.map((p) => (
              <div key={p.id} class="lf-section-card lf-web-pack-card">
                <div
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    gap: "8px",
                    alignItems: "flex-start",
                  }}
                >
                  <div>
                    <div
                      style={{
                        display: "flex",
                        gap: "6px",
                        alignItems: "center",
                        flexWrap: "wrap",
                      }}
                    >
                      <span class={`lf-kind-tag ${p.kind === "leveling" ? "quest" : "item"}`}>
                        {p.kind === "leveling" ? "LEVELING" : "ADDONS"}
                      </span>
                      <strong>{p.name}</strong>
                      <span class="meta">v{p.version}</span>
                      <FactionBadge faction={p.faction} />
                    </div>
                    <div class="meta" style={{ marginTop: "3px" }}>
                      by <strong>{p.authorName}</strong> • {p.flavor} •{" "}
                      {p.itemCount}{" "}
                      {p.kind === "leveling" ? "steps" : "addons"} •{" "}
                      {p.downloads} pulls
                    </div>
                  </div>
                </div>
                {p.tagline && (
                  <p style={{ margin: "8px 0 10px", fontSize: "13px" }}>
                    {p.tagline}
                  </p>
                )}
                <div style={{ display: "flex", gap: "8px", marginTop: "auto" }}>
                  <button
                    type="button"
                    class="lf-mini-btn"
                    onClick={() => void handleDownloadJson(p)}
                  >
                    <DownloadIcon />
                    <span>Download JSON</span>
                  </button>
                  <button
                    type="button"
                    class="lf-mini-btn"
                    onClick={() => {
                      if (
                        typeof navigator !== "undefined" &&
                        navigator.clipboard
                      ) {
                        void navigator.clipboard.writeText(p.id);
                      }
                      props.showToast?.(`Copied Pack ID: ${p.id}`);
                    }}
                  >
                    <CopyIcon />
                    <span>Copy Pack ID</span>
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
