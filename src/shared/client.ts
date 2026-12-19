import type {
  CodexEntityKind,
  CodexItemDetail,
  CodexNpcDetail,
  CodexObjectDetail,
  CodexQuestDetail,
  CodexSearchResponse,
  CodexStats,
  CodexSyncSummary,
  CodexZoneSummary,
  WebCommunityPackListResponse,
  WebRealmMarketResponse,
  WebRealmSummary,
} from "./types";

export const DEFAULT_SERVER_BASE = "https://liteforge-market.fly.dev";

export function isTauriDesktop(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

let customServerBase = "";

export function setSharedServerBase(baseUrl?: string | null) {
  customServerBase = (baseUrl ?? "").trim().replace(/\/+$/, "");
}

export function resolveApiBase(): string {
  if (customServerBase) return customServerBase;
  if (!isTauriDesktop() && typeof window !== "undefined" && window.location) {
    // On the hosted Web SPA (or Vite web dev proxy), call same-origin relative /api/v1/...
    const proto = window.location.protocol;
    if (proto === "http:" || proto === "https:") {
      return "";
    }
  }
  return DEFAULT_SERVER_BASE;
}

async function getJson<T>(relPathAndQuery: string): Promise<T> {
  if (isTauriDesktop() && relPathAndQuery.startsWith("/api/v1/db/")) {
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      return await invoke<T>("codex_fetch_json", {
        relPathAndQuery,
      });
    } catch {
      // Fall back to direct HTTPS fetch if Tauri bridge throws or older binary
    }
  }

  const url = `${resolveApiBase()}${relPathAndQuery}`;
  const resp = await fetch(url, {
    headers: { Accept: "application/json" },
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

  searchCodex(params: {
    q: string;
    kind?: CodexEntityKind;
    flavor?: string;
    zone?: string;
    limit?: number;
  }): Promise<CodexSearchResponse> {
    const qs = new URLSearchParams();
    if (params.q.trim()) qs.set("q", params.q.trim());
    if (params.kind) qs.set("kind", params.kind);
    qs.set("flavor", params.flavor || "forever");
    if (params.zone?.trim()) qs.set("zone", params.zone.trim());
    if (params.limit) qs.set("limit", String(params.limit));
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

  async syncPassiveCodexFromClient(client: unknown): Promise<CodexSyncSummary> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<CodexSyncSummary>("sync_codex_from_client", { client });
  },

  // Web Market & Community Packs helpers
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
  }): Promise<WebRealmMarketResponse> {
    const qs = new URLSearchParams({
      flavor: params.flavor,
      region: params.region,
      ruleset: params.ruleset,
      realm: params.realm,
      days: String(params.days ?? 30),
    });
    return getJson<WebRealmMarketResponse>(`/api/v1/market?${qs.toString()}`);
  },

  listCommunityPacks(params: {
    kind?: string;
    flavor?: string;
    faction?: string;
    q?: string;
    sort?: string;
  }): Promise<WebCommunityPackListResponse> {
    const qs = new URLSearchParams();
    if (params.kind && params.kind !== "all") qs.set("kind", params.kind);
    if (params.flavor && params.flavor !== "all") qs.set("flavor", params.flavor);
    if (params.faction && params.faction !== "all") qs.set("faction", params.faction);
    if (params.q?.trim()) qs.set("q", params.q.trim());
    if (params.sort) qs.set("sort", params.sort);
    return getJson<WebCommunityPackListResponse>(`/api/v1/packs?${qs.toString()}`);
  },

  getCommunityPackDetail(packId: string): Promise<{
    summary: WebCommunityPackListResponse["packs"][number];
    payload: unknown;
  }> {
    return getJson(`/api/v1/packs/${encodeURIComponent(packId)}`);
  },
};
