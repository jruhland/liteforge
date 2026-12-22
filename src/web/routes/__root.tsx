import type { QueryClient } from "@tanstack/react-query";
import { AccountProvider } from "../../shared/AccountContext";
import {
  GAME_REGIONS,
  getClientRegion,
  setClientRegion,
  type GameRegion,
} from "../../shared/preferences";
import {
  safeInternalPath,
  safeJsonLd,
  sanitizeSearchText,
} from "../../shared/safeUrl";
import { LiteForgeErrorBoundary, LiteForgeNotFound } from "../routerError";
import {
  createRootRouteWithContext,
  HeadContent,
  Link,
  Outlet,
  Scripts,
  useLocation,
  useNavigate,
} from "@tanstack/react-router";
import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
} from "react";
import {
  BrandMark,
  CloudIcon,
  DownloadIcon,
  ExternalLinkIcon,
  SearchIcon,
  ShieldIcon,
  UserIcon,
} from "../../icons";
import {
  formatPublicHandle,
  loadWebAuthSession,
  sharedClient,
  syncWebCookieUser,
} from "../../shared/client";
import {
  flavorToSlug,
  GAME_FLAVORS,
  getFlavorInfo,
  normalizeGameFlavor,
  slugToFlavor,
} from "../../shared/flavors";
import { CloudWtfBackupsModal } from "../../shared/CloudWtfBackupsModal";
import { GuildsModal } from "../../shared/GuildsModal";
import { CommandPalette } from "../CommandPalette";
import type { PlannerDraftSeed } from "../../shared/ArmoryView";
import type {
  ArmoryCharacterSummary,
  CodexSearchHit,
  SharedAuthSession,
} from "../../shared/types";
import { qualityHex, wowClassColor } from "../../shared/ui";
import { WowIcon } from "../../shared/WowTooltip";
import appCss from "../../styles.css?url";
import { buildGenericOgCardUrl } from "../og";
import {
  getServerSessionUser,
  getServerUserPrefs,
  WebShellContext,
} from "../shellContext";

const WEB_FLAVOR_STORAGE_KEY = "liteforge_web_flavor_v1";

function loadSavedFlavor(): string {
  if (
    typeof window === "undefined" ||
    typeof window.localStorage === "undefined"
  ) {
    return "forever";
  }
  try {
    const saved = window.localStorage.getItem(WEB_FLAVOR_STORAGE_KEY);
    if (saved) return normalizeGameFlavor(saved);
  } catch {
    // ignore
  }
  return "forever";
}

function saveFlavorPreference(flavor: string) {
  if (
    typeof window === "undefined" ||
    typeof window.localStorage === "undefined"
  ) {
    return;
  }
  try {
    window.localStorage.setItem(
      WEB_FLAVOR_STORAGE_KEY,
      normalizeGameFlavor(flavor),
    );
  } catch {
    // ignore
  }
}

function inferFlavorFromPath(pathname: string): string | null {
  const parts = pathname.split("/").filter(Boolean);
  if (parts.length >= 1) {
    const matched = slugToFlavor(parts[0]);
    if (matched) return matched;
  }
  return null;
}

function stripFlavorSubParts(pathname: string): string[] {
  const parts = pathname.split("/").filter(Boolean);
  if (parts.length >= 1 && slugToFlavor(parts[0]) !== null) {
    return parts.slice(1);
  }
  return parts;
}

function rewritePathForFlavor(pathname: string, nextSlug: string): string {
  const subParts = stripFlavorSubParts(pathname);
  const section = (subParts[0] || "").toLowerCase();
  if (!section || section === "news") {
    return `/${nextSlug}`;
  }
  if (
    section === "codex" ||
    section === "db" ||
    section === "item" ||
    section === "spell" ||
    section === "quest" ||
    section === "npc" ||
    section === "object"
  ) {
    return `/${nextSlug}/codex`;
  }
  if (section === "armory") {
    if ((subParts[1] || "").toLowerCase() === "planner") {
      return `/${nextSlug}/armory/planner`;
    }
    return `/${nextSlug}/armory`;
  }
  if (section === "market") {
    return `/${nextSlug}/market`;
  }
  if (section === "guides") {
    return `/${nextSlug}/guides`;
  }
  if (section === "maps") {
    return `/${nextSlug}/maps`;
  }
  if (section === "guilds" || section === "guild") {
    return `/${nextSlug}/guilds`;
  }
  if (section === "packs") {
    return `/${nextSlug}/packs`;
  }
  if (section === "addons") {
    return `/${nextSlug}/addons`;
  }
  if (section === "logs") {
    if ((subParts[1] || "").toLowerCase() === "rankings") {
      return `/${nextSlug}/logs/rankings`;
    }
    return `/${nextSlug}/logs`;
  }
  return `/${nextSlug}`;
}

export const Route = createRootRouteWithContext<{
  queryClient: QueryClient;
}>()({
  loader: async () => {
    if (typeof window === "undefined") {
      const [ssrUser, prefs] = await Promise.all([
        getServerSessionUser(),
        getServerUserPrefs(),
      ]);
      return { ssrUser, ssrRegion: prefs.region };
    }
    const localRegion = getClientRegion();
    const local = loadWebAuthSession();
    if (local?.user) return { ssrUser: local.user, ssrRegion: localRegion };
    const verified = await sharedClient.verifyWebAuthSession().catch(() => null);
    return { ssrUser: verified?.user ?? null, ssrRegion: localRegion };
  },
  head: () => {
    const title = "LiteForge — World of Warcraft Blue Tracker, Codex & Raid Logs";
    const description =
      "World of Warcraft developer Blue Post tracker, crowdsourced Codex encyclopedia, Armory, Auction House price history, raid logs with boss replays, class guides, interactive maps, and addon directory.";
    const ogImage = buildGenericOgCardUrl({
      title: "LiteForge",
      subtitle: "WoW Blue Tracker, Codex, Armory, Guides & Raid Logs",
      badge: "LITEFORGE",
      accent: "#c59b45",
      lines: [
        "Forever · Classic · Retail",
        "Crowdsourced Codex & Drop Rates",
        "Boss Room Replays & Dungeon Run Lines",
        "Class Builds, Rotations & Addon Directory",
      ],
    });
    return {
      meta: [
        { charSet: "utf-8" },
        { name: "viewport", content: "width=device-width, initial-scale=1" },
        { title },
        { name: "description", content: description },
        {
          name: "robots",
          content: "index, follow, max-image-preview:large, max-snippet:-1",
        },
        { name: "theme-color", content: "#c59b45" },
        { name: "application-name", content: "LiteForge" },
        { name: "apple-mobile-web-app-title", content: "LiteForge" },
        { property: "og:site_name", content: "LiteForge" },
        { property: "og:type", content: "website" },
        { property: "og:title", content: title },
        { property: "og:description", content: description },
        { property: "og:image", content: ogImage },
        { property: "og:image:type", content: "image/png" },
        { property: "og:image:width", content: "1200" },
        { property: "og:image:height", content: "630" },
        { name: "twitter:card", content: "summary_large_image" },
        { name: "twitter:title", content: title },
        { name: "twitter:description", content: description },
        { name: "twitter:image", content: ogImage },
      ],
      links: [
        { rel: "stylesheet", href: appCss },
        { rel: "icon", type: "image/x-icon", href: "/favicon.ico" },
        { rel: "shortcut icon", href: "/favicon.ico" },
        { rel: "icon", type: "image/png", sizes: "32x32", href: "/favicon-32x32.png" },
        { rel: "icon", type: "image/png", sizes: "64x64", href: "/favicon-64x64.png" },
        { rel: "apple-touch-icon", sizes: "256x256", href: "/apple-touch-icon.png" },
        { rel: "manifest", href: "/site.webmanifest" },
      ],
    };
  },
  component: RootComponent,
  errorComponent: LiteForgeErrorBoundary,
  notFoundComponent: LiteForgeNotFound,
});

