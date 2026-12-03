import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import type {
  AddonDetails,
  ApiKeyStatus,
  AppConfig,
  InstalledAddonView,
  ProviderKind,
  SearchResult,
  WowClient,
} from "./types";

export const api = {
  discoverClients: () => invoke<WowClient[]>("discover_wow_clients"),
  addCustomPath: (path: string) =>
    invoke<WowClient[]>("add_custom_wow_path", { path }),
  removeCustomPath: (path: string) =>
    invoke<WowClient[]>("remove_custom_wow_path", { path }),
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<void>("save_config", { config }),
  getApiKeyStatus: () => invoke<ApiKeyStatus>("get_api_key_status"),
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
  ) =>
    invoke<InstalledAddonView>("install_addon", {
      client,
      provider,
      externalId,
      fileId,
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

  checkAppUpdate: async (): Promise<Update | null> => {
    try {
      return await check();
    } catch {
      return null;
    }
  },

  installAppUpdate: async (update: Update): Promise<void> => {
    await update.downloadAndInstall();
    await relaunch();
  },
};
