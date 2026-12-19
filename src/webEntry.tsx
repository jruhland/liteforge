import { render } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import {
  BarChartIcon,
  BrandMark,
  CompassIcon,
  DownloadIcon,
  ExternalLinkIcon,
  GlobeIcon,
  GridIcon,
  PackageIcon,
  TrendingUpIcon,
  UserIcon,
} from "./icons";
import { loadWebAuthSession, sharedClient } from "./shared/client";
import { CodexView, type SelectedCodexEntity } from "./shared/CodexView";
import {
  buildCodexPath,
  flavorToSlug,
  GAME_FLAVORS,
  getFlavorInfo,
  normalizeGameFlavor,
  slugToFlavor,
} from "./shared/flavors";
import { LogsView, type LogsRouteState } from "./shared/LogsView";
import type { SharedAuthSession } from "./shared/types";
import { WebAddonCatalogView } from "./shared/WebAddonCatalogView";
import { WebMarketView, type WebMarketSubTab } from "./shared/WebMarketView";
import { WebOverviewView } from "./shared/WebOverviewView";
import { WebPacksView } from "./shared/WebPacksView";
import "./styles.css";

const WEB_FLAVOR_STORAGE_KEY = "liteforge_web_flavor_v1";

type WebSection =
  | "overview"
  | "addons"
  | "db"
  | "logs"
  | "market"
  | "packs";

interface ParsedRoute {
  section: WebSection;
  codexEntity: SelectedCodexEntity | null;
  logsRoute: LogsRouteState;
  marketTab: WebMarketSubTab;
  flavor?: string;
}

function loadSavedFlavor(): string {
  if (typeof localStorage === "undefined") return "forever";
  try {
    const saved = localStorage.getItem(WEB_FLAVOR_STORAGE_KEY);
    if (saved) return normalizeGameFlavor(saved);
  } catch {
    // ignore
  }
  return "forever";
}

function saveFlavorPreference(flavor: string) {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(WEB_FLAVOR_STORAGE_KEY, normalizeGameFlavor(flavor));
  } catch {
    // ignore
  }
}

