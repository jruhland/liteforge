export interface CodexStats {
  flavor: string;
  itemCount: number;
  questCount: number;
  npcCount: number;
  objectCount: number;
  spellCount: number;
  commentCount: number;
  crowdsourcedItems: number;
  crowdsourcedQuests: number;
  crowdsourcedNpcs: number;
  dropSamples: number;
  contributionBatches: number;
  recentContributors: string[];
}

export interface CodexZoneSummary {
  zoneName: string;
  questCount: number;
  npcCount: number;
  objectCount?: number;
  minLevel: number;
  maxLevel: number;
  isCustomForever: boolean;
}

export type CodexEntityKind =
  | "all"
  | "item"
  | "spell"
  | "quest"
  | "npc"
  | "object"
  | "area";

export interface CodexSearchHit {
  flavor?: string;
  kind: "item" | "spell" | "quest" | "npc" | "object" | "area";
  id: number;
  name: string;
  subtitle: string;
  zone: string;
  level: number;
  reqLevel: number;
  quality: number;
  faction: string;
  icon?: string;
  equipLoc?: string;
  tooltipLines?: string[];
  matchedLine?: string;
  marketCopper?: number;
  isCustomForever: boolean;
  crowdsourced: boolean;
}

export interface CodexSpawnPin {
  zoneName: string;
  x: number;
  y: number;
  seenCount: number;
}

export interface CodexComment {
  id: number;
  flavor: string;
  entityKind: string;
  entityId: number;
  parentId?: number | null;
  authorUserId: number;
  authorName?: string;
  authorBattletag: string;
  body: string;
  patchTag?: string;
  score?: number;
  viewerVote?: number;
  isDeleted?: boolean;
  createdAt: number;
  updatedAt?: number;
}

export interface CodexSearchResponse {
  flavor: string;
  query: string;
  kind: string;
  results: CodexSearchHit[];
}

export interface CodexNpcRef {
  id: number;
  name: string;
  subName: string;
  zoneName: string;
  minLevel: number;
  maxLevel: number;
  rank: number;
  faction: string;
  x: number;
  y: number;
}

export interface CodexQuestRef {
  id: number;
  name: string;
  reqLevel: number;
  questLevel: number;
  zoneName: string;
  faction: string;
}

export interface CodexItemRef {
  id: number;
  name: string;
  quality: number;
  itemLevel: number;
  reqLevel: number;
  typeLabel: string;
  subtypeLabel: string;
  icon: string;
}

export interface CodexDropSource {
  npcId: number;
  npcName: string;
  zoneName: string;
  minLevel: number;
  maxLevel: number;
  rank: number;
  dropCount: number;
  killSamples: number;
  dropPct: number | null;
  dropPctCiLow?: number | null;
  dropPctCiHigh?: number | null;
  confidenceLabel?: string;
  isQuestOnly?: boolean;
  questDropCount?: number;
  questKillSamples?: number;
  x: number;
  y: number;
}

export interface CodexNpcLootRow {
  itemId: number;
  itemName: string;
  quality: number;
  itemLevel: number;
  reqLevel: number;
  typeLabel: string;
  subtypeLabel: string;
  icon?: string;
  marketCopper?: number;
  sellCopper?: number;
  dropCount: number;
  killSamples: number;
  dropPct: number | null;
  dropPctCiLow?: number | null;
  dropPctCiHigh?: number | null;
  confidenceLabel?: string;
  isQuestOnly?: boolean;
  questDropCount?: number;
  questKillSamples?: number;
}

export interface CodexRecipeReagent {
  itemId: number;
  name: string;
  quality: number;
  icon: string;
  count: number;
  unitCopper?: number;
}

export interface CodexRecipeSummary {
  spellId: number;
  name: string;
  profession: string;
  outputItemId: number;
  outputName: string;
  outputQuality: number;
  outputIcon: string;
  outputCount: number;
  outputMarketCopper?: number;
  craftCostCopper?: number;
  profitCopper?: number;
  reagents: CodexRecipeReagent[];
}

