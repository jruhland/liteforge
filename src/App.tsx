import { useEffect, useRef, useState } from "preact/hooks";
import { api, type AppUpdateCheckResult, type DeepLinkInstall } from "./api";
import {
  BrandMark,
  CompassIcon,
  DownloadIcon,
  FolderPlusIcon,
  GridIcon,
  ListIcon,
  PackageIcon,
  RefreshIcon,
  SearchIcon,
  SettingsIcon,
  TrashIcon,
} from "./icons";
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
  { label: "Boss Encounters", cfId: 1008, wowiId: 26 },
  { label: "Action Bars", cfId: 1004, wowiId: 19 },
  { label: "Bags & Inventory", cfId: 1006, wowiId: 20 },
  { label: "Combat", cfId: 1011, wowiId: 25 },
  { label: "Unit Frames", cfId: 1027, wowiId: 21 },
  { label: "Map & Minimap", cfId: 1016, wowiId: 24 },
  { label: "Quests", cfId: 1020, wowiId: 18 },
  { label: "Classic", cfId: null, wowiId: 160 },
  { label: "UI & Misc", cfId: 1017, wowiId: 27 },
];

function providerToSearchKey(p: ProviderKind): string {
  switch (p) {
    case "curse_forge":
      return "curseforge";
    case "wow_interface":
      return "wowinterface";
    case "tuk_ui":
      return "tukui";
    default:
      return "github";
  }
}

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
  const ts = raw.startsWith("ms:") ? Number(raw.slice(3)) : Date.parse(raw);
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
  const [pageView, setPageView] = useState<"installed" | "search" | "settings">(
    "installed",
  );

  const [installed, setInstalled] = useState<InstalledAddonView[]>([]);
  const [loadingInstalled, setLoadingInstalled] = useState(false);

  const [searchQuery, setSearchQuery] = useState("");
  const [searchProvider, setSearchProvider] = useState("github");
  const [sortField, setSortField] = useState(2);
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
  const [cfKeyDraft, setCfKeyDraft] = useState("");
  const [channelDraft, setChannelDraft] = useState<ReleaseChannel>("release");
  const [closeToTrayDraft, setCloseToTrayDraft] = useState(true);
  const [preferredDraft, setPreferredDraft] =
    useState<ProviderKind>("curse_forge");
  const [confirmUninstallApp, setConfirmUninstallApp] = useState(false);

  const [appVersion, setAppVersion] = useState("");
  const [appUpdate, setAppUpdate] = useState<AppUpdateCheckResult | null>(null);
  const [updatingApp, setUpdatingApp] = useState(false);

  const activeClient = clients.find((c) => c.id === selectedClientId) ?? null;
  const activeClientRef = useRef<WowClient | null>(null);
  activeClientRef.current = activeClient;
  const pendingDeeplinksRef = useRef<DeepLinkInstall[]>([]);
  const searchSeqRef = useRef(0);

  // Auto-dismiss non-error toast after 4.5s
  useEffect(() => {
    if (!statusMsg) return;
    const t = setTimeout(() => setStatusMsg(null), 4500);
    return () => clearTimeout(t);
  }, [statusMsg]);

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
          setPageView("installed");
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
        setPreferredDraft(cfg.preferredProvider);
        setApiKeyStatus(keyStat);
        setClients(found);

        const initial =
          found.find((c) => c.id === cfg.selectedClientId)?.id ??
          found[0]?.id ??
          "";
        setSelectedClientId(initial);

        const prefKey = providerToSearchKey(cfg.preferredProvider);
        if (prefKey === "curseforge" && !keyStat.configured) {
          setSearchProvider("github");
        } else {
          setSearchProvider(prefKey);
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
    if (pageView !== "search" || !activeClient) {
      return;
    }
    if (searchProvider === "curseforge" && !apiKeyStatus?.configured) {
      return;
    }
    const timer = setTimeout(() => {
      runSearch(
        activeClient,
        searchQuery,
        searchProvider,
        sortField,
        selectedCategory,
        0,
        false,
      );
    }, 200);
    return () => clearTimeout(timer);
  }, [
    pageView,
    searchQuery,
    searchProvider,
    sortField,
    selectedCategory,
    selectedClientId,
  ]);

  async function runSearch(
    client: WowClient,
    query: string,
    provider: string,
    sort: number,
    catIdx: number,
    targetPage: number,
    append: boolean,
  ) {
    const seq = ++searchSeqRef.current;
    setSearching(true);
    setError(null);
    try {
      const catId = currentCategoryId(provider, catIdx);
      const res = await api.searchAddons(
        client,
        query,
        provider,
        sort,
        catId,
        targetPage,
      );
      if (seq !== searchSeqRef.current) return;
      setSearchResults((prev) => (append ? [...prev, ...res] : res));
      setPage(targetPage);
      setHasMore(
        res.length >= 24 && provider !== "tukui" && provider !== "github",
      );
    } catch (err) {
      if (seq !== searchSeqRef.current) return;
      setError(String(err));
    } finally {
      if (seq === searchSeqRef.current) {
        setSearching(false);
      }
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
      // Keep card summary visible if remote details fail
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
    await runSearch(
      activeClient,
      searchQuery,
      searchProvider,
      sortField,
      selectedCategory,
      0,
      false,
    );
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
      preferredProvider: preferredDraft,
    };
    await api.saveConfig(next);
    setConfig(next);
    const keyStat = await api.getApiKeyStatus();
    setApiKeyStatus(keyStat);
    setConfirmUninstallApp(false);
    const prefKey = providerToSearchKey(preferredDraft);
    if (prefKey !== "curseforge" || keyStat.configured) {
      setSearchProvider(prefKey);
    }
    setStatusMsg("Settings saved");
    if (activeClient) {
      refreshInstalled(activeClient, true);
    }
  }

  async function handleUninstallLiteForge() {
    try {
      const msg = await api.launchUninstaller();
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
    <div class="app-shell">
      {/* Left Navigation Sidebar */}
      <aside class="sidebar">
        <div class="brand-row">
          <BrandMark />
          <span class="brand-title">LiteForge</span>
          {appVersion && <span class="version-chip">v{appVersion}</span>}
        </div>

        <nav class="nav-section">
          <div class="nav-label">Library</div>
          <button
            class={`nav-item ${pageView === "installed" ? "active" : ""}`}
            onClick={() => setPageView("installed")}
          >
            <PackageIcon />
            <span>My Addons</span>
            {updatesCount > 0 ? (
              <span class="nav-badge accent">{updatesCount}</span>
            ) : (
              <span class="nav-badge">{installed.length}</span>
            )}
          </button>
          <button
            class={`nav-item ${pageView === "search" ? "active" : ""}`}
            onClick={() => setPageView("search")}
          >
            <CompassIcon />
            <span>Browse &amp; Install</span>
          </button>
          <button
            class={`nav-item ${pageView === "settings" ? "active" : ""}`}
            onClick={() => setPageView("settings")}
          >
            <SettingsIcon />
            <span>Settings</span>
          </button>
        </nav>

        <div class="nav-section" style={{ flex: 1, minHeight: 0 }}>
          <div class="nav-label">WoW Clients</div>
          <div class="client-list">
            {clients.length === 0 ? (
              <div class="meta" style={{ padding: "4px 8px" }}>
                No installs detected
              </div>
            ) : (
              clients.map((c) => (
                <button
                  key={c.id}
                  class={`client-item ${c.id === selectedClientId ? "active" : ""}`}
                  onClick={() => handleSelectClient(c.id)}
                  title={c.path}
                >
                  <span class={`flavor-dot ${c.flavor}`} />
                  <span class="client-name">{c.name}</span>
                </button>
              ))
            )}
          </div>
        </div>

        <div class="sidebar-footer">
          <button onClick={handleAddFolder} title="Add custom WoW folder">
            <FolderPlusIcon />
            <span>Folder</span>
          </button>
          <button onClick={handleRescanClients} title="Rescan WoW installs">
            <RefreshIcon />
            <span>Scan</span>
          </button>
        </div>
      </aside>

      {/* Main Content Stage */}
      <main class="main-stage">
        {appUpdate && (
          <div class="update-banner">
            <span>
              LiteForge <strong>v{appUpdate.version}</strong> is available
              {appVersion ? ` (installed: v${appVersion})` : ""}
            </span>
            <div class="actions">
              {appUpdate.fallback && (
                <button
                  onClick={() =>
                    api.openExternal(appUpdate.fallback!.releaseUrl)
                  }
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

        {pageView === "settings" ? (
          <>
            <div class="stage-header">
              <div class="stage-title-group">
                <h1 class="stage-title">Settings</h1>
                <div class="stage-subtitle">
                  Configure your preferred addon source, CurseForge key, and
                  desktop behavior
                </div>
              </div>
              <div class="header-actions">
                <button class="primary" onClick={handleSaveSettings}>
                  Save Changes
                </button>
              </div>
            </div>

            <div class="stage-content">
              {config && (
                <div class="settings-grid">
                  <div class="settings-card">
                    <h4>Preferred Addon Provider</h4>
                    <div class="field">
                      <label>
                        Default source for browsing and adopting newly detected
                        addons (reinstalling from another source automatically
                        hands off ownership cleanly)
                      </label>
                      <select
                        value={preferredDraft}
                        onChange={(e) =>
                          setPreferredDraft(
                            e.currentTarget.value as ProviderKind,
                          )
                        }
                      >
                        <option value="curse_forge">CurseForge</option>
                        <option value="git_hub">GitHub Releases</option>
                        <option value="wow_interface">WoWInterface</option>
                        <option value="tuk_ui">TukUI / ElvUI</option>
                      </select>
                    </div>

                    <div class="field">
                      <label>Default Release Channel</label>
                      <select
                        value={channelDraft}
                        onChange={(e) =>
                          setChannelDraft(
                            e.currentTarget.value as ReleaseChannel,
                          )
                        }
                      >
                        <option value="release">Release (Stable)</option>
                        <option value="beta">Beta</option>
                        <option value="alpha">Alpha</option>
                      </select>
                    </div>
                  </div>

                  <div class="settings-card">
                    <h4>CurseForge API Key</h4>
                    <div class="field">
                      <label>
                        {apiKeyStatus?.configured
                          ? `Active via ${apiKeyStatus.source}`
                          : "Not configured — GitHub Releases, WoWInterface, and TukUI work without a key"}
                      </label>
                      <input
                        type="password"
                        placeholder="Paste your CurseForge developer API key (optional)"
                        value={cfKeyDraft}
                        onInput={(e) => setCfKeyDraft(e.currentTarget.value)}
                      />
                    </div>
                  </div>

                  <div class="settings-card">
                    <h4>Desktop &amp; Background Mode</h4>
                    <label class="checkbox-row">
                      <input
                        type="checkbox"
                        checked={closeToTrayDraft}
                        onChange={(e) =>
                          setCloseToTrayDraft(e.currentTarget.checked)
                        }
                      />
                      <span>
                        Close to system tray (keep running in background for
                        quick access &amp; deeplinks)
                      </span>
                    </label>
                  </div>

                  <div class="settings-card">
                    <h4>Custom WoW Folders</h4>
                    {config.customPaths.length === 0 ? (
                      <div class="meta">
                        No custom folders added. Use "+ Folder" in the sidebar
                        to add one.
                      </div>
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

                  <div class="settings-card">
                    <h4>LiteForge Application</h4>
                    <div class="settings-actions">
                      <button
                        onClick={async () => {
                          const u = await api.checkAppUpdate();
                          if (u) {
                            setAppUpdate(u);
                          } else {
                            setStatusMsg("LiteForge is up to date.");
                          }
                        }}
                      >
                        <RefreshIcon />
                        <span>Check for App Updates</span>
                      </button>
                      {!confirmUninstallApp ? (
                        <button
                          class="danger"
                          onClick={() => setConfirmUninstallApp(true)}
                        >
                          <TrashIcon />
                          <span>Uninstall LiteForge</span>
                        </button>
                      ) : (
                        <>
                          <button
                            class="danger"
                            onClick={handleUninstallLiteForge}
                          >
                            Confirm Uninstall
                          </button>
                          <button
                            class="ghost"
                            onClick={() => setConfirmUninstallApp(false)}
                          >
                            Cancel
                          </button>
                        </>
                      )}
                    </div>
                  </div>
                </div>
              )}
            </div>
          </>
        ) : !activeClient ? (
          <div class="stage-content">
            <div class="empty-card">
              <BrandMark />
              <h4>No World of Warcraft client found</h4>
              <p>
                Point LiteForge to your World of Warcraft directory (or any
                flavor folder like <code>_retail_</code> or{" "}
                <code>__forever__</code>).
              </p>
              <button class="primary" onClick={handleAddFolder}>
                <FolderPlusIcon />
                <span>Select WoW Folder</span>
              </button>
            </div>
          </div>
        ) : pageView === "installed" ? (
          <>
            <div class="stage-header">
              <div class="stage-title-group">
                <h1 class="stage-title">{activeClient.name}</h1>
                <div class="stage-subtitle">{activeClient.addonsPath}</div>
              </div>
              <div class="header-actions">
                <button onClick={handleInstallLocalZip}>
                  <DownloadIcon />
                  <span>Install .zip</span>
                </button>
                <button
                  onClick={() => refreshInstalled(activeClient, true)}
                  disabled={loadingInstalled}
                >
                  <RefreshIcon />
                  <span>{loadingInstalled ? "Checking..." : "Check Updates"}</span>
                </button>
                <button
                  class="primary"
                  disabled={updatesCount === 0 || loadingInstalled}
                  onClick={handleUpdateAll}
                >
                  Update All ({updatesCount})
                </button>
              </div>
            </div>

            <div class="stage-content">
              {installed.length === 0 ? (
                <div class="empty-card">
                  <PackageIcon />
                  <h4>
                    {loadingInstalled
                      ? "Scanning Interface/AddOns..."
                      : "No addons installed yet"}
                  </h4>
                  <p>
                    {loadingInstalled
                      ? "Checking installed folders and remote versions."
                      : "Head over to Browse & Install to add your favorite WoW addons."}
                  </p>
                  {!loadingInstalled && (
                    <button
                      class="primary"
                      onClick={() => setPageView("search")}
                    >
                      <CompassIcon />
                      <span>Browse Addons</span>
                    </button>
                  )}
                </div>
              ) : (
                <div class="addon-list">
                  {installed.map((addon) => (
                    <div class="addon-row" key={addon.id}>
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
                              addon.websiteUrl &&
                              api.openExternal(addon.websiteUrl)
                            }
                          >
                            {addon.name}
                          </span>
                          <span class="pill">
                            {providerLabel(addon.provider)}
                          </span>
                          {addon.status === "up_to_date" && (
                            <span class="pill ok">Up to date</span>
                          )}
                          {addon.status === "update_available" && (
                            <span class="pill warn">Update available</span>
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
                        {addon.status === "update_available" &&
                          addon.externalId && (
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
                          class="ghost"
                          disabled={!!busyIds[addon.id]}
                          onClick={() => handleUninstall(addon)}
                          title="Uninstall addon"
                        >
                          <TrashIcon />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </>
        ) : (
          <>
            <div class="stage-header">
              <div class="stage-title-group">
                <h1 class="stage-title">Browse &amp; Install</h1>
                <div class="stage-subtitle">
                  Installing into <strong>{activeClient.name}</strong>
                </div>
              </div>
              <div class="header-actions">
                <div class="segmented">
                  {[
                    { id: "github", label: "GitHub" },
                    { id: "wowinterface", label: "WoWInterface" },
                    { id: "tukui", label: "TukUI" },
                    { id: "curseforge", label: "CurseForge" },
                  ].map((p) => (
                    <button
                      key={p.id}
                      class={`seg-btn ${searchProvider === p.id ? "active" : ""}`}
                      onClick={() => {
                        setSearchProvider(p.id);
                        setSelectedCategory(0);
                        setSearchResults([]);
                      }}
                    >
                      {p.label}
                    </button>
                  ))}
                </div>
              </div>
            </div>

            <div class="search-bar-wrap">
              <form class="search-row" onSubmit={handleSearchSubmit}>
                <div class="search-input-box">
                  <SearchIcon />
                  <input
                    type="text"
                    placeholder={
                      searchProvider === "github"
                        ? "Type to filter GitHub WoW addons or paste owner/repo..."
                        : `Type to search ${searchProvider} addons...`
                    }
                    value={searchQuery}
                    onInput={(e) => setSearchQuery(e.currentTarget.value)}
                  />
                  {searching ? (
                    <span class="search-status">Searching...</span>
                  ) : searchQuery ? (
                    <button
                      type="button"
                      class="search-clear"
                      onClick={() => setSearchQuery("")}
                      title="Clear search"
                    >
                      ✕
                    </button>
                  ) : null}
                </div>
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
                  title="Toggle Grid / List view"
                >
                  {viewMode === "grid" ? <ListIcon /> : <GridIcon />}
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
            </div>

            <div class="stage-content">
              {searchProvider === "curseforge" && !apiKeyStatus?.configured ? (
                <div class="empty-card">
                  <SettingsIcon />
                  <h4>CurseForge API key not configured</h4>
                  <p>
                    Add your CurseForge API key in Settings, or browse{" "}
                    <strong>GitHub</strong>, <strong>WoWInterface</strong>, and{" "}
                    <strong>TukUI</strong> right now with no key required.
                  </p>
                  <button
                    class="primary"
                    onClick={() => setPageView("settings")}
                  >
                    Open Settings
                  </button>
                </div>
              ) : searchResults.length === 0 ? (
                <div class="empty-card">
                  <CompassIcon />
                  <h4>
                    {searching ? "Loading addons..." : "No matching addons"}
                  </h4>
                  <p>
                    {searching
                      ? "Fetching compatible addons for your selected WoW client."
                      : "Try a different search query, category, or addon source."}
                  </p>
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
                            <img
                              class="cover"
                              src={coverUrl}
                              alt=""
                              loading="lazy"
                            />
                          ) : item.thumbnailUrl ? (
                            <img
                              class="logo-bg"
                              src={item.thumbnailUrl}
                              alt=""
                              loading="lazy"
                            />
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
                                : "Details"}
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
                <div class="addon-list">
                  {searchResults.map((item) => {
                    const key = `${item.provider}:${item.externalId}`;
                    return (
                      <div
                        class="addon-row"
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
                            <span class="pill">
                              {providerLabel(item.provider)}
                            </span>
                            {item.downloadCount > 0 && (
                              <span class="meta">
                                {formatDownloads(item.downloadCount)}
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

        {/* Floating Toast */}
        {(error || statusMsg) && (
          <div class={`toast ${error ? "error" : ""}`}>
            <span style={{ flex: 1 }}>{error ?? statusMsg}</span>
            <button
              class="ghost"
              onClick={() => {
                setError(null);
                setStatusMsg(null);
              }}
            >
              ✕
            </button>
          </div>
        )}
      </main>

      {/* Addon Detail & Screenshot Gallery Modal */}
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
                  <span class="pill">
                    {providerLabel(detailTarget.provider)}
                  </span>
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
              <div>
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
                  class="ghost"
                  onClick={() =>
                    api.openExternal(
                      (detailData?.websiteUrl ?? detailTarget.websiteUrl)!,
                    )
                  }
                >
                  View Project Page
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
    </div>
  );
}
