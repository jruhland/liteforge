import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrent, onOpenUrl } from "@tauri-apps/plugin-deep-link";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

export interface DeepLinkInstall {
  addonId: string;
  fileId: string | null;
}
import type {
  AddonDetails,
  AddonProgressEvent,
  ApiKeyStatus,
  AppConfig,
  AvailableAppUpdate,
  BackupInfo,
  ExportedAddonPack,
  InstalledAddonView,
  ProviderKind,
  SearchResult,
  WowClient,
} from "./types";

export interface AppUpdateCheckResult {
  version: string;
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
    categoryId: number | null,
    page: number,
  ) =>
    invoke<SearchResult[]>("search_addons", {
      client,
      query,
      provider,
      sortField,
      categoryId,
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
  listWtfBackups: (client: WowClient) =>
    invoke<BackupInfo[]>("list_wtf_backups", { client }),
  restoreWtfBackup: (client: WowClient, backupId: string) =>
    invoke<void>("restore_wtf_backup", { client, backupId }),
  deleteWtfBackup: (backupId: string) =>
    invoke<void>("delete_wtf_backup", { backupId }),
  exportAddonList: (client: WowClient) =>
    invoke<string>("export_addon_list", { client }),
  parseAddonPack: (payload: string) =>
    invoke<ExportedAddonPack>("parse_addon_pack", { payload }),
  isWowRunning: () => invoke<boolean>("is_wow_running"),
  launchUninstaller: () => invoke<string>("launch_uninstaller"),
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
    // 1. Try signed Tauri updater first (works once TAURI_SIGNING_PRIVATE_KEY & pubkey are configured)
    try {
      const signed = await check();
      if (signed) {
        return {
          version: signed.version,
          signedUpdate: signed,
          fallback: null,
        };
      }
    } catch {
      // Fall through to GitHub Releases check (e.g. unsigned release / no latest.json yet)
    }

    // 2. Fallback: query GitHub Releases directly so unsigned releases & .deb installs still detect updates
    try {
      const gh = await invoke<AvailableAppUpdate | null>(
        "check_github_app_update",
      );
      if (gh) {
        return {
          version: gh.latestVersion,
          signedUpdate: null,
          fallback: gh,
        };
      }
    } catch {
      // Network offline or rate-limited
    }
    return null;
  },

  installAppUpdate: async (result: AppUpdateCheckResult): Promise<void> => {
    if (result.signedUpdate) {
      await result.signedUpdate.downloadAndInstall();
      await relaunch();
    } else if (result.fallback) {
      await openUrl(result.fallback.downloadUrl ?? result.fallback.releaseUrl);
    }
  },

  subscribeDeeplinks: async (
    onInstall: (dl: DeepLinkInstall) => void,
  ): Promise<() => void> => {
    const parseAndDispatch = async (urls: string[] | null) => {
      if (!urls) return;
      for (const u of urls) {
        try {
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
