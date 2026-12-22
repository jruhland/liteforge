import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrent, onOpenUrl } from "@tauri-apps/plugin-deep-link";
import { open } from "@tauri-apps/plugin-dialog";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { openUrl } from "@tauri-apps/plugin-opener";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

export interface DeepLinkInstall {
  addonId: string;
  fileId: string | null;
}
import type { CodexSyncSummary } from "@liteforge/ui/lib/types";
import type {
  AddonDetails,
  AddonHealthIssue,
  AddonProgressEvent,
  AllMarketSearchResult,
  ApiKeyStatus,
  AppConfig,
  AvailableAppUpdate,
  BackupInfo,
  BnetPollPayload,
  CloudWtfBackupListResponse,
  CloudWtfBackupSummary,
  CommunityPackDetailPayload,
  CommunityPackListPayload,
  CommunityPackSummary,
  CustomAddonPack,
  ExportedAddonEntry,
  ExportedAddonPack,
  GuideDataset,
  GuideRouteSettings,
  GuideStatePayload,
  InstalledAddonView,
  ItemCandlesResponse,
  LevelingPackSummary,
  LevelingPacksState,
  LiteForgeAuthStatus,
  MachineInfo,
  MarketAutoSyncResult,
  MarketListItem,
  MarketSnapshot,
  MarketSyncResult,
  OtaUiUpdateInfo,
  ProviderKind,
  SavedVarItem,
  SearchResult,
  StartBnetOAuthPayload,
  TradeskillSnapshot,
  WclAuthStatus,
  WclCharacterProfile,
  WclReportAnalysis,
  WowClient,
  WowFlavor,
  WtfCharacter,
} from "./types";

export interface AppUpdateCheckResult {
  version: string;
  kind: "ota_ui" | "binary_ota" | "fallback";
  otaUi: OtaUiUpdateInfo | null;
  signedUpdate: Update | null;
  fallback: AvailableAppUpdate | null;
}