export interface CodexQuestChainStep {
  id: number;
  name: string;
  reqLevel: number;
  questLevel: number;
  zoneName: string;
  xpReward: number;
  moneyCopper: number;
  isCurrent: boolean;
  rewardItems: CodexItemRef[];
}

export interface CodexVendorSource {
  npcId: number;
  npcName: string;
  subName: string;
  zoneName: string;
  faction: string;
  priceCopper: number;
  x: number;
  y: number;
}

export interface CodexVendorInventoryRow {
  itemId: number;
  itemName: string;
  quality: number;
  itemLevel: number;
  reqLevel: number;
  typeLabel: string;
  icon?: string;
  marketCopper?: number;
  priceCopper: number;
}

export interface CodexRealmPriceRow {
  realm: string;
  ruleset: string;
  latestCopper: number;
  lowCopper: number;
  highCopper: number;
  day: string;
  qty: number | null;
}

export interface CodexMarketPriceSummary {
  realm: string;
  latestCopper: number;
  lowCopper: number;
  highCopper: number;
  day: string;
  qty: number | null;
  candles?: [string, number, number, number][];
  realms?: CodexRealmPriceRow[];
}

export interface CodexZoneMapPin {
  kind: "npc" | "object";
  id: number;
  name: string;
  subName: string;
  category: "quest" | "boss" | "rare" | "vendor" | "object" | "npc" | string;
  rank: number;
  faction: string;
  minLevel: number;
  maxLevel: number;
  x: number;
  y: number;
  seenCount: number;
}

export interface CodexAreaSummary {
  areaId: number;
  zoneKey: string;
  name: string;
  continentId: number;
  parentAreaId: number;
  parentName: string;
  explorationLevel: number;
}

export interface CodexAreaEntityRef {
  kind: "npc" | "object" | "quest" | string;
  id: number;
  name: string;
  subName: string;
  zoneName: string;
  rank: number;
  minLevel: number;
  maxLevel: number;
  faction: string;
  objectType: string;
  x: number;
  y: number;
}

export interface CodexAreaDetail {
  flavor: string;
  id: number;
  name: string;
  zoneKey: string;
  continentId: number;
  parentAreaId: number;
  parentName: string;
  explorationLevel: number;
  subZones: Array<{ id: number; name: string; explorationLevel: number }>;
  pins: CodexZoneMapPin[];
  npcs: CodexAreaEntityRef[];
  objects: CodexAreaEntityRef[];
  quests: CodexAreaEntityRef[];
}

export interface CodexZoneOverview {
  flavor: string;
  zoneName: string;
  minLevel: number;
  maxLevel: number;
  isCustomForever: boolean;
  pins: CodexZoneMapPin[];
  quests: CodexQuestRef[];
  npcs: CodexNpcRef[];
  objects: CodexObjectRef[];
  notableDrops: CodexItemRef[];
  comments: CodexComment[];
}

export interface CodexObjectRef {
  id: number;
  name: string;
  objectType: string;
  zoneName: string;
  x: number;
  y: number;
}

export interface CodexObjectDropSource {
  objectId: number;
  objectName: string;
  objectType: string;
  zoneName: string;
  dropCount: number;
  openSamples: number;
  dropPct: number | null;
  dropPctCiLow?: number | null;
  dropPctCiHigh?: number | null;
  confidenceLabel?: string;
  isQuestOnly?: boolean;
  questDropCount?: number;
  questOpenSamples?: number;
  x: number;
  y: number;
}

export interface CodexItemRevision {
  versionNum: number;
  patchTag: string;
  name: string;
  quality: number;
  itemLevel: number;
  reqLevel: number;
  sellCopper: number;
  tooltipLines: string[];
  changedFields: string[];
  observedAt: number;
}

