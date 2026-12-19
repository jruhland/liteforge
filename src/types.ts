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
  cloudSyncWtfBackups?: boolean;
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
  marketSelectedRealms?: Record<string, string>;
  wclClientId?: string | null;
  wclClientSecret?: string | null;
  wclLinkedCharacters?: WclLinkedCharacter[];
  wclRecentReports?: WclSavedReport[];
  authSession?: LiteForgeAuthSession | null;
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
  serverId?: string | null;
  author?: string | null;
  version?: string | null;
  tags?: string[];
  downloads?: number | null;
  updatedAt?: number | null;
}

export interface MachineInfo {
  machineName: string;
  machineOs: string;
  machineArch: string;
  machineId: string;
}

export interface BackupInfo {
  id: string;
  label: string;
  flavorDir: string;
  createdAt: number;
  sizeBytes: number;
  path: string;
  sha256?: string;
  machineName?: string;
  machineOs?: string;
  machineArch?: string;
  machineId?: string;
  cloudId?: string | null;
}

export interface CloudWtfBackupSummary {
  id: string;
  flavor: string;
  flavorDir: string;
  clientName: string;
  label: string;
  sha256: string;
  sizeBytes: number;
  machineName: string;
  machineOs: string;
  machineArch: string;
  machineId: string;
  appVersion: string;
  originalTs: number;
  uploadedAt: number;
  deduplicated?: boolean;
}

