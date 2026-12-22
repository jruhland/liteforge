import { safeInternalPath } from "./safeUrl";
import type {
  ArmoryBnetSyncResponse,
  ArmoryBuildDetail,
  ArmoryBuildSummary,
  ArmoryCharacterDetail,
  ArmoryCharacterSummary,
  CodexFactionEntry,
  CommunityGuideDetail,
  CommunityGuideSummary,
  CrafterDirectoryEntry,
  ArmoryMyCharactersResponse,
  CodexComment,
  CodexEntityKind,
  CodexItemDetail,
  CodexNpcDetail,
  CodexObjectDetail,
  CodexQuestDetail,
  CodexSearchResponse,
  CodexSpellDetail,
  CodexStats,
  CodexSyncSummary,
  CodexZoneOverview,
  CodexZoneSummary,
  DesktopArchivedCombatLogFile,
  DesktopClientLoggingStatus,
  DesktopLocalCombatLogPreview,
  DiscordNewsFeed,
  LiteForgeGuild,
  LogCharacterProfile,
  LogFightDetailPayload,
  LogRankingsResponse,
  LogRawEventsPage,
  LogReportListItem,
  LogReportOverview,
  LogUploadResponse,
  NewsFeedResponse,
  NewsPostDetail,
  SaveArmoryBuildInput,
  SharedAuthSession,
  SharedAuthUser,
  SharedCloudWtfBackup,
  SharedCloudWtfBackupListResponse,
  ShareVisibility,
  WebAddonCatalogResponse,
  WebCommunityPackListResponse,
  WebRealmMarketResponse,
  WebRealmSummary,
} from "./types";
import { flavorToSlug } from "./flavors";

export const DEFAULT_SERVER_BASE = "https://lite-forge.app";

export function isTauriDesktop(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

let customServerBase = "";
const WEB_AUTH_STORAGE_KEY = "liteforge_web_auth_v1";

export function loadWebAuthSession(): SharedAuthSession | null {
  if (isTauriDesktop() || typeof window === "undefined" || typeof window.localStorage === "undefined") return null;
  try {
    const raw = localStorage.getItem(WEB_AUTH_STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as SharedAuthSession;
    if (parsed?.token && parsed?.user?.battletag) return parsed;
  } catch {
    // ignore
  }
  return null;
}

export function formatPublicHandle(raw?: string | null): string {
  const s = (raw ?? "").trim();
  if (!s) return "Adventurer";
  if (s === "[deleted]") return "[deleted]";
  const base = s.split("#")[0]?.trim();
  return base || "Adventurer";
}

export function syncWebCookieUser(user: SharedAuthUser | null) {
  if (!user) return;
  const cur = loadWebAuthSession();
  saveWebAuthSession({
    token: cur?.token || "cookie",
    user,
  });
}

function saveWebAuthSession(sess: SharedAuthSession | null) {
  if (isTauriDesktop() || typeof window === "undefined" || typeof window.localStorage === "undefined") return;
  try {
    if (sess) {
      localStorage.setItem(WEB_AUTH_STORAGE_KEY, JSON.stringify(sess));
    } else {
      localStorage.removeItem(WEB_AUTH_STORAGE_KEY);
    }
  } catch {
    // ignore
  }
}

export function webAuthHeaders(): Record<string, string> {
  const sess = loadWebAuthSession();
  return sess?.token && sess.token !== "cookie"
    ? { Authorization: `Bearer ${sess.token}` }
    : {};
}

export function setSharedServerBase(baseUrl?: string | null) {
  customServerBase = (baseUrl ?? "").trim().replace(/\/+$/, "");
}

export function resolveApiBase(): string {
  if (customServerBase) return customServerBase;
  if (typeof window === "undefined") {
    const internal =
      typeof process !== "undefined"
        ? process.env?.LITEFORGE_INTERNAL_API?.trim()
        : undefined;
    return (internal || "http://127.0.0.1:8080").replace(/\/+$/, "");
  }
  if (!isTauriDesktop() && window.location) {
    // On the hosted Web app (or Vite web dev proxy), call same-origin relative /api/v1/...
    const proto = window.location.protocol;
    if (proto === "http:" || proto === "https:") {
      return "";
    }
  }
  return DEFAULT_SERVER_BASE;
}

/**
 * Single canonical Battle.net OAuth sign-in / authorization URL for LiteForge Web.
 * Always hits `/api/v1/auth/bnet/authorize` directly (bypassing the desktop-only `/auth/login`
 * interstitial page) and stays relative during both SSR and browser hydration so the server
 * never emits `127.0.0.1:8080` into `<a href>` links.
 */
export function buildWebBnetSignInUrl(returnToPath = "/"): string {
  const safeReturn = safeInternalPath(returnToPath, "/");
  const base =
    customServerBase || (isTauriDesktop() ? DEFAULT_SERVER_BASE : "");
  return `${base}/api/v1/auth/bnet/authorize?return_to=${encodeURIComponent(safeReturn)}`;
}

const inflightGetRequests = new Map<string, Promise<unknown>>();
const clientSeedCache = new Map<string, { data: unknown; expiresAt: number }>();

export function seedSharedClientCache(relPathAndQuery: string, data: unknown, ttlMs = 12_000) {
  if (typeof window === "undefined") return;
  clientSeedCache.set(relPathAndQuery, {
    data,
    expiresAt: Date.now() + ttlMs,
  });
}

async function getJson<T>(relPathAndQuery: string): Promise<T> {
  if (typeof window !== "undefined") {
    const seeded = clientSeedCache.get(relPathAndQuery);
    if (seeded) {
      clientSeedCache.delete(relPathAndQuery);
      if (Date.now() < seeded.expiresAt) {
        return seeded.data as T;
      }
    }
  }

  if (
    isTauriDesktop() &&
    (relPathAndQuery.startsWith("/api/v1/db/") ||
      relPathAndQuery.startsWith("/api/v1/armory/"))
  ) {
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      return await invoke<T>("codex_fetch_json", {
        relPathAndQuery,
      });
    } catch {
      // Fall back to direct HTTPS fetch if Tauri bridge throws or older binary
    }
  }
  if (isTauriDesktop() && relPathAndQuery.startsWith("/api/v1/logs/")) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>("logs_fetch_json", {
      relPathAndQuery,
    });
  }

  if (typeof window !== "undefined") {
    const existing = inflightGetRequests.get(relPathAndQuery);
    if (existing) return existing as Promise<T>;
  }

  const url = `${resolveApiBase()}${relPathAndQuery}`;
  const reqPromise = (async () => {
    const resp = await fetch(url, {
      credentials: "same-origin",
      headers: { Accept: "application/json", ...webAuthHeaders() },
    });
    if (!resp.ok) {
      let errMsg = `HTTP ${resp.status}`;
      try {
        const j = await resp.json();
        if (j && typeof j.error === "string") errMsg = j.error;
      } catch {
        // ignore
      }
      throw new Error(errMsg);
    }
    return (await resp.json()) as T;
  })();

  if (typeof window !== "undefined") {
    inflightGetRequests.set(relPathAndQuery, reqPromise);
    void reqPromise.finally(() => {
      if (inflightGetRequests.get(relPathAndQuery) === reqPromise) {
        inflightGetRequests.delete(relPathAndQuery);
      }
    });
  }

  return reqPromise;
}