export interface CodexItemDetail {
  flavor: string;
  id: number;
  name: string;
  quality: number;
  itemLevel: number;
  reqLevel: number;
  itemClass: number;
  itemSubclass: number;
  typeLabel: string;
  subtypeLabel: string;
  equipLoc: string;
  icon: string;
  sellCopper: number;
  tooltipLines: string[];
  isCustomForever: boolean;
  crowdsourced: boolean;
  sampleCount: number;
  market: CodexMarketPriceSummary | null;
  startsQuest: CodexQuestRef | null;
  rewardFromQuests: CodexQuestRef[];
  objectiveOfQuests?: CodexQuestRef[];
  droppedBy: CodexDropSource[];
  containedIn?: CodexObjectDropSource[];
  soldBy: CodexVendorSource[];
  craftedBy?: CodexRecipeSummary[];
  reagentFor?: CodexRecipeSummary[];
  revisions?: CodexItemRevision[];
  comments?: CodexComment[];
}

export interface CodexObjectiveLink {
  kind: "item" | "npc" | "object" | "quest" | "spell";
  id: number;
  name: string;
  count?: number;
  icon?: string;
  quality?: number;
}

export interface CodexQuestDetail {
  flavor: string;
  id: number;
  name: string;
  reqLevel: number;
  questLevel: number;
  zoneId: number;
  zoneName: string;
  faction: string;
  classNames: string[];
  objectives: string;
  description: string;
  xpReward: number;
  moneyCopper: number;
  isCustomForever: boolean;
  crowdsourced: boolean;
  sampleCount?: number;
  startNpcs: CodexNpcRef[];
  endNpcs: CodexNpcRef[];
  startObjects?: CodexObjectRef[];
  endObjects?: CodexObjectRef[];
  preQuests: CodexQuestRef[];
  nextQuest: CodexQuestRef | null;
  chain?: CodexQuestChainStep[];
  chainTotalXp?: number;
  chainTotalCopper?: number;
  objectiveLinks?: CodexObjectiveLink[];
  rewardItems: CodexItemRef[];
  choiceItems: CodexItemRef[];
  comments?: CodexComment[];
}

export interface CodexNpcDetail {
  flavor: string;
  id: number;
  name: string;
  subName: string;
  creatureType?: string;
  maxHealth?: number;
  minLevel: number;
  maxLevel: number;
  rank: number;
  classification: string;
  zoneId: number;
  zoneName: string;
  x: number;
  y: number;
  spawns?: CodexSpawnPin[];
  faction: string;
  killSamples: number;
  avgValueCopper?: number;
  isCustomForever: boolean;
  crowdsourced: boolean;
  loot: CodexNpcLootRow[];
  vendorItems: CodexVendorInventoryRow[];
  startsQuests: CodexQuestRef[];
  endsQuests: CodexQuestRef[];
  comments?: CodexComment[];
}

export interface CodexObjectDetail {
  flavor: string;
  id: number;
  name: string;
  objectType?: string;
  zoneId: number;
  zoneName: string;
  x: number;
  y: number;
  openSamples?: number;
  avgValueCopper?: number;
  spawns?: CodexSpawnPin[];
  isCustomForever: boolean;
  loot?: CodexNpcLootRow[];
  startsQuests: CodexQuestRef[];
  endsQuests: CodexQuestRef[];
  comments?: CodexComment[];
}

export interface CodexSpellRankRow {
  id: number;
  rankText: string;
  reqLevel: number;
  costText: string;
  castTimeText: string;
  cooldownText: string;
  rangeText: string;
  isCurrent: boolean;
}

export interface CodexSpellDetail {
  flavor: string;
  id: number;
  name: string;
  rankText: string;
  school: string;
  icon: string;
  castTimeText: string;
  rangeText: string;
  costText: string;
  cooldownText: string;
  reqLevel: number;
  className: string;
  tooltipLines: string[];
  sampleCount: number;
  isCustomForever: boolean;
  crowdsourced?: boolean;
  ranks?: CodexSpellRankRow[];
  craftedRecipe?: CodexRecipeSummary | null;
  comments?: CodexComment[];
}