function RootComponent() {
  return (
    <RootDocument>
      <AccountProvider>
        <LiteForgeWebsiteLayout>
          <Outlet />
        </LiteForgeWebsiteLayout>
      </AccountProvider>
    </RootDocument>
  );
}

function RootDocument({ children }: Readonly<{ children: ReactNode }>) {
  const jsonLd = safeJsonLd({
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "WebSite",
        name: "LiteForge",
        url: "https://liteforge.gg",
        description:
          "World of Warcraft Blue Post tracker, crowdsourced Codex encyclopedia, Armory, Raid Logs, Class Builds & Rotations, Interactive Maps, and Addon Manager.",
        potentialAction: {
          "@type": "SearchAction",
          target: "https://liteforge.gg/forever/codex?q={search_term_string}",
          "query-input": "required name=search_term_string",
        },
      },
      {
        "@type": "Organization",
        name: "LiteForge",
        url: "https://liteforge.gg",
        logo: "https://liteforge.gg/icon.png",
      },
    ],
  });
  return (
    <html lang="en" className="lf-web-doc">
      <head>
        <HeadContent />
        <script
          type="application/ld+json"
          dangerouslySetInnerHTML={{ __html: jsonLd }}
        />
      </head>
      <body className="lf-web-body">
        <div id="app">{children}</div>
        <Scripts />
      </body>
    </html>
  );
}