export const sharedClient = {
  getCodexStats(flavor = "forever"): Promise<CodexStats> {
    return getJson<CodexStats>(
      `/api/v1/db/stats?flavor=${encodeURIComponent(flavor)}`,
    );
  },

  listCodexZones(flavor = "forever"): Promise<CodexZoneSummary[]> {
    return getJson<CodexZoneSummary[]>(
      `/api/v1/db/zones?flavor=${encodeURIComponent(flavor)}`,
    );
  },

  getCodexZoneOverview(
    zoneName: string,
    flavor = "forever",
  ): Promise<CodexZoneOverview> {
    const qs = new URLSearchParams({
      flavor: flavor || "forever",
      name: zoneName.trim(),
    });
    return getJson<CodexZoneOverview>(`/api/v1/db/zone?${qs.toString()}`);
  },

  searchCodex(params: {
    q: string;
    kind?: CodexEntityKind;
    flavor?: string;
    zone?: string;
    slot?: number;
    limit?: number;
    includeUnverified?: boolean;
  }): Promise<CodexSearchResponse> {
    const qs = new URLSearchParams();
    if (params.q.trim()) qs.set("q", params.q.trim());
    if (params.kind) qs.set("kind", params.kind);
    qs.set("flavor", params.flavor || "forever");
    if (params.zone?.trim()) qs.set("zone", params.zone.trim());
    if (params.slot && params.slot >= 1 && params.slot <= 19) {
      qs.set("slot", String(params.slot));
    }
    if (params.limit) qs.set("limit", String(params.limit));
    if (params.includeUnverified === false) {
      qs.set("includeUnverified", "false");
    } else if (params.includeUnverified === true) {
      qs.set("includeUnverified", "true");
    }
    return getJson<CodexSearchResponse>(`/api/v1/db/search?${qs.toString()}`);
  },

  getCodexItem(id: number, flavor = "forever"): Promise<CodexItemDetail> {
    return getJson<CodexItemDetail>(
      `/api/v1/db/item/${id}?flavor=${encodeURIComponent(flavor)}`,
    );
  },

  getCodexQuest(id: number, flavor = "forever"): Promise<CodexQuestDetail> {
    return getJson<CodexQuestDetail>(
      `/api/v1/db/quest/${id}?flavor=${encodeURIComponent(flavor)}`,
    );
  },

  getCodexNpc(id: number, flavor = "forever"): Promise<CodexNpcDetail> {
    return getJson<CodexNpcDetail>(
      `/api/v1/db/npc/${id}?flavor=${encodeURIComponent(flavor)}`,
    );
  },

  getCodexObject(id: number, flavor = "forever"): Promise<CodexObjectDetail> {
    return getJson<CodexObjectDetail>(
      `/api/v1/db/object/${id}?flavor=${encodeURIComponent(flavor)}`,
    );
  },

  listCodexAreas(opts: {
    flavor?: string;
    q?: string;
    limit?: number;
  }): Promise<{ flavor: string; areas: import("./types").CodexAreaSummary[] }> {
    const p = new URLSearchParams();
    p.set("flavor", opts.flavor || "forever");
    if (opts.q && opts.q.trim()) p.set("q", opts.q.trim());
    if (opts.limit) p.set("limit", String(opts.limit));
    return getJson<{ flavor: string; areas: import("./types").CodexAreaSummary[] }>(
      `/api/v1/db/areas?${p.toString()}`,
    );
  },

  getCodexArea(
    areaId: number,
    flavor = "forever",
  ): Promise<import("./types").CodexAreaDetail> {
    return getJson<import("./types").CodexAreaDetail>(
      `/api/v1/db/area/${areaId}?flavor=${encodeURIComponent(flavor)}`,
    );
  },

  getCodexSpell(id: number, flavor = "forever"): Promise<CodexSpellDetail> {
    return getJson<CodexSpellDetail>(
      `/api/v1/db/spell/${id}?flavor=${encodeURIComponent(flavor)}`,
    );
  },

  listCodexComments(params: {
    flavor: string;
    kind: string;
    id: number;
  }): Promise<{ comments: CodexComment[] }> {
    const qs = new URLSearchParams({
      flavor: params.flavor || "forever",
      kind: params.kind,
      id: String(params.id),
    });
    return getJson<{ comments: CodexComment[] }>(
      `/api/v1/db/comments?${qs.toString()}`,
    );
  },

  async postCodexComment(params: {
    flavor: string;
    kind: string;
    id: number;
    body: string;
    parentId?: number | null;
    patchTag?: string;
  }): Promise<CodexComment> {
    if (isTauriDesktop()) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<CodexComment>("server_api_request", {
        method: "POST",
        relPathAndQuery: "/api/v1/db/comments",
        body: params,
      });
    }
    const resp = await fetch(`${resolveApiBase()}/api/v1/db/comments`, {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        ...webAuthHeaders(),
      },
      body: JSON.stringify(params),
    });
    if (!resp.ok) {
      let errMsg = `HTTP ${resp.status}`;
      try {
        const j = await resp.json();
        if (j?.error) errMsg = j.error;
      } catch {
        // ignore
      }
      throw new Error(errMsg);
    }
    return (await resp.json()) as CodexComment;
  },

  async editCodexComment(
    commentId: number,
    body: string,
  ): Promise<{ ok: boolean; id: number; body: string; updatedAt: number }> {
    const rel = `/api/v1/db/comments/${commentId}/edit`;
    if (isTauriDesktop()) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke("server_api_request", {
        method: "POST",
        relPathAndQuery: rel,
        body: { body },
      });
    }
    const resp = await fetch(`${resolveApiBase()}${rel}`, {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        ...webAuthHeaders(),
      },
      body: JSON.stringify({ body }),
    });
    if (!resp.ok) {
      let errMsg = `HTTP ${resp.status}`;
      try {
        const j = await resp.json();
        if (j?.error) errMsg = j.error;
      } catch {
        // ignore
      }
      throw new Error(errMsg);
    }
    return resp.json();
  },

  async voteCodexComment(
    commentId: number,
    vote: -1 | 0 | 1,
  ): Promise<{
    ok: boolean;
    commentId: number;
    score: number;
    viewerVote: number;
  }> {
    const rel = `/api/v1/db/comments/${commentId}/vote`;
    if (isTauriDesktop()) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke("server_api_request", {
        method: "POST",
        relPathAndQuery: rel,
        body: { vote },
      });
    }
    const resp = await fetch(`${resolveApiBase()}${rel}`, {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        ...webAuthHeaders(),
      },
      body: JSON.stringify({ vote }),
    });
    if (!resp.ok) {
      let errMsg = `HTTP ${resp.status}`;
      try {
        const j = await resp.json();
        if (j?.error) errMsg = j.error;
      } catch {
        // ignore
      }
      throw new Error(errMsg);
    }
    return resp.json();
  },

  async deleteCodexComment(
    commentId: number,
  ): Promise<{ ok: boolean; softDeleted?: boolean }> {
    if (isTauriDesktop()) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<{ ok: boolean; softDeleted?: boolean }>(
        "server_api_request",
        {
          method: "DELETE",
          relPathAndQuery: `/api/v1/db/comments/${commentId}`,
          body: null,
        },
      );
    }
    const resp = await fetch(
      `${resolveApiBase()}/api/v1/db/comments/${commentId}`,
      {
        method: "DELETE",
        credentials: "same-origin",
        headers: { Accept: "application/json", ...webAuthHeaders() },
      },
    );
    if (!resp.ok) {
      let errMsg = `HTTP ${resp.status}`;
      try {
        const j = await resp.json();
        if (j?.error) errMsg = j.error;
      } catch {
        // ignore
      }
      throw new Error(errMsg);
    }
    return (await resp.json().catch(() => ({ ok: true }))) as {
      ok: boolean;
      softDeleted?: boolean;
    };
  },

  async syncPassiveCodexFromClient(client: unknown): Promise<CodexSyncSummary> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<CodexSyncSummary>("sync_codex_from_client", { client });
  },

  // ==========================================================================
  // Mirrored Official Blue Posts & Patch News API
  // ==========================================================================

  async listGuildRankings(flavor: string): Promise<
    Array<{
      rank: number;
      guildId: number;
      name: string;
      slug: string;
      realm: string;
      flavor: string;
      faction: string;
      memberCount: number;
      uniqueBossesKilled: number;
      totalBossKills: number;
      totalReports: number;
      bestKillMs: number | null;
      latestKillAt: number | null;
    }>
  > {
    const res = await getJson<{
      rankings?: Array<{
        rank: number;
        guildId: number;
        name: string;
        slug: string;
        realm: string;
        flavor: string;
        faction: string;
        memberCount: number;
        uniqueBossesKilled: number;
        totalBossKills: number;
        totalReports: number;
        bestKillMs: number | null;
        latestKillAt: number | null;
      }>;
    }>(`/api/v1/guilds/rankings?flavor=${encodeURIComponent(flavor || "forever")}`);
    return Array.isArray(res?.rankings) ? res.rankings : [];
  },

  listNews(params: {
    flavor?: string;
    region?: string;
    badge?: string;
    q?: string;
    limit?: number;
    offset?: number;
  }): Promise<NewsFeedResponse> {
    const qs = new URLSearchParams();
    qs.set("flavor", params.flavor || "forever");
    if (params.region) qs.set("region", params.region);
    if (params.badge && params.badge !== "all") qs.set("badge", params.badge);
    if (params.q?.trim()) qs.set("q", params.q.trim());
    if (params.limit) qs.set("limit", String(params.limit));
    if (params.offset) qs.set("offset", String(params.offset));
    return getJson<NewsFeedResponse>(`/api/v1/news?${qs.toString()}`);
  },

  getNewsRssUrl(flavorSlug: string, region = "us"): string {
    const cleanFlavor = (flavorSlug || "forever").trim().toLowerCase();
    const cleanRegion = (region || "us").trim().toLowerCase();
    const origin =
      typeof window !== "undefined" &&
      !isTauriDesktop() &&
      window.location?.origin
        ? window.location.origin
        : DEFAULT_SERVER_BASE;
    return `${origin}/${encodeURIComponent(cleanFlavor)}/rss.xml?region=${encodeURIComponent(cleanRegion)}`;
  },

  async listDiscordNewsFeeds(): Promise<DiscordNewsFeed[]> {
    const resp = await fetch(`${resolveApiBase()}/api/v1/news/discord-feeds`, {
      credentials: "same-origin",
      headers: { Accept: "application/json", ...webAuthHeaders() },
    });
    if (!resp.ok) {
      const j = await resp.json().catch(() => ({}));
      throw new Error((j as { error?: string })?.error || `HTTP ${resp.status}`);
    }
    const data = (await resp.json()) as { feeds?: DiscordNewsFeed[] };
    return data.feeds ?? [];
  },

  async createDiscordNewsFeed(input: {
    name?: string;
    flavor: string;
    region: string;
    webhookUrl: string;
  }): Promise<DiscordNewsFeed> {
    const resp = await fetch(`${resolveApiBase()}/api/v1/news/discord-feeds`, {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        ...webAuthHeaders(),
      },
      body: JSON.stringify(input),
    });
    const j = (await resp.json().catch(() => ({}))) as {
      feed?: DiscordNewsFeed;
      error?: string;
    };
    if (!resp.ok || !j.feed) {
      throw new Error(j.error || `HTTP ${resp.status}`);
    }
    return j.feed;
  },

  async updateDiscordNewsFeed(
    id: number,
    patch: {
      name?: string;
      flavor?: string;
      region?: string;
      webhookUrl?: string;
      enabled?: boolean;
    },
  ): Promise<void> {
    const resp = await fetch(
      `${resolveApiBase()}/api/v1/news/discord-feeds/${id}`,
      {
        method: "PUT",
        credentials: "same-origin",
        headers: {
          "Content-Type": "application/json",
          Accept: "application/json",
          ...webAuthHeaders(),
        },
        body: JSON.stringify(patch),
      },
    );
    if (!resp.ok) {
      const j = (await resp.json().catch(() => ({}))) as { error?: string };
      throw new Error(j.error || `HTTP ${resp.status}`);
    }
  },

  async deleteDiscordNewsFeed(id: number): Promise<void> {
    const resp = await fetch(
      `${resolveApiBase()}/api/v1/news/discord-feeds/${id}`,
      {
        method: "DELETE",
        credentials: "same-origin",
        headers: { Accept: "application/json", ...webAuthHeaders() },
      },
    );
    if (!resp.ok) {
      const j = (await resp.json().catch(() => ({}))) as { error?: string };
      throw new Error(j.error || `HTTP ${resp.status}`);
    }
  },

  async syncDiscordNewsFeed(
    id: number,
  ): Promise<{ ok: boolean; posted: number; edited: number; error?: string }> {
    const resp = await fetch(
      `${resolveApiBase()}/api/v1/news/discord-feeds/${id}/sync`,
      {
        method: "POST",
        credentials: "same-origin",
        headers: { Accept: "application/json", ...webAuthHeaders() },
      },
    );
    const j = (await resp.json().catch(() => ({}))) as {
      ok?: boolean;
      posted?: number;
      edited?: number;
      error?: string;
    };
    if (!resp.ok) {
      throw new Error(j.error || `HTTP ${resp.status}`);
    }
    return {
      ok: Boolean(j.ok),
      posted: j.posted ?? 0,
      edited: j.edited ?? 0,
      error: j.error,
    };
  },

  getNewsPost(idOrSlug: string): Promise<NewsPostDetail> {
    return getJson<NewsPostDetail>(
      `/api/v1/news/${encodeURIComponent(idOrSlug.trim())}`,
    );
  },

  // ==========================================================================
  // LiteForge Guilds API (Web Cookie & Desktop Bearer)
  // ==========================================================================

  async listMyGuilds(): Promise<LiteForgeGuild[]> {
    if (isTauriDesktop()) {
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        const res = await invoke<{ guilds: LiteForgeGuild[] }>(
          "server_api_request",
          {
            method: "GET",
            relPathAndQuery: "/api/v1/guilds",
            body: null,
          },
        );
        return res.guilds ?? [];
      } catch {
        return [];
      }
    }
    const resp = await fetch(`${resolveApiBase()}/api/v1/guilds`, {
      credentials: "same-origin",
      headers: { Accept: "application/json", ...webAuthHeaders() },
    });
    if (!resp.ok) return [];
    const j = (await resp.json()) as { guilds?: LiteForgeGuild[] };
    return j.guilds ?? [];
  },

  async createGuild(params: {
    name: string;
    realm: string;
    flavor: string;
    faction: string;
  }): Promise<LiteForgeGuild> {
    if (isTauriDesktop()) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<LiteForgeGuild>("server_api_request", {
        method: "POST",
        relPathAndQuery: "/api/v1/guilds",
        body: params,
      });
    }
    const resp = await fetch(`${resolveApiBase()}/api/v1/guilds`, {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        ...webAuthHeaders(),
      },
      body: JSON.stringify(params),
    });
    const j = await resp.json();
    if (!resp.ok) throw new Error(j?.error || `HTTP ${resp.status}`);
    return j as LiteForgeGuild;
  },

  async joinGuild(inviteCode: string): Promise<LiteForgeGuild> {
    if (isTauriDesktop()) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<LiteForgeGuild>("server_api_request", {
        method: "POST",
        relPathAndQuery: "/api/v1/guilds/join",
        body: { inviteCode },
      });
    }
    const resp = await fetch(`${resolveApiBase()}/api/v1/guilds/join`, {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        ...webAuthHeaders(),
      },
      body: JSON.stringify({ inviteCode }),
    });
    const j = await resp.json();
    if (!resp.ok) throw new Error(j?.error || `HTTP ${resp.status}`);
    return j as LiteForgeGuild;
  },

  async leaveGuild(guildId: number): Promise<void> {
    if (isTauriDesktop()) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("server_api_request", {
        method: "DELETE",
        relPathAndQuery: `/api/v1/guilds/${guildId}`,
        body: null,
      });
      return;
    }
    const resp = await fetch(`${resolveApiBase()}/api/v1/guilds/${guildId}`, {
      method: "DELETE",
      credentials: "same-origin",
      headers: { Accept: "application/json", ...webAuthHeaders() },
    });
    if (!resp.ok) {
      const j = await resp.json().catch(() => null);
      throw new Error(j?.error || `HTTP ${resp.status}`);
    }
  },

  searchAddonCatalog(params: {
    flavor?: string;
    q?: string;
    category?: string;
    sort?: string;
  }): Promise<WebAddonCatalogResponse> {
    const qs = new URLSearchParams();
    qs.set("flavor", params.flavor || "forever");
    if (params.q?.trim()) qs.set("q", params.q.trim());
    if (params.category && params.category !== "all") {
      qs.set("category", params.category);
    }
    if (params.sort) qs.set("sort", params.sort);
    return getJson<WebAddonCatalogResponse>(
      `/api/v1/addons/catalog?${qs.toString()}`,
    );
  },

  listRealms(flavor?: string): Promise<WebRealmSummary[]> {
    const qs = flavor ? `?flavor=${encodeURIComponent(flavor)}` : "";
    return getJson<WebRealmSummary[]>(`/api/v1/realms${qs}`);
  },

  getRealmMarket(params: {
    flavor: string;
    region: string;
    ruleset: string;
    realm: string;
    days?: number;
    limit?: number;
    q?: string;
  }): Promise<WebRealmMarketResponse> {
    const qs = new URLSearchParams({
      flavor: params.flavor,
      region: params.region,
      ruleset: params.ruleset,
      realm: params.realm,
      days: String(params.days ?? 30),
    });
    if (params.limit && params.limit > 0) qs.set("limit", String(params.limit));
    if (params.q && params.q.trim()) qs.set("q", params.q.trim());
    return getJson<WebRealmMarketResponse>(`/api/v1/market?${qs.toString()}`);
  },

  listCommunityPacks(params: {
    kind?: string;
    flavor?: string;
    faction?: string;
    q?: string;
    scope?: "public" | "guild" | "mine";
    guildId?: number | null;
    sort?: string;
  }): Promise<WebCommunityPackListResponse> {
    const qs = new URLSearchParams();
    if (params.kind && params.kind !== "all") qs.set("kind", params.kind);
    if (params.flavor && params.flavor !== "all") qs.set("flavor", params.flavor);
    if (params.faction && params.faction !== "all") qs.set("faction", params.faction);
    if (params.q?.trim()) qs.set("q", params.q.trim());
    if (params.scope && params.scope !== "public") qs.set("scope", params.scope);
    if (params.guildId) qs.set("guildId", String(params.guildId));
    if (params.sort) qs.set("sort", params.sort);
    return getJson<WebCommunityPackListResponse>(`/api/v1/packs?${qs.toString()}`);
  },

  getCommunityPackDetail(packId: string): Promise<{
    summary: WebCommunityPackListResponse["packs"][number];
    payload: unknown;
  }> {
    return getJson(`/api/v1/packs/${encodeURIComponent(packId)}`);
  },

  // ==========================================================================
  // LiteForge Combat Logs API (Shared Desktop & Web)
  // ==========================================================================

  listLogReports(params: {
    flavor?: string;
    zone?: string;
    q?: string;
    mine?: boolean;
    scope?: "public" | "guild" | "mine";
    guildId?: number | null;
    limit?: number;
  }): Promise<LogReportListItem[]> {
    const qs = new URLSearchParams();
    if (params.flavor) qs.set("flavor", params.flavor);
    if (params.zone?.trim()) qs.set("zone", params.zone.trim());
    if (params.q?.trim()) qs.set("q", params.q.trim());
    if (params.mine) qs.set("mine", "true");
    if (params.scope && params.scope !== "public") qs.set("scope", params.scope);
    if (params.guildId) qs.set("guildId", String(params.guildId));
    if (params.limit) qs.set("limit", String(params.limit));
    return getJson<LogReportListItem[]>(`/api/v1/logs/reports?${qs.toString()}`);
  },

  async updateLogReportVisibility(params: {
    code: string;
    visibility: ShareVisibility;
    guildId?: number | null;
  }): Promise<{
    ok: boolean;
    visibility: ShareVisibility;
    guildId?: number | null;
    guildName?: string | null;
  }> {
    const path = `/api/v1/logs/reports/${encodeURIComponent(params.code.trim())}/visibility`;
    const body = {
      visibility: params.visibility,
      guildId: params.guildId ?? null,
    };
    if (isTauriDesktop()) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke("server_api_request", {
        method: "POST",
        relPathAndQuery: path,
        body,
      });
    }
    const resp = await fetch(`${resolveApiBase()}${path}`, {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        ...webAuthHeaders(),
      },
      body: JSON.stringify(body),
    });
    const j = await resp.json();
    if (!resp.ok) throw new Error(j?.error || `HTTP ${resp.status}`);
    return j;
  },

  getLogReportOverview(code: string): Promise<LogReportOverview> {
    return getJson<LogReportOverview>(
      `/api/v1/logs/reports/${encodeURIComponent(code.trim())}`,
    );
  },

  getLogFightDetail(
    code: string,
    fightId: number,
  ): Promise<LogFightDetailPayload> {
    return getJson<LogFightDetailPayload>(
      `/api/v1/logs/reports/${encodeURIComponent(code.trim())}/fights/${fightId}`,
    );
  },

  getLogRawEvents(params: {
    code: string;
    fightId?: number | null;
    eventType?: string;
    actor?: string;
    q?: string;
    offset?: number;
    limit?: number;
  }): Promise<LogRawEventsPage> {
    const qs = new URLSearchParams();
    if (params.fightId && params.fightId > 0) {
      qs.set("fightId", String(params.fightId));
    }
    if (params.eventType && params.eventType !== "all") {
      qs.set("eventType", params.eventType);
    }
    if (params.actor?.trim()) qs.set("actor", params.actor.trim());
    if (params.q?.trim()) qs.set("q", params.q.trim());
    if (params.offset != null) qs.set("offset", String(params.offset));
    if (params.limit != null) qs.set("limit", String(params.limit));
    return getJson<LogRawEventsPage>(
      `/api/v1/logs/reports/${encodeURIComponent(params.code.trim())}/events?${qs.toString()}`,
    );
  },

  getRawLogDownloadUrl(code: string): string {
    return `${resolveApiBase()}/api/v1/logs/reports/${encodeURIComponent(code.trim())}/raw`;
  },

  getWebReportUrl(
    code: string,
    fightId?: number | null,
    flavor?: string | null,
  ): string {
    const base =
      customServerBase ||
      (!isTauriDesktop() && typeof window !== "undefined"
        ? window.location.origin
        : DEFAULT_SERVER_BASE);
    const prefix = flavor ? `/${flavorToSlug(flavor)}` : "";
    return fightId
      ? `${base}${prefix}/logs/report/${encodeURIComponent(code.trim())}/${fightId}`
      : `${base}${prefix}/logs/report/${encodeURIComponent(code.trim())}`;
  },

  getLogRankings(params: {
    flavor?: string;
    encounterId?: number | null;
    className?: string;
    specName?: string;
    metric?: "dps" | "hps";
  }): Promise<LogRankingsResponse> {
    const qs = new URLSearchParams();
    qs.set("flavor", params.flavor || "forever");
    if (params.encounterId) qs.set("encounterId", String(params.encounterId));
    if (params.className) qs.set("className", params.className);
    if (params.specName) qs.set("specName", params.specName);
    if (params.metric) qs.set("metric", params.metric);
    return getJson<LogRankingsResponse>(
      `/api/v1/logs/rankings?${qs.toString()}`,
    );
  },

  getCharacterLogsProfile(params: {
    flavor?: string;
    realm?: string;
    name: string;
  }): Promise<LogCharacterProfile> {
    const qs = new URLSearchParams();
    qs.set("flavor", params.flavor || "forever");
    if (params.realm?.trim()) qs.set("realm", params.realm.trim());
    qs.set("name", params.name.trim());
    return getJson<LogCharacterProfile>(
      `/api/v1/logs/character?${qs.toString()}`,
    );
  },

  async uploadRawBrowserCombatLog(params: {
    file: File;
    flavor: string;
    realm?: string;
    title?: string;
    uploader?: string;
    visibility?: ShareVisibility;
    guildId?: number | null;
    reportCode?: string | null;
    autoMerge?: boolean;
  }): Promise<LogUploadResponse> {
    const webSess =
      loadWebAuthSession() ?? (await this.verifyWebAuthSession());
    if (!webSess?.user) {
      throw new Error("Sign in with Battle.net first to upload combat logs.");
    }
    const qs = new URLSearchParams();
    qs.set("flavor", params.flavor || "forever");
    if (params.realm?.trim()) qs.set("realm", params.realm.trim());
    if (params.title?.trim()) qs.set("title", params.title.trim());
    if (params.uploader?.trim()) qs.set("uploader", params.uploader.trim());
    if (params.visibility) qs.set("visibility", params.visibility);
    if (params.guildId) qs.set("guildId", String(params.guildId));
    if (params.reportCode?.trim()) qs.set("reportCode", params.reportCode.trim());
    if (typeof params.autoMerge === "boolean") {
      qs.set("autoMerge", params.autoMerge ? "true" : "false");
    }

    const isAlreadyGz = params.file.name.toLowerCase().endsWith(".gz");
    let bodyBlob: Blob = params.file;
    const headers: Record<string, string> = {
      Accept: "application/json",
      ...webAuthHeaders(),
    };

    if (isAlreadyGz) {
      headers["Content-Encoding"] = "gzip";
    } else if (typeof CompressionStream !== "undefined") {
      try {
        const compressedStream = params.file
          .stream()
          .pipeThrough(new CompressionStream("gzip"));
        bodyBlob = await new Response(compressedStream).blob();
        headers["Content-Encoding"] = "gzip";
      } catch {
        bodyBlob = params.file;
      }
    }

    const url = `${resolveApiBase()}/api/v1/logs/upload-raw?${qs.toString()}`;
    const resp = await fetch(url, {
      method: "POST",
      credentials: "same-origin",
      headers,
      body: bodyBlob,
    });
    if (!resp.ok) {
      let msg = `Upload failed (HTTP ${resp.status})`;
      try {
        const j = await resp.json();
        if (j?.error) msg = j.error;
      } catch {
        // ignore
      }
      throw new Error(msg);
    }
    return (await resp.json()) as LogUploadResponse;
  },

  async inspectDesktopCombatLogs(
    client: unknown,
  ): Promise<DesktopClientLoggingStatus> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DesktopClientLoggingStatus>("inspect_local_combat_logs", {
      client,
    });
  },

  async enableDesktopAdvancedLogging(client: unknown): Promise<boolean> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<boolean>("enable_client_advanced_logging", { client });
  },

  async uploadDesktopCombatLog(
    client: unknown,
    logPath: string,
    title?: string,
    archiveAfterUpload = true,
    visibility: ShareVisibility = "public",
    guildId?: number | null,
    reportCode?: string | null,
    autoMerge?: boolean,
  ): Promise<LogUploadResponse> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<LogUploadResponse>("upload_local_combat_log", {
      client,
      logPath,
      title: title?.trim() || null,
      visibility,
      guildId: guildId ?? null,
      archiveAfterUpload,
      reportCode: reportCode?.trim() || null,
      autoMerge: typeof autoMerge === "boolean" ? autoMerge : null,
    });
  },

  async previewDesktopCombatLog(
    client: unknown,
    logPath: string,
    title?: string,
  ): Promise<DesktopLocalCombatLogPreview> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DesktopLocalCombatLogPreview>("preview_local_combat_log", {
      client,
      logPath,
      title: title?.trim() || null,
    });
  },

  async queryDesktopLocalRawEvents(params: {
    logPath: string;
    startLine?: number | null;
    endLine?: number | null;
    eventType?: string;
    actor?: string;
    q?: string;
    offset?: number;
    limit?: number;
  }): Promise<LogRawEventsPage> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<LogRawEventsPage>("query_local_combat_log_events", {
      logPath: params.logPath,
      startLine: params.startLine ?? null,
      endLine: params.endLine ?? null,
      eventType: params.eventType || "all",
      actor: params.actor?.trim() || "",
      q: params.q?.trim() || "",
      offset: params.offset ?? 0,
      limit: params.limit ?? 150,
    });
  },

  async archiveDesktopCombatLog(
    client: unknown,
    logPath: string,
    rotateOriginal = true,
  ): Promise<DesktopArchivedCombatLogFile> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DesktopArchivedCombatLogFile>("archive_local_combat_log", {
      client,
      logPath,
      rotateOriginal,
    });
  },

  async deleteDesktopCombatLogFile(
    client: unknown,
    filePath: string,
  ): Promise<boolean> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<boolean>("delete_local_combat_log_file", {
      client,
      filePath,
    });
  },

  async revealDesktopPath(path: string): Promise<void> {
    if (!isTauriDesktop()) return;
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke<void>("reveal_in_file_manager", { path });
  },

  async openExternalUrl(url: string): Promise<void> {
    if (isTauriDesktop()) {
      const { openUrl } = await import("@tauri-apps/plugin-opener");
      await openUrl(url);
      return;
    }
    if (typeof window !== "undefined") {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  },

  async deleteLogReport(code: string): Promise<void> {
    if (isTauriDesktop()) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("logs_delete_report", { code });
      return;
    }
    const resp = await fetch(
      `${resolveApiBase()}/api/v1/logs/reports/${encodeURIComponent(code)}`,
      {
        method: "DELETE",
        credentials: "same-origin",
        headers: { ...webAuthHeaders() },
      },
    );
    if (!resp.ok) {
      throw new Error(`Delete failed (HTTP ${resp.status})`);
    }
  },

  // ==========================================================================
  // Character Armory & Standalone Gear / Talent Planner API
  // ==========================================================================

  getMyArmoryCharacters(): Promise<ArmoryMyCharactersResponse> {
    return getJson<ArmoryMyCharactersResponse>("/api/v1/armory/my-characters");
  },

  async syncBnetCharacters(): Promise<ArmoryBnetSyncResponse> {
    const rel = "/api/v1/armory/sync-bnet";
    if (isTauriDesktop()) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<ArmoryBnetSyncResponse>("server_api_request", {
        method: "POST",
        relPathAndQuery: rel,
        body: {},
      });
    }
    const resp = await fetch(`${resolveApiBase()}${rel}`, {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        ...webAuthHeaders(),
      },
      body: "{}",
    });
    if (!resp.ok) {
      let errMsg = `Character sync failed (HTTP ${resp.status})`;
      try {
        const j = await resp.json();
        if (j?.error) errMsg = j.error;
      } catch {
        // ignore
      }
      throw new Error(errMsg);
    }
    return (await resp.json()) as ArmoryBnetSyncResponse;
  },

  async listCommunityGuides(params?: {
    flavor?: string;
    category?: string;
    q?: string;
    scope?: "all" | "mine" | "guild";
  }): Promise<{
    flavor: string;
    isReviewer: boolean;
    guides: CommunityGuideSummary[];
  }> {
    const qs = new URLSearchParams();
    if (params?.flavor) qs.set("flavor", params.flavor);
    if (params?.category) qs.set("category", params.category);
    if (params?.q?.trim()) qs.set("q", params.q.trim());
    if (params?.scope) qs.set("scope", params.scope);
    const suffix = qs.toString() ? `?${qs.toString()}` : "";
    const resp = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guides${suffix}`, {
      headers: webAuthHeaders(),
    });
    if (!resp.ok) throw new Error(`Failed (${resp.status})`);
    return resp.json();
  },

  async getCommunityGuide(slug: string): Promise<CommunityGuideDetail> {
    const resp = await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/guides/${encodeURIComponent(slug)}`,
      { headers: webAuthHeaders() },
    );
    if (!resp.ok) throw new Error(`Failed (${resp.status})`);
    return resp.json();
  },

  async createCommunityGuide(payload: {
    flavor: string;
    title: string;
    category: string;
    classTag?: string;
    summary?: string;
    bodyMd: string;
    visibility: "private" | "guild" | "public";
    guildId?: number | null;
  }): Promise<{ ok: boolean; slug: string; visibility: string; reviewStatus: string }> {
    const resp = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guides`, {
      method: "POST",
      headers: { ...webAuthHeaders(), "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    if (!resp.ok) {
      const err = await resp.json().catch(() => ({}));
      throw new Error((err as { error?: string }).error || `Failed (${resp.status})`);
    }
    return resp.json();
  },

  async updateCommunityGuide(
    slug: string,
    payload: {
      flavor: string;
      title: string;
      category: string;
      classTag?: string;
      summary?: string;
      bodyMd: string;
      visibility: "private" | "guild" | "public";
      guildId?: number | null;
    },
  ): Promise<{ ok: boolean; slug: string; visibility: string; reviewStatus: string }> {
    const resp = await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/guides/${encodeURIComponent(slug)}`,
      {
        method: "PUT",
        headers: { ...webAuthHeaders(), "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      },
    );
    if (!resp.ok) {
      const err = await resp.json().catch(() => ({}));
      throw new Error((err as { error?: string }).error || `Failed (${resp.status})`);
    }
    return resp.json();
  },

  async deleteCommunityGuide(slug: string): Promise<void> {
    const resp = await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/guides/${encodeURIComponent(slug)}`,
      {
        method: "DELETE",
        headers: webAuthHeaders(),
      },
    );
    if (!resp.ok) {
      const err = await resp.json().catch(() => ({}));
      throw new Error((err as { error?: string }).error || `Failed (${resp.status})`);
    }
  },

  async listPendingGuides(): Promise<{ guides: CommunityGuideSummary[] }> {
    const resp = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guides/pending`, {
      headers: webAuthHeaders(),
    });
    if (!resp.ok) {
      const err = await resp.json().catch(() => ({}));
      throw new Error((err as { error?: string }).error || `Failed (${resp.status})`);
    }
    return resp.json();
  },

  async reviewCommunityGuide(
    slug: string,
    action: "approve" | "reject",
    note = "",
  ): Promise<void> {
    const resp = await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/guides/${encodeURIComponent(slug)}/review`,
      {
        method: "POST",
        headers: { ...webAuthHeaders(), "Content-Type": "application/json" },
        body: JSON.stringify({ action, note }),
      },
    );
    if (!resp.ok) {
      const err = await resp.json().catch(() => ({}));
      throw new Error((err as { error?: string }).error || `Failed (${resp.status})`);
    }
  },

  async listGuidesForEntity(params: {
    flavor: string;
    kind: string;
    id: number;
  }): Promise<{ guides: CommunityGuideSummary[] }> {
    const qs = new URLSearchParams({
      flavor: params.flavor,
      kind: params.kind,
      id: String(params.id),
    });
    const resp = await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/db/guides-for?${qs.toString()}`,
      { headers: webAuthHeaders() },
    );
    if (!resp.ok) return { guides: [] };
    return resp.json();
  },

  listCodexFactions(params?: {
    flavor?: string;
    q?: string;
    limit?: number;
  }): Promise<{ flavor: string; factions: CodexFactionEntry[] }> {
    const qs = new URLSearchParams();
    if (params?.flavor) qs.set("flavor", params.flavor);
    if (params?.q?.trim()) qs.set("q", params.q.trim());
    if (params?.limit) qs.set("limit", String(params.limit));
    const suffix = qs.toString() ? `?${qs.toString()}` : "";
    return getJson<{ flavor: string; factions: CodexFactionEntry[] }>(
      `/api/v1/db/factions${suffix}`,
    );
  },

  listCrafters(params?: {
    flavor?: string;
    q?: string;
    profession?: string;
    realm?: string;
    faction?: string;
    limit?: number;
  }): Promise<{ flavor: string; crafters: CrafterDirectoryEntry[] }> {
    const qs = new URLSearchParams();
    if (params?.flavor) qs.set("flavor", params.flavor);
    if (params?.q?.trim()) qs.set("q", params.q.trim());
    if (params?.profession?.trim()) qs.set("profession", params.profession.trim());
    if (params?.realm?.trim()) qs.set("realm", params.realm.trim());
    if (params?.faction?.trim()) qs.set("faction", params.faction.trim());
    if (params?.limit) qs.set("limit", String(params.limit));
    const suffix = qs.toString() ? `?${qs.toString()}` : "";
    return getJson<{ flavor: string; crafters: CrafterDirectoryEntry[] }>(
      `/api/v1/armory/crafters${suffix}`,
    );
  },

  listArmoryCharacters(params?: {
    flavor?: string;
    q?: string;
    className?: string;
    limit?: number;
  }): Promise<{ characters: ArmoryCharacterSummary[] }> {
    const qs = new URLSearchParams();
    if (params?.flavor) qs.set("flavor", params.flavor);
    if (params?.q?.trim()) qs.set("q", params.q.trim());
    if (params?.className?.trim()) qs.set("class", params.className.trim());
    if (params?.limit) qs.set("limit", String(params.limit));
    const suffix = qs.toString() ? `?${qs.toString()}` : "";
    return getJson<{ characters: ArmoryCharacterSummary[] }>(
      `/api/v1/armory/characters${suffix}`,
    );
  },

  getArmoryCharacter(
    realm: string,
    name: string,
    flavor?: string,
  ): Promise<ArmoryCharacterDetail> {
    const qs = flavor ? `?flavor=${encodeURIComponent(flavor)}` : "";
    return getJson<ArmoryCharacterDetail>(
      `/api/v1/armory/character/${encodeURIComponent(realm)}/${encodeURIComponent(name)}${qs}`,
    );
  },

  listArmoryBuilds(params?: {
    flavor?: string;
    className?: string;
    scope?: "all" | "mine";
    q?: string;
    limit?: number;
  }): Promise<{ builds: ArmoryBuildSummary[] }> {
    const qs = new URLSearchParams();
    if (params?.flavor) qs.set("flavor", params.flavor);
    if (params?.className?.trim()) qs.set("class", params.className.trim());
    if (params?.scope) qs.set("scope", params.scope);
    if (params?.q?.trim()) qs.set("q", params.q.trim());
    if (params?.limit) qs.set("limit", String(params.limit));
    const suffix = qs.toString() ? `?${qs.toString()}` : "";
    return getJson<{ builds: ArmoryBuildSummary[] }>(
      `/api/v1/armory/builds${suffix}`,
    );
  },

  getArmoryBuild(code: string): Promise<ArmoryBuildDetail> {
    return getJson<ArmoryBuildDetail>(
      `/api/v1/armory/builds/${encodeURIComponent(code)}`,
    );
  },

  async saveArmoryBuild(input: SaveArmoryBuildInput): Promise<ArmoryBuildDetail> {
    const rel = "/api/v1/armory/builds";
    if (isTauriDesktop()) {
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        return await invoke<ArmoryBuildDetail>("server_api_request", {
          method: "POST",
          relPathAndQuery: rel,
          body: input,
        });
      } catch {
        // Fall through to anonymous HTTPS POST when Desktop user is not signed in
      }
    }
    const resp = await fetch(`${resolveApiBase()}${rel}`, {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        ...webAuthHeaders(),
      },
      body: JSON.stringify(input),
    });
    if (!resp.ok) {
      let errMsg = `Failed saving build (HTTP ${resp.status})`;
      try {
        const j = await resp.json();
        if (j?.error) errMsg = j.error;
      } catch {
        // ignore
      }
      throw new Error(errMsg);
    }
    return (await resp.json()) as ArmoryBuildDetail;
  },

  async deleteArmoryBuild(code: string): Promise<{ ok: boolean }> {
    const rel = `/api/v1/armory/builds/${encodeURIComponent(code)}`;
    if (isTauriDesktop()) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<{ ok: boolean }>("server_api_request", {
        method: "DELETE",
        relPathAndQuery: rel,
        body: null,
      });
    }
    const resp = await fetch(`${resolveApiBase()}${rel}`, {
      method: "DELETE",
      credentials: "same-origin",
      headers: { Accept: "application/json", ...webAuthHeaders() },
    });
    if (!resp.ok) {
      let errMsg = `Delete failed (HTTP ${resp.status})`;
      try {
        const j = await resp.json();
        if (j?.error) errMsg = j.error;
      } catch {
        // ignore
      }
      throw new Error(errMsg);
    }
    return (await resp.json().catch(() => ({ ok: true }))) as { ok: boolean };
  },

  // ==========================================================================
  // Private Cloud WTF Backups (Web Account Inspector & Download)
  // ==========================================================================

  listCloudWtfBackups(flavor?: string): Promise<SharedCloudWtfBackupListResponse> {
    const qs = flavor ? `?flavor=${encodeURIComponent(flavor)}` : "";
    return getJson<SharedCloudWtfBackupListResponse>(
      `/api/v1/wtf-backups${qs}`,
    );
  },

  getCloudWtfBackupDownloadUrl(backupId: string): string {
    return `${resolveApiBase()}/api/v1/wtf-backups/${encodeURIComponent(backupId)}/download`;
  },

  async downloadCloudWtfBackup(backup: SharedCloudWtfBackup): Promise<void> {
    const url = `${resolveApiBase()}/api/v1/wtf-backups/${encodeURIComponent(backup.id)}/download`;
    const resp = await fetch(url, {
      method: "GET",
      credentials: "same-origin",
      headers: { ...webAuthHeaders() },
    });
    if (!resp.ok) {
      let errMsg = `Download failed (HTTP ${resp.status})`;
      try {
        const j = await resp.json();
        if (j?.error) errMsg = j.error;
      } catch {
        // ignore
      }
      throw new Error(errMsg);
    }
    const blob = await resp.blob();
    const safeFlavor = (backup.flavorDir || backup.flavor || "wtf").replace(
      /[^a-zA-Z0-9_-]/g,
      "_",
    );
    const safeLabel = (backup.label || "snapshot").replace(
      /[^a-zA-Z0-9_-]/g,
      "_",
    );
    const filename = `${safeFlavor}__${backup.originalTs}__${safeLabel}.zip`;
    const objUrl = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = objUrl;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    setTimeout(() => URL.revokeObjectURL(objUrl), 4000);
  },

  async deleteCloudWtfBackup(backupId: string): Promise<{ ok: boolean }> {
    const rel = `/api/v1/wtf-backups/${encodeURIComponent(backupId)}`;
    const resp = await fetch(`${resolveApiBase()}${rel}`, {
      method: "DELETE",
      credentials: "same-origin",
      headers: { Accept: "application/json", ...webAuthHeaders() },
    });
    if (!resp.ok) {
      let errMsg = `Delete failed (HTTP ${resp.status})`;
      try {
        const j = await resp.json();
        if (j?.error) errMsg = j.error;
      } catch {
        // ignore
      }
      throw new Error(errMsg);
    }
    return (await resp.json().catch(() => ({ ok: true }))) as { ok: boolean };
  },

  // ==========================================================================
  // Direct Battle.net OAuth Helpers (Web SPA)
  // ==========================================================================

  getWebBnetSignInUrl(returnToPath = "/"): string {
    return buildWebBnetSignInUrl(returnToPath);
  },

  async exchangeWebAuthCode(code: string): Promise<SharedAuthSession> {
    const resp = await fetch(`${resolveApiBase()}/api/v1/auth/exchange`, {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
      },
      body: JSON.stringify({ code: code.trim() }),
    });
    if (!resp.ok) {
      let msg = `Sign-in failed (HTTP ${resp.status})`;
      try {
        const j = await resp.json();
        if (j?.error) msg = j.error;
      } catch {
        // ignore
      }
      throw new Error(msg);
    }
    const sess = (await resp.json()) as SharedAuthSession;
    saveWebAuthSession(sess);
    return sess;
  },

  async verifyWebAuthSession(): Promise<SharedAuthSession | null> {
    const cur = loadWebAuthSession();
    try {
      const resp = await fetch(`${resolveApiBase()}/api/v1/auth/me`, {
        credentials: "same-origin",
        headers: {
          Accept: "application/json",
          ...webAuthHeaders(),
        },
      });
      if (resp.status === 401) {
        saveWebAuthSession(null);
        return null;
      }
      if (resp.ok) {
        const user = (await resp.json()) as SharedAuthUser;
        const updated: SharedAuthSession = {
          token: cur?.token || "cookie",
          user,
        };
        saveWebAuthSession(updated);
        return updated;
      }
    } catch {
      // keep cached session on transient offline error
    }
    return cur;
  },

  async logoutWebSession(): Promise<void> {
    const headers = webAuthHeaders();
    saveWebAuthSession(null);
    await fetch(`${resolveApiBase()}/api/v1/auth/logout`, {
      method: "POST",
      credentials: "same-origin",
      headers,
    }).catch(() => {});
  },
};