export interface CodexSyncSummary {
  localItemsTracked: number;
  localQuestsTracked: number;
  localNpcsTracked: number;
  localObjectsTracked?: number;
  localSpellsTracked?: number;
  uploadedItems: number;
  uploadedQuests: number;
  uploadedNpcs: number;
  uploadedObjects?: number;
  uploadedSpells?: number;
  uploadedDropSamples: number;
  requiresAuth?: boolean;
  pendingItems?: number;
  pendingQuests?: number;
  pendingNpcs?: number;
  pendingObjects?: number;
  pendingSpells?: number;
  pendingDropSamples?: number;
  clientId?: string;
  fileSha256?: string;
  batchSha256?: string;
  lastUploadedAt?: number;
}

export interface WebRealmSummary {
  flavor: string;
  region: string;
  ruleset: string;
  realm: string;
  itemCount: number;
  lastUpdated: number;
}

export interface WebRealmMarketItem {
  id: number;
  c: number;
  q?: number;
  name?: string;
  quality?: number;
  icon?: string;
  itemLevel?: number;
  reqLevel?: number;
  typeLabel?: string;
  subtypeLabel?: string;
  equipLoc?: string;
  sellCopper?: number;
  inCodex?: boolean;
  candles: [string, number, number, number][];
}

export interface WebRealmMarketResponse {
  flavor: string;
  region: string;
  ruleset: string;
  realm: string;
  lastUpdated: number;
  items: WebRealmMarketItem[];
}

export type ShareVisibility = "public" | "guild" | "private";

export interface LiteForgeGuild {
  id: number;
  name: string;
  slug: string;
  realm: string;
  flavor: string;
  faction: string;
  role: "owner" | "officer" | "member" | string;
  memberCount: number;
  inviteCode?: string;
  createdAt: number;
}

export interface NewsPostSummary {
  postId: number;
  region?: string;
  slug: string;
  flavor: string;
  categoryId: number;
  categoryLabel: string;
  badge: string;
  topicId: number;
  postNumber: number;
  title: string;
  excerpt: string;
  hasFullBody: boolean;
  authorName: string;
  authorRole: string;
  authorAvatar: string;
  sourceUrl: string;
  replyCount: number;
  isPinned: boolean;
  publishedAt: number;
  updatedAt?: number;
}

export interface NewsPostDetail {
  post: NewsPostSummary;
  bodyHtml: string;
  related: NewsPostSummary[];
}

export interface NewsFeedResponse {
  flavor: string;
  region?: string;
  total: number;
  posts: NewsPostSummary[];
}

export interface DiscordNewsFeed {
  id: number;
  name: string;
  flavor: string;
  region: string;
  webhookMasked: string;
  enabled: boolean;
  deliveryCount: number;
  lastSyncedAt: number;
  lastError: string;
  createdAt: number;
}

export interface WebCommunityPackSummary {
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
  isOwner?: boolean;
  visibility?: ShareVisibility;
  guildId?: number | null;
  guildName?: string | null;
}

export interface WebCommunityPackListResponse {
  packs: WebCommunityPackSummary[];
  total: number;
}

export interface SharedAuthUser {
  id: number;
  bnetSub: string;
  battletag: string;
  createdAt: number;
  hasWowProfileScope?: boolean;
}

export interface SharedAuthSession {
  token: string;
  user: SharedAuthUser;
}

export interface WebPlatformSummary {
  ok: boolean;
  candles: number;
  uploads: number;
  realms: number;
  packs: number;
  users: number;
  reports: number;
  bossKills: number;
  codexItems: number;
  codexQuests: number;
  codexNpcs: number;
  codexObjects?: number;
  codexSpells?: number;
  codexComments?: number;
}

