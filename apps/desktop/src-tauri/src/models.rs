use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WowFlavor {
    Retail,
    Classic,
    ClassicEra,
    ClassicAnniversary,
    Forever,
    RetailPtr,
    RetailBeta,
    ClassicPtr,
    Unknown,
}

impl WowFlavor {
    pub fn from_dir_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "_retail_" => Some(Self::Retail),
            "_classic_" => Some(Self::Classic),
            "_classic_era_" => Some(Self::ClassicEra),
            "_anniversary_" | "_classic_anniversary_" => Some(Self::ClassicAnniversary),
            "_forever_" | "__forever__" => Some(Self::Forever),
            "_ptr_" | "_xptr_" => Some(Self::RetailPtr),
            "_beta_" => Some(Self::RetailBeta),
            "_classic_ptr_" | "_classic_beta_" | "_classic_era_ptr_" => Some(Self::ClassicPtr),
            _ => None,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Retail => "Retail",
            Self::Classic => "Classic: Mists of Pandaria",
            Self::ClassicEra => "Classic Era",
            Self::ClassicAnniversary => "Classic: Burning Crusade",
            Self::Forever => "WoW Forever",
            Self::RetailPtr => "Retail PTR",
            Self::RetailBeta => "Retail Beta",
            Self::ClassicPtr => "Classic PTR",
            Self::Unknown => "World of Warcraft",
        }
    }

    pub fn default_cf_version_type_id(&self) -> Option<u32> {
        match self {
            Self::Retail | Self::RetailPtr | Self::RetailBeta | Self::Unknown => Some(517),
            Self::ClassicEra => Some(67408),
            Self::ClassicAnniversary => Some(73246),
            // Mists of Pandaria Classic progression
            Self::Classic | Self::ClassicPtr => Some(79434),
            // WoW Forever (verified live ID from CurseForge /v1/games/1/version-types)
            Self::Forever => Some(88568),
        }
    }

    pub fn toc_flavor_suffixes(&self) -> &'static [&'static str] {
        match self {
            Self::Retail | Self::RetailPtr | Self::RetailBeta => &["_Mainline", "-Mainline"],
            Self::Forever => &["_Forever", "-Forever"],
            Self::ClassicEra => &["_Vanilla", "-Vanilla", "_Classic", "-Classic"],
            Self::ClassicAnniversary => &["_TBC", "-TBC", "_BCC", "-BCC", "_Vanilla", "-Vanilla"],
            Self::Classic | Self::ClassicPtr => &[
                "_Mists", "-Mists", "_Cata", "-Cata", "_Wrath", "-Wrath", "_Classic", "-Classic",
            ],
            Self::Unknown => &["_Mainline", "-Mainline"],
        }
    }

    pub fn packager_flavor_keys(&self) -> &'static [&'static str] {
        match self {
            Self::Retail | Self::RetailPtr | Self::RetailBeta => &["mainline", "retail"],
            Self::Forever => &["forever"],
            Self::ClassicEra => &["classic", "vanilla"],
            Self::ClassicAnniversary => &["tbc", "bcc", "classic"],
            Self::Classic | Self::ClassicPtr => &["mists", "cata", "wrath", "classic"],
            Self::Unknown => &["mainline", "retail"],
        }
    }

    /// Patch prefixes used by WoWInterface `gameVersions` and TukUI `patch` arrays
    /// to ensure only addons built for the selected WoW client flavor are shown/installed.
    pub fn patch_prefixes(&self) -> &'static [&'static str] {
        match self {
            Self::Retail | Self::RetailPtr | Self::RetailBeta => &["12.", "11."],
            Self::Forever => &["1.60."],
            Self::ClassicEra => &["1.15."],
            Self::ClassicAnniversary => &["2.5."],
            Self::Classic | Self::ClassicPtr => &["5.5.", "4.4."],
            Self::Unknown => &[],
        }
    }

    pub fn matches_game_version(&self, version: &str) -> bool {
        let prefixes = self.patch_prefixes();
        if prefixes.is_empty() {
            return true;
        }
        let v = version.trim();
        prefixes.iter().any(|p| v.starts_with(p))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WowClient {
    pub id: String,
    pub name: String,
    pub flavor: WowFlavor,
    pub flavor_dir: String,
    pub path: String,
    pub addons_path: String,
    pub manual: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    CurseForge,
    WowInterface,
    TukUi,
    GitHub,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseChannel {
    #[default]
    Release,
    Beta,
    Alpha,
}

impl ReleaseChannel {
    pub fn cf_release_type(&self) -> u32 {
        match self {
            Self::Release => 1,
            Self::Beta => 2,
            Self::Alpha => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateStatus {
    UpToDate,
    UpdateAvailable,
    Pinned,
    ManualDownloadRequired,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedAddon {
    pub provider: ProviderKind,
    pub external_id: String,
    pub name: String,
    pub author: String,
    pub installed_version: String,
    pub installed_file_id: Option<String>,
    pub folders: Vec<String>,
    pub website_url: Option<String>,
    pub thumbnail_url: Option<String>,
    pub release_channel: ReleaseChannel,
    #[serde(default)]
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledAddonView {
    pub id: String,
    pub provider: ProviderKind,
    pub external_id: Option<String>,
    pub name: String,
    pub author: String,
    pub summary: String,
    pub installed_version: String,
    pub latest_version: Option<String>,
    pub latest_file_id: Option<String>,
    pub status: UpdateStatus,
    pub folders: Vec<String>,
    pub website_url: Option<String>,
    pub manual_download_url: Option<String>,
    pub thumbnail_url: Option<String>,
    pub game_version: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub has_rollback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Screenshot {
    pub title: String,
    pub thumbnail_url: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub provider: ProviderKind,
    pub external_id: String,
    pub name: String,
    pub author: String,
    pub summary: String,
    pub download_count: u64,
    pub thumbnail_url: Option<String>,
    pub website_url: Option<String>,
    #[serde(default)]
    pub manual_download_url: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    pub latest_version: Option<String>,
    pub latest_file_id: Option<String>,
    pub allow_mod_distribution: bool,
    pub installed: bool,
    pub categories: Vec<String>,
    pub game_versions: Vec<String>,
    pub last_updated: Option<String>,
    pub screenshots: Vec<Screenshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonFileInfo {
    pub file_id: String,
    pub display_name: String,
    pub game_version: String,
    pub release_type: ReleaseChannel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonDetails {
    pub provider: ProviderKind,
    pub external_id: String,
    pub name: String,
    pub author: String,
    pub summary: String,
    pub description: String,
    pub download_count: u64,
    pub thumbnail_url: Option<String>,
    pub website_url: Option<String>,
    #[serde(default)]
    pub manual_download_url: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    pub last_updated: Option<String>,
    pub categories: Vec<String>,
    pub game_versions: Vec<String>,
    pub screenshots: Vec<Screenshot>,
    pub allow_mod_distribution: bool,
    pub latest_version: Option<String>,
    pub latest_file_id: Option<String>,
    #[serde(default)]
    pub files: Vec<AddonFileInfo>,
}

fn default_close_to_tray() -> bool {
    // Background close-to-tray is idiomatic on Windows & Linux; macOS apps stay in Dock by default
    !cfg!(target_os = "macos")
}

fn default_preferred_provider() -> ProviderKind {
    ProviderKind::CurseForge
}

pub const DEFAULT_MARKET_SERVER_URL: &str = "https://lite-forge.app";
pub const CURRENT_CONFIG_VERSION: u32 = 2;

const BUILTIN_AND_RETIRED_LITEFORGE_HOSTS: &[&str] = &[
    "liteforge-market.fly.dev",
    "liteforge.fly.dev",
    "liteforge.gg",
    "www.liteforge.gg",
    "www.lite-forge.app",
    "lite-forge.app",
];

/// Canonicalizes a persisted or user-supplied server URL override.
/// Returns `None` ("follow the app's built-in `DEFAULT_MARKET_SERVER_URL`") whenever
/// the value is empty, matches `DEFAULT_MARKET_SERVER_URL`, or points to any retired
/// built-in LiteForge host (`liteforge-market.fly.dev`, `liteforge.fly.dev`,
/// `liteforge.gg`, `www.liteforge.gg`, `www.lite-forge.app`, `lite-forge.app`).
/// Genuine custom overrides (e.g. `http://127.0.0.1:8080` or a self-hosted domain)
/// are preserved with trailing slashes trimmed.
pub fn canonicalize_custom_server_url(raw: Option<&str>) -> Option<String> {
    let trimmed = raw.unwrap_or("").trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{}", trimmed)
    };
    if let Ok(parsed) = reqwest::Url::parse(&candidate) {
        if let Some(host) = parsed.host_str() {
            let host_lower = host.to_ascii_lowercase();
            if BUILTIN_AND_RETIRED_LITEFORGE_HOSTS.contains(&host_lower.as_str()) {
                return None;
            }
        }
    }
    Some(trimmed.to_string())
}

/// Resolves the active LiteForge server base URL from an optional custom override.
pub fn resolve_market_server_url(custom: Option<&str>) -> String {
    canonicalize_custom_server_url(custom)
        .unwrap_or_else(|| DEFAULT_MARKET_SERVER_URL.to_string())
}

fn default_market_region() -> String {
    "us".to_string()
}

fn default_market_ruleset() -> String {
    "default".to_string()
}

fn default_cloud_sync_wtf_backups() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub config_version: u32,
    pub curseforge_api_key: Option<String>,
    pub custom_paths: Vec<String>,
    pub selected_client_id: Option<String>,
    pub default_channel: ReleaseChannel,
    #[serde(default = "default_close_to_tray")]
    pub close_to_tray: bool,
    #[serde(default = "default_preferred_provider")]
    pub preferred_provider: ProviderKind,
    #[serde(default)]
    pub auto_backup_wtf: bool,
    #[serde(default = "default_cloud_sync_wtf_backups")]
    pub cloud_sync_wtf_backups: bool,
    #[serde(default)]
    pub background_check_minutes: u32,
    #[serde(default)]
    pub auto_update_in_background: bool,
    #[serde(default)]
    pub client_order: Vec<String>,
    #[serde(default)]
    pub favorite_client_id: Option<String>,
    #[serde(default)]
    pub custom_packs: Vec<CustomAddonPack>,
    #[serde(default)]
    pub custom_market_lists: Vec<CustomMarketList>,
    #[serde(default)]
    pub hidden_staple_ids: Vec<u32>,
    #[serde(default)]
    pub extra_staple_items: Vec<MarketListItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_server_url: Option<String>,
    #[serde(default = "default_market_region")]
    pub market_region: String,
    #[serde(default = "default_market_ruleset")]
    pub market_ruleset: String,
    #[serde(default)]
    pub market_selected_realms: HashMap<String, String>,
    #[serde(default)]
    pub wcl_client_id: Option<String>,
    #[serde(default)]
    pub wcl_client_secret: Option<String>,
    #[serde(default)]
    pub wcl_linked_characters: Vec<WclLinkedCharacter>,
    #[serde(default)]
    pub wcl_recent_reports: Vec<WclSavedReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_session: Option<LiteForgeAuthSession>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_version: CURRENT_CONFIG_VERSION,
            curseforge_api_key: None,
            custom_paths: Vec::new(),
            selected_client_id: None,
            default_channel: ReleaseChannel::Release,
            close_to_tray: default_close_to_tray(),
            preferred_provider: default_preferred_provider(),
            auto_backup_wtf: false,
            cloud_sync_wtf_backups: true,
            background_check_minutes: 0,
            auto_update_in_background: false,
            client_order: Vec::new(),
            favorite_client_id: None,
            custom_packs: Vec::new(),
            custom_market_lists: Vec::new(),
            hidden_staple_ids: Vec::new(),
            extra_staple_items: Vec::new(),
            market_server_url: None,
            market_region: default_market_region(),
            market_ruleset: default_market_ruleset(),
            market_selected_realms: HashMap::new(),
            wcl_client_id: None,
            wcl_client_secret: None,
            wcl_linked_characters: Vec::new(),
            wcl_recent_reports: Vec::new(),
            auth_session: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketListItem {
    pub item_id: u32,
    pub name: String,
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomMarketList {
    pub id: String,
    pub name: String,
    pub items: Vec<MarketListItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomAddonPack {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tagline: String,
    pub flavor: WowFlavor,
    pub addons: Vec<ExportedAddonEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketPricePoint {
    pub day: u32,
    pub copper: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketItemTrend {
    pub item_id: u32,
    pub name: String,
    pub category: String,
    pub current_copper: u64,
    pub avg_7d_copper: u64,
    pub avg_30d_copper: u64,
    pub min_30d_copper: u64,
    pub max_30d_copper: u64,
    pub pct_vs_avg: f64,
    pub signal: String,
    pub available_qty: Option<u32>,
    pub history: Vec<MarketPricePoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CooldownProfit {
    pub name: String,
    pub match_key: String,
    pub profession: String,
    pub output_copper: u64,
    pub reagent_copper: u64,
    pub profit_copper: i64,
    pub reagents_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketSnapshot {
    pub has_data: bool,
    #[serde(default)]
    pub has_local_scan: bool,
    #[serde(default)]
    pub source: String,
    pub realms: Vec<String>,
    pub active_realm: String,
    #[serde(default)]
    pub active_ruleset: String,
    pub last_scanned_at: Option<u64>,
    #[serde(default)]
    pub last_auto_uploaded_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_scan_sha256: Option<String>,
    #[serde(default)]
    pub total_scanned_items: usize,
    pub items: Vec<MarketItemTrend>,
    pub cooldown_profits: Vec<CooldownProfit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllMarketSearchResult {
    pub total_scanned_items: usize,
    pub total_matched: usize,
    pub active_realm: String,
    pub items: Vec<MarketItemTrend>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OhlcCandle {
    pub day: String,
    pub open: u64,
    pub high: u64,
    pub low: u64,
    pub close: u64,
    pub qty: Option<u32>,
    pub samples: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemCandlesResponse {
    pub item_id: u32,
    pub source: String,
    pub candles: Vec<OhlcCandle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketSyncResult {
    pub ok: bool,
    pub accepted: usize,
    pub day: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketAutoSyncResult {
    pub client_id: String,
    pub uploaded: bool,
    pub uploaded_realms: Vec<String>,
    pub total_accepted: usize,
    pub file_sha256: Option<String>,
    pub last_uploaded_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TradeskillCooldown {
    pub id: String,
    pub name: String,
    pub profession: String,
    pub ready_at: u64,
    pub duration: u64,
    pub recorded_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterTradeskills {
    pub key: String,
    pub name: String,
    pub realm: String,
    pub class_file: String,
    pub level: u32,
    pub account: String,
    pub last_seen: u64,
    pub cooldowns: Vec<TradeskillCooldown>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TradeskillSnapshot {
    pub companion_installed: bool,
    pub has_data: bool,
    pub characters: Vec<CharacterTradeskills>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedVarItem {
    pub addon_name: String,
    pub file_name: String,
    pub path: String,
    pub scope: String,
    pub size_bytes: u64,
    pub is_bloated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonHealthIssue {
    pub folder_name: String,
    pub kind: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonProgressEvent {
    pub key: String,
    pub stage: String,
    pub percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedAddonEntry {
    pub provider: ProviderKind,
    pub external_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedAddonPack {
    pub version: u32,
    pub flavor: WowFlavor,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub tagline: Option<String>,
    pub addons: Vec<ExportedAddonEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PersistedState {
    /// Keyed by canonical client addons_path -> list of tracked addons
    pub clients: HashMap<String, Vec<TrackedAddon>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeyStatus {
    pub configured: bool,
    pub source: String,
}

// --- Warcraft Logs (WCL v2) & Parse Coaching Models ---

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WtfCharacter {
    pub name: String,
    pub realm: String,
    pub class_file: String,
    pub level: u32,
    pub account: String,
    pub wcl_character_id: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclLinkedCharacter {
    pub id: u64,
    pub name: String,
    pub server_name: String,
    pub server_slug: String,
    pub region: String,
    pub class_name: String,
    pub flavor: WowFlavor,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclSavedReport {
    pub code: String,
    pub title: String,
    pub zone_name: String,
    pub start_time: u64,
    pub web_url: String,
    #[serde(default)]
    pub player_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclAuthStatus {
    pub configured: bool,
    pub source: String,
    pub client_id_preview: Option<String>,
    pub verified: bool,
    pub limit_per_hour: Option<u32>,
    pub points_spent_this_hour: Option<f64>,
    pub points_reset_in_sec: Option<u32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclZoneOption {
    pub id: u32,
    pub name: String,
    pub encounter_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclBossRankingCard {
    pub encounter_id: u32,
    pub encounter_name: String,
    pub rank_percent: Option<f64>,
    pub median_percent: Option<f64>,
    pub best_dps: f64,
    pub total_kills: u32,
    pub fastest_kill_ms: Option<u64>,
    pub spec: Option<String>,
    pub target_90_dps: Option<f64>,
    pub target_95_dps: Option<f64>,
    pub target_99_dps: Option<f64>,
    pub next_tier_label: Option<String>,
    pub dps_to_next_tier: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclRecentReportItem {
    pub code: String,
    pub title: String,
    pub start_time: u64,
    pub end_time: u64,
    pub zone_id: u32,
    pub zone_name: String,
    pub web_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclCharacterProfile {
    pub id: u64,
    pub name: String,
    pub class_name: String,
    pub level: u32,
    pub server_name: String,
    pub server_slug: String,
    pub region: String,
    pub web_url: String,
    pub claim_url: String,
    pub zone_id: u32,
    pub zone_name: String,
    pub available_zones: Vec<WclZoneOption>,
    pub best_avg: Option<f64>,
    pub median_avg: Option<f64>,
    pub all_stars_rank: Option<u32>,
    pub all_stars_percent: Option<f64>,
    pub bosses: Vec<WclBossRankingCard>,
    pub recent_reports: Vec<WclRecentReportItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclReportPlayer {
    pub id: u32,
    pub wcl_character_id: Option<u64>,
    pub name: String,
    pub class_name: String,
    pub spec: Option<String>,
    pub server: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclAbilityBreakdown {
    pub ability_id: u32,
    pub name: String,
    pub total: u64,
    pub share_pct: f64,
    pub casts: u32,
    pub cpm: f64,
    pub hits: u32,
    pub ticks: u32,
    pub ticks_per_cast: Option<f64>,
    pub crit_pct: f64,
    pub misses: u32,
    pub top_benchmark_share_pct: Option<f64>,
    pub top_benchmark_cpm: Option<f64>,
    pub targets_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclBuffSummary {
    pub ability_id: u32,
    pub name: String,
    pub uptime_pct: f64,
    pub uses: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclPullAnalysis {
    pub fight_id: u32,
    pub encounter_id: u32,
    pub boss_name: String,
    pub kill: bool,
    pub boss_pct: Option<f64>,
    pub duration_sec: f64,
    pub dps: f64,
    pub total_damage: u64,
    pub raid_rank: usize,
    pub raid_dps_count: usize,
    pub parse_percent: Option<f64>,
    pub spec: Option<String>,
    pub active_pct: f64,
    pub cpm: f64,
    pub miss_count: u32,
    pub friendly_cast_count: u32,
    pub died: bool,
    pub death_time_sec: Option<f64>,
    pub death_ability: Option<String>,
    pub estimated_death_dps_loss: Option<f64>,
    pub off_target_damage_pct: f64,
    pub top_benchmark_off_target_pct: Option<f64>,
    pub top1_dps: Option<f64>,
    pub top1_player: Option<String>,
    pub target_90_dps: Option<f64>,
    pub target_95_dps: Option<f64>,
    pub target_99_dps: Option<f64>,
    pub dps_to_90: Option<f64>,
    pub missing_consumables: Vec<String>,
    pub pull_notes: Vec<String>,
    pub abilities: Vec<WclAbilityBreakdown>,
    pub buffs: Vec<WclBuffSummary>,
    pub fight_web_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclCoachingFinding {
    pub severity: String,
    pub category: String,
    pub title: String,
    pub estimated_dps_gain: Option<String>,
    pub detail: String,
    pub action: String,
    pub market_search_terms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WclReportAnalysis {
    pub code: String,
    pub title: String,
    pub zone_name: String,
    pub start_time: u64,
    pub web_url: String,
    pub players: Vec<WclReportPlayer>,
    pub selected_player: WclReportPlayer,
    pub kills_count: usize,
    pub wipes_count: usize,
    pub avg_kill_parse: Option<f64>,
    pub best_kill_parse: Option<f64>,
    pub total_misses: u32,
    pub total_deaths: usize,
    pub missing_enchants: Vec<String>,
    pub findings: Vec<WclCoachingFinding>,
    pub pulls: Vec<WclPullAnalysis>,
}

// ============================================================================
// Leveling Guide (rizzydoors.com/guide + LiteForgeCompanion Sync)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GuideAudience {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub races: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classes: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_classes: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub any_of: Option<Vec<GuideAudience>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideOrderRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<GuideAudience>,
    pub step_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideTextVariant {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<GuideAudience>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideCardDetail {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideLocation {
    pub name: String,
    pub zone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinates: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub essential: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<GuideAudience>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideQuestObjective {
    pub quest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    #[serde(default)]
    pub requirements: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<GuideAudience>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideTrackerQuest {
    pub id: u32,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideTrackerVariant {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<GuideAudience>,
    pub quests: Vec<GuideTrackerQuest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideQuestTracking {
    pub variants: Vec<GuideTrackerVariant>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideOptionalInstructions {
    pub title: String,
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuidePath {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideChapter {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideStep {
    pub id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_variants: Option<Vec<GuideTextVariant>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_details: Option<Vec<GuideCardDetail>>,
    pub section: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub category: String,
    #[serde(default)]
    pub secondary_categories: Vec<String>,
    #[serde(default)]
    pub conditions: Vec<String>,
    #[serde(default)]
    pub note_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<GuideAudience>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_after: Option<Vec<GuideOrderRule>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_from: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest_ids: Option<Vec<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest_objectives: Option<Vec<GuideQuestObjective>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_quest_objectives: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest_tracking: Option<GuideQuestTracking>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incidental_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional_instructions: Option<GuideOptionalInstructions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locations: Option<Vec<GuideLocation>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profession_milestone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_level: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub essential: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideTalentBracket {
    pub start_level: u32,
    pub end_level: u32,
    pub tree: String,
    pub talent: String,
    pub points: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideLevelTraining {
    pub level: u32,
    pub priority: String,
    #[serde(default)]
    pub train: Vec<String>,
    #[serde(default)]
    pub skip: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideSpecPlan {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub role_tag: String,
    pub why_this_spec: String,
    pub weapon_progression: String,
    pub rotation_summary: String,
    #[serde(default)]
    pub gold_rules: Vec<String>,
    #[serde(default)]
    pub talents: Vec<GuideTalentBracket>,
    #[serde(default)]
    pub training: Vec<GuideLevelTraining>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideClassPlan {
    #[serde(rename = "class")]
    pub class_name: String,
    pub default_spec: String,
    pub specs: Vec<GuideSpecPlan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideDataset {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_revision: Option<String>,
    #[serde(default)]
    pub paths: Vec<GuidePath>,
    #[serde(default)]
    pub chapters: Vec<GuideChapter>,
    #[serde(default)]
    pub class_guides: Vec<GuideClassPlan>,
    pub steps: Vec<GuideStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct GuideRouteSettings {
    #[serde(default)]
    pub race: String,
    #[serde(default, rename = "class")]
    pub class_name: String,
    #[serde(default)]
    pub start: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub spec: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideActiveQuestLive {
    pub quest_id: u32,
    pub complete: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objectives_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideCompanionLive {
    pub char_key: String,
    pub name: String,
    pub realm: String,
    pub class_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub race_key: Option<String>,
    pub level: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xp: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xp_max: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_zone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    pub last_seen: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind_location: Option<String>,
    #[serde(default)]
    pub completed_quest_ids: Vec<u32>,
    #[serde(default)]
    pub active_quests: Vec<GuideActiveQuestLive>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideCharacterRecord {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub realm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub char_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(default)]
    pub settings: Option<GuideRouteSettings>,
    #[serde(default)]
    pub progress: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub step_notes: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub history: Vec<std::collections::HashMap<String, String>>,
    #[serde(default)]
    pub redo_history: Vec<std::collections::HashMap<String, String>>,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<GuideCompanionLive>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuidePersistedState {
    pub version: u32,
    pub guide_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_pack_id: Option<String>,
    pub last_character_id: Option<String>,
    #[serde(default)]
    pub last_character_by_client: std::collections::HashMap<String, String>,
    pub characters: Vec<GuideCharacterRecord>,
}

impl Default for GuidePersistedState {
    fn default() -> Self {
        Self {
            version: 1,
            guide_id: "forever-session-1".to_string(),
            active_pack_id: None,
            last_character_id: None,
            last_character_by_client: std::collections::HashMap::new(),
            characters: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideStatePayload {
    pub companion_installed: bool,
    pub companion_guide_ready: bool,
    pub guide_source: String,
    pub guide_revision: String,
    #[serde(default)]
    pub active_pack_id: String,
    #[serde(default)]
    pub active_pack_name: String,
    pub last_character_id: Option<String>,
    pub characters: Vec<GuideCharacterRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_note: Option<String>,
}

// ============================================================================
// Battle.net OAuth Accounts & Community Addon / Leveling Packs
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiteForgeAuthUser {
    pub id: i64,
    pub bnet_sub: String,
    pub battletag: String,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiteForgeAuthSession {
    pub token: String,
    pub user: LiteForgeAuthUser,
    pub logged_in_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiteForgeAuthStatus {
    pub logged_in: bool,
    pub user: Option<LiteForgeAuthUser>,
    pub server_url: String,
    pub server_bnet_configured: bool,
    #[serde(default)]
    pub login_url: String,
    pub callback_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartBnetOAuthPayload {
    pub authorize_url: String,
    pub poll_token: String,
    pub callback_url: String,
    pub expires_in: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BnetPollPayload {
    pub status: String,
    #[serde(default)]
    pub auth: Option<LiteForgeAuthStatus>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityPackSummary {
    pub id: String,
    pub kind: String,
    pub slug: String,
    pub author_user_id: i64,
    pub author_name: String,
    pub name: String,
    pub tagline: String,
    pub description: String,
    pub flavor: String,
    pub faction: String,
    pub version: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub item_count: i64,
    pub downloads: i64,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub is_owner: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityPackListPayload {
    pub total: i64,
    pub packs: Vec<CommunityPackSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityPackDetailPayload {
    pub pack: CommunityPackSummary,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelingPackMeta {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_leveling_flavor")]
    pub flavor: String,
    #[serde(default = "default_leveling_faction")]
    pub faction: String,
    #[serde(default = "default_leveling_version")]
    pub version: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
    #[serde(default)]
    pub updated_at: u64,
}

fn default_leveling_flavor() -> String {
    "forever".to_string()
}

fn default_leveling_faction() -> String {
    "horde".to_string()
}

fn default_leveling_version() -> String {
    "1.0.0".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelingPackFile {
    #[serde(default = "default_leveling_pack_format")]
    pub format: String,
    #[serde(default = "default_leveling_format_version")]
    pub format_version: u32,
    pub pack: LevelingPackMeta,
    pub dataset: GuideDataset,
}

fn default_leveling_pack_format() -> String {
    "liteforge-leveling-pack".to_string()
}

fn default_leveling_format_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelingPackSummary {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub description: String,
    pub flavor: String,
    pub faction: String,
    pub version: String,
    pub tags: Vec<String>,
    pub author: String,
    pub step_count: usize,
    pub chapter_count: usize,
    pub is_builtin: bool,
    pub is_active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelingPacksState {
    pub active_pack_id: String,
    pub packs: Vec<LevelingPackSummary>,
}
