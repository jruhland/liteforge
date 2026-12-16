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

pub const DEFAULT_MARKET_SERVER_URL: &str = "https://liteforge-market.fly.dev";

fn default_market_server_url() -> Option<String> {
    Some(DEFAULT_MARKET_SERVER_URL.to_string())
}

fn default_market_region() -> String {
    "us".to_string()
}

fn default_market_ruleset() -> String {
    "default".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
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
    #[serde(default = "default_market_server_url")]
    pub market_server_url: Option<String>,
    #[serde(default = "default_market_region")]
    pub market_region: String,
    #[serde(default = "default_market_ruleset")]
    pub market_ruleset: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            curseforge_api_key: None,
            custom_paths: Vec::new(),
            selected_client_id: None,
            default_channel: ReleaseChannel::Release,
            close_to_tray: default_close_to_tray(),
            preferred_provider: default_preferred_provider(),
            auto_backup_wtf: false,
            background_check_minutes: 0,
            auto_update_in_background: false,
            client_order: Vec::new(),
            favorite_client_id: None,
            custom_packs: Vec::new(),
            custom_market_lists: Vec::new(),
            hidden_staple_ids: Vec::new(),
            extra_staple_items: Vec::new(),
            market_server_url: default_market_server_url(),
            market_region: default_market_region(),
            market_ruleset: default_market_ruleset(),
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
    pub last_scanned_at: Option<u64>,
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