export interface WebMarketUploadEntry {
  id: number;
  uploader: string;
  flavor: string;
  region: string;
  ruleset: string;
  realm: string;
  itemCount: number;
  backupFile: string;
  uploadedAt: number;
}

export interface WebCatalogAddon {
  id: string;
  provider: "curseforge" | "github" | "tukui" | string;
  externalId: string;
  name: string;
  author: string;
  summary: string;
  downloadCount: number;
  thumbnailUrl: string | null;
  websiteUrl: string | null;
  installDeeplink: string | null;
  categories: string[];
  lastUpdated: string | null;
  latestVersion: string | null;
}

export interface WebAddonCatalogResponse {
  flavor: string;
  total: number;
  addons: WebCatalogAddon[];
}

// ============================================================================
// LiteForge Combat Logs Types (Shared Desktop & Web)
// ============================================================================

export interface LogAbilityBreakdownRow {
  spellId: number;
  name: string;
  total: number;
  overheal: number;
  hits: number;
  crits: number;
  glancing: number;
  crushing: number;
  misses: number;
  dodges: number;
  parries: number;
  maxHit: number;
  isPet?: boolean;
}

export interface LogAuraUptimeRow {
  spellId: number;
  name: string;
  uptimePct: number;
  applications: number;
  isConsumable: boolean;
  isWorldBuff: boolean;
}

export interface LogDeathRecapEvent {
  offsetMs: number;
  kind: "dmg" | "heal" | string;
  sourceName: string;
  abilityName: string;
  spellId: number;
  amount: number;
  overkill: number;
  crit: boolean;
  crushing: boolean;
}

export interface LogPlayerDeathRecord {
  playerName: string;
  playerClass: string;
  offsetMs: number;
  killingSource: string;
  killingAbility: string;
  killingAmount: number;
  events: LogDeathRecapEvent[];
}

export interface LogInterruptDispelRecord {
  offsetMs: number;
  kind: "interrupt" | "dispel" | string;
  actorName: string;
  actorClass: string;
  targetName: string;
  extraSpellName: string;
}

export interface LogRaidCoachTip {
  severity: "high" | "medium" | "good" | string;
  category: string;
  targetPlayer: string | null;
  title: string;
  detail: string;
  marketQuery?: string | null;
}

export interface LogCombatantGearItem {
  slot: number; // 1..19 canonical WoW InventorySlotId
  itemId: number;
  itemLevel: number;
  enchantId?: number;
  name?: string;
  icon?: string;
  quality?: number;
}

export interface LogCombatantStats {
  strength: number;
  agility: number;
  stamina: number;
  intellect: number;
  spirit: number;
  armor: number;
  avgItemLevel: number;
}

export interface LogFightPlayerStats {
  guid: string;
  name: string;
  realm: string;
  faction?: string;
  className: string;
  specName: string;
  role: "tank" | "healer" | "dps" | string;
  avgItemLevel?: number;
  damageDone: number;
  dps: number;
  damagePct: number;
  healingDone: number;
  rawHealing: number;
  overhealPct: number;
  hps: number;
  damageTaken: number;
  deaths: number;
  casts: number;
  cpm: number;
  activeTimeMs: number;
  activePct: number;
  interrupts: number;
  dispels: number;
  parsePct: number | null;
  consumables: string[];
  worldBuffs: string[];
  damageAbilities: LogAbilityBreakdownRow[];
  healingAbilities: LogAbilityBreakdownRow[];
  damageTakenAbilities: LogAbilityBreakdownRow[];
  castAbilities?: LogAbilityBreakdownRow[];
  buffs: LogAuraUptimeRow[];
  gear?: LogCombatantGearItem[];
  stats?: LogCombatantStats | null;
}

export interface LogFightSummaryCard {
  fightId: number;
  encounterId: number;
  name: string;
  zoneName?: string;
  instanceId?: number;
  isBoss: boolean;
  kill: boolean;
  startOffsetMs: number;
  durationMs: number;
  raidSize: number;
  raidDps: number;
  raidHps: number;
  totalDamage: number;
  totalHealing: number;
  deathsCount: number;
  rawStartLine?: number;
  rawEndLine?: number;
}

