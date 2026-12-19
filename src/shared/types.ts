export interface CodexStats {
  flavor: string;
  itemCount: number;
  questCount: number;
  npcCount: number;
  objectCount: number;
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
  minLevel: number;
  maxLevel: number;
  isCustomForever: boolean;
}

export type CodexEntityKind = "all" | "item" | "quest" | "npc" | "object";

export interface CodexSearchHit {
  kind: "item" | "quest" | "npc" | "object";
  id: number;
  name: string;
  subtitle: string;
  zone: string;
  level: number;
  reqLevel: number;
  quality: number;
  faction: string;
  isCustomForever: boolean;
  crowdsourced: boolean;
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
  dropCount: number;
  killSamples: number;
  dropPct: number | null;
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
  priceCopper: number;
}

export interface CodexMarketPriceSummary {
  realm: string;
  latestCopper: number;
  lowCopper: number;
  highCopper: number;
  day: string;
  qty: number | null;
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
  droppedBy: CodexDropSource[];
  soldBy: CodexVendorSource[];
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
  startNpcs: CodexNpcRef[];
  endNpcs: CodexNpcRef[];
  preQuests: CodexQuestRef[];
  nextQuest: CodexQuestRef | null;
  rewardItems: CodexItemRef[];
  choiceItems: CodexItemRef[];
}

export interface CodexNpcDetail {
  flavor: string;
  id: number;
  name: string;
  subName: string;
  minLevel: number;
  maxLevel: number;
  rank: number;
  classification: string;
  zoneId: number;
  zoneName: string;
  x: number;
  y: number;
  faction: string;
  killSamples: number;
  isCustomForever: boolean;
  crowdsourced: boolean;
  loot: CodexNpcLootRow[];
  vendorItems: CodexVendorInventoryRow[];
  startsQuests: CodexQuestRef[];
  endsQuests: CodexQuestRef[];
}

export interface CodexObjectDetail {
  flavor: string;
  id: number;
  name: string;
  zoneId: number;
  zoneName: string;
  x: number;
  y: number;
  isCustomForever: boolean;
  startsQuests: CodexQuestRef[];
  endsQuests: CodexQuestRef[];
}

export interface CodexSyncSummary {
  localItemsTracked: number;
  localQuestsTracked: number;
  localNpcsTracked: number;
  uploadedItems: number;
  uploadedQuests: number;
  uploadedNpcs: number;
  uploadedDropSamples: number;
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
}

export interface WebCommunityPackListResponse {
  packs: WebCommunityPackSummary[];
  total: number;
}
