import { useEffect, useRef, useState } from "preact/hooks";
import { api, type AppUpdateCheckResult, type DeepLinkInstall } from "./api";
import type {
  AddonDetails,
  ApiKeyStatus,
  AppConfig,
  InstalledAddonView,
  ProviderKind,
  ReleaseChannel,
  SearchResult,
  WowClient,
} from "./types";

interface CategoryDef {
  label: string;
  cfId: number | null;
  wowiId: number | null;
}

const CATEGORIES: CategoryDef[] = [
  { label: "All", cfId: null, wowiId: null },
  { label: "Action Bars", cfId: 1004, wowiId: 19 },
  { label: "Bags & Inventory", cfId: 1006, wowiId: 20 },
  { label: "Boss Encounters", cfId: 1008, wowiId: 26 },
  { label: "Combat", cfId: 1011, wowiId: 25 },
  { label: "Map & Minimap", cfId: 1016, wowiId: 24 },
  { label: "Quests", cfId: 1020, wowiId: 18 },
  { label: "Unit Frames", cfId: 1027, wowiId: 21 },
  { label: "Classic", cfId: null, wowiId: 160 },
  { label: "UI & Misc", cfId: 1017, wowiId: 27 },
];

function providerLabel(p: ProviderKind): string {
  switch (p) {
    case "curse_forge":
      return "CurseForge";
    case "wow_interface":
      return "WoWI";
    case "tuk_ui":
      return "TukUI";
    case "git_hub":
      return "GitHub";
    default:
      return "Local";
  }
}

function formatDownloads(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return n > 0 ? String(n) : "";
}

function formatUpdated(raw: string | null): string {
  if (!raw) return "";
  let ts: number;
  if (raw.startsWith("ms:")) {
    ts = Number(raw.slice(3));
  } else {
    ts = Date.parse(raw);
  }
  if (!ts || Number.isNaN(ts)) return "";
  const days = Math.floor((Date.now() - ts) / 86_400_000);
  if (days <= 0) return "Today";
  if (days === 1) return "1d ago";
  if (days < 30) return `${days}d ago`;
  if (days < 365) return `${Math.floor(days / 30)}mo ago`;
  return `${Math.floor(days / 365)}y ago`;
}