export interface LogReplayBounds {
  uiMapId: number;
  minX: number;
  maxX: number;
  minY: number;
  maxY: number;
}

export interface LogReplayActorSample {
  actorName: string;
  className: string;
  role: string;
  isBoss: boolean;
  x: number;
  y: number;
  hpPct: number;
}

export interface LogReplayFrame {
  offsetMs: number;
  samples: LogReplayActorSample[];
}

export interface LogFightDetailPayload {
  summary: LogFightSummaryCard;
  bucketSec: number;
  timelineDps: number[];
  timelineHps: number[];
  players: LogFightPlayerStats[];
  deaths: LogPlayerDeathRecord[];
  mechanics: LogInterruptDispelRecord[];
  coachTips: LogRaidCoachTip[];
  replayBounds?: LogReplayBounds | null;
  replayFrames?: LogReplayFrame[];
}

export interface LogReportParticipantSummary {
  name: string;
  realm?: string;
  faction?: string;
  className: string;
  specName: string;
  role: string;
  avgItemLevel?: number;
  totalDamage: number;
  totalHealing: number;
  deaths: number;
}

export interface LogReportListItem {
  code: string;
  title: string;
  zoneName: string;
  flavor: string;
  realm: string;
  authorName: string;
  authorUserId: number | null;
  startedAt: number;
  durationMs: number;
  bossKills: number;
  wipes: number;
  playerCount: number;
  hasRawLog?: boolean;
  rawGzBytes?: number;
  visibility?: ShareVisibility;
  guildId?: number | null;
  guildName?: string | null;
  createdAt: number;
}

export interface LogSiblingReportLink {
  code: string;
  title: string;
  zoneName: string;
  bossKills: number;
  wipes: number;
  durationMs: number;
}

export interface LogReportOverview {
  code: string;
  title: string;
  zoneName: string;
  flavor: string;
  realm: string;
  authorName: string;
  authorUserId: number | null;
  startedAt: number;
  durationMs: number;
  bossKills: number;
  wipes: number;
  hasRawLog?: boolean;
  rawGzBytes?: number;
  rawObjectKey?: string;
  sessionGroup?: string;
  siblingReports?: LogSiblingReportLink[];
  visibility?: ShareVisibility;
  guildId?: number | null;
  guildName?: string | null;
  createdAt: number;
  participants: LogReportParticipantSummary[];
  fights: LogFightSummaryCard[];
}

export interface LogUploadResponse {
  ok: boolean;
  code: string;
  deduplicated?: boolean;
  merged?: boolean;
  newFightsAdded?: number;
  duplicateFightsSkipped?: number;
  overview: LogReportOverview;
  createdReports?: LogReportOverview[];
  archivedLocalPath?: string;
  rotatedActiveLog?: boolean;
}

export interface LogCloudRawEvent {
  lineNo: number;
  timestamp: string;
  subevent: string;
  sourceName: string;
  destName: string;
  spellId: number;
  spellName: string;
  amount: number | null;
  detail: string;
  rawLine: string;
}

export interface LogRawEventsPage {
  hasRawLog: boolean;
  totalMatched: number;
  offset: number;
  limit: number;
  events: LogCloudRawEvent[];
}

export interface LogEncounterCatalogRow {
  encounterId: number;
  bossName: string;
  zoneName: string;
  sampleKills: number;
}

export interface LogRankingLeaderboardRow {
  rank: number;
  charName: string;
  realm: string;
  className: string;
  specName: string;
  role: string;
  encounterId: number;
  bossName: string;
  zoneName: string;
  dps: number;
  hps: number;
  parsePct: number;
  durationMs: number;
  reportCode: string;
  fightId: number;
  recordedAt: number;
}