export interface CloudWtfBackupListResponse {
  backups: CloudWtfBackupSummary[];
  totalBytes: number;
  maxBackupsPerFlavor: number;
  maxBytesPerBackup: number;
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
  activeRuleset?: string;
  lastScannedAt: number | null;
  lastAutoUploadedAt?: number | null;
  localScanSha256?: string | null;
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

export interface MarketAutoSyncResult {
  clientId: string;
  uploaded: boolean;
  uploadedRealms: string[];
  totalAccepted: number;
  fileSha256: string | null;
  lastUploadedAt: number | null;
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

export interface WtfCharacter {
  name: string;
  realm: string;
  classFile: string;
  level: number;
  account: string;
  wclCharacterId: number | null;
}

export interface WclLinkedCharacter {
  id: number;
  name: string;
  serverName: string;
  serverSlug: string;
  region: string;
  className: string;
  flavor: WowFlavor;
}

export interface WclSavedReport {
  code: string;
  title: string;
  zoneName: string;
  startTime: number;
  webUrl: string;
  playerName?: string | null;
}

export interface WclAuthStatus {
  configured: boolean;
  source: string;
  clientIdPreview: string | null;
  verified: boolean;
  limitPerHour: number | null;
  pointsSpentThisHour: number | null;
  pointsResetInSec: number | null;
  error: string | null;
}

export interface WclZoneOption {
  id: number;
  name: string;
  encounterCount: number;
}

export interface WclBossRankingCard {
  encounterId: number;
  encounterName: string;
  rankPercent: number | null;
  medianPercent: number | null;
  bestDps: number;
  totalKills: number;
  fastestKillMs: number | null;
  spec: string | null;
  target90Dps: number | null;
  target95Dps: number | null;
  target99Dps: number | null;
  nextTierLabel: string | null;
  dpsToNextTier: number | null;
}

export interface WclRecentReportItem {
  code: string;
  title: string;
  startTime: number;
  endTime: number;
  zoneId: number;
  zoneName: string;
  webUrl: string;
}

export interface WclCharacterProfile {
  id: number;
  name: string;
  className: string;
  level: number;
  serverName: string;
  serverSlug: string;
  region: string;
  webUrl: string;
  claimUrl: string;
  zoneId: number;
  zoneName: string;
  availableZones: WclZoneOption[];
  bestAvg: number | null;
  medianAvg: number | null;
  allStarsRank: number | null;
  allStarsPercent: number | null;
  bosses: WclBossRankingCard[];
  recentReports: WclRecentReportItem[];
}

export interface WclReportPlayer {
  id: number;
  wclCharacterId: number | null;
  name: string;
  className: string;
  spec: string | null;
  server: string | null;
}

export interface WclAbilityBreakdown {
  abilityId: number;
  name: string;
  total: number;
  sharePct: number;
  casts: number;
  cpm: number;
  hits: number;
  ticks: number;
  ticksPerCast: number | null;
  critPct: number;
  misses: number;
  topBenchmarkSharePct: number | null;
  topBenchmarkCpm: number | null;
  targetsSummary: string;
}

export interface WclBuffSummary {
  abilityId: number;
  name: string;
  uptimePct: number;
  uses: number;
}

export interface WclPullAnalysis {
  fightId: number;
  encounterId: number;
  bossName: string;
  kill: boolean;
  bossPct: number | null;
  durationSec: number;
  dps: number;
  totalDamage: number;
  raidRank: number;
  raidDpsCount: number;
  parsePercent: number | null;
  spec: string | null;
  activePct: number;
  cpm: number;
  missCount: number;
  friendlyCastCount: number;
  died: boolean;
  deathTimeSec: number | null;
  deathAbility: string | null;
  estimatedDeathDpsLoss: number | null;
  offTargetDamagePct: number;
  topBenchmarkOffTargetPct: number | null;
  top1Dps: number | null;
  top1Player: string | null;
  target90Dps: number | null;
  target95Dps: number | null;
  target99Dps: number | null;
  dpsTo90: number | null;
  missingConsumables: string[];
  pullNotes: string[];
  abilities: WclAbilityBreakdown[];
  buffs: WclBuffSummary[];
  fightWebUrl: string;
}

export interface WclCoachingFinding {
  severity: "high" | "medium" | "good" | string;
  category: string;
  title: string;
  estimatedDpsGain: string | null;
  detail: string;
  action: string;
  marketSearchTerms: string[];
}

export interface WclReportAnalysis {
  code: string;
  title: string;
  zoneName: string;
  startTime: number;
  webUrl: string;
  players: WclReportPlayer[];
  selectedPlayer: WclReportPlayer;
  killsCount: number;
  wipesCount: number;
  avgKillParse: number | null;
  bestKillParse: number | null;
  totalMisses: number;
  totalDeaths: number;
  missingEnchants: string[];
  findings: WclCoachingFinding[];
  pulls: WclPullAnalysis[];
}

// ============================================================================
// Leveling Guide (rizzydoors.com/guide + LiteForgeCompanion Sync)
// ============================================================================

export interface GuideAudience {
  starts?: string[];
  legs?: string[];
  races?: string[];
  classes?: string[];
  specs?: string[];
  excludeClasses?: string[];
  anyOf?: GuideAudience[];
}

export interface GuideOrderRule {
  audience?: GuideAudience;
  stepId: string;
}

export interface GuideTextVariant {
  audience?: GuideAudience;
  text: string;
}

export interface GuideCardDetail {
  label?: string;
  text: string;
}

export interface GuideLocation {
  name: string;
  zone: string;
  purpose?: string;
  sourceUrl?: string;
  coordinates?: number[];
  area?: number[];
  note?: string;
  essential?: boolean;
  entityId?: number;
  entityType?: string;
  audience?: GuideAudience;
}

export interface GuideQuestObjective {
  quest: string;
  questId?: number;
  sourceUrl?: string;
  action: "progress" | "partial" | "complete" | "start" | "follow" | string;
  instruction?: string;
  requirements: string[];
  audience?: GuideAudience;
}

export interface GuideTrackerQuest {
  id: number;
  name: string;
}

export interface GuideTrackerVariant {
  audience?: GuideAudience;
  quests: GuideTrackerQuest[];
}

export interface GuideQuestTracking {
  variants: GuideTrackerVariant[];
}

export interface GuideOptionalInstructions {
  title: string;
  steps: string[];
}

export interface GuidePath {
  id: string;
  kind?: string;
  title: string;
  description: string;
}

export interface GuideChapter {
  id: string;
  title: string;
  status?: string;
}

export interface GuideStep {
  id: string;
  text: string;
  textVariants?: GuideTextVariant[];
  cardTitle?: string;
  cardDetails?: GuideCardDetail[];
  section: string;
  chapter?: string;
  path?: string;
  category:
    | "accept"
    | "objectives"
    | "turn-in"
    | "travel"
    | "train"
    | "supplies"
    | "note"
    | string;
  secondaryCategories: string[];
  conditions: string[];
  noteLabel: string;
  audience?: GuideAudience;
  orderAfter?: GuideOrderRule[];
  orderBefore?: string;
  completionFrom?: string[];
  questId?: number;
  questIds?: number[];
  questObjectives?: GuideQuestObjective[];
  showQuestObjectives?: boolean;
  questTracking?: GuideQuestTracking;
  incidentalText?: string;
  playerNote?: string;
  optionalInstructions?: GuideOptionalInstructions;
  locationSummary?: string;
  locationNote?: string;
  locations?: GuideLocation[];
  professionMilestone?: string;
  sourceUrl?: string;
  targetLevel?: number;
  essential?: boolean;
}

export interface GuideTalentBracket {
  startLevel: number;
  endLevel: number;
  tree: string;
  talent: string;
  points: string;
  note: string;
}

export interface GuideLevelTraining {
  level: number;
  priority: "essential" | "recommended" | "skip-visit" | string;
  train: string[];
  skip: string[];
  tip?: string;
}

export interface GuideSpecPlan {
  id: string;
  name: string;
  shortName: string;
  roleTag: string;
  whyThisSpec: string;
  weaponProgression: string;
  rotationSummary: string;
  goldRules: string[];
  talents: GuideTalentBracket[];
  training: GuideLevelTraining[];
}

export interface GuideClassPlan {
  class: string;
  defaultSpec: string;
  specs: GuideSpecPlan[];
}

export interface GuideDataset {
  id: string;
  title: string;
  sourceRevision?: string;
  paths: GuidePath[];
  chapters: GuideChapter[];
  classGuides: GuideClassPlan[];
  steps: GuideStep[];
}

export interface GuideRouteSettings {
  race: string;
  class: string;
  start: string;
  spec?: string;
}

export interface GuideActiveQuestLive {
  questId: number;
  complete: boolean;
  objectivesText?: string;
}

export interface GuideCompanionLive {
  charKey: string;
  name: string;
  realm: string;
  classFile: string;
  raceKey?: string;
  level: number;
  xp?: number;
  xpMax?: number;
  zone?: string;
  subZone?: string;
  x?: number;
  y?: number;
  lastSeen: number;
  bindLocation?: string;
  completedQuestIds: number[];
  activeQuests: GuideActiveQuestLive[];
}

export interface GuideCharacterRecord {
  id: string;
  name: string;
  realm?: string;
  charKey?: string;
  clientId?: string;
  settings: GuideRouteSettings | null;
  progress: Record<string, string>;
  stepNotes: Record<string, string>;
  history: Record<string, string>[];
  redoHistory: Record<string, string>[];
  updatedAt: number;
  live?: GuideCompanionLive;
}

export interface GuideStatePayload {
  companionInstalled: boolean;
  companionGuideReady: boolean;
  guideSource: string;
  guideRevision: string;
  activePackId?: string;
  activePackName?: string;
  lastCharacterId: string | null;
  characters: GuideCharacterRecord[];
  syncNote?: string;
}

// ============================================================================
// Battle.net OAuth Accounts & Community Addon / Leveling Packs
// ============================================================================

export interface LiteForgeAuthUser {
  id: number;
  bnetSub: string;
  battletag: string;
  createdAt: number;
}

export interface LiteForgeAuthSession {
  token: string;
  user: LiteForgeAuthUser;
  loggedInAt: number;
}

export interface LiteForgeAuthStatus {
  loggedIn: boolean;
  user: LiteForgeAuthUser | null;
  serverUrl: string;
  serverBnetConfigured: boolean;
  loginUrl?: string;
  callbackUrl: string;
}

export interface StartBnetOAuthPayload {
  authorizeUrl: string;
  pollToken: string;
  callbackUrl: string;
  expiresIn: number;
}

export interface BnetPollPayload {
  status: "pending" | "complete" | "expired" | "error" | string;
  auth?: LiteForgeAuthStatus | null;
  error?: string | null;
}

export interface CommunityPackSummary {
  id: string;
  kind: "addon" | "leveling" | string;
  slug: string;
  authorUserId: number;
  authorName: string;
  name: string;
  tagline: string;
  description: string;
  flavor: string;
  faction: string;
  version: string;
  tags: string[];
  itemCount: number;
  downloads: number;
  createdAt: number;
  updatedAt: number;
  isOwner: boolean;
}

export interface CommunityPackListPayload {
  total: number;
  packs: CommunityPackSummary[];
}

export interface CommunityPackDetailPayload {
  pack: CommunityPackSummary;
  payload: unknown;
}

export interface LevelingPackSummary {
  id: string;
  name: string;
  tagline: string;
  description: string;
  flavor: string;
  faction: string;
  version: string;
  tags: string[];
  author: string;
  stepCount: number;
  chapterCount: number;
  isBuiltin: boolean;
  isActive: boolean;
  serverId?: string | null;
  updatedAt: number;
}

export interface LevelingPacksState {
  activePackId: string;
  packs: LevelingPackSummary[];
}
