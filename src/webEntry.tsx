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
  UserIcon,
} from "./icons";
import { loadWebAuthSession, sharedClient } from "./shared/client";
import { CodexView, type SelectedCodexEntity } from "./shared/CodexView";
import { LogsView, type LogsRouteState } from "./shared/LogsView";
import type { SharedAuthSession } from "./shared/types";
import { WebMarketView } from "./shared/WebMarketView";
import { WebPacksView } from "./shared/WebPacksView";
import "./styles.css";

type WebSection = "db" | "market" | "packs" | "logs";

interface ParsedRoute {
  section: WebSection;
  codexEntity: SelectedCodexEntity | null;
  logsRoute: LogsRouteState;
  flavor?: string;
}

function parseLocationRoute(): ParsedRoute {
  if (typeof window === "undefined") {
    return {
      section: "db",
      codexEntity: null,
      logsRoute: { mode: "reports" },
    };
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
      logsRoute: { mode: "reports" },
      flavor,
    };
  }

  const logRepMatch = path.match(/^\/logs\/report\/([a-z0-9]+)(?:\/(\d+))?$/i);
  if (logRepMatch) {
    return {
      section: "logs",
      codexEntity: null,
      logsRoute: {
        mode: "reports",
        reportCode: logRepMatch[1].toUpperCase(),
        fightId: logRepMatch[2] ? Number(logRepMatch[2]) : null,
      },
      flavor,
    };
  }
  if (path === "/logs/rankings") {
    return {
      section: "logs",
      codexEntity: null,
      logsRoute: { mode: "rankings" },
      flavor,
    };
  }
  const logCharMatch = path.match(/^\/logs\/character\/([^/]+)\/([^/]+)$/i);
  if (logCharMatch) {
    return {
      section: "logs",
      codexEntity: null,
      logsRoute: {
        mode: "character",
        charRealm: decodeURIComponent(logCharMatch[1]),
        charName: decodeURIComponent(logCharMatch[2]),
      },
      flavor,
    };
  }
  if (path === "/logs" || path.startsWith("/logs/")) {
    return {
      section: "logs",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      flavor,
    };
  }
  if (path === "/market" || path.startsWith("/market/")) {
    return {
      section: "market",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      flavor,
    };
  }
  if (path === "/packs" || path.startsWith("/packs/")) {
    return {
      section: "packs",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      flavor,
    };
  }
  return {
    section: "db",
    codexEntity: null,
    logsRoute: { mode: "reports" },
    flavor,
  };
}