export interface LogRankingsResponse {
  flavor: string;
  metric: "dps" | "hps" | string;
  encounters: LogEncounterCatalogRow[];
  activeEncounterId: number | null;
  rankings: LogRankingLeaderboardRow[];
}

export interface LogCharacterBossBest {
  encounterId: number;
  bossName: string;
  zoneName: string;
  kills: number;
  bestDps: number;
  bestHps: number;
  bestParsePct: number;
  fastestMs: number;
  className: string;
  specName: string;
  bestReportCode: string;
  bestFightId: number;
}

export interface LogCharacterProfile {
  flavor: string;
  name: string;
  realm: string;
  className: string;
  specName: string;
  bestAvgParse: number;
  medianParse: number;
  totalKills: number;
  bosses: LogCharacterBossBest[];
}

export interface DesktopLocalCombatLogFile {
  path: string;
  fileName: string;
  sizeBytes: number;
  modifiedUnix: number;
}

export interface DesktopArchivedCombatLogFile {
  path: string;
  fileName: string;
  sizeBytes: number;
  modifiedUnix: number;
  reportCode?: string | null;
}

export interface DesktopClientLoggingStatus {
  logsDir: string;
  archiveDir: string;
  advancedLoggingEnabled: boolean;
  files: DesktopLocalCombatLogFile[];
  archives: DesktopArchivedCombatLogFile[];
}

export interface DesktopLocalCombatLogPreview {
  sourcePath: string;
  overview: LogReportOverview;
  fights: LogFightDetailPayload[];
}

// ============================================================================
// Character Armory & Standalone Gear / Talent Planner Types
// ============================================================================

export interface ArmoryEquippedItem {
  slot: number; // 1..19 canonical WoW InventorySlotId
  itemId: number;
  name: string;
  quality: number;
  itemLevel: number;
  reqLevel: number;
  icon: string;
  equipLoc: string;
  typeLabel: string;
  subtypeLabel: string;
  enchantId: number;
  enchantText?: string;
  gems?: string[];
  tooltipLines?: string[];
}

export interface ArmoryTalentTreeAllocation {
  name: string;
  points: number;
  icon?: string;
  /** Maps `"tier:col"` (0-based, e.g. `"0:1"`) -> allocated rank `1..5` */
  ranks?: Record<string, number>;
}

export interface ArmoryTalentOrderStep {
  /** 0-based tree index (0..2) */
  treeIdx: number;
  /** `"tier:col"` node key within that tree */
  key: string;
}

export interface ArmoryTalentsPayload {
  specName: string;
  summary: string;
  trees: ArmoryTalentTreeAllocation[];
  /** Exact click-in sequence of class talent points for leveling order (Lv 10..60+) */
  pointOrder?: ArmoryTalentOrderStep[];
  /** WoW Forever 16-point Legacy Tree summary (e.g. `"5 / 6 / 5"`) */
  legacySummary?: string;
  /** WoW Forever 3 Legacy Trees: Professions, Adventure, Resourcefulness (16-pt cap) */
  legacyTrees?: ArmoryTalentTreeAllocation[];
  /** Exact click-in sequence of WoW Forever Legacy points (1..16) */
  legacyOrder?: ArmoryTalentOrderStep[];
}

export interface ArmoryStatsPayload {
  health: number;
  power: number;
  powerType: string;
  armor: number;
  strength: number;
  agility: number;
  stamina: number;
  intellect: number;
  spirit: number;
  attackPower: number;
  spellPower: number;
  healingPower: number;
  critPct: number;
  spellCritPct: number;
  hitPct: number;
  hastePct: number;
  mp5: number;
  defense: number;
  dodgePct: number;
  parryPct: number;
  blockPct: number;
}

export interface ArmoryProfession {
  name: string;
  rank: number;
  maxRank: number;
}