function LiteForgeWebsiteLayout({ children }: { children: ReactNode }) {
  const { ssrUser, ssrRegion } = Route.useLoaderData();
  const location = useLocation();
  const navigate = useNavigate();

  const urlFlavor = inferFlavorFromPath(location.pathname);

  const [activeFlavor, setActiveFlavorState] = useState<string>(
    () => urlFlavor || "forever",
  );
  const [activeRegion, setActiveRegionState] = useState<GameRegion>(
    () => ssrRegion || "us",
  );
  const [openFlavorMenu, setOpenFlavorMenu] = useState(false);
  const [openUserMenu, setOpenUserMenu] = useState(false);
  const [mobileSearchOpen, setMobileSearchOpen] = useState(false);
  const [guildsOpen, setGuildsOpen] = useState(false);
  const [wtfBackupsOpen, setWtfBackupsOpen] = useState(false);
  const [cmdkOpen, setCmdkOpen] = useState(false);
  const flavorMenuRef = useRef<HTMLDivElement>(null);
  const userMenuRef = useRef<HTMLDivElement>(null);
  const omniRef = useRef<HTMLDivElement>(null);
  const omniInputRef = useRef<HTMLInputElement>(null);
  const mobileSearchInputRef = useRef<HTMLInputElement>(null);

  // Global Codex Omnibar state
  const [omniQuery, setOmniQuery] = useState("");
  const [omniHits, setOmniHits] = useState<CodexSearchHit[]>([]);
  const [omniOpen, setOmniOpen] = useState(false);

  const [webSession, setWebSession] = useState<SharedAuthSession | null>(() =>
    ssrUser ? { token: "cookie", user: ssrUser } : loadWebAuthSession(),
  );
  const [hasBnetProfileScope, setHasBnetProfileScope] = useState<boolean>(() => {
    if (typeof ssrUser?.hasWowProfileScope === "boolean") {
      return ssrUser.hasWowProfileScope;
    }
    const cached = loadWebAuthSession();
    if (typeof cached?.user?.hasWowProfileScope === "boolean") {
      return cached.user.hasWowProfileScope;
    }
    return true;
  });
  const [scopeBannerDismissed, setScopeBannerDismissed] =
    useState<boolean>(false);
  const [myArmoryChars, setMyArmoryChars] = useState<ArmoryCharacterSummary[]>(
    [],
  );
  const [syncingDropdownChars, setSyncingDropdownChars] = useState(false);
  const [plannerSeed, setPlannerSeed] = useState<PlannerDraftSeed | null>(null);
  const [toast, setToast] = useState<{ msg: string; isErr?: boolean } | null>(
    null,
  );

  function showToast(msg: string, isErr?: boolean) {
    setToast({ msg, isErr });
    setTimeout(() => {
      setToast((cur) => (cur?.msg === msg ? null : cur));
    }, 3800);
  }

  useEffect(() => {
    if (urlFlavor) {
      if (urlFlavor !== activeFlavor) {
        setActiveFlavorState(urlFlavor);
      }
      saveFlavorPreference(urlFlavor);
    } else {
      const saved = loadSavedFlavor();
      if (saved && saved !== activeFlavor) {
        setActiveFlavorState(saved);
      }
    }
  }, [urlFlavor]);

  useEffect(() => {
    setOpenFlavorMenu(false);
    setOpenUserMenu(false);
    setOmniOpen(false);
    setMobileSearchOpen(false);
  }, [location.pathname]);

  useEffect(() => {
    if (mobileSearchOpen) {
      const t = setTimeout(() => mobileSearchInputRef.current?.focus(), 20);
      return () => clearTimeout(t);
    }
  }, [mobileSearchOpen]);

  useEffect(() => {
    if (typeof document === "undefined") return;
    const isMobileViewport =
      typeof window !== "undefined" && window.innerWidth <= 900;
    const lockScroll =
      guildsOpen ||
      wtfBackupsOpen ||
      mobileSearchOpen ||
      (isMobileViewport && (openFlavorMenu || openUserMenu));
    if (!lockScroll) return;
    const prev = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    return () => {
      document.body.style.overflow = prev;
    };
  }, [guildsOpen, wtfBackupsOpen, mobileSearchOpen, openFlavorMenu, openUserMenu]);

  useEffect(() => {
    const onDocClick = (e: MouseEvent) => {
      if (typeof window !== "undefined" && window.innerWidth <= 900) {
        return;
      }
      const t = e.target as Node;
      if (flavorMenuRef.current && !flavorMenuRef.current.contains(t)) {
        setOpenFlavorMenu(false);
      }
      if (userMenuRef.current && !userMenuRef.current.contains(t)) {
        setOpenUserMenu(false);
      }
      if (omniRef.current && !omniRef.current.contains(t)) {
        setOmniOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (
        e.key === "/" &&
        document.activeElement?.tagName !== "INPUT" &&
        document.activeElement?.tagName !== "TEXTAREA" &&
        document.activeElement?.tagName !== "SELECT"
      ) {
        e.preventDefault();
        if (typeof window !== "undefined" && window.innerWidth <= 900) {
          setMobileSearchOpen(true);
        } else {
          omniInputRef.current?.focus();
        }
      } else if (e.key === "Escape") {
        setOmniOpen(false);
        setMobileSearchOpen(false);
        setOpenFlavorMenu(false);
        setOpenUserMenu(false);
      }
    };
    document.addEventListener("mousedown", onDocClick);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onDocClick);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, []);

  function parseOmniPrefix(raw: string): {
    kind: "all" | "item" | "spell" | "quest" | "npc" | "object" | "guide";
    term: string;
  } {
    const clean = sanitizeSearchText(raw, 120);
    const m = clean.match(/^(item|quest|spell|npc|object|guide):\s*(.*)$/i);
    if (!m) {
      return { kind: "all", term: clean };
    }
    return {
      kind: m[1].toLowerCase() as
        | "item"
        | "spell"
        | "quest"
        | "npc"
        | "object"
        | "guide",
      term: sanitizeSearchText(m[2], 120),
    };
  }

  // Sync global Omnibar with URL `?q=` when navigating Codex search routes
  useEffect(() => {
    const parts = stripFlavorSubParts(location.pathname);
    if ((parts[0] || "").toLowerCase() === "codex" && parts.length === 1) {
      const sp = new URLSearchParams(location.searchStr || "");
      const urlQ = sanitizeSearchText(sp.get("q") || "", 120);
      const urlKind = sanitizeSearchText(sp.get("kind") || "", 24).toLowerCase();
      const formatted =
        urlQ && ["item", "quest", "spell", "npc", "object"].includes(urlKind)
          ? `${urlKind}: ${urlQ}`
          : urlQ;
      setOmniQuery(formatted);
    }
  }, [location.pathname, location.searchStr]);

  // Debounced Omnibar Codex live autocomplete
  useEffect(() => {
    const parsed = parseOmniPrefix(omniQuery);
    if (parsed.kind === "guide" || parsed.term.length < 2) {
      setOmniHits([]);
      return;
    }
    const codexKind = parsed.kind;
    let cancelled = false;
    const t = setTimeout(() => {
      void sharedClient
        .searchCodex({
          q: parsed.term,
          kind: codexKind,
          flavor: activeFlavor,
          limit: 8,
        })
        .then((res) => {
          if (!cancelled) {
            setOmniHits(res.results);
            if (
              typeof document !== "undefined" &&
              document.activeElement === omniInputRef.current
            ) {
              setOmniOpen(true);
            }
          }
        })
        .catch(() => {});
    }, 130);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [omniQuery, activeFlavor]);

  useEffect(() => {
    if (typeof window === "undefined") return;
    const syncCookieOrLocalSession = () => {
      void sharedClient.verifyWebAuthSession().then((fresh) => {
        setWebSession(fresh);
        if (typeof fresh?.user?.hasWowProfileScope === "boolean") {
          setHasBnetProfileScope(fresh.user.hasWowProfileScope);
        }
      });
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
          if (typeof sess.user.hasWowProfileScope === "boolean") {
            setHasBnetProfileScope(sess.user.hasWowProfileScope);
          }
          showToast(`Signed in as ${formatPublicHandle(sess.user.battletag)}`);
        })
        .catch((err) => {
          showToast(String(err), true);
          syncCookieOrLocalSession();
        });
    } else if (ssrUser) {
      syncWebCookieUser(ssrUser);
      setWebSession((prev) => ({
        token: prev?.token || "cookie",
        user: ssrUser,
      }));
      if (typeof ssrUser.hasWowProfileScope === "boolean") {
        setHasBnetProfileScope(ssrUser.hasWowProfileScope);
      }
    } else {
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

  function handleSelectRegion(nextRegion: GameRegion) {
    if (nextRegion === activeRegion) return;
    setActiveRegionState(nextRegion);
    setClientRegion(nextRegion);
    const parts = stripFlavorSubParts(location.pathname);
    if ((parts[0] || "").toLowerCase() === "market") {
      const sp = new URLSearchParams(location.searchStr || "");
      sp.set("region", nextRegion);
      sp.delete("realm");
      const nextSearch: Record<string, unknown> = {};
      for (const [k, v] of sp.entries()) {
        nextSearch[k] = k === "item" || k === "days" ? Number(v) : v;
      }
      void navigate({
        to: "/{-$flavor}/market",
        params: { flavor: flavorToSlug(activeFlavor) },
        search: nextSearch as never,
        replace: true,
      });
    }
  }

  function handleSelectFlavor(nextFlavor: string) {
    const norm = normalizeGameFlavor(nextFlavor);
    const nextSlug = flavorToSlug(norm);
    setActiveFlavorState(norm);
    saveFlavorPreference(norm);
    setOpenFlavorMenu(false);

    const nextPath = rewritePathForFlavor(location.pathname, nextSlug);
    void navigate({ to: nextPath });
  }

  function handleOmniSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const parsed = parseOmniPrefix(omniQuery);
    setOmniOpen(false);
    setMobileSearchOpen(false);
    if (parsed.kind === "guide") {
      void navigate({
        to: "/{-$flavor}/guides",
        params: { flavor: flavorToSlug(activeFlavor) },
      });
      return;
    }
    void navigate({
      to: "/{-$flavor}/codex",
      params: { flavor: flavorToSlug(activeFlavor) },
      search: {
        ...(parsed.term ? { q: parsed.term } : {}),
        ...(parsed.kind !== "all" ? { kind: parsed.kind } : {}),
      } as never,
    });
  }

  const currentFlavorInfo = getFlavorInfo(activeFlavor);
  const subParts = stripFlavorSubParts(location.pathname);
  const topSection = (subParts[0] || "").toLowerCase();
  const isNews = subParts.length === 0;
  const isArmory = topSection === "armory";
  const isAddons = topSection === "addons";
  const isLogs = topSection === "logs";
  const isMarket = topSection === "market";
  const isGuides = topSection === "guides";
  const isGuilds = topSection === "guilds" || topSection === "guild";
  const isPacks = topSection === "packs";
  const isCodex =
    topSection === "codex" ||
    topSection === "db" ||
    topSection === "maps" ||
    topSection === "area" ||
    topSection === "item" ||
    topSection === "spell" ||
    topSection === "quest" ||
    topSection === "npc" ||
    topSection === "object";

  const returnToPath = safeInternalPath(
    location.href || location.pathname,
    "/",
  );
  const bnetSignInUrl = sharedClient.getWebBnetSignInUrl(returnToPath);

  useEffect(() => {
    if (typeof window === "undefined" || !webSession?.user?.id) {
      setScopeBannerDismissed(false);
      return;
    }
    try {
      const key = `lf_hide_wow_scope_banner_${webSession.user.id}`;
      setScopeBannerDismissed(window.sessionStorage.getItem(key) === "1");
    } catch {
      setScopeBannerDismissed(false);
    }
  }, [webSession?.user?.id]);

  function dismissScopeBanner() {
    setScopeBannerDismissed(true);
    if (typeof window !== "undefined" && webSession?.user?.id) {
      try {
        window.sessionStorage.setItem(
          `lf_hide_wow_scope_banner_${webSession.user.id}`,
          "1",
        );
      } catch {
        // ignore
      }
    }
  }

  function requestSignIn() {
    if (typeof window !== "undefined") {
      window.location.href = bnetSignInUrl;
    }
  }

  function requestBnetProfileScope() {
    setHasBnetProfileScope(false);
    setScopeBannerDismissed(false);
    requestSignIn();
  }

  useEffect(() => {
    if (!webSession?.user?.id) {
      setMyArmoryChars([]);
      return;
    }
    let cancelled = false;
    void sharedClient
      .getMyArmoryCharacters()
      .then((res) => {
        if (cancelled) return;
        setMyArmoryChars(res.characters || []);
        if (typeof res.hasBnetProfileScope === "boolean") {
          setHasBnetProfileScope(res.hasBnetProfileScope);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [webSession?.user?.id, openUserMenu]);

  async function handleDropdownSyncCharacters() {
    if (!webSession) return;
    if (!hasBnetProfileScope) {
      requestBnetProfileScope();
      return;
    }
    setSyncingDropdownChars(true);
    try {
      const res = await sharedClient.syncBnetCharacters();
      if (res.requiresReauth) {
        requestBnetProfileScope();
        return;
      }
      setHasBnetProfileScope(true);
      if (res.characters) {
        setMyArmoryChars(res.characters);
      }
      showToast(
        res.syncedCount > 0
          ? `Synced ${res.syncedCount} Battle.net character${res.syncedCount === 1 ? "" : "s"}`
          : "Character sync up to date",
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), true);
    } finally {
      setSyncingDropdownChars(false);
    }
  }

  const sortedDropdownChars = useMemo(() => {
    return [...myArmoryChars].sort(
      (a, b) =>
        Number(b.flavor === activeFlavor) - Number(a.flavor === activeFlavor) ||
        b.level - a.level ||
        b.avgItemLevel - a.avgItemLevel ||
        a.name.localeCompare(b.name),
    );
  }, [myArmoryChars, activeFlavor]);

  const ctxValue = useMemo(
    () => ({
      activeFlavor,
      setActiveFlavor: (f: string) => {
        const norm = normalizeGameFlavor(f);
        setActiveFlavorState(norm);
        saveFlavorPreference(norm);
      },
      activeRegion,
      setActiveRegion: (r: GameRegion) => {
        setActiveRegionState(r);
        setClientRegion(r);
      },
      webSession,
      setWebSession,
      bnetSignInUrl,
      requestSignIn,
      hasBnetProfileScope,
      requestBnetProfileScope,
      myArmoryChars,
      setMyArmoryChars,
      plannerSeed,
      setPlannerSeed,
      focusGlobalSearch: (prefill?: string) => {
        if (prefill !== undefined) {
          setOmniQuery(prefill);
        }
        if (
          omniInputRef.current &&
          omniInputRef.current.offsetParent !== null
        ) {
          omniInputRef.current.focus();
          const len = (prefill ?? omniInputRef.current.value).length;
          requestAnimationFrame(() => {
            omniInputRef.current?.setSelectionRange(len, len);
          });
        } else {
          setMobileSearchOpen(true);
        }
      },
      openGuildsModal: () => setGuildsOpen(true),
      showToast,
    }),
    [
      activeFlavor,
      activeRegion,
      webSession,
      hasBnetProfileScope,
      bnetSignInUrl,
      myArmoryChars,
      plannerSeed,
    ],
  );

  return (
    <WebShellContext.Provider value={ctxValue}>
      <div className="lf-site-root" data-flavor={currentFlavorInfo.id}>
        {/* ARCHITECTURAL PUBLICATION MASTHEAD */}
        <header className="lf-site-topbar">
          <div className="lf-site-topbar-inner">
            <div className="lf-topbar-left">
              <div className="lf-topbar-flavor" ref={flavorMenuRef}>
                <button
                  type="button"
                  className={`lf-flavor-pill-btn ${openFlavorMenu ? "open" : ""}`}
                  onClick={() => {
                    setOpenUserMenu(false);
                    setMobileSearchOpen(false);
                    setOpenFlavorMenu((v) => !v);
                  }}
                  title="Switch World of Warcraft edition"
                >
                  <span className={`flavor-dot ${currentFlavorInfo.id}`} />
                  <span className="lf-flavor-label-full">
                    {currentFlavorInfo.shortLabel}
                  </span>
                  <span className="lf-flavor-label-short">
                    {currentFlavorInfo.id === "forever"
                      ? "Forever"
                      : currentFlavorInfo.id === "classic_era"
                        ? "Classic"
                        : currentFlavorInfo.id === "classic_anniversary"
                          ? "TBC"
                          : currentFlavorInfo.id === "classic"
                            ? "MoP"
                            : "Retail"}
                  </span>
                  <span className="lf-edition-patch lf-desktop-only">
                    {currentFlavorInfo.patchTag}
                  </span>
                  <span className="lf-chevron">▾</span>
                </button>

                {openFlavorMenu && (
                  <div className="lf-top-dropdown lf-desktop-dropdown">
                    <div className="lf-top-dropdown-label">Select Edition</div>
                    {GAME_FLAVORS.map((f) => (
                      <button
                        key={f.id}
                        type="button"
                        className={`lf-top-dropdown-item ${f.id === currentFlavorInfo.id ? "active" : ""}`}
                        onClick={() => handleSelectFlavor(f.id)}
                      >
                        <span className={`flavor-dot ${f.id}`} />
                        <span>{f.label}</span>
                        <span className="lf-slug-hint">{f.patchTag}</span>
                      </button>
                    ))}
                  </div>
                )}
              </div>

              <div
                className="lf-region-toggle"
                role="group"
                aria-label="Game region"
                title="Switch region (US / EU)"
              >
                {GAME_REGIONS.map((reg) => (
                  <button
                    key={reg}
                    type="button"
                    aria-pressed={activeRegion === reg}
                    className={`lf-region-toggle-btn ${activeRegion === reg ? "active" : ""}`}
                    onClick={() => handleSelectRegion(reg)}
                  >
                    {reg.toUpperCase()}
                  </button>
                ))}
              </div>

              <span className="lf-topbar-sep lf-desktop-only" aria-hidden="true" />

              <nav
                className="lf-topbar-nav lf-desktop-only"
                aria-label="Primary sections"
              >
                <Link
                  to="/{-$flavor}"
                  params={{ flavor: currentFlavorInfo.slug }}
                  activeOptions={{ exact: true }}
                  preload="intent"
                  className={`lf-topnav-link ${isNews ? "active" : ""}`.trim()}
                >
                  News
                </Link>
                <Link
                  to="/{-$flavor}/codex"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className={`lf-topnav-link ${isCodex ? "active" : ""}`}
                >
                  Codex
                </Link>
                <Link
                  to="/{-$flavor}/armory"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className={`lf-topnav-link ${isArmory ? "active" : ""}`}
                >
                  Armory
                </Link>
                <Link
                  to="/{-$flavor}/market"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className={`lf-topnav-link ${isMarket ? "active" : ""}`}
                >
                  Market
                </Link>
                <Link
                  to="/{-$flavor}/guides"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className={`lf-topnav-link ${isGuides ? "active" : ""}`}
                >
                  Guides
                </Link>
                <Link
                  to="/{-$flavor}/logs"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className={`lf-topnav-link ${isLogs ? "active" : ""}`}
                >
                  Logs
                </Link>
                <Link
                  to="/{-$flavor}/guilds"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className={`lf-topnav-link ${isGuilds ? "active" : ""}`}
                >
                  Guilds
                </Link>
                <Link
                  to="/{-$flavor}/packs"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className={`lf-topnav-link ${isPacks ? "active" : ""}`}
                >
                  Packs
                </Link>
                <Link
                  to="/{-$flavor}/addons"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className={`lf-topnav-link ${isAddons ? "active" : ""}`}
                >
                  Addons
                </Link>
              </nav>
            </div>

            <div className="lf-topbar-right">
              <div className="lf-omnibar-wrap lf-desktop-only" ref={omniRef}>
                <form onSubmit={handleOmniSubmit} className="lf-omnibar-form">
                  <SearchIcon />
                  <input
                    ref={omniInputRef}
                    type="text"
                    placeholder={`Search ${currentFlavorInfo.shortLabel} (item:, quest:, spell:, npc:, guide:)…`}
                    value={omniQuery}
                    onFocus={() => {
                      if (omniHits.length > 0) setOmniOpen(true);
                    }}
                    onChange={(e) => setOmniQuery(e.currentTarget.value)}
                  />
                  {omniQuery ? (
                    <button
                      type="button"
                      className="lf-omnibar-clear"
                      aria-label="Clear search"
                      style={{
                        background: "transparent",
                        border: "none",
                        color: "var(--web-ink-muted, #94a3b8)",
                        cursor: "pointer",
                        fontSize: "15px",
                        lineHeight: 1,
                        padding: "0 4px",
                      }}
                      onClick={() => {
                        setOmniQuery("");
                        setOmniHits([]);
                        setOmniOpen(false);
                        const parts = stripFlavorSubParts(location.pathname);
                        if (
                          (parts[0] || "").toLowerCase() === "codex" &&
                          parts.length === 1
                        ) {
                          void navigate({
                            to: "/{-$flavor}/codex",
                            params: { flavor: currentFlavorInfo.slug },
                            search: {},
                            replace: true,
                          });
                        }
                        omniInputRef.current?.focus();
                      }}
                    >
                      ×
                    </button>
                  ) : (
                    <kbd className="lf-omnibar-kbd">/</kbd>
                  )}
                </form>

                {omniOpen && omniHits.length > 0 && (
                  <div className="lf-omnibar-dropdown">
                    <div className="lf-omnibar-head">
                      <span>{currentFlavorInfo.shortLabel} Codex Matches</span>
                      <span>Enter for full index</span>
                    </div>
                    {omniHits.map((hit) => (
                      <Link
                        key={`${hit.kind}-${hit.id}`}
                        to="/{-$flavor}/codex/$kind/$id"
                        params={{
                          flavor: currentFlavorInfo.slug,
                          kind: hit.kind,
                          id: String(hit.id),
                        }}
                        preload="intent"
                        className="lf-omnibar-hit"
                        onClick={() => {
                          setOmniOpen(false);
                          setOmniQuery("");
                        }}
                      >
                        <div className="lf-omnibar-hit-left">
                          {hit.kind === "item" || hit.kind === "spell" ? (
                            <WowIcon
                              icon={hit.icon}
                              quality={hit.quality}
                              isSpell={hit.kind === "spell"}
                              size={24}
                            />
                          ) : (
                            <span className={`lf-kind-tag ${hit.kind}`}>
                              {hit.kind.toUpperCase()}
                            </span>
                          )}
                          <div style={{ minWidth: 0 }}>
                            <div
                              className="lf-omnibar-hit-name"
                              style={{
                                color:
                                  hit.kind === "item"
                                    ? qualityHex(hit.quality)
                                    : "var(--web-ink)",
                              }}
                            >
                              {hit.name}
                            </div>
                            <div className="lf-omnibar-hit-meta">
                              {hit.subtitle || hit.kind}
                              {hit.zone ? ` · ${hit.zone}` : ""}
                            </div>
                          </div>
                        </div>
                        <span className="lf-omnibar-hit-id">#{hit.id}</span>
                      </Link>
                    ))}
                    <button
                      type="button"
                      className="lf-omnibar-hit"
                      style={{
                        width: "100%",
                        justifyContent: "center",
                        color: "var(--lf-gold-bright, #e4bf6b)",
                        fontSize: "0.8rem",
                        fontWeight: 600,
                        borderTop: "1px solid rgba(255,255,255,0.06)",
                      }}
                      onClick={() => {
                        const parsed = parseOmniPrefix(omniQuery);
                        setOmniOpen(false);
                        void navigate({
                          to: "/{-$flavor}/codex",
                          params: { flavor: currentFlavorInfo.slug },
                          search: {
                            ...(parsed.term ? { q: parsed.term } : {}),
                            ...(parsed.kind !== "all" && parsed.kind !== "guide"
                              ? { kind: parsed.kind }
                              : {}),
                          } as never,
                        });
                      }}
                    >
                      View all results for &ldquo;{parseOmniPrefix(omniQuery).term}&rdquo; →
                    </button>
                  </div>
                )}
              </div>

              <button
                type="button"
                className="lf-desktop-only lf-mini-btn"
                onClick={() => setCmdkOpen(true)}
                aria-label="Open command menu (Cmd+K / Ctrl+K)"
                title="Open command menu (Cmd+K / Ctrl+K)"
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  gap: 6,
                  padding: "6px 10px",
                  fontSize: "0.78rem",
                  whiteSpace: "nowrap",
                }}
              >
                <SearchIcon />
                <kbd style={{ fontFamily: "inherit", opacity: 0.8 }}>⌘K</kbd>
              </button>

              <button
                type="button"
                className="lf-mobile-icon-btn lf-mobile-only"
                onClick={() => {
                  setOpenFlavorMenu(false);
                  setOpenUserMenu(false);
                  setMobileSearchOpen(true);
                }}
                aria-label={`Search ${currentFlavorInfo.shortLabel} Codex`}
                title={`Search ${currentFlavorInfo.shortLabel} Codex`}
              >
                <SearchIcon />
              </button>

              <button
                type="button"
                className="lf-top-guild-btn"
                onClick={() => {
                  setOpenFlavorMenu(false);
                  setOpenUserMenu(false);
                  setMobileSearchOpen(false);
                  setGuildsOpen(true);
                }}
                title="Guilds & Private Sharing"
              >
                <ShieldIcon />
                <span className="lf-top-btn-label">Guilds</span>
              </button>

              {webSession ? (
                <div className="lf-top-user-wrap" ref={userMenuRef}>
                  <button
                    type="button"
                    className="lf-top-user-btn"
                    onClick={() => {
                      setOpenFlavorMenu(false);
                      setMobileSearchOpen(false);
                      setOpenUserMenu((v) => !v);
                    }}
                  >
                    <UserIcon />
                    <span className="lf-top-battletag">
                      {formatPublicHandle(webSession.user.battletag)}
                    </span>
                    <span className="lf-chevron">▾</span>
                  </button>

                  {openUserMenu && (
                    <div className="lf-top-dropdown right lf-desktop-dropdown" style={{ minWidth: 276 }}>
                      <div className="lf-top-dropdown-label">
                        {formatPublicHandle(webSession.user.battletag)}
                      </div>

                      <div className="lf-dropdown-armory-head">
                        <span>My Characters ({myArmoryChars.length})</span>
                        {hasBnetProfileScope ? (
                          <button
                            type="button"
                            className="lf-dropdown-sync-btn"
                            disabled={syncingDropdownChars}
                            onClick={() => void handleDropdownSyncCharacters()}
                          >
                            {syncingDropdownChars ? "Syncing…" : "↻ Sync BNet"}
                          </button>
                        ) : (
                          <a
                            href={bnetSignInUrl}
                            className="lf-dropdown-sync-btn"
                          >
                            Authorize BNet →
                          </a>
                        )}
                      </div>

                      {sortedDropdownChars.length > 0 ? (
                        <div className="lf-dropdown-char-list">
                          {sortedDropdownChars.slice(0, 8).map((ch) => {
                            const col = wowClassColor(ch.className);
                            const edShort = getFlavorInfo(ch.flavor).shortLabel;
                            return (
                              <Link
                                key={`${ch.flavor}:${ch.realmSlug}:${ch.name}`}
                                to="/{-$flavor}/armory/character/$realm/$name"
                                params={{
                                  flavor: flavorToSlug(ch.flavor),
                                  realm: ch.realmSlug,
                                  name:
                                    ch.flavor === "forever"
                                      ? ch.name.trim().toLowerCase().replace(/\s+/g, "-")
                                      : ch.name,
                                }}
                                preload="intent"
                                className="lf-dropdown-char-item"
                                onClick={() => setOpenUserMenu(false)}
                              >
                                <div className="lf-dropdown-char-left">
                                  <WowIcon
                                    icon={`classicon_${ch.className.toLowerCase().replace(/\s+/g, "")}`}
                                    size={22}
                                    alt={ch.className}
                                  />
                                  <div className="lf-dropdown-char-text">
                                    <strong style={{ color: col }}>
                                      {ch.name}
                                    </strong>
                                    <span>
                                      Lv {ch.level} {ch.className} · {ch.realm} ·{" "}
                                      {edShort}
                                    </span>
                                  </div>
                                </div>
                                {ch.avgItemLevel > 0 ? (
                                  <span className="lf-armory-ilvl-chip">
                                    {ch.avgItemLevel}
                                  </span>
                                ) : null}
                              </Link>
                            );
                          })}
                        </div>
                      ) : (
                        <div
                          style={{
                            padding: "4px 10px 8px",
                            fontSize: 11.5,
                            color: "var(--muted)",
                          }}
                        >
                          Click <strong>Sync BNet</strong> or run{" "}
                          <strong>LiteForgeCompanion</strong> to list your
                          characters here.
                        </div>
                      )}

                      <Link
                        to="/{-$flavor}/armory"
                        params={{ flavor: currentFlavorInfo.slug }}
                        preload="intent"
                        className="lf-top-dropdown-item"
                        onClick={() => setOpenUserMenu(false)}
                      >
                        <span>Character Armory</span>
                      </Link>
                      <Link
                        to="/{-$flavor}/armory/planner"
                        params={{ flavor: currentFlavorInfo.slug }}
                        preload="intent"
                        className="lf-top-dropdown-item"
                        onClick={() => {
                          setPlannerSeed(null);
                          setOpenUserMenu(false);
                        }}
                      >
                        <span>Gear &amp; Talent Planner</span>
                      </Link>
                      <button
                        type="button"
                        className="lf-top-dropdown-item"
                        onClick={() => {
                          setOpenUserMenu(false);
                          setWtfBackupsOpen(true);
                        }}
                      >
                        <CloudIcon />
                        <span>Cloud WTF Backups</span>
                      </button>
                      <button
                        type="button"
                        className="lf-top-dropdown-item"
                        onClick={() => {
                          setOpenUserMenu(false);
                          setGuildsOpen(true);
                        }}
                      >
                        <ShieldIcon />
                        <span>Guilds &amp; Invites</span>
                      </button>
                      <Link
                        to="/{-$flavor}/logs"
                        params={{ flavor: currentFlavorInfo.slug }}
                        preload="intent"
                        className="lf-top-dropdown-item"
                        onClick={() => setOpenUserMenu(false)}
                      >
                        <span>My Raid Logs</span>
                      </Link>
                      <Link
                        to="/{-$flavor}/packs"
                        params={{ flavor: currentFlavorInfo.slug }}
                        preload="intent"
                        className="lf-top-dropdown-item"
                        onClick={() => setOpenUserMenu(false)}
                      >
                        <span>My Packs</span>
                      </Link>
                      <a
                        href="https://github.com/jruhland/liteforge/releases/latest"
                        target="_blank"
                        rel="noopener noreferrer"
                        className="lf-top-dropdown-item"
                        onClick={() => setOpenUserMenu(false)}
                      >
                        <DownloadIcon />
                        <span>Desktop Client</span>
                        <ExternalLinkIcon />
                      </a>
                      <button
                        type="button"
                        className="lf-top-dropdown-item danger"
                        onClick={async () => {
                          setOpenUserMenu(false);
                          await sharedClient.logoutWebSession();
                          setWebSession(null);
                          showToast("Signed out");
                        }}
                      >
                        <span>Sign Out</span>
                      </button>
                    </div>
                  )}
                </div>
              ) : (
                <a href={bnetSignInUrl} className="lf-top-signin-btn">
                  <UserIcon />
                  <span>Sign In</span>
                </a>
              )}
            </div>
          </div>

          {/* MOBILE HORIZONTAL SECTION RAIL (Flush architectural sub-bar on <= 900px) */}
          <nav
            className="lf-mobile-subnav lf-mobile-only"
            aria-label="Mobile section navigation"
          >
            <Link
              to="/{-$flavor}"
              params={{ flavor: currentFlavorInfo.slug }}
              activeOptions={{ exact: true }}
              preload="intent"
              className={`lf-topnav-link ${isNews ? "active" : ""}`.trim()}
            >
              News
            </Link>
            <Link
              to="/{-$flavor}/codex"
              params={{ flavor: currentFlavorInfo.slug }}
              preload="intent"
              className={`lf-topnav-link ${isCodex ? "active" : ""}`}
            >
              Codex
            </Link>
            <Link
              to="/{-$flavor}/armory"
              params={{ flavor: currentFlavorInfo.slug }}
              preload="intent"
              className={`lf-topnav-link ${isArmory ? "active" : ""}`}
            >
              Armory
            </Link>
            <Link
              to="/{-$flavor}/market"
              params={{ flavor: currentFlavorInfo.slug }}
              preload="intent"
              className={`lf-topnav-link ${isMarket ? "active" : ""}`}
            >
              Market
            </Link>
            <Link
              to="/{-$flavor}/guides"
              params={{ flavor: currentFlavorInfo.slug }}
              preload="intent"
              className={`lf-topnav-link ${isGuides ? "active" : ""}`}
            >
              Guides
            </Link>
            <Link
              to="/{-$flavor}/logs"
              params={{ flavor: currentFlavorInfo.slug }}
              preload="intent"
              className={`lf-topnav-link ${isLogs ? "active" : ""}`}
            >
              Logs
            </Link>
            <Link
              to="/{-$flavor}/guilds"
              params={{ flavor: currentFlavorInfo.slug }}
              preload="intent"
              className={`lf-topnav-link ${isGuilds ? "active" : ""}`}
            >
              Guilds
            </Link>
            <Link
              to="/{-$flavor}/packs"
              params={{ flavor: currentFlavorInfo.slug }}
              preload="intent"
              className={`lf-topnav-link ${isPacks ? "active" : ""}`}
            >
              Packs
            </Link>
            <Link
              to="/{-$flavor}/addons"
              params={{ flavor: currentFlavorInfo.slug }}
              preload="intent"
              className={`lf-topnav-link ${isAddons ? "active" : ""}`}
            >
              Addons
            </Link>
          </nav>

          {webSession &&
            !hasBnetProfileScope &&
            myArmoryChars.length === 0 &&
            !scopeBannerDismissed && (
            <div
              className="lf-topbar-scope-banner"
              role="region"
              aria-label="Battle.net WoW Profile authorization"
            >
              <div className="lf-topbar-scope-inner">
                <div className="lf-topbar-scope-msg">
                  <span className="lf-topbar-scope-dot" aria-hidden="true" />
                  <span>
                    Grant Battle.net <strong>WoW Profile</strong> access once to
                    auto-sync your characters to Armory.
                  </span>
                </div>
                <div className="lf-topbar-scope-actions">
                  <a href={bnetSignInUrl} className="lf-topbar-scope-cta">
                    Authorize WoW Profile →
                  </a>
                  <button
                    type="button"
                    className="lf-topbar-scope-close"
                    onClick={dismissScopeBanner}
                    aria-label="Dismiss WoW Profile banner"
                    title="Dismiss"
                  >
                    ×
                  </button>
                </div>
              </div>
            </div>
          )}
        </header>

        {/* MAIN WEBSITE CONTENT */}
        <main className="lf-site-main">{children}</main>

        {/* ROOT-LEVEL TOAST & MOBILE OVERLAY SHEETS */}
        {toast && (
          <div className={`lf-web-toast ${toast.isErr ? "err" : ""}`}>
            {toast.msg}
          </div>
        )}

        {openFlavorMenu && (
          <div
            className="lf-mobile-sheet-backdrop lf-mobile-only"
            onClick={() => setOpenFlavorMenu(false)}
          >
            <div
              className="lf-mobile-sheet"
              onClick={(e) => e.stopPropagation()}
            >
              <div className="lf-mobile-sheet-head">
                <span>Select Edition</span>
                <button
                  type="button"
                  className="lf-mobile-sheet-close"
                  onClick={() => setOpenFlavorMenu(false)}
                >
                  Done
                </button>
              </div>
              <div className="lf-mobile-sheet-list">
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    padding: "6px 10px 10px",
                    borderBottom: "1px solid var(--web-border)",
                    marginBottom: 6,
                  }}
                >
                  <span className="meta" style={{ fontWeight: 600 }}>
                    Region
                  </span>
                  <div className="lf-region-toggle" role="group" aria-label="Mobile game region">
                    {GAME_REGIONS.map((reg) => (
                      <button
                        key={reg}
                        type="button"
                        aria-pressed={activeRegion === reg}
                        className={`lf-region-toggle-btn ${activeRegion === reg ? "active" : ""}`}
                        onClick={() => handleSelectRegion(reg)}
                      >
                        {reg.toUpperCase()}
                      </button>
                    ))}
                  </div>
                </div>
                {GAME_FLAVORS.map((f) => (
                  <button
                    key={f.id}
                    type="button"
                    className={`lf-top-dropdown-item ${f.id === currentFlavorInfo.id ? "active" : ""}`}
                    onClick={() => handleSelectFlavor(f.id)}
                  >
                    <span className={`flavor-dot ${f.id}`} />
                    <span>{f.label}</span>
                    <span className="lf-slug-hint">{f.patchTag}</span>
                  </button>
                ))}
              </div>
            </div>
          </div>
        )}

        {openUserMenu && webSession && (
          <div
            className="lf-mobile-sheet-backdrop lf-mobile-only"
            onClick={() => setOpenUserMenu(false)}
          >
            <div
              className="lf-mobile-sheet"
              onClick={(e) => e.stopPropagation()}
            >
              <div className="lf-mobile-sheet-head">
                <span>{formatPublicHandle(webSession.user.battletag)}</span>
                <button
                  type="button"
                  className="lf-mobile-sheet-close"
                  onClick={() => setOpenUserMenu(false)}
                >
                  Close
                </button>
              </div>
              <div className="lf-mobile-sheet-list">
                <div className="lf-dropdown-armory-head">
                  <span>My Characters ({myArmoryChars.length})</span>
                  {hasBnetProfileScope ? (
                    <button
                      type="button"
                      className="lf-dropdown-sync-btn"
                      disabled={syncingDropdownChars}
                      onClick={() => void handleDropdownSyncCharacters()}
                    >
                      {syncingDropdownChars ? "Syncing…" : "↻ Sync BNet"}
                    </button>
                  ) : (
                    <a
                      href={bnetSignInUrl}
                      className="lf-dropdown-sync-btn"
                    >
                      Authorize BNet →
                    </a>
                  )}
                </div>

                {sortedDropdownChars.length > 0 ? (
                  <div className="lf-dropdown-char-list">
                    {sortedDropdownChars.slice(0, 8).map((ch) => {
                      const col = wowClassColor(ch.className);
                      const edShort = getFlavorInfo(ch.flavor).shortLabel;
                      return (
                        <Link
                          key={`${ch.flavor}:${ch.realmSlug}:${ch.name}`}
                          to="/{-$flavor}/armory/character/$realm/$name"
                          params={{
                            flavor: flavorToSlug(ch.flavor),
                            realm: ch.realmSlug,
                            name:
                              ch.flavor === "forever"
                                ? ch.name.trim().toLowerCase().replace(/\s+/g, "-")
                                : ch.name,
                          }}
                          preload="intent"
                          className="lf-dropdown-char-item"
                          onClick={() => setOpenUserMenu(false)}
                        >
                          <div className="lf-dropdown-char-left">
                            <WowIcon
                              icon={`classicon_${ch.className.toLowerCase().replace(/\s+/g, "")}`}
                              size={22}
                              alt={ch.className}
                            />
                            <div className="lf-dropdown-char-text">
                              <strong style={{ color: col }}>{ch.name}</strong>
                              <span>
                                Lv {ch.level} {ch.className} · {ch.realm} ·{" "}
                                {edShort}
                              </span>
                            </div>
                          </div>
                          {ch.avgItemLevel > 0 ? (
                            <span className="lf-armory-ilvl-chip">
                              {ch.avgItemLevel}
                            </span>
                          ) : null}
                        </Link>
                      );
                    })}
                  </div>
                ) : null}

                <Link
                  to="/{-$flavor}/armory"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className="lf-top-dropdown-item"
                  onClick={() => setOpenUserMenu(false)}
                >
                  <span>Character Armory</span>
                </Link>
                <Link
                  to="/{-$flavor}/armory/planner"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className="lf-top-dropdown-item"
                  onClick={() => {
                    setPlannerSeed(null);
                    setOpenUserMenu(false);
                  }}
                >
                  <span>Gear &amp; Talent Planner</span>
                </Link>
                <button
                  type="button"
                  className="lf-top-dropdown-item"
                  onClick={() => {
                    setOpenUserMenu(false);
                    setWtfBackupsOpen(true);
                  }}
                >
                  <CloudIcon />
                  <span>Cloud WTF Backups</span>
                </button>
                <button
                  type="button"
                  className="lf-top-dropdown-item"
                  onClick={() => {
                    setOpenUserMenu(false);
                    setGuildsOpen(true);
                  }}
                >
                  <ShieldIcon />
                  <span>Guilds &amp; Invites</span>
                </button>
                <Link
                  to="/{-$flavor}/logs"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className="lf-top-dropdown-item"
                  onClick={() => setOpenUserMenu(false)}
                >
                  <span>My Raid Logs</span>
                </Link>
                <Link
                  to="/{-$flavor}/packs"
                  params={{ flavor: currentFlavorInfo.slug }}
                  preload="intent"
                  className="lf-top-dropdown-item"
                  onClick={() => setOpenUserMenu(false)}
                >
                  <span>My Packs</span>
                </Link>
                <a
                  href="https://github.com/jruhland/liteforge/releases/latest"
                  target="_blank"
                  rel="noopener noreferrer"
                  className="lf-top-dropdown-item"
                  onClick={() => setOpenUserMenu(false)}
                >
                  <DownloadIcon />
                  <span>Desktop Client</span>
                  <ExternalLinkIcon />
                </a>
                <button
                  type="button"
                  className="lf-top-dropdown-item danger"
                  onClick={async () => {
                    setOpenUserMenu(false);
                    await sharedClient.logoutWebSession();
                    setWebSession(null);
                    showToast("Signed out");
                  }}
                >
                  <span>Sign Out</span>
                </button>
              </div>
            </div>
          </div>
        )}

        {mobileSearchOpen && (
          <div
            className="lf-mobile-sheet-backdrop"
            onClick={() => setMobileSearchOpen(false)}
          >
            <div
              className="lf-mobile-search-sheet"
              onClick={(e) => e.stopPropagation()}
            >
              <form
                onSubmit={handleOmniSubmit}
                className="lf-mobile-search-bar"
              >
                <SearchIcon />
                <input
                  ref={mobileSearchInputRef}
                  type="search"
                  placeholder={`Search ${currentFlavorInfo.shortLabel} (item:, quest:, spell:, npc:, guide:)…`}
                  value={omniQuery}
                  onChange={(e) => setOmniQuery(e.currentTarget.value)}
                />
                {omniQuery && (
                  <button
                    type="button"
                    className="lf-mobile-search-clear"
                    onClick={() => setOmniQuery("")}
                    aria-label="Clear search"
                  >
                    ×
                  </button>
                )}
                <button
                  type="button"
                  className="lf-mobile-sheet-close"
                  onClick={() => setMobileSearchOpen(false)}
                >
                  Cancel
                </button>
              </form>

              {omniHits.length > 0 ? (
                <div className="lf-mobile-search-results">
                  {omniHits.map((hit) => (
                    <Link
                      key={`${hit.kind}-${hit.id}`}
                      to="/{-$flavor}/codex/$kind/$id"
                      params={{
                        flavor: currentFlavorInfo.slug,
                        kind: hit.kind,
                        id: String(hit.id),
                      }}
                      preload="intent"
                      className="lf-omnibar-hit"
                      onClick={() => {
                        setMobileSearchOpen(false);
                        setOmniQuery("");
                      }}
                    >
                      <div className="lf-omnibar-hit-left">
                        <span className={`lf-kind-tag ${hit.kind}`}>
                          {hit.kind.toUpperCase()}
                        </span>
                        <div style={{ minWidth: 0 }}>
                          <div
                            className="lf-omnibar-hit-name"
                            style={{
                              color:
                                hit.kind === "item"
                                  ? qualityHex(hit.quality)
                                  : "var(--web-ink)",
                            }}
                          >
                            {hit.name}
                          </div>
                          <div className="lf-omnibar-hit-meta">
                            {hit.subtitle || hit.kind}
                            {hit.zone ? ` · ${hit.zone}` : ""}
                          </div>
                        </div>
                      </div>
                      <span className="lf-omnibar-hit-id">#{hit.id}</span>
                    </Link>
                  ))}
                </div>
              ) : omniQuery.trim().length >= 2 ? (
                <div className="lf-mobile-search-hint">
                  Press Search to browse all {currentFlavorInfo.shortLabel}{" "}
                  Codex entries for &ldquo;{omniQuery.trim()}&rdquo;.
                </div>
              ) : (
                <div className="lf-mobile-search-quick">
                  <span className="meta">Index:</span>
                  <Link
                    to="/{-$flavor}/codex"
                    params={{ flavor: currentFlavorInfo.slug }}
                    onClick={() => setMobileSearchOpen(false)}
                  >
                    Codex
                  </Link>
                  <Link
                    to="/{-$flavor}/armory"
                    params={{ flavor: currentFlavorInfo.slug }}
                    onClick={() => setMobileSearchOpen(false)}
                  >
                    Armory
                  </Link>
                  <Link
                    to="/{-$flavor}/market"
                    params={{ flavor: currentFlavorInfo.slug }}
                    onClick={() => setMobileSearchOpen(false)}
                  >
                    Market
                  </Link>
                  <Link
                    to="/{-$flavor}/logs"
                    params={{ flavor: currentFlavorInfo.slug }}
                    onClick={() => setMobileSearchOpen(false)}
                  >
                    Logs
                  </Link>
                  <Link
                    to="/{-$flavor}/addons"
                    params={{ flavor: currentFlavorInfo.slug }}
                    onClick={() => setMobileSearchOpen(false)}
                  >
                    Addons
                  </Link>
                </div>
              )}
            </div>
          </div>
        )}

        {/* STRUCTURED 4-COLUMN EDITORIAL FOOTER */}
        <footer className="lf-site-footer">
          <div className="lf-site-footer-grid">
            <div className="lf-footer-col brand-col">
              <div className="lf-footer-brand">
                <BrandMark />
                <span className="lf-footer-wordmark">LiteForge</span>
              </div>
              <p className="lf-footer-copy">
                Independent World of Warcraft developer Blue Tracker, crowdsourced
                Codex encyclopedia, Auction House price index, and combat log
                analytics.
              </p>
            </div>

            <div className="lf-footer-col">
              <div className="lf-footer-heading">Editions</div>
              {GAME_FLAVORS.map((f) => (
                <Link
                  key={f.id}
                  to="/{-$flavor}"
                  params={{ flavor: f.slug }}
                  activeOptions={{ exact: true }}
                  preload="intent"
                  className="lf-footer-link"
                >
                  <span>{f.shortLabel}</span>
                  <span className="lf-footer-meta">{f.patchTag}</span>
                </Link>
              ))}
            </div>

            <div className="lf-footer-col">
              <div className="lf-footer-heading">
                {currentFlavorInfo.shortLabel} Index
              </div>
              <Link
                to="/{-$flavor}"
                params={{ flavor: currentFlavorInfo.slug }}
                activeOptions={{ exact: true }}
                preload="intent"
                className="lf-footer-link"
              >
                Blue Tracker &amp; News
              </Link>
              <Link
                to="/{-$flavor}/codex"
                params={{ flavor: currentFlavorInfo.slug }}
                preload="intent"
                className="lf-footer-link"
              >
                Codex Encyclopedia
              </Link>
              <Link
                to="/{-$flavor}/armory"
                params={{ flavor: currentFlavorInfo.slug }}
                preload="intent"
                className="lf-footer-link"
              >
                Character Armory &amp; Planner
              </Link>
              <Link
                to="/{-$flavor}/market"
                params={{ flavor: currentFlavorInfo.slug }}
                preload="intent"
                className="lf-footer-link"
              >
                Auction House Market
              </Link>
              <Link
                to="/{-$flavor}/logs"
                params={{ flavor: currentFlavorInfo.slug }}
                preload="intent"
                className="lf-footer-link"
              >
                Combat Logs &amp; Rankings
              </Link>
              <Link
                to="/{-$flavor}/packs"
                params={{ flavor: currentFlavorInfo.slug }}
                preload="intent"
                className="lf-footer-link"
              >
                Leveling &amp; Addon Packs
              </Link>
              <Link
                to="/{-$flavor}/addons"
                params={{ flavor: currentFlavorInfo.slug }}
                preload="intent"
                className="lf-footer-link"
              >
                Addon Directory
              </Link>
            </div>

            <div className="lf-footer-col">
              <div className="lf-footer-heading">Tools &amp; Addons</div>
              <a
                href="https://github.com/jruhland/liteforge/releases/latest"
                target="_blank"
                rel="noopener noreferrer"
                className="lf-footer-link"
              >
                <span>LiteForge Desktop</span>
                <span className="lf-footer-meta">Win · Mac · Linux</span>
              </a>
              <a
                href="https://github.com/jruhland/liteforge/releases/latest/download/LiteForgeCompanion.zip"
                target="_blank"
                rel="noopener noreferrer"
                className="lf-footer-link"
              >
                <span>LiteForge Companion</span>
                <span className="lf-footer-meta">.zip</span>
              </a>
              <button
                type="button"
                className="lf-footer-btn-link"
                onClick={() => setGuildsOpen(true)}
              >
                Guilds &amp; Private Sharing
              </button>
              <a
                href="https://github.com/jruhland/liteforge"
                target="_blank"
                rel="noopener noreferrer"
                className="lf-footer-link"
              >
                <span>Source Repository</span>
                <span className="lf-footer-meta">GitHub</span>
              </a>
            </div>
          </div>

          <div
            style={{
              maxWidth: 1280,
              margin: "24px auto 0",
              paddingTop: 16,
              borderTop: "1px solid var(--border)",
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              gap: 12,
              flexWrap: "wrap",
              fontSize: 12,
              color: "var(--text-muted, #9ca3af)",
            }}
          >
            <span>
              Unofficial fan project · World of Warcraft &amp; Battle.net are trademarks of Blizzard Entertainment, Inc.
            </span>
            <div style={{ display: "flex", gap: 16, alignItems: "center" }}>
              <Link
                to="/terms"
                preload="intent"
                className="lf-footer-link"
                style={{ fontSize: 12, padding: 0 }}
              >
                Terms of Service
              </Link>
              <Link
                to="/privacy"
                preload="intent"
                className="lf-footer-link"
                style={{ fontSize: 12, padding: 0 }}
              >
                Privacy Policy
              </Link>
            </div>
          </div>
        </footer>

        <GuildsModal
          open={guildsOpen}
          onClose={() => setGuildsOpen(false)}
          activeFlavor={activeFlavor}
          authUser={webSession?.user ?? null}
          loginUrl={bnetSignInUrl}
          showToast={showToast}
        />
        <CloudWtfBackupsModal
          open={wtfBackupsOpen}
          onClose={() => setWtfBackupsOpen(false)}
          activeFlavor={activeFlavor}
          authUser={webSession?.user ?? null}
          loginUrl={bnetSignInUrl}
          showToast={showToast}
        />
        <CommandPalette
          open={cmdkOpen}
          onOpenChange={setCmdkOpen}
          activeFlavor={activeFlavor}
          onNavigatePath={(path) => {
            void navigate({ to: path });
          }}
          onSelectFlavor={handleSelectFlavor}
          onOpenGuildsModal={() => setGuildsOpen(true)}
          onOpenWtfBackups={() => setWtfBackupsOpen(true)}
        />
      </div>
    </WebShellContext.Provider>
  );
}
