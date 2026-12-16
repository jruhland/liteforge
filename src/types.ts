export type WowFlavor =
  | "retail"
  | "classic"
  | "classic_era"
  | "classic_anniversary"
  | "forever"
  | "retail_ptr"
  | "retail_beta"
  | "classic_ptr"
  | "unknown";

export interface WowClient {
  id: string;
  name: string;
  flavor: WowFlavor;
  flavorDir: string;
  path: string;
  addonsPath: string;
  manual: boolean;
}

export type ProviderKind =
  | "curse_forge"
  | "wow_interface"
  | "tuk_ui"
  | "git_hub"
  | "local";

export type ReleaseChannel = "release" | "beta" | "alpha";

export type UpdateStatus =
  | "up_to_date"
  | "update_available"
  | "pinned"
  | "manual_download_required"
  | "unknown";

export interface InstalledAddonView {
  id: string;
  provider: ProviderKind;
  externalId: string | null;
  name: string;
  author: string;
  summary: string;
  installedVersion: string;
  latestVersion: string | null;
  latestFileId: string | null;
  status: UpdateStatus;
  folders: string[];
  websiteUrl: string | null;
  manualDownloadUrl: string | null;
  thumbnailUrl: string | null;
  gameVersion: string | null;
  pinned: boolean;
  hasRollback: boolean;
}

export interface Screenshot {
  title: string;
  thumbnailUrl: string;
  url: string;
}

export interface SearchResult {
  provider: ProviderKind;
  externalId: string;
  name: string;
  author: string;
  summary: string;
  downloadCount: number;
  thumbnailUrl: string | null;
  websiteUrl: string | null;
  manualDownloadUrl?: string | null;
  sourceUrl?: string | null;
  latestVersion: string | null;
  latestFileId: string | null;
  allowModDistribution: boolean;
  installed: boolean;
  categories: string[];
  gameVersions: string[];
  lastUpdated: string | null;
  screenshots: Screenshot[];
}

export interface AddonFileInfo {
  fileId: string;
  displayName: string;
  gameVersion: string;
  releaseType: ReleaseChannel;
}

export interface AddonDetails {
  provider: ProviderKind;
  externalId: string;
  name: string;
  author: string;
  summary: string;
  description: string;
  downloadCount: number;
  thumbnailUrl: string | null;
  websiteUrl: string | null;
  manualDownloadUrl?: string | null;
  sourceUrl?: string | null;
  lastUpdated: string | null;
  categories: string[];
  gameVersions: string[];
  screenshots: Screenshot[];
  allowModDistribution: boolean;
  latestVersion: string | null;
  latestFileId: string | null;
  files: AddonFileInfo[];
}

export interface AppConfig {
  curseforgeApiKey: string | null;
  customPaths: string[];
  selectedClientId: string | null;
  defaultChannel: ReleaseChannel;
  closeToTray: boolean;
  preferredProvider: ProviderKind;
  autoBackupWtf: boolean;
  backgroundCheckMinutes: number;
  autoUpdateInBackground: boolean;
  clientOrder: string[];
  favoriteClientId: string | null;
  customPacks?: CustomAddonPack[];
  customMarketLists?: CustomMarketList[];
  hiddenStapleIds?: number[];
  extraStapleItems?: MarketListItem[];
  marketServerUrl?: string | null;
  marketRegion?: string;
  marketRuleset?: string;
}

export interface MarketListItem {
  itemId: number;
  name: string;
  category?: string | null;
}

export interface CustomMarketList {
  id: string;
  name: string;
  items: MarketListItem[];
}

export interface CustomAddonPack {
  id: string;
  name: string;
  tagline: string;
  flavor: WowFlavor;
  addons: ExportedAddonEntry[];
}

export interface BackupInfo {
  id: string;
  label: string;
  flavorDir: string;
  createdAt: number;
  sizeBytes: number;
  path: string;
}

export interface AddonProgressEvent {
  key: string;
  stage: "downloading" | "extracting" | "browser_download" | "done";
  percent: number | null;
}

export interface ExportedAddonEntry {
  provider: ProviderKind;
  externalId: string;
  name: string;
}

export interface ExportedAddonPack {
  version: number;
  flavor: WowFlavor;
  name?: string | null;
  tagline?: string | null;
  addons: ExportedAddonEntry[];
}

export interface ApiKeyStatus {
  configured: boolean;
  source: string;
}

export interface TradeskillCooldown {
  id: string;
  name: string;
  profession: string;
  readyAt: number;
  duration: number;
  recordedAt: number;
}

export interface CharacterTradeskills {
  key: string;
  name: string;
  realm: string;
  classFile: string;
  level: number;
  account: string;
  lastSeen: number;
  cooldowns: TradeskillCooldown[];
}

export interface TradeskillSnapshot {
  companionInstalled: boolean;
  hasData: boolean;
  characters: CharacterTradeskills[];
}

export interface MarketPricePoint {
  day: number;
  copper: number;
}

export interface MarketItemTrend {
  itemId: number;
  name: string;
  category: string;
  currentCopper: number;
  avg7dCopper: number;
  avg30dCopper: number;
  min30dCopper: number;
  max30dCopper: number;
  pctVsAvg: number;
  signal: "buy" | "sell" | "fair" | string;
  availableQty: number | null;
  history: MarketPricePoint[];
}

export interface CooldownProfit {
  name: string;
  matchKey: string;
  profession: string;
  outputCopper: number;
  reagentCopper: number;
  profitCopper: number;
  reagentsSummary: string;
}

export interface MarketSnapshot {
  hasData: boolean;
  hasLocalScan?: boolean;
  source?: "local" | "community" | "hybrid" | string;
  realms: string[];
  activeRealm: string;
  lastScannedAt: number | null;
  totalScannedItems?: number;
  items: MarketItemTrend[];
  cooldownProfits: CooldownProfit[];
}

export interface AllMarketSearchResult {
  totalScannedItems: number;
  totalMatched: number;
  activeRealm: string;
  items: MarketItemTrend[];
}

export interface OhlcCandle {
  day: string;
  open: number;
  high: number;
  low: number;
  close: number;
  qty: number | null;
  samples: number;
}

export interface ItemCandlesResponse {
  itemId: number;
  source: "community" | "local" | string;
  candles: OhlcCandle[];
}

export interface MarketSyncResult {
  ok: boolean;
  accepted: number;
  day: string;
}

export interface SavedVarItem {
  addonName: string;
  fileName: string;
  path: string;
  scope: string;
  sizeBytes: number;
  isBloated: boolean;
}

export interface AddonHealthIssue {
  folderName: string;
  kind: string;
  reason: string;
}

export interface OtaUiUpdateInfo {
  version: string;
  notes: string;
  backendApiVersion: number;
}

export interface AvailableAppUpdate {
  currentVersion: string;
  latestVersion: string;
  releaseUrl: string;
  downloadUrl: string | null;
  notes: string;
}