export const api = {
  discoverClients: () => invoke<WowClient[]>("discover_wow_clients"),
  addCustomPath: (path: string) =>
    invoke<WowClient[]>("add_custom_wow_path", { path }),
  removeCustomPath: (path: string) =>
    invoke<WowClient[]>("remove_custom_wow_path", { path }),
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<void>("save_config", { config }),
  getApiKeyStatus: () => invoke<ApiKeyStatus>("get_api_key_status"),
  getAppVersion: () => invoke<string>("get_app_version"),
  checkGithubAppUpdate: () =>
    invoke<AvailableAppUpdate | null>("check_github_app_update"),
  scanInstalled: (client: WowClient, checkRemote: boolean) =>
    invoke<InstalledAddonView[]>("scan_installed_addons", {
      client,
      checkRemote,
    }),
  searchAddons: (
    client: WowClient,
    query: string,
    provider: string,
    sortField: number,
    categoryIds: number[],
    page: number,
  ) =>
    invoke<SearchResult[]>("search_addons", {
      client,
      query,
      provider,
      sortField,
      categoryIds,
      page,
    }),
  getAddonDetails: (
    client: WowClient,
    provider: ProviderKind,
    externalId: string,
  ) =>
    invoke<AddonDetails>("get_addon_details", {
      client,
      provider,
      externalId,
    }),
  getAddonChangelog: (
    client: WowClient,
    provider: ProviderKind,
    externalId: string,
    fileId: string | null,
  ) =>
    invoke<string>("get_addon_changelog", {
      client,
      provider,
      externalId,
      fileId,
    }),
  scanAddonHealth: (client: WowClient) =>
    invoke<AddonHealthIssue[]>("scan_addon_health", { client }),
  cleanAddonFolders: (client: WowClient, folders: string[]) =>
    invoke<string[]>("clean_addon_folders", { client, folders }),
  clearOtaUi: () => invoke<void>("clear_ota_ui"),
  installAddon: (
    client: WowClient,
    provider: ProviderKind,
    externalId: string,
    fileId: string | null,
    progressKey?: string,
  ) =>
    invoke<InstalledAddonView>("install_addon", {
      client,
      provider,
      externalId,
      fileId,
      progressKey: progressKey ?? null,
    }),
  installLocalZip: (client: WowClient, zipPath: string) =>
    invoke<string[]>("install_local_zip", { client, zipPath }),
  uninstallAddon: (
    client: WowClient,
    provider: ProviderKind,
    externalId: string | null,
    folders: string[],
  ) =>
    invoke<void>("uninstall_addon", {
      client,
      provider,
      externalId,
      folders,
    }),
  togglePinAddon: (
    client: WowClient,
    provider: ProviderKind,
    externalId: string,
    pinned: boolean,
  ) =>
    invoke<boolean>("toggle_pin_addon", {
      client,
      provider,
      externalId,
      pinned,
    }),
  rollbackAddon: (
    client: WowClient,
    provider: ProviderKind,
    externalId: string,
  ) =>
    invoke<string[]>("rollback_addon", { client, provider, externalId }),
  createWtfBackup: (client: WowClient, label: string | null) =>
    invoke<BackupInfo>("create_wtf_backup", { client, label }),
  getMachineInfo: () => invoke<MachineInfo>("get_machine_info"),
  listWtfBackups: (client: WowClient) =>
    invoke<BackupInfo[]>("list_wtf_backups", { client }),
  restoreWtfBackup: (client: WowClient, backupId: string) =>
    invoke<void>("restore_wtf_backup", { client, backupId }),
  deleteWtfBackup: (backupId: string) =>
    invoke<void>("delete_wtf_backup", { backupId }),
  listCloudWtfBackups: (flavor?: string | null) =>
    invoke<CloudWtfBackupListResponse>("list_cloud_wtf_backups", {
      flavor: flavor ?? null,
    }),
  uploadWtfBackupToCloud: (client: WowClient, backupId: string) =>
    invoke<CloudWtfBackupSummary>("upload_wtf_backup_to_cloud", {
      client,
      backupId,
    }),
  restoreCloudWtfBackup: (
    client: WowClient,
    cloudBackup: CloudWtfBackupSummary,
    restoreNow = true,
  ) =>
    invoke<BackupInfo>("restore_cloud_wtf_backup", {
      client,
      cloudBackup,
      restoreNow,
    }),
  deleteCloudWtfBackup: (cloudBackupId: string) =>
    invoke<void>("delete_cloud_wtf_backup", { cloudBackupId }),
  scanSavedVariables: (client: WowClient) =>
    invoke<SavedVarItem[]>("scan_saved_variables", { client }),
  resetSavedVariable: (
    client: WowClient,
    filePath: string,
    backupFirst: boolean,
  ) =>
    invoke<void>("reset_saved_variable", { client, filePath, backupFirst }),
  revealInFileManager: (path: string) =>
    invoke<void>("reveal_in_file_manager", { path }),
  exportAddonList: (client: WowClient) =>
    invoke<string>("export_addon_list", { client }),
  encodeAddonPack: (pack: ExportedAddonPack) =>
    invoke<string>("encode_addon_pack", { pack }),
  parseAddonPack: (payload: string) =>
    invoke<ExportedAddonPack>("parse_addon_pack", { payload }),
  launchWowClient: (client: WowClient) =>
    invoke<string>("launch_wow_client", { client }),
  installCompanionAddon: (client: WowClient) =>
    invoke<void>("install_companion_addon", { client }),
  readTradeskillCooldowns: (client: WowClient) =>
    invoke<TradeskillSnapshot>("read_tradeskill_cooldowns", { client }),
  readMarketSnapshot: (
    client: WowClient,
    realm: string | null,
    extraItems: MarketListItem[],
  ) =>
    invoke<MarketSnapshot>("read_market_snapshot", {
      client,
      realm,
      extraItems,
    }),
  searchAllMarketItems: (
    client: WowClient,
    realm: string | null,
    query: string,
    signalFilter: string,
    sortBy: string,
    limit = 80,
  ) =>
    invoke<AllMarketSearchResult>("search_all_market_items", {
      client,
      realm,
      query,
      signalFilter,
      sortBy,
      limit,
    }),
  resolveMarketItemNames: (itemIds: number[]) =>
    invoke<Record<string, string>>("resolve_market_item_names", { itemIds }),
  getMarketCatalog: () => invoke<MarketListItem[]>("get_market_catalog"),
  resolveMarketItem: (input: string) =>
    invoke<MarketListItem>("resolve_market_item", { input }),
  syncMarketToServer: (client: WowClient, realm: string | null) =>
    invoke<MarketSyncResult>("sync_market_to_server", { client, realm }),
  checkMarketAutoSync: (client: WowClient, realm: string | null) =>
    invoke<MarketAutoSyncResult>("check_market_auto_sync", { client, realm }),
  getItemCandles: (
    client: WowClient,
    realm: string | null,
    itemId: number,
    days = 30,
  ) =>
    invoke<ItemCandlesResponse>("get_item_candles", {
      client,
      realm,
      itemId,
      days,
    }),
  isWowRunning: () => invoke<boolean>("is_wow_running"),
  launchUninstaller: () => invoke<string>("launch_uninstaller"),
  getWclAuthStatus: (flavor: WowFlavor, verify = false) =>
    invoke<WclAuthStatus>("get_wcl_auth_status", { flavor, verify }),
  saveWclCredentials: (
    clientId: string | null,
    clientSecret: string | null,
    flavor: WowFlavor,
  ) =>
    invoke<WclAuthStatus>("save_wcl_credentials", {
      clientId,
      clientSecret,
      flavor,
    }),
  discoverWtfCharacters: (client: WowClient) =>
    invoke<WtfCharacter[]>("discover_wtf_characters", { client }),
  fetchWclCharacterProfile: (
    client: WowClient,
    opts: {
      characterId?: number | null;
      name?: string | null;
      realm?: string | null;
      region?: string | null;
      zoneId?: number | null;
    },
  ) =>
    invoke<WclCharacterProfile>("fetch_wcl_character_profile", {
      client,
      characterId: opts.characterId ?? null,
      name: opts.name ?? null,
      realm: opts.realm ?? null,
      region: opts.region ?? null,
      zoneId: opts.zoneId ?? null,
    }),
  analyzeWclReport: (
    client: WowClient,
    reportInput: string,
    playerName?: string | null,
  ) =>
    invoke<WclReportAnalysis>("analyze_wcl_report", {
      client,
      reportInput,
      playerName: playerName ?? null,
    }),
  getLevelingGuideDataset: () =>
    invoke<GuideDataset>("get_leveling_guide_dataset"),
  refreshLevelingGuide: (client: WowClient | null) =>
    invoke<GuideDataset>("refresh_leveling_guide", { client }),
  getGuideState: (
    client: WowClient | null,
    catchUpCharacterId?: string | null,
  ) =>
    invoke<GuideStatePayload>("get_guide_state", {
      client,
      catchUpCharacterId: catchUpCharacterId ?? null,
    }),
  selectGuideCharacter: (client: WowClient | null, characterId: string) =>
    invoke<GuideStatePayload>("select_guide_character", {
      client,
      characterId,
    }),
  addGuideCharacter: (client: WowClient | null, name: string) =>
    invoke<GuideStatePayload>("add_guide_character", { client, name }),
  renameGuideCharacter: (
    client: WowClient | null,
    characterId: string,
    name: string,
  ) =>
    invoke<GuideStatePayload>("rename_guide_character", {
      client,
      characterId,
      name,
    }),
  deleteGuideCharacter: (client: WowClient | null, characterId: string) =>
    invoke<GuideStatePayload>("delete_guide_character", {
      client,
      characterId,
    }),
  updateGuideRouteSettings: (
    client: WowClient | null,
    characterId: string,
    settings: GuideRouteSettings,
  ) =>
    invoke<GuideStatePayload>("update_guide_route_settings", {
      client,
      characterId,
      settings,
    }),
  setGuideStepStatus: (
    client: WowClient | null,
    characterId: string,
    stepId: string,
    status: string | null,
  ) =>
    invoke<GuideStatePayload>("set_guide_step_status", {
      client,
      characterId,
      stepId,
      status,
    }),
  setGuideActiveStep: (
    client: WowClient | null,
    characterId: string,
    stepId: string,
  ) =>
    invoke<GuideStatePayload>("set_guide_active_step", {
      client,
      characterId,
      stepId,
    }),
  setGuideStepNote: (
    client: WowClient | null,
    characterId: string,
    stepId: string,
    note: string,
  ) =>
    invoke<GuideStatePayload>("set_guide_step_note", {
      client,
      characterId,
      stepId,
      note,
    }),
  undoGuideProgress: (client: WowClient | null, characterId: string) =>
    invoke<GuideStatePayload>("undo_guide_progress", {
      client,
      characterId,
    }),
  redoGuideProgress: (client: WowClient | null, characterId: string) =>
    invoke<GuideStatePayload>("redo_guide_progress", {
      client,
      characterId,
    }),
  catchUpGuideByLevel: (
    client: WowClient | null,
    characterId: string,
    overrideLevel?: number | null,
  ) =>
    invoke<GuideStatePayload>("catch_up_guide_by_level", {
      client,
      characterId,
      overrideLevel: overrideLevel ?? null,
    }),
  exportGuideBackup: () => invoke<string>("export_guide_backup"),
  importGuideBackup: (client: WowClient | null, rawJson: string) =>
    invoke<GuideStatePayload>("import_guide_backup", { client, rawJson }),
  getLiteForgeAuthStatus: (verify = false) =>
    invoke<LiteForgeAuthStatus>("get_liteforge_auth_status", { verify }),
  startBnetOAuthLogin: () =>
    invoke<StartBnetOAuthPayload>("start_bnet_oauth_login"),
  pollBnetOAuthLogin: (pollToken: string) =>
    invoke<BnetPollPayload>("poll_bnet_oauth_login", { pollToken }),
  cancelBnetOAuthLogin: () => invoke<void>("cancel_bnet_oauth_login"),
  logoutLiteForgeAccount: () =>
    invoke<LiteForgeAuthStatus>("logout_liteforge_account"),
  getAuthenticatedWebUrl: (relPath?: string | null) =>
    invoke<string>("get_authenticated_web_url", { relPath: relPath ?? null }),
  subscribeLiteForgeAuth: async (
    onAuth: (status: LiteForgeAuthStatus) => void,
  ): Promise<() => void> => {
    return listen<LiteForgeAuthStatus>("liteforge-auth-updated", (ev) => {
      if (ev.payload) onAuth(ev.payload);
    }).catch(() => () => {});
  },
  searchCommunityPacks: (opts: {
    kind?: "addon" | "leveling" | string | null;
    flavor?: string | null;
    faction?: string | null;
    query?: string;
    sort?: "popular" | "recent" | "name" | string;
    mineOnly?: boolean;
  }) =>
    invoke<CommunityPackListPayload>("search_community_packs", {
      kind: opts.kind ?? null,
      flavor: opts.flavor ?? null,
      faction: opts.faction ?? null,
      query: opts.query ?? "",
      sort: opts.sort ?? "popular",
      mineOnly: opts.mineOnly ?? false,
    }),
  fetchCommunityPack: (packId: string, preview = false) =>
    invoke<CommunityPackDetailPayload>("fetch_community_pack", {
      packId,
      preview,
    }),
  publishAddonPackToServer: (opts: {
    localPackId?: string | null;
    serverPackId?: string | null;
    name: string;
    tagline: string;
    description?: string;
    flavor: WowFlavor;
    version?: string;
    tags?: string[];
    addons: ExportedAddonEntry[];
  }) =>
    invoke<CommunityPackSummary>("publish_addon_pack_to_server", {
      localPackId: opts.localPackId ?? null,
      serverPackId: opts.serverPackId ?? null,
      name: opts.name,
      tagline: opts.tagline,
      description: opts.description ?? "",
      flavor: opts.flavor,
      version: opts.version ?? "1.0.0",
      tags: opts.tags ?? [],
      addons: opts.addons,
    }),
  pullCommunityAddonPack: (serverPackId: string) =>
    invoke<CustomAddonPack>("pull_community_addon_pack", { serverPackId }),
  publishLevelingPackToServer: (opts: {
    localPackId: string;
    name: string;
    tagline: string;
    description?: string;
    flavor: string;
    faction: string;
    version?: string;
    tags?: string[];
  }) =>
    invoke<CommunityPackSummary>("publish_leveling_pack_to_server", {
      localPackId: opts.localPackId,
      name: opts.name,
      tagline: opts.tagline,
      description: opts.description ?? "",
      flavor: opts.flavor,
      faction: opts.faction,
      version: opts.version ?? "1.0.0",
      tags: opts.tags ?? [],
    }),
  pullCommunityLevelingPack: (
    client: WowClient | null,
    serverPackId: string,
    activate = true,
  ) =>
    invoke<LevelingPackSummary>("pull_community_leveling_pack", {
      client,
      serverPackId,
      activate,
    }),
  deleteCommunityPack: (serverPackId: string) =>
    invoke<void>("delete_community_pack", { serverPackId }),
  listLevelingPacks: () => invoke<LevelingPacksState>("list_leveling_packs"),
  activateLevelingPack: (client: WowClient | null, packId: string) =>
    invoke<LevelingPacksState>("activate_leveling_pack", { client, packId }),
  exportLevelingPackJson: (packId?: string | null) =>
    invoke<string>("export_leveling_pack_json", { packId: packId ?? null }),
  encodeLevelingPackShareCode: (packId?: string | null) =>
    invoke<string>("encode_leveling_pack_share_code", {
      packId: packId ?? null,
    }),
  importLevelingPackInput: (
    client: WowClient | null,
    rawInput: string,
    activate = true,
  ) =>
    invoke<LevelingPackSummary>("import_leveling_pack_input", {
      client,
      rawInput,
      activate,
    }),
  deleteLocalLevelingPack: (client: WowClient | null, packId: string) =>
    invoke<LevelingPacksState>("delete_local_leveling_pack", {
      client,
      packId,
    }),
  onTrayCheckUpdates: (cb: () => void) =>
    listen<void>("tray-check-updates", () => cb()).catch(() => () => {}),
  onAddonProgress: (cb: (ev: AddonProgressEvent) => void) =>
    listen<AddonProgressEvent>("addon-progress", (e) => cb(e.payload)).catch(
      () => () => {},
    ),
  onBackgroundUpdateTick: (cb: (wowRunning: boolean) => void) =>
    listen<boolean>("background-update-tick", (e) => cb(e.payload)).catch(
      () => () => {},
    ),
  onMarketAutoUploaded: (cb: (ev: MarketAutoSyncResult) => void) =>
    listen<MarketAutoSyncResult>("market-auto-uploaded", (e) =>
      cb(e.payload),
    ).catch(() => () => {}),
  onCodexAutoUploaded: (cb: (ev: CodexSyncSummary) => void) =>
    listen<CodexSyncSummary>("codex-auto-uploaded", (e) =>
      cb(e.payload),
    ).catch(() => () => {}),

  pickFolder: async (): Promise<string | null> => {
    const selected = await open({ directory: true, multiple: false });
    return typeof selected === "string" ? selected : null;
  },

  pickZipFile: async (): Promise<string | null> => {
    const selected = await open({
      multiple: false,
      filters: [{ name: "WoW Addon ZIP", extensions: ["zip"] }],
    });
    return typeof selected === "string" ? selected : null;
  },

  openExternal: (url: string) => openUrl(url),

  checkAppUpdate: async (): Promise<AppUpdateCheckResult | null> => {
    // 1. Check signed in-place native binary OTA FIRST so we always jump straight
    //    to the latest native release in a single update & relaunch (never a 2-step
    //    Hot-UI reload followed by a binary reload).
    try {
      const signed = await check();
      if (signed) {
        return {
          version: signed.version,
          kind: "binary_ota",
          otaUi: null,
          signedUpdate: signed,
          fallback: null,
        };
      }
    } catch {
      // Fall through to Hot-UI OTA / GitHub Releases check
    }

    // 2. If already on the latest native binary, check for a newer UI-only Hot-UI OTA
    //    bundle (~36 KB, <1s instant reload, no binary reinstall).
    try {
      const ota = await invoke<OtaUiUpdateInfo | null>("check_ota_ui_update");
      if (ota) {
        return {
          version: ota.version,
          kind: "ota_ui",
          otaUi: ota,
          signedUpdate: null,
          fallback: null,
        };
      }
    } catch {
      // Ignore network/404 errors and fall through
    }

    // 3. Fallback: GitHub Releases check (e.g. .deb installs managed by APT)
    try {
      const gh = await invoke<AvailableAppUpdate | null>(
        "check_github_app_update",
      );
      if (gh) {
        return {
          version: gh.latestVersion,
          kind: "fallback",
          otaUi: null,
          signedUpdate: null,
          fallback: gh,
        };
      }
    } catch {
      // Network offline or rate-limited
    }
    return null;
  },

  installAppUpdate: async (
    result: AppUpdateCheckResult,
    onProgress?: (percent: number | null) => void,
  ): Promise<void> => {
    if (result.kind === "ota_ui") {
      onProgress?.(50);
      await invoke<string>("install_ota_ui_update");
      onProgress?.(100);
      window.location.reload();
      return;
    }
    if (result.signedUpdate) {
      let downloaded = 0;
      let total = 0;
      await result.signedUpdate.downloadAndInstall((ev) => {
        if (ev.event === "Started") {
          total = ev.data.contentLength ?? 0;
          downloaded = 0;
          onProgress?.(0);
        } else if (ev.event === "Progress") {
          downloaded += ev.data.chunkLength;
          if (total > 0) {
            onProgress?.(Math.min(99, Math.round((downloaded / total) * 100)));
          }
        } else if (ev.event === "Finished") {
          onProgress?.(100);
        }
      });
      // On Windows, the NSIS updater installer terminates and relaunches LiteForge
      // itself; calling `relaunch()` can race file replacement.
      const isWindows =
        typeof navigator !== "undefined" &&
        /win/i.test(navigator.userAgent || navigator.platform || "");
      if (!isWindows) {
        await relaunch();
      }
    } else if (result.fallback) {
      await openUrl(result.fallback.downloadUrl ?? result.fallback.releaseUrl);
    }
  },

  sendDesktopNotification: async (
    title: string,
    body: string,
  ): Promise<void> => {
    try {
      let granted = await isPermissionGranted();
      if (!granted) {
        const perm = await requestPermission();
        granted = perm === "granted";
      }
      if (granted) {
        sendNotification({ title, body });
      }
    } catch {
      // Ignore on environments without OS notification daemon
    }
  },

  subscribeDeeplinks: async (
    onInstall: (dl: DeepLinkInstall) => void,
  ): Promise<() => void> => {
    const parseAndDispatch = async (urls: string[] | null) => {
      if (!urls) return;
      for (const u of urls) {
        try {
          const authHandled = await invoke<LiteForgeAuthStatus | null>(
            "handle_auth_deeplink_url",
            { url: u },
          ).catch(() => null);
          if (authHandled) continue;
          const parsed = await invoke<DeepLinkInstall | null>(
            "parse_deeplink_url",
            { url: u },
          );
          if (parsed) onInstall(parsed);
        } catch {
          // ignore malformed URLs
        }
      }
    };

    try {
      const initial = await getCurrent();
      await parseAndDispatch(initial);
    } catch {
      // ignore on platforms without initial deep link
    }

    const unlistenOpen = await onOpenUrl((urls) => {
      void parseAndDispatch(urls);
    }).catch(() => () => {});

    const unlistenEvent = await listen<DeepLinkInstall>(
      "deep-link-install",
      (ev) => {
        if (ev.payload?.addonId) onInstall(ev.payload);
      },
    ).catch(() => () => {});

    return () => {
      unlistenOpen();
      unlistenEvent();
    };
  },
};