function parseLocationRoute(): ParsedRoute {
  if (typeof window === "undefined") {
    return {
      section: "overview",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      marketTab: "prices",
    };
  }
  const rawPath = window.location.pathname.replace(/\/+$/, "") || "/";
  const qs = new URLSearchParams(window.location.search);
  const queryFlavorRaw = qs.get("flavor");
  const queryFlavor = queryFlavorRaw
    ? slugToFlavor(queryFlavorRaw) || normalizeGameFlavor(queryFlavorRaw)
    : undefined;

  // Check if the URL starts with a clean game-type slug (`/forever`, `/classic`, `/tbc`, `/mop`, `/retail`)
  const parts = rawPath.split("/").filter(Boolean);
  let urlFlavor: string | undefined;
  let subParts = parts;
  if (parts.length >= 1) {
    const matchedFlavor = slugToFlavor(parts[0]);
    if (matchedFlavor) {
      urlFlavor = matchedFlavor;
      subParts = parts.slice(1);
    }
  }
  const effectiveUrlFlavor = urlFlavor || queryFlavor;
  const subPath = "/" + subParts.join("/");

  // Bare flavor slug (`/forever`, `/classic`, `/tbc`, `/mop`, `/retail`) -> Codex DB for that game type!
  if (urlFlavor && subParts.length === 0) {
    return {
      section: "db",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      marketTab: "prices",
      flavor: urlFlavor,
    };
  }

  // Clean Codex entity slug (`/<flavor>/<kind>/<id>`, e.g. `/forever/item/19019`, `/classic/quest/783`, `/retail/spell/133`)
  if (urlFlavor) {
    const directEntity = subPath.match(
      /^\/(item|spell|quest|npc|object)\/(\d+)$/i,
    );
    if (directEntity) {
      return {
        section: "db",
        codexEntity: {
          kind: directEntity[1].toLowerCase() as SelectedCodexEntity["kind"],
          id: Number(directEntity[2]),
        },
        logsRoute: { mode: "reports" },
        marketTab: "prices",
        flavor: urlFlavor,
      };
    }
  }

  if (subPath === "/" || subPath === "/overview" || subPath === "/app") {
    return {
      section: "overview",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      marketTab: "prices",
      flavor: effectiveUrlFlavor,
    };
  }

  if (subPath === "/addons" || subPath.startsWith("/addons/")) {
    return {
      section: "addons",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      marketTab: "prices",
      flavor: effectiveUrlFlavor,
    };
  }

  // Legacy `/db/<slug>` or `/db/<slug>/<kind>/<id>` or `/db/<kind>/<id>`
  const dbSlugEntityMatch = subPath.match(
    /^\/db\/([a-z_-]+)\/(item|spell|quest|npc|object)\/(\d+)$/i,
  );
  if (dbSlugEntityMatch) {
    const f =
      slugToFlavor(dbSlugEntityMatch[1]) ||
      effectiveUrlFlavor ||
      "forever";
    return {
      section: "db",
      codexEntity: {
        kind: dbSlugEntityMatch[2].toLowerCase() as SelectedCodexEntity["kind"],
        id: Number(dbSlugEntityMatch[3]),
      },
      logsRoute: { mode: "reports" },
      marketTab: "prices",
      flavor: f,
    };
  }
  const dbEntityMatch = subPath.match(
    /^\/db\/(item|spell|quest|npc|object)\/(\d+)$/i,
  );
  if (dbEntityMatch) {
    return {
      section: "db",
      codexEntity: {
        kind: dbEntityMatch[1].toLowerCase() as SelectedCodexEntity["kind"],
        id: Number(dbEntityMatch[2]),
      },
      logsRoute: { mode: "reports" },
      marketTab: "prices",
      flavor: effectiveUrlFlavor,
    };
  }
  const dbSlugOnlyMatch = subPath.match(/^\/db\/([a-z_-]+)$/i);
  if (dbSlugOnlyMatch && slugToFlavor(dbSlugOnlyMatch[1])) {
    return {
      section: "db",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      marketTab: "prices",
      flavor: slugToFlavor(dbSlugOnlyMatch[1])!,
    };
  }
  if (subPath === "/db" || subPath.startsWith("/db/")) {
    return {
      section: "db",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      marketTab: "prices",
      flavor: effectiveUrlFlavor,
    };
  }

  const logRepMatch = subPath.match(/^\/logs\/report\/([a-z0-9]+)(?:\/(\d+))?$/i);
  if (logRepMatch) {
    return {
      section: "logs",
      codexEntity: null,
      logsRoute: {
        mode: "reports",
        reportCode: logRepMatch[1].toUpperCase(),
        fightId: logRepMatch[2] ? Number(logRepMatch[2]) : null,
      },
      marketTab: "prices",
      flavor: effectiveUrlFlavor,
    };
  }
  if (subPath === "/logs/rankings") {
    return {
      section: "logs",
      codexEntity: null,
      logsRoute: { mode: "rankings" },
      marketTab: "prices",
      flavor: effectiveUrlFlavor,
    };
  }
  const logCharMatch = subPath.match(/^\/logs\/character\/([^/]+)\/([^/]+)$/i);
  if (logCharMatch) {
    return {
      section: "logs",
      codexEntity: null,
      logsRoute: {
        mode: "character",
        charRealm: decodeURIComponent(logCharMatch[1]),
        charName: decodeURIComponent(logCharMatch[2]),
      },
      marketTab: "prices",
      flavor: effectiveUrlFlavor,
    };
  }
  if (subPath === "/logs" || subPath.startsWith("/logs/")) {
    return {
      section: "logs",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      marketTab: "prices",
      flavor: effectiveUrlFlavor,
    };
  }

  if (
    subPath === "/uploads" ||
    subPath === "/status" ||
    subPath === "/market/uploads"
  ) {
    return {
      section: "market",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      marketTab: "uploads",
      flavor: effectiveUrlFlavor,
    };
  }
  if (subPath === "/market" || subPath.startsWith("/market/")) {
    return {
      section: "market",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      marketTab: "prices",
      flavor: effectiveUrlFlavor,
    };
  }
  if (subPath === "/packs" || subPath.startsWith("/packs/")) {
    return {
      section: "packs",
      codexEntity: null,
      logsRoute: { mode: "reports" },
      marketTab: "prices",
      flavor: effectiveUrlFlavor,
    };
  }

  return {
    section: "overview",
    codexEntity: null,
    logsRoute: { mode: "reports" },
    marketTab: "prices",
    flavor: effectiveUrlFlavor,
  };
}

