import { render } from "preact";
import { useEffect, useState } from "preact/hooks";
import {
  BarChartIcon,
  BrandMark,
  DownloadIcon,
  ExternalLinkIcon,
  GlobeIcon,
  PackageIcon,
  TrendingUpIcon,
} from "./icons";
import { CodexView, type SelectedCodexEntity } from "./shared/CodexView";
import { WebMarketView } from "./shared/WebMarketView";
import { WebPacksView } from "./shared/WebPacksView";
import "./styles.css";

type WebSection = "db" | "market" | "packs" | "logs";

interface ParsedRoute {
  section: WebSection;
  codexEntity: SelectedCodexEntity | null;
  flavor?: string;
}

function parseLocationRoute(): ParsedRoute {
  if (typeof window === "undefined") {
    return { section: "db", codexEntity: null };
  }
  const path = window.location.pathname.replace(/\/+$/, "") || "/";
  const qs = new URLSearchParams(window.location.search);
  const flavor = qs.get("flavor") || undefined;

  const dbMatch = path.match(/^\/db\/(item|quest|npc|object)\/(\d+)$/i);
  if (dbMatch) {
    return {
      section: "db",
      codexEntity: {
        kind: dbMatch[1].toLowerCase() as SelectedCodexEntity["kind"],
        id: Number(dbMatch[2]),
      },
      flavor,
    };
  }
  if (path === "/market" || path.startsWith("/market/")) {
    return { section: "market", codexEntity: null, flavor };
  }
  if (path === "/packs" || path.startsWith("/packs/")) {
    return { section: "packs", codexEntity: null, flavor };
  }
  if (path === "/logs" || path.startsWith("/logs/")) {
    return { section: "logs", codexEntity: null, flavor };
  }
  return { section: "db", codexEntity: null, flavor };
}

function WebApp() {
  const [route, setRoute] = useState<ParsedRoute>(() => parseLocationRoute());
  const [marketJumpQuery, setMarketJumpQuery] = useState<string>("");
  const [toast, setToast] = useState<{ msg: string; isErr?: boolean } | null>(
    null,
  );

  useEffect(() => {
    const onPop = () => setRoute(parseLocationRoute());
    window.addEventListener("popstate", onPop);
    return () => window.removeEventListener("popstate", onPop);
  }, []);

  function showToast(msg: string, isErr?: boolean) {
    setToast({ msg, isErr });
    setTimeout(() => {
      setToast((cur) => (cur?.msg === msg ? null : cur));
    }, 3800);
  }

  function navigate(nextPath: string, nextRoute: ParsedRoute) {
    if (
      typeof window !== "undefined" &&
      window.location.pathname !== nextPath
    ) {
      window.history.pushState({}, "", nextPath);
    }
    setRoute(nextRoute);
  }

  return (
    <div class="app-shell web-app-shell">
      <aside class="sidebar">
        <div
          class="brand-row"
          style={{ cursor: "pointer" }}
          onClick={() => navigate("/db", { section: "db", codexEntity: null })}
        >
          <BrandMark />
          <span class="brand-title">LiteForge</span>
          <span class="version-chip">WEB</span>
        </div>

        <nav class="nav-list" style={{ marginTop: "10px" }}>
          <button
            type="button"
            class={`nav-item ${route.section === "db" ? "active" : ""}`}
            onClick={() =>
              navigate("/db", { section: "db", codexEntity: null })
            }
          >
            <GlobeIcon />
            <span>Codex DB</span>
          </button>

          <button
            type="button"
            class={`nav-item ${route.section === "logs" ? "active" : ""}`}
            onClick={() =>
              navigate("/logs", { section: "logs", codexEntity: null })
            }
          >
            <BarChartIcon />
            <span>Combat Logs</span>
          </button>

          <button
            type="button"
            class={`nav-item ${route.section === "market" ? "active" : ""}`}
            onClick={() =>
              navigate("/market", { section: "market", codexEntity: null })
            }
          >
            <TrendingUpIcon />
            <span>AH Market</span>
          </button>

          <button
            type="button"
            class={`nav-item ${route.section === "packs" ? "active" : ""}`}
            onClick={() =>
              navigate("/packs", { section: "packs", codexEntity: null })
            }
          >
            <PackageIcon />
            <span>Community Packs</span>
          </button>
        </nav>

        <div class="sidebar-footer">
          <a
            class="nav-item"
            href="https://github.com/jruhland/liteforge/releases/latest"
            target="_blank"
            rel="noopener noreferrer"
            style={{ textDecoration: "none" }}
          >
            <DownloadIcon />
            <span>Get Desktop App</span>
            <ExternalLinkIcon />
          </a>
        </div>
      </aside>

      <main class="stage">
        {toast && (
          <div class={`lf-web-toast ${toast.isErr ? "err" : ""}`}>
            {toast.msg}
          </div>
        )}

        {route.section === "db" ? (
          <CodexView
            defaultFlavor={route.flavor || "forever"}
            selectedEntity={route.codexEntity}
            onSelectEntity={(ent) => {
              if (ent) {
                navigate(`/db/${ent.kind}/${ent.id}`, {
                  section: "db",
                  codexEntity: ent,
                  flavor: route.flavor,
                });
              } else {
                navigate("/db", {
                  section: "db",
                  codexEntity: null,
                  flavor: route.flavor,
                });
              }
            }}
            onJumpToMarket={(itemName) => {
              setMarketJumpQuery(itemName);
              navigate("/market", { section: "market", codexEntity: null });
            }}
            showToast={showToast}
          />
        ) : route.section === "market" ? (
          <WebMarketView
            initialQuery={marketJumpQuery}
            onOpenCodexItem={(itemId, flav) => {
              navigate(`/db/item/${itemId}`, {
                section: "db",
                codexEntity: { kind: "item", id: itemId },
                flavor: flav,
              });
            }}
            showToast={showToast}
          />
        ) : route.section === "packs" ? (
          <WebPacksView showToast={showToast} />
        ) : (
          <div class="lf-codex-wrap">
            <div class="stage-header">
              <div class="stage-title-row">
                <div>
                  <h2
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: "8px",
                    }}
                  >
                    <BarChartIcon />
                    <span>LiteForge Combat Logs</span>
                  </h2>
                  <p class="stage-sub">
                    Native WoWCombatLog.txt analytics, boss rankings, death
                    recaps &amp; Raid Coach.
                  </p>
                </div>
              </div>
            </div>
            <div class="stage-body">
              <div class="empty-state">
                <BarChartIcon />
                <p>
                  Upload combat logs directly from LiteForge Desktop or Web to
                  inspect boss kills, parses &amp; Raid Coach insights.
                </p>
              </div>
            </div>
          </div>
        )}
      </main>
    </div>
  );
}

const root = document.getElementById("app");
if (root) {
  render(<WebApp />, root);
}