export interface ArmoryCharacterSummary {
  id: number;
  flavor: string;
  region: string;
  realm: string;
  realmSlug: string;
  name: string;
  level: number;
  race: string;
  className: string;
  faction: string;
  guildName: string;
  title: string;
  specName: string;
  talentSummary: string;
  avgItemLevel: number;
  avatarUrl?: string;
  ownerName: string;
  source: "bnet" | "companion" | string;
  syncedAt: number;
}

export interface CommunityGuideSummary {
  slug: string;
  flavor: string;
  authorName: string;
  title: string;
  category: string;
  classTag: string;
  summary: string;
  visibility: "private" | "guild" | "public" | string;
  guildId?: number | null;
  guildName?: string | null;
  reviewStatus: "not_required" | "pending" | "approved" | "rejected" | string;
  reviewNote: string;
  isAuthor: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface CommunityGuideDetail extends CommunityGuideSummary {
  bodyMd: string;
}

export interface CodexFactionEntry {
  slug: string;
  name: string;
  sampleCount: number;
  updatedAt: number;
}

export interface ArmoryReputation {
  name: string;
  standingId: number;
  barMin: number;
  barMax: number;
  barValue: number;
}

export interface ArmoryPvpSummary {
  rank: number;
  rankName: string;
  rankProgress: number;
  lifetimeKills: number;
  lifetimeHighestRank: number;
  yesterdayKills: number;
  yesterdayHonor: number;
}

export interface CrafterDirectoryEntry {
  charName: string;
  realm: string;
  realmSlug: string;
  faction: string;
  profession: string;
  skillLevel: number;
  recipeName: string;
  itemId: number;
  updatedAt: number;
  flavor: string;
}

export interface ArmoryCharacterDetail extends ArmoryCharacterSummary {
  renderUrl?: string;
  isOwner: boolean;
  equipment: ArmoryEquippedItem[];
  talents: ArmoryTalentsPayload;
  stats: ArmoryStatsPayload;
  professions: ArmoryProfession[];
  reputations?: ArmoryReputation[];
  pvp?: ArmoryPvpSummary;
}

export interface ArmoryMyCharactersResponse {
  characters: ArmoryCharacterSummary[];
  hasBnetProfileScope: boolean;
}

export interface ArmoryBnetSyncResponse {
  ok: boolean;
  syncedCount: number;
  requiresReauth?: boolean;
  message?: string;
  characters?: ArmoryCharacterSummary[];
}

export interface ArmoryBuildSummary {
  code: string;
  flavor: string;
  title: string;
  notes: string;
  className: string;
  race: string;
  faction: string;
  level: number;
  specName: string;
  talentSummary: string;
  avgItemLevel: number;
  equippedCount: number;
  authorName: string;
  views: number;
  createdAt: number;
  updatedAt: number;
}

export interface ArmoryBuildDetail {
  code: string;
  flavor: string;
  title: string;
  notes: string;
  className: string;
  race: string;
  faction: string;
  level: number;
  specName: string;
  talentSummary: string;
  avgItemLevel: number;
  authorName: string;
  isOwner: boolean;
  views: number;
  createdAt: number;
  updatedAt: number;
  equipment: ArmoryEquippedItem[];
  talents: ArmoryTalentsPayload;
  stats: ArmoryStatsPayload;
}

export interface SharedCloudWtfBackup {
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
}

export interface SharedCloudWtfBackupListResponse {
  backups: SharedCloudWtfBackup[];
  totalBytes: number;
  maxBackupsPerFlavor: number;
  maxBytesPerBackup: number;
}

export interface SaveArmoryBuildInput {
  code?: string | null;
  flavor: string;
  title: string;
  notes: string;
  className: string;
  race: string;
  faction: string;
  level: number;
  equipment: ArmoryEquippedItem[];
  talents: ArmoryTalentsPayload;
  stats: ArmoryStatsPayload;
}

export interface MarketPricePoint {
  day: number;
  copper: number;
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

export interface OhlcCandle {
  day: string;
  open: number;
  high: number;
  low: number;
  close: number;
  qty: number | null;
  samples: number;
}