function WebApp() {
  const initialParsed = parseLocationRoute();
  const [route, setRoute] = useState<ParsedRoute>(initialParsed);
  const [activeFlavor, setActiveFlavor] = useState<string>(
    () => initialParsed.flavor || loadSavedFlavor(),
  );
  const [openFlavorMenu, setOpenFlavorMenu] = useState(false);
  const flavorMenuRef = useRef<HTMLDivElement>(null);

  const [webSession, setWebSession] = useState<SharedAuthSession | null>(() =>
    loadWebAuthSession(),
  );
  const [marketJumpQuery, setMarketJumpQuery] = useState<string>("");
  const [marketJumpRealm, setMarketJumpRealm] = useState<string>("");
  const [codexJumpQuery, setCodexJumpQuery] = useState<string>("");
  const [addonJumpQuery, setAddonJumpQuery] = useState<string>("");
  const [toast, setToast] = useState<{ msg: string; isErr?: boolean } | null>(
    null,
  );

  // Canonicalize legacy `/db` URLs into clean flavor slug URLs (`/forever`, `/classic`, `/retail`, etc.)
  useEffect(() => {
    if (typeof window === "undefined") return;
    if (route.flavor) {
      saveFlavorPreference(route.flavor);
    }
    if (route.section === "db") {
      const canonical = buildCodexPath(activeFlavor, route.codexEntity);
      if (window.location.pathname !== canonical) {
        window.history.replaceState({}, "", canonical);
      }
    }
  }, []);

  useEffect(() => {
    const onPop = () => {
      const parsed = parseLocationRoute();
      setRoute(parsed);
      if (parsed.flavor) {
        setActiveFlavor(parsed.flavor);
        saveFlavorPreference(parsed.flavor);
      }
    };
    window.addEventListener("popstate", onPop);
    return () => window.removeEventListener("popstate", onPop);
  }, []);

  useEffect(() => {
    if (!openFlavorMenu) return;
    const onDocClick = (e: MouseEvent) => {
      if (
        flavorMenuRef.current &&
        !flavorMenuRef.current.contains(e.target as Node)
      ) {
        setOpenFlavorMenu(false);
      }
    };
    document.addEventListener("mousedown", onDocClick);
    return () => document.removeEventListener("mousedown", onDocClick);
  }, [openFlavorMenu]);

  useEffect(() => {
    if (typeof window === "undefined") return;
    const syncCookieOrLocalSession = () => {
      void sharedClient
        .verifyWebAuthSession()
        .then((fresh) => setWebSession(fresh));
    };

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
          syncCookieOrLocalSession();
        });
    } else {
      // Always check `/api/v1/auth/me` so an `lf_session` cookie set during Desktop sign-in
      // automatically logs in the Web App even when localStorage is empty!
      syncCookieOrLocalSession();
    }

    const onVisibility = () => {
      if (document.visibilityState === "visible") {
        syncCookieOrLocalSession();
      }
    };
    window.addEventListener("focus", syncCookieOrLocalSession);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("focus", syncCookieOrLocalSession);
      document.removeEventListener("visibilitychange", onVisibility);
    };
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
    if (nextRoute.flavor && nextRoute.flavor !== activeFlavor) {
      setActiveFlavor(nextRoute.flavor);
      saveFlavorPreference(nextRoute.flavor);
    }
  }

  function handleSelectFlavor(nextFlavor: string) {
    const norm = normalizeGameFlavor(nextFlavor);
    setActiveFlavor(norm);
    saveFlavorPreference(norm);
    setOpenFlavorMenu(false);

    if (route.section === "db") {
      // Update Codex URL slug immediately (`/forever`, `/classic`, `/tbc`, `/mop`, `/retail`)
      const nextCodexPath = buildCodexPath(norm, null);
      navigate(nextCodexPath, {
        section: "db",
        codexEntity: null,
        logsRoute: { mode: "reports" },
        marketTab: "prices",
        flavor: norm,
      });
    } else if (typeof window !== "undefined") {
      // If current path had a leading flavor slug (e.g. `/forever/addons`), update that slug in place
      const parts = window.location.pathname.split("/").filter(Boolean);
      if (parts.length >= 2 && slugToFlavor(parts[0])) {
        const updatedPath = `/${flavorToSlug(norm)}/${parts.slice(1).join("/")}`;
        window.history.replaceState({}, "", updatedPath);
      }
      setRoute((cur) => ({ ...cur, flavor: norm }));
    }
  }

  const currentFlavorInfo = getFlavorInfo(activeFlavor);

  return (
    <div class="app-shell web-app-shell">
      <aside class="sidebar">
        <div
          class="brand-row"
          style={{ cursor: "pointer" }}
          onClick={() =>
            navigate("/", {
              section: "overview",
              codexEntity: null,
              logsRoute: { mode: "reports" },
              marketTab: "prices",
              flavor: activeFlavor,
            })
          }
        >
          <BrandMark />
          <span class="brand-title">LiteForge</span>
          <span class="version-chip">CLOUD</span>
        </div>

        {/* Single Unified Game-Type Switcher (matches LiteForge Desktop client picker) */}
        <div class="client-picker-wrap" ref={flavorMenuRef}>
          <div class="client-picker-row">
            <button
              type="button"
              class={`client-picker-btn ${openFlavorMenu ? "open" : ""}`}
              onClick={() => setOpenFlavorMenu((v) => !v)}
              title={`Active game version: ${currentFlavorInfo.label} (/${currentFlavorInfo.slug})`}
            >
              <span class={`flavor-dot ${currentFlavorInfo.id}`} />
              <span class="client-name">{currentFlavorInfo.label}</span>
              <span class="client-picker-chevron">▾</span>
            </button>
          </div>

          {openFlavorMenu && (
            <div class="client-dropdown-menu">
              <div class="dropdown-header">
                <span>Game Version</span>
                <span style={{ fontWeight: 500, textTransform: "none" }}>
                  /{currentFlavorInfo.slug}
                </span>
              </div>
              <div class="client-list">
                {GAME_FLAVORS.map((f) => (
                  <div
                    key={f.id}
                    class={`client-item ${f.id === currentFlavorInfo.id ? "active" : ""}`}
                    onClick={() => handleSelectFlavor(f.id)}
                  >
                    <span class={`flavor-dot ${f.id}`} />
                    <span class="client-name">{f.label}</span>
                    <span
                      class="meta"
                      style={{ marginLeft: "auto", fontSize: "11px" }}
                    >
                      /{f.slug}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>

        <nav class="nav-list" style={{ marginTop: "6px" }}>
          <button
            type="button"
            class={`nav-item ${route.section === "overview" ? "active" : ""}`}
            onClick={() =>
              navigate("/", {
                section: "overview",
                codexEntity: null,
                logsRoute: { mode: "reports" },
                marketTab: "prices",
                flavor: activeFlavor,
              })
            }
          >
            <CompassIcon />
            <span>Overview &amp; App</span>
          </button>

          <button
            type="button"
            class={`nav-item ${route.section === "addons" ? "active" : ""}`}
            onClick={() =>
              navigate("/addons", {
                section: "addons",
                codexEntity: null,
                logsRoute: { mode: "reports" },
                marketTab: "prices",
                flavor: activeFlavor,
              })
            }
          >
            <GridIcon />
            <span>Addon Catalog</span>
          </button>

          <button
            type="button"
            class={`nav-item ${route.section === "db" ? "active" : ""}`}
            onClick={() =>
              navigate(buildCodexPath(activeFlavor), {
                section: "db",
                codexEntity: null,
                logsRoute: { mode: "reports" },
                marketTab: "prices",
                flavor: activeFlavor,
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
                marketTab: "prices",
                flavor: activeFlavor,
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
                marketTab: "prices",
                flavor: activeFlavor,
              })
            }
          >
            <TrendingUpIcon />
            <span>AH Market &amp; Uploads</span>
          </button>

          <button
            type="button"
            class={`nav-item ${route.section === "packs" ? "active" : ""}`}
            onClick={() =>
              navigate("/packs", {
                section: "packs",
                codexEntity: null,
                logsRoute: { mode: "reports" },
                marketTab: "prices",
                flavor: activeFlavor,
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
                  : "/",
              )}
              style={{ textDecoration: "none", marginBottom: "6px" }}
            >
              <UserIcon />
              <span>Battle.net Sign In</span>
            </a>
          )}
          <a
            class="nav-item"
            href="https://github.com/jruhland/liteforge/releases/latest/download/LiteForgeCompanion.zip"
            target="_blank"
            rel="noopener noreferrer"
            title="Download the modular LiteForge Companion WoW addon suite (Codex Collector, Leveling Guide HUD & Tradeskill Cooldowns)"
            style={{ textDecoration: "none", marginBottom: "4px" }}
          >
            <CompassIcon />
            <span>Companion Addon (.zip)</span>
            <DownloadIcon />
          </a>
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

        {route.section === "overview" ? (
          <WebOverviewView
            webSession={webSession}
            onNavigateSection={(sec, opts) => {
              if (sec === "addons") {
                setAddonJumpQuery(opts?.query || "");
                navigate("/addons", {
                  section: "addons",
                  codexEntity: null,
                  logsRoute: { mode: "reports" },
                  marketTab: "prices",
                  flavor: activeFlavor,
                });
              } else if (sec === "db") {
                setCodexJumpQuery(opts?.query || "");
                navigate(buildCodexPath(activeFlavor), {
                  section: "db",
                  codexEntity: null,
                  logsRoute: { mode: "reports" },
                  marketTab: "prices",
                  flavor: activeFlavor,
                });
              } else if (sec === "logs") {
                const lr: LogsRouteState = opts?.reportCode
                  ? { mode: "reports", reportCode: opts.reportCode }
                  : { mode: "reports" };
                navigate(
                  opts?.reportCode
                    ? `/logs/report/${opts.reportCode}`
                    : "/logs",
                  {
                    section: "logs",
                    codexEntity: null,
                    logsRoute: lr,
                    marketTab: "prices",
                    flavor: activeFlavor,
                  },
                );
              } else if (sec === "uploads") {
                navigate("/uploads", {
                  section: "market",
                  codexEntity: null,
                  logsRoute: { mode: "reports" },
                  marketTab: "uploads",
                  flavor: activeFlavor,
                });
              } else if (sec === "market") {
                if (opts?.realm) setMarketJumpRealm(opts.realm);
                navigate("/market", {
                  section: "market",
                  codexEntity: null,
                  logsRoute: { mode: "reports" },
                  marketTab: "prices",
                  flavor: activeFlavor,
                });
              } else if (sec === "packs") {
                navigate("/packs", {
                  section: "packs",
                  codexEntity: null,
                  logsRoute: { mode: "reports" },
                  marketTab: "prices",
                  flavor: activeFlavor,
                });
              }
            }}
            showToast={showToast}
          />
        ) : route.section === "addons" ? (
          <WebAddonCatalogView
            initialFlavor={activeFlavor}
            initialQuery={addonJumpQuery}
            onOpenAppPage={() =>
              navigate("/", {
                section: "overview",
                codexEntity: null,
                logsRoute: { mode: "reports" },
                marketTab: "prices",
                flavor: activeFlavor,
              })
            }
            showToast={showToast}
          />
        ) : route.section === "db" ? (
          <CodexView
            defaultFlavor={activeFlavor}
            initialQuery={codexJumpQuery}
            authUser={webSession?.user ?? null}
            onRequestLogin={() => {
              if (typeof window !== "undefined") {
                window.location.href = sharedClient.getWebServerLoginUrl(
                  window.location.pathname + window.location.search,
                );
              }
            }}
            selectedEntity={route.codexEntity}
            onSelectEntity={(ent) => {
              const nextPath = buildCodexPath(activeFlavor, ent);
              navigate(nextPath, {
                section: "db",
                codexEntity: ent,
                logsRoute: { mode: "reports" },
                marketTab: "prices",
                flavor: activeFlavor,
              });
            }}
            onJumpToMarket={(itemName) => {
              setMarketJumpQuery(itemName);
              navigate("/market", {
                section: "market",
                codexEntity: null,
                logsRoute: { mode: "reports" },
                marketTab: "prices",
                flavor: activeFlavor,
              });
            }}
            showToast={showToast}
          />
        ) : route.section === "logs" ? (
          <LogsView
            defaultFlavor={activeFlavor}
            loggedInUserId={webSession?.user.id ?? null}
            onRequestLogin={() => {
              if (typeof window !== "undefined") {
                window.location.href = sharedClient.getWebServerLoginUrl(
                  window.location.pathname + window.location.search,
                );
              }
            }}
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
                marketTab: "prices",
                flavor: activeFlavor,
              });
            }}
            onJumpToMarket={(itemName) => {
              setMarketJumpQuery(itemName);
              navigate("/market", {
                section: "market",
                codexEntity: null,
                logsRoute: { mode: "reports" },
                marketTab: "prices",
                flavor: activeFlavor,
              });
            }}
            showToast={showToast}
          />
        ) : route.section === "market" ? (
          <WebMarketView
            activeFlavor={activeFlavor}
            initialQuery={marketJumpQuery}
            initialRealm={marketJumpRealm}
            initialTab={route.marketTab}
            onTabChange={(nextTab) => {
              const p = nextTab === "uploads" ? "/uploads" : "/market";
              navigate(p, {
                ...route,
                section: "market",
                marketTab: nextTab,
                flavor: activeFlavor,
              });
            }}
            onOpenCodexItem={(itemId, flav) => {
              const effFlavor = normalizeGameFlavor(flav || activeFlavor);
              navigate(buildCodexPath(effFlavor, { kind: "item", id: itemId }), {
                section: "db",
                codexEntity: { kind: "item", id: itemId },
                logsRoute: { mode: "reports" },
                marketTab: "prices",
                flavor: effFlavor,
              });
            }}
            showToast={showToast}
          />
        ) : (
          <WebPacksView activeFlavor={activeFlavor} showToast={showToast} />
        )}
      </main>
    </div>
  );
}

const root = document.getElementById("app");
if (root) {
  render(<WebApp />, root);
}