export function App() {
  const [clients, setClients] = useState<WowClient[]>([]);
  const [selectedClientId, setSelectedClientId] = useState<string>("");
  const [tab, setTab] = useState<"installed" | "search">("installed");

  const [installed, setInstalled] = useState<InstalledAddonView[]>([]);
  const [loadingInstalled, setLoadingInstalled] = useState(false);

  const [searchQuery, setSearchQuery] = useState("");
  const [searchProvider, setSearchProvider] = useState("curseforge");
  const [sortField, setSortField] = useState(2); // 2 = Popularity, 6 = Total DLs, 3 = Updated
  const [selectedCategory, setSelectedCategory] = useState(0);
  const [viewMode, setViewMode] = useState<"grid" | "list">("grid");
  const [page, setPage] = useState(0);
  const [hasMore, setHasMore] = useState(false);
  const [searchResults, setSearchResults] = useState<SearchResult[]>([]);
  const [searching, setSearching] = useState(false);

  const [detailTarget, setDetailTarget] = useState<SearchResult | null>(null);
  const [detailData, setDetailData] = useState<AddonDetails | null>(null);
  const [loadingDetail, setLoadingDetail] = useState(false);
  const [activeShot, setActiveShot] = useState(0);

  const [busyIds, setBusyIds] = useState<Record<string, boolean>>({});
  const [error, setError] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  const [config, setConfig] = useState<AppConfig | null>(null);
  const [apiKeyStatus, setApiKeyStatus] = useState<ApiKeyStatus | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  const [cfKeyDraft, setCfKeyDraft] = useState("");
  const [channelDraft, setChannelDraft] = useState<ReleaseChannel>("release");
  const [closeToTrayDraft, setCloseToTrayDraft] = useState(true);
  const [confirmUninstallApp, setConfirmUninstallApp] = useState(false);

  const [appVersion, setAppVersion] = useState("");
  const [appUpdate, setAppUpdate] = useState<AppUpdateCheckResult | null>(null);
  const [updatingApp, setUpdatingApp] = useState(false);

  const activeClient = clients.find((c) => c.id === selectedClientId) ?? null;
  const activeClientRef = useRef<WowClient | null>(null);
  activeClientRef.current = activeClient;
  const pendingDeeplinksRef = useRef<DeepLinkInstall[]>([]);

  async function processDeeplink(dl: DeepLinkInstall) {
    const targetClient = activeClientRef.current;
    if (!targetClient) {
      pendingDeeplinksRef.current.push(dl);
      return;
    }
    setStatusMsg(`Installing CurseForge addon #${dl.addonId} from link...`);
    setError(null);
    try {
      const view = await api.installAddon(
        targetClient,
        "curse_forge",
        dl.addonId,
        dl.fileId,
      );
      setStatusMsg(
        `Installed ${view.name} (${view.installedVersion}) into ${targetClient.name}`,
      );
      await refreshInstalled(targetClient, true);
    } catch (err) {
      setError(String(err));
    }
  }

  useEffect(() => {
    let cleanupDl = () => {};
    let cleanupTray = () => {};
    void api
      .subscribeDeeplinks((dl) => {
        void processDeeplink(dl);
      })
      .then((fn) => {
        cleanupDl = fn;
      });
    void api
      .onTrayCheckUpdates(() => {
        const c = activeClientRef.current;
        if (c) {
          setTab("installed");
          void refreshInstalled(c, true);
        }
      })
      .then((fn) => {
        cleanupTray = fn;
      });
    return () => {
      cleanupDl();
      cleanupTray();
    };
  }, []);

  useEffect(() => {
    if (activeClient && pendingDeeplinksRef.current.length > 0) {
      const queued = pendingDeeplinksRef.current.splice(0);
      for (const dl of queued) {
        void processDeeplink(dl);
      }
    }
  }, [selectedClientId]);

  useEffect(() => {
    (async () => {
      try {
        const [cfg, keyStat, found, ver] = await Promise.all([
          api.getConfig(),
          api.getApiKeyStatus(),
          api.discoverClients(),
          api.getAppVersion(),
        ]);
        setAppVersion(ver);
        setConfig(cfg);
        setCfKeyDraft(cfg.curseforgeApiKey ?? "");
        setChannelDraft(cfg.defaultChannel);
        setCloseToTrayDraft(cfg.closeToTray);
        setApiKeyStatus(keyStat);
        setClients(found);

        const initial =
          found.find((c) => c.id === cfg.selectedClientId)?.id ??
          found[0]?.id ??
          "";
        setSelectedClientId(initial);

        if (!keyStat.configured) {
          setSearchProvider("github");
        }
      } catch (e) {
        setError(String(e));
      }

      const upd = await api.checkAppUpdate();
      if (upd) setAppUpdate(upd);
    })();
  }, []);

  useEffect(() => {
    if (activeClient) {
      refreshInstalled(activeClient, true);
    } else {
      setInstalled([]);
    }
  }, [selectedClientId]);

  function currentCategoryId(provider: string, catIdx: number): number | null {
    const cat = CATEGORIES[catIdx];
    if (!cat) return null;
    if (provider === "curseforge") return cat.cfId;
    if (provider === "wowinterface" || provider === "github") return cat.wowiId;
    return null;
  }

  useEffect(() => {
    if (tab !== "search" || !activeClient) {
      return;
    }
    if (searchProvider === "curseforge" && !apiKeyStatus?.configured) {
      return;
    }
    const timer = setTimeout(() => {
      runSearch(activeClient, searchQuery, searchProvider, sortField, selectedCategory, 0, false);
    }, 220);
    return () => clearTimeout(timer);
  }, [tab, searchQuery, searchProvider, sortField, selectedCategory, selectedClientId]);

  async function runSearch(
    client: WowClient,
    query: string,
    provider: string,
    sort: number,
    catIdx: number,
    targetPage: number,
    append: boolean,
  ) {
    setSearching(true);
    setError(null);
    try {
      const catId = currentCategoryId(provider, catIdx);
      const res = await api.searchAddons(client, query, provider, sort, catId, targetPage);
      setSearchResults((prev) => (append ? [...prev, ...res] : res));
      setPage(targetPage);
      setHasMore(res.length >= 24 && provider !== "tukui" && provider !== "github");
    } catch (err) {
      setError(String(err));
    } finally {
      setSearching(false);
    }
  }

  async function refreshInstalled(client: WowClient, checkRemote: boolean) {
    setLoadingInstalled(true);
    setError(null);
    try {
      const list = await api.scanInstalled(client, checkRemote);
      setInstalled(list);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoadingInstalled(false);
    }
  }

  async function openDetail(item: SearchResult) {
    if (!activeClient) return;
    setDetailTarget(item);
    setDetailData(null);
    setActiveShot(0);
    setLoadingDetail(true);
    try {
      const details = await api.getAddonDetails(
        activeClient,
        item.provider,
        item.externalId,
      );
      setDetailData(details);
    } catch {
      // Keep basic search card data visible even if full description fetch fails
    } finally {
      setLoadingDetail(false);
    }
  }

  async function handleSelectClient(id: string) {
    setSelectedClientId(id);
    if (config) {
      const next = { ...config, selectedClientId: id };
      setConfig(next);
      await api.saveConfig(next);
    }
  }

  async function handleAddFolder() {
    const folder = await api.pickFolder();
    if (!folder) return;
    try {
      const updated = await api.addCustomPath(folder);
      setClients(updated);
      const cfg = await api.getConfig();
      setConfig(cfg);
      if (!selectedClientId && updated.length > 0) {
        handleSelectClient(updated[0].id);
      }
      setStatusMsg(`Added folder: ${folder}`);
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleRescanClients() {
    const found = await api.discoverClients();
    setClients(found);
    if (found.length > 0 && !found.some((c) => c.id === selectedClientId)) {
      handleSelectClient(found[0].id);
    }
    setStatusMsg(`Found ${found.length} WoW client(s)`);
  }

  async function handleSearchSubmit(e?: Event) {
    e?.preventDefault();
    if (!activeClient) return;
    await runSearch(activeClient, searchQuery, searchProvider, sortField, selectedCategory, 0, false);
  }

  async function handleInstall(
    provider: ProviderKind,
    externalId: string,
    fileId: string | null,
    key: string,
  ) {
    if (!activeClient) return;
    setBusyIds((b) => ({ ...b, [key]: true }));
    setError(null);
    try {
      const view = await api.installAddon(
        activeClient,
        provider,
        externalId,
        fileId,
      );
      setStatusMsg(`Installed ${view.name} (${view.installedVersion})`);
      setSearchResults((prev) =>
        prev.map((r) =>
          r.provider === provider && r.externalId === externalId
            ? { ...r, installed: true }
            : r,
        ),
      );
      if (
        detailTarget &&
        detailTarget.provider === provider &&
        detailTarget.externalId === externalId
      ) {
        setDetailTarget({ ...detailTarget, installed: true });
      }
      await refreshInstalled(activeClient, true);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusyIds((b) => ({ ...b, [key]: false }));
    }
  }

  async function handleUpdateAll() {
    if (!activeClient) return;
    const pending = installed.filter(
      (a) => a.status === "update_available" && a.externalId,
    );
    for (const addon of pending) {
      await handleInstall(
        addon.provider,
        addon.externalId!,
        addon.latestFileId,
        addon.id,
      );
    }
  }

  async function handleInstallLocalZip() {
    if (!activeClient) return;
    const zip = await api.pickZipFile();
    if (!zip) return;
    setError(null);
    try {
      const folders = await api.installLocalZip(activeClient, zip);
      setStatusMsg(`Extracted ${folders.join(", ")}`);
      await refreshInstalled(activeClient, true);
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleUninstall(addon: InstalledAddonView) {
    if (!activeClient) return;
    setBusyIds((b) => ({ ...b, [addon.id]: true }));
    setError(null);
    try {
      await api.uninstallAddon(
        activeClient,
        addon.provider,
        addon.externalId,
        addon.folders,
      );
      setStatusMsg(`Removed ${addon.name}`);
      await refreshInstalled(activeClient, false);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusyIds((b) => ({ ...b, [addon.id]: false }));
    }
  }

  async function handleSaveSettings() {
    if (!config) return;
    const next: AppConfig = {
      ...config,
      curseforgeApiKey: cfKeyDraft.trim() || null,
      defaultChannel: channelDraft,
      closeToTray: closeToTrayDraft,
    };
    await api.saveConfig(next);
    setConfig(next);
    const keyStat = await api.getApiKeyStatus();
    setApiKeyStatus(keyStat);
    setShowSettings(false);
    setConfirmUninstallApp(false);
    setStatusMsg("Settings saved");
    if (activeClient) {
      refreshInstalled(activeClient, true);
    }
  }

  async function handleUninstallLiteForge() {
    try {
      const msg = await api.launchUninstaller();
      setShowSettings(false);
      setConfirmUninstallApp(false);
      setStatusMsg(msg);
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleRemoveCustomPath(path: string) {
    const updated = await api.removeCustomPath(path);
    setClients(updated);
    const cfg = await api.getConfig();
    setConfig(cfg);
  }

  async function handleApplyAppUpdate() {
    if (!appUpdate) return;
    setUpdatingApp(true);
    try {
      await api.installAppUpdate(appUpdate);
    } catch (e) {
      setError(`Self-update failed: ${e}`);
    } finally {
      setUpdatingApp(false);
    }
  }

  const updatesCount = installed.filter(
    (a) => a.status === "update_available",
  ).length;

  const detailShots = detailData?.screenshots.length
    ? detailData.screenshots
    : detailTarget?.screenshots ?? [];

  return (
    <div class="shell">
      <div class="topbar">
        <span class="brand">LiteForge</span>
        <select
          value={selectedClientId}
          onChange={(e) => handleSelectClient(e.currentTarget.value)}
          disabled={clients.length === 0}
        >
          {clients.length === 0 ? (
            <option value="">No WoW client detected</option>
          ) : (
            clients.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))
          )}
        </select>
        <button onClick={handleAddFolder}>+ Folder</button>
        <button onClick={handleRescanClients}>Rescan</button>
        <div class="spacer" />
        <button onClick={() => setShowSettings(true)}>Settings</button>
      </div>

      {appUpdate && (
        <div class="banner update">
          <span>
            LiteForge <strong>v{appUpdate.version}</strong> is available!
            {appVersion ? ` (installed: v${appVersion})` : ""}
          </span>
          <div class="actions">
            {appUpdate.fallback && (
              <button
                onClick={() => api.openExternal(appUpdate.fallback!.releaseUrl)}
              >
                Release Notes
              </button>
            )}
            <button
              class="primary"
              disabled={updatingApp}
              onClick={handleApplyAppUpdate}
            >
              {updatingApp
                ? "Updating..."
                : appUpdate.signedUpdate
                  ? "Update & Restart"
                  : "Download Installer"}
            </button>
          </div>
        </div>
      )}

      {error && (
        <div class="banner error">
          <span>{error}</span>
          <button onClick={() => setError(null)}>Dismiss</button>
        </div>
      )}

      {statusMsg && !error && (
        <div class="banner">
          <span>{statusMsg}</span>
          <button onClick={() => setStatusMsg(null)}>OK</button>
        </div>
      )}

      <div class="tabs">
        <button
          class={`tab ${tab === "installed" ? "active" : ""}`}
          onClick={() => setTab("installed")}
        >
          Installed ({installed.length})
          {updatesCount > 0
            ? ` • ${updatesCount} update${updatesCount > 1 ? "s" : ""}`
            : ""}
        </button>
        <button
          class={`tab ${tab === "search" ? "active" : ""}`}
          onClick={() => setTab("search")}
        >
          Browse &amp; Install
        </button>
      </div>

      {!activeClient ? (
        <div class="empty">
          <p>No World of Warcraft installation found automatically.</p>
          <button class="primary" onClick={handleAddFolder}>
            Select WoW Folder
          </button>
        </div>
      ) : tab === "installed" ? (
        <>
          <div class="toolbar">
            <button
              onClick={() => refreshInstalled(activeClient, true)}
              disabled={loadingInstalled}
            >
              {loadingInstalled ? "Checking..." : "Check Updates"}
            </button>
            <button
              class="primary"
              disabled={updatesCount === 0 || loadingInstalled}
              onClick={handleUpdateAll}
            >
              Update All ({updatesCount})
            </button>
            <div class="spacer" />
            <button onClick={handleInstallLocalZip}>Install .zip</button>
          </div>
          <div class="list">
            {installed.length === 0 ? (
              <div class="empty">
                {loadingInstalled
                  ? "Scanning Interface/AddOns..."
                  : "No addons installed in this client yet. Switch to Browse & Install!"}
              </div>
            ) : (
              installed.map((addon) => (
                <div class="row" key={addon.id}>
                  {addon.thumbnailUrl ? (
                    <img class="thumb" src={addon.thumbnailUrl} alt="" />
                  ) : (
                    <div class="thumb-placeholder">
                      {addon.name.slice(0, 2).toUpperCase()}
                    </div>
                  )}
                  <div class="info">
                    <div class="title-line">
                      <span
                        class={`addon-name ${addon.websiteUrl ? "link" : ""}`}
                        onClick={() =>
                          addon.websiteUrl && api.openExternal(addon.websiteUrl)
                        }
                      >
                        {addon.name}
                      </span>
                      <span class="pill">{providerLabel(addon.provider)}</span>
                      {addon.status === "up_to_date" && (
                        <span class="pill ok">Up to date</span>
                      )}
                      {addon.status === "update_available" && (
                        <span class="pill warn">Update</span>
                      )}
                    </div>
                    <div class="meta">
                      {addon.installedVersion || "Unknown version"}
                      {addon.latestVersion &&
                      addon.latestVersion !== addon.installedVersion
                        ? ` → ${addon.latestVersion}`
                        : ""}
                      {addon.folders.length > 1
                        ? ` • ${addon.folders.length} folders`
                        : ""}
                    </div>
                  </div>
                  <div class="actions">
                    {addon.status === "update_available" && addon.externalId && (
                      <button
                        class="primary"
                        disabled={!!busyIds[addon.id]}
                        onClick={() =>
                          handleInstall(
                            addon.provider,
                            addon.externalId!,
                            addon.latestFileId,
                            addon.id,
                          )
                        }
                      >
                        {busyIds[addon.id] ? "Updating..." : "Update"}
                      </button>
                    )}
                    <button
                      class="danger"
                      disabled={!!busyIds[addon.id]}
                      onClick={() => handleUninstall(addon)}
                    >
                      Remove
                    </button>
                  </div>
                </div>
              ))
            )}
          </div>
        </>
      ) : (
        <>
          <form class="toolbar" onSubmit={handleSearchSubmit}>
            <select
              value={searchProvider}
              onChange={(e) => {
                setSearchProvider(e.currentTarget.value);
                setSelectedCategory(0);
                setSearchResults([]);
              }}
            >
              <option value="curseforge">CurseForge</option>
              <option value="wowinterface">WoWInterface</option>
              <option value="tukui">TukUI / ElvUI</option>
              <option value="github">GitHub (owner/repo)</option>
            </select>
            <input
              type="text"
              placeholder={
                searchProvider === "github"
                  ? "Search GitHub WoW addons or paste owner/repo..."
                  : "Filter World of Warcraft addons..."
              }
              value={searchQuery}
              onInput={(e) => setSearchQuery(e.currentTarget.value)}
            />
            {(searchProvider === "curseforge" ||
              searchProvider === "wowinterface") && (
              <select
                value={sortField}
                onChange={(e) => setSortField(Number(e.currentTarget.value))}
              >
                <option value={2}>Popular</option>
                <option value={6}>Most Downloaded</option>
                <option value={3}>Recently Updated</option>
              </select>
            )}
            <button
              type="button"
              onClick={() =>
                setViewMode((v) => (v === "grid" ? "list" : "grid"))
              }
              title="Toggle Gallery Grid / List"
            >
              {viewMode === "grid" ? "List" : "Grid"}
            </button>
            <button class="primary" type="submit" disabled={searching}>
              {searching ? "..." : "Search"}
            </button>
          </form>

          {(searchProvider === "curseforge" ||
            searchProvider === "wowinterface" ||
            searchProvider === "github") && (
            <div class="cat-bar">
              {CATEGORIES.map((cat, idx) => (
                <button
                  key={cat.label}
                  class={`cat-pill ${selectedCategory === idx ? "active" : ""}`}
                  onClick={() => setSelectedCategory(idx)}
                >
                  {cat.label}
                </button>
              ))}
            </div>
          )}

          <div class="list" style={{ padding: 0 }}>
            {searchResults.length === 0 ? (
              <div class="empty">
                {searching
                  ? "Loading addons..."
                  : searchProvider === "github"
                    ? "Enter a GitHub repo (e.g. BigWigsMods/BigWigs) and click Search."
                    : "No matching addons found."}
              </div>
            ) : viewMode === "grid" ? (
              <div class="gallery-grid">
                {searchResults.map((item) => {
                  const key = `${item.provider}:${item.externalId}`;
                  const coverUrl = item.screenshots[0]?.thumbnailUrl ?? null;
                  const updatedStr = formatUpdated(item.lastUpdated);
                  return (
                    <div
                      class="card"
                      key={key}
                      onClick={() => openDetail(item)}
                    >
                      <div class="card-banner">
                        {coverUrl ? (
                          <img class="cover" src={coverUrl} alt="" loading="lazy" />
                        ) : item.thumbnailUrl ? (
                          <img class="logo-bg" src={item.thumbnailUrl} alt="" loading="lazy" />
                        ) : (
                          <div class="mono-badge">
                            {item.name.slice(0, 2).toUpperCase()}
                          </div>
                        )}
                        <span class="card-badge-top">
                          {providerLabel(item.provider)}
                          {item.downloadCount > 0
                            ? ` • ${formatDownloads(item.downloadCount)}`
                            : ""}
                        </span>
                      </div>
                      <div class="card-body">
                        <div class="card-title">{item.name}</div>
                        <div class="meta">
                          {item.author ? `by ${item.author}` : ""}
                          {updatedStr ? ` • ${updatedStr}` : ""}
                        </div>
                        <div class="card-summary">{item.summary}</div>
                        {(item.categories.length > 0 ||
                          item.gameVersions.length > 0) && (
                          <div class="card-tags">
                            {item.categories.slice(0, 2).map((c) => (
                              <span class="pill" key={c}>
                                {c}
                              </span>
                            ))}
                            {item.gameVersions.slice(0, 2).map((gv) => (
                              <span class="pill ok" key={gv}>
                                {gv}
                              </span>
                            ))}
                          </div>
                        )}
                        <div
                          class="card-footer"
                          onClick={(e) => e.stopPropagation()}
                        >
                          <span class="meta">
                            {item.screenshots.length > 0
                              ? `${item.screenshots.length} screenshot${item.screenshots.length > 1 ? "s" : ""}`
                              : "Click for details"}
                          </span>
                          <button
                            class={item.installed ? "" : "primary"}
                            disabled={!!busyIds[key]}
                            onClick={() =>
                              handleInstall(
                                item.provider,
                                item.externalId,
                                item.latestFileId,
                                key,
                              )
                            }
                          >
                            {busyIds[key]
                              ? "Installing..."
                              : item.installed
                                ? "Installed"
                                : "Install"}
                          </button>
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : (
              <div style={{ padding: "6px 14px 14px" }}>
                {searchResults.map((item) => {
                  const key = `${item.provider}:${item.externalId}`;
                  return (
                    <div
                      class="row"
                      key={key}
                      style={{ cursor: "pointer" }}
                      onClick={() => openDetail(item)}
                    >
                      {item.thumbnailUrl ? (
                        <img class="thumb" src={item.thumbnailUrl} alt="" />
                      ) : (
                        <div class="thumb-placeholder">
                          {item.name.slice(0, 2).toUpperCase()}
                        </div>
                      )}
                      <div class="info">
                        <div class="title-line">
                          <span class="addon-name">{item.name}</span>
                          <span class="pill">{providerLabel(item.provider)}</span>
                          {item.downloadCount > 0 && (
                            <span class="meta">
                              {formatDownloads(item.downloadCount)} DLs
                            </span>
                          )}
                          {item.lastUpdated && (
                            <span class="meta">
                              • {formatUpdated(item.lastUpdated)}
                            </span>
                          )}
                        </div>
                        <div class="meta">
                          {item.author ? `by ${item.author} — ` : ""}
                          {item.summary}
                        </div>
                      </div>
                      <div
                        class="actions"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <button
                          class={item.installed ? "" : "primary"}
                          disabled={!!busyIds[key]}
                          onClick={() =>
                            handleInstall(
                              item.provider,
                              item.externalId,
                              item.latestFileId,
                              key,
                            )
                          }
                        >
                          {busyIds[key]
                            ? "Installing..."
                            : item.installed
                              ? "Reinstall"
                              : "Install"}
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}

            {hasMore && (
              <div class="load-more">
                <button
                  disabled={searching}
                  onClick={() =>
                    runSearch(
                      activeClient,
                      searchQuery,
                      searchProvider,
                      sortField,
                      selectedCategory,
                      page + 1,
                      true,
                    )
                  }
                >
                  {searching ? "Loading..." : "Load More Addons"}
                </button>
              </div>
            )}
          </div>
        </>
      )}

      {detailTarget && (
        <div
          class="modal-backdrop"
          onClick={() => {
            setDetailTarget(null);
            setDetailData(null);
          }}
        >
          <div class="detail-modal" onClick={(e) => e.stopPropagation()}>
            <div class="detail-header">
              {detailTarget.thumbnailUrl ? (
                <img class="thumb" src={detailTarget.thumbnailUrl} alt="" />
              ) : (
                <div class="thumb-placeholder">
                  {detailTarget.name.slice(0, 2).toUpperCase()}
                </div>
              )}
              <div class="info">
                <div class="title-line">
                  <strong style={{ fontSize: "16px" }}>
                    {detailTarget.name}
                  </strong>
                  <span class="pill">{providerLabel(detailTarget.provider)}</span>
                  {detailTarget.downloadCount > 0 && (
                    <span class="meta">
                      {formatDownloads(detailTarget.downloadCount)} downloads
                    </span>
                  )}
                </div>
                <div class="meta">
                  {detailTarget.author ? `by ${detailTarget.author}` : ""}
                  {detailTarget.latestVersion
                    ? ` • Latest: ${detailTarget.latestVersion}`
                    : ""}
                  {detailTarget.lastUpdated
                    ? ` • Updated ${formatUpdated(detailTarget.lastUpdated)}`
                    : ""}
                </div>
              </div>
            </div>

            {detailShots.length > 0 && (
              <div class="detail-gallery">
                <div class="detail-hero">
                  <img
                    src={detailShots[activeShot]?.url ?? detailShots[0].url}
                    alt={detailShots[activeShot]?.title ?? ""}
                  />
                </div>
                {detailShots.length > 1 && (
                  <div class="detail-thumbs">
                    {detailShots.map((s, i) => (
                      <img
                        key={s.url}
                        src={s.thumbnailUrl}
                        alt={s.title}
                        class={i === activeShot ? "active" : ""}
                        onClick={() => setActiveShot(i)}
                      />
                    ))}
                  </div>
                )}
              </div>
            )}

            <div class="detail-desc">
              {loadingDetail
                ? "Loading full description & screenshots..."
                : detailData?.description || detailTarget.summary}
            </div>

            <div class="modal-footer">
              {(detailData?.websiteUrl ?? detailTarget.websiteUrl) && (
                <button
                  onClick={() =>
                    api.openExternal(
                      (detailData?.websiteUrl ?? detailTarget.websiteUrl)!,
                    )
                  }
                >
                  Open Website
                </button>
              )}
              <div class="spacer" />
              <button
                onClick={() => {
                  setDetailTarget(null);
                  setDetailData(null);
                }}
              >
                Close
              </button>
              <button
                class="primary"
                disabled={
                  !!busyIds[
                    `${detailTarget.provider}:${detailTarget.externalId}`
                  ]
                }
                onClick={() =>
                  handleInstall(
                    detailTarget.provider,
                    detailTarget.externalId,
                    detailData?.latestFileId ?? detailTarget.latestFileId,
                    `${detailTarget.provider}:${detailTarget.externalId}`,
                  )
                }
              >
                {busyIds[`${detailTarget.provider}:${detailTarget.externalId}`]
                  ? "Installing..."
                  : detailTarget.installed
                    ? "Reinstall"
                    : "Install"}
              </button>
            </div>
          </div>
        </div>
      )}

      {showSettings && config && (
        <div class="modal-backdrop" onClick={() => setShowSettings(false)}>
          <div class="modal" onClick={(e) => e.stopPropagation()}>
            <h3>LiteForge Settings {appVersion ? `(v${appVersion})` : ""}</h3>

            <div class="field">
              <label>
                CurseForge API Key{" "}
                {apiKeyStatus?.configured
                  ? `(Active via ${apiKeyStatus.source})`
                  : "(Not configured — WoWInterface/TukUI/GitHub still work without a key)"}
              </label>
              <input
                type="password"
                placeholder="Optional fallback if the cf.polymc.org key is unavailable or rejected"
                value={cfKeyDraft}
                onInput={(e) => setCfKeyDraft(e.currentTarget.value)}
              />
            </div>

            <div class="field">
              <label>Default Release Channel</label>
              <select
                value={channelDraft}
                onChange={(e) =>
                  setChannelDraft(e.currentTarget.value as ReleaseChannel)
                }
              >
                <option value="release">Release (Stable)</option>
                <option value="beta">Beta</option>
                <option value="alpha">Alpha</option>
              </select>
            </div>

            <div class="field">
              <label style={{ display: "flex", alignItems: "center", gap: "8px", cursor: "pointer", color: "var(--text)" }}>
                <input
                  type="checkbox"
                  checked={closeToTrayDraft}
                  onChange={(e) => setCloseToTrayDraft(e.currentTarget.checked)}
                />
                Close to system tray (keep running in background)
              </label>
            </div>

            <div class="field">
              <label>Custom WoW Folders</label>
              {config.customPaths.length === 0 ? (
                <div class="meta">No custom folders added.</div>
              ) : (
                config.customPaths.map((p) => (
                  <div class="path-item" key={p}>
                    <span>{p}</span>
                    <button
                      class="danger"
                      onClick={() => handleRemoveCustomPath(p)}
                    >
                      Remove
                    </button>
                  </div>
                ))
              )}
            </div>

            <div class="modal-footer">
              <button
                onClick={async () => {
                  const u = await api.checkAppUpdate();
                  if (u) {
                    setAppUpdate(u);
                    setShowSettings(false);
                  } else {
                    setStatusMsg("LiteForge is up to date.");
                  }
                }}
              >
                Check for App Updates
              </button>
              {!confirmUninstallApp ? (
                <button
                  class="danger"
                  onClick={() => setConfirmUninstallApp(true)}
                >
                  Uninstall LiteForge
                </button>
              ) : (
                <button
                  class="danger"
                  onClick={handleUninstallLiteForge}
                >
                  Confirm Uninstall
                </button>
              )}
              <div class="spacer" />
              <button
                onClick={() => {
                  setShowSettings(false);
                  setConfirmUninstallApp(false);
                }}
              >
                Cancel
              </button>
              <button class="primary" onClick={handleSaveSettings}>
                Save
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