function WebApp() {
  const [route, setRoute] = useState<ParsedRoute>(() => parseLocationRoute());
  const [webSession, setWebSession] = useState<SharedAuthSession | null>(() =>
    loadWebAuthSession(),
  );
  const [marketJumpQuery, setMarketJumpQuery] = useState<string>("");
  const [toast, setToast] = useState<{ msg: string; isErr?: boolean } | null>(
    null,
  );

  useEffect(() => {
    const onPop = () => setRoute(parseLocationRoute());
    window.addEventListener("popstate", onPop);
    return () => window.removeEventListener("popstate", onPop);
  }, []);

  useEffect(() => {
    if (typeof window === "undefined") return;
    const url = new URL(window.location.href);
    const authCode = url.searchParams.get("auth_code");
    if (authCode) {
      url.searchParams.delete("auth_code");
      window.history.replaceState({}, "", url.pathname + url.search);
      void sharedClient
        .exchangeWebAuthCode(authCode)
        .then((sess) => {
          setWebSession(sess);
          showToast(`Signed in with Battle.net as ${sess.user.battletag}`);
        })
        .catch((err) => {
          showToast(String(err), true);
        });
    } else if (webSession) {
      void sharedClient
        .verifyWebAuthSession()
        .then((fresh) => setWebSession(fresh));
    }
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
          onClick={() =>
            navigate("/db", {
              section: "db",
              codexEntity: null,
              logsRoute: { mode: "reports" },
            })
          }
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
              navigate("/db", {
                section: "db",
                codexEntity: null,
                logsRoute: { mode: "reports" },
              })
            }
          >
            <GlobeIcon />
            <span>Codex DB</span>
          </button>

          <button
            type="button"
            class={`nav-item ${route.section === "logs" ? "active" : ""}`}
            onClick={() =>
              navigate("/logs", {
                section: "logs",
                codexEntity: null,
                logsRoute: { mode: "reports" },
              })
            }
          >
            <BarChartIcon />
            <span>Combat Logs</span>
          </button>

          <button
            type="button"
            class={`nav-item ${route.section === "market" ? "active" : ""}`}
            onClick={() =>
              navigate("/market", {
                section: "market",
                codexEntity: null,
                logsRoute: { mode: "reports" },
              })
            }
          >
            <TrendingUpIcon />
            <span>AH Market</span>
          </button>

          <button
            type="button"
            class={`nav-item ${route.section === "packs" ? "active" : ""}`}
            onClick={() =>
              navigate("/packs", {
                section: "packs",
                codexEntity: null,
                logsRoute: { mode: "reports" },
              })
            }
          >
            <PackageIcon />
            <span>Community Packs</span>
          </button>
        </nav>

        <div class="sidebar-footer">
          {webSession ? (
            <div
              style={{
                display: "flex",
                flexDirection: "column",
                gap: "4px",
                marginBottom: "6px",
              }}
            >
              <button
                type="button"
                class="nav-item"
                title={`Signed in as ${webSession.user.battletag} — click to sign out`}
                onClick={async () => {
                  await sharedClient.logoutWebSession();
                  setWebSession(null);
                  showToast("Signed out of Battle.net account");
                }}
              >
                <UserIcon />
                <span style={{ overflow: "hidden", textOverflow: "ellipsis" }}>
                  {webSession.user.battletag}
                </span>
              </button>
            </div>
          ) : (
            <a
              class="nav-item"
              href={sharedClient.getWebServerLoginUrl(
                typeof window !== "undefined"
                  ? window.location.pathname
                  : "/packs",
              )}
              style={{ textDecoration: "none", marginBottom: "6px" }}
            >
              <UserIcon />
              <span>Battle.net Sign In</span>
            </a>
          )}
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
                  logsRoute: { mode: "reports" },
                  flavor: route.flavor,
                });
              } else {
                navigate("/db", {
                  section: "db",
                  codexEntity: null,
                  logsRoute: { mode: "reports" },
                  flavor: route.flavor,
                });
              }
            }}
            onJumpToMarket={(itemName) => {
              setMarketJumpQuery(itemName);
              navigate("/market", {
                section: "market",
                codexEntity: null,
                logsRoute: { mode: "reports" },
              });
            }}
            showToast={showToast}
          />
        ) : route.section === "logs" ? (
          <LogsView
            defaultFlavor={route.flavor || "forever"}
            loggedInUserId={webSession?.user.id ?? null}
            routeState={route.logsRoute}
            onRouteChange={(nextLogs) => {
              let path = "/logs";
              if (nextLogs.mode === "rankings") {
                path = "/logs/rankings";
              } else if (
                nextLogs.mode === "character" &&
                nextLogs.charName
              ) {
                path = `/logs/character/${encodeURIComponent(nextLogs.charRealm || "Forever")}/${encodeURIComponent(nextLogs.charName)}`;
              } else if (nextLogs.reportCode) {
                path = nextLogs.fightId
                  ? `/logs/report/${nextLogs.reportCode}/${nextLogs.fightId}`
                  : `/logs/report/${nextLogs.reportCode}`;
              }
              navigate(path, {
                section: "logs",
                codexEntity: null,
                logsRoute: nextLogs,
                flavor: route.flavor,
              });
            }}
            onJumpToMarket={(itemName) => {
              setMarketJumpQuery(itemName);
              navigate("/market", {
                section: "market",
                codexEntity: null,
                logsRoute: { mode: "reports" },
              });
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
                logsRoute: { mode: "reports" },
                flavor: flav,
              });
            }}
            showToast={showToast}
          />
        ) : (
          <WebPacksView showToast={showToast} />
        )}
      </main>
    </div>
  );
}

const root = document.getElementById("app");
if (root) {
  render(<WebApp />, root);
}
