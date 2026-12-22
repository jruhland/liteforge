use axum::{
    body::Bytes,
    extract::{Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use flate2::{write::GzEncoder, Compression};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio_postgres::types::ToSql;
use tokio_postgres::{Client, GenericClient, Transaction};

use crate::{now_secs, packs_auth, pg, pg_auth, sanitize_part, unix_secs_to_ymd, AppState};

static BATCH_SEQ: AtomicU64 = AtomicU64::new(1);

// ============================================================================
// Public API Types
// ============================================================================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexFlavorQuery {
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
}

fn default_forever_flavor() -> String {
    "forever".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSearchQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default = "default_all_kind")]
    pub kind: String,
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
    #[serde(default)]
    pub zone: String,
    #[serde(default)]
    pub slot: Option<u8>,
    #[serde(default)]
    pub limit: Option<usize>,
    /// Defaults to `true` so Omnibar & Codex search return DB2-indexed items/spells
    /// (with verified in-game entries ranked first and dev placeholders filtered).
    /// Pass `includeUnverified=false` to restrict to in-game verified observations only.
    #[serde(default = "default_true")]
    pub include_unverified: bool,
}

fn default_all_kind() -> String {
    "all".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSearchHit {
    pub flavor: String,
    pub kind: String, // "item" | "quest" | "npc" | "object" | "spell"
    pub id: i64,
    pub name: String,
    pub subtitle: String,
    pub zone: String,
    pub level: i64,
    pub req_level: i64,
    pub quality: i64,
    pub faction: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub equip_loc: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tooltip_lines: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_copper: Option<i64>,
    pub is_custom_forever: bool,
    pub crowdsourced: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSearchResponse {
    pub flavor: String,
    pub query: String,
    pub kind: String,
    pub results: Vec<CodexSearchHit>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexStatsResponse {
    pub flavor: String,
    pub item_count: i64,
    pub quest_count: i64,
    pub npc_count: i64,
    pub object_count: i64,
    pub spell_count: i64,
    pub comment_count: i64,
    pub crowdsourced_items: i64,
    pub crowdsourced_quests: i64,
    pub crowdsourced_npcs: i64,
    pub drop_samples: i64,
    pub contribution_batches: i64,
    pub recent_contributors: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexZoneSummary {
    pub zone_name: String,
    pub quest_count: i64,
    pub npc_count: i64,
    pub object_count: i64,
    pub min_level: i64,
    pub max_level: i64,
    pub is_custom_forever: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSpawnPin {
    pub zone_name: String,
    pub x: f64,
    pub y: f64,
    pub seen_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexComment {
    pub id: i64,
    pub flavor: String,
    pub entity_kind: String,
    pub entity_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<i64>,
    pub author_user_id: i64,
    /// Public author handle with any `#12345` BattleTag discriminator stripped.
    pub author_name: String,
    /// Sanitized backwards-compatible alias (never exposes `#12345` BattleTag discriminators).
    pub author_battletag: String,
    pub body: String,
    #[serde(default)]
    pub patch_tag: String,
    #[serde(default)]
    pub score: i64,
    #[serde(default)]
    pub viewer_vote: i64,
    #[serde(default)]
    pub is_deleted: bool,
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexNpcRef {
    pub id: i64,
    pub name: String,
    pub sub_name: String,
    pub zone_name: String,
    pub min_level: i64,
    pub max_level: i64,
    pub rank: i64,
    pub faction: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexObjectRef {
    pub id: i64,
    pub name: String,
    pub object_type: String,
    pub zone_name: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexQuestRef {
    pub id: i64,
    pub name: String,
    pub req_level: i64,
    pub quest_level: i64,
    pub zone_name: String,
    pub faction: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexItemRef {
    pub id: i64,
    pub name: String,
    pub quality: i64,
    pub item_level: i64,
    pub req_level: i64,
    pub type_label: String,
    pub subtype_label: String,
    pub icon: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexDropSource {
    pub npc_id: i64,
    pub npc_name: String,
    pub zone_name: String,
    pub min_level: i64,
    pub max_level: i64,
    pub rank: i64,
    pub drop_count: i64,
    pub kill_samples: i64,
    pub drop_pct: Option<f64>,
    #[serde(default)]
    pub drop_pct_ci_low: Option<f64>,
    #[serde(default)]
    pub drop_pct_ci_high: Option<f64>,
    #[serde(default)]
    pub confidence_label: String,
    #[serde(default)]
    pub is_quest_only: bool,
    #[serde(default)]
    pub quest_drop_count: i64,
    #[serde(default)]
    pub quest_kill_samples: i64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexObjectDropSource {
    pub object_id: i64,
    pub object_name: String,
    pub object_type: String,
    pub zone_name: String,
    pub drop_count: i64,
    pub open_samples: i64,
    pub drop_pct: Option<f64>,
    #[serde(default)]
    pub drop_pct_ci_low: Option<f64>,
    #[serde(default)]
    pub drop_pct_ci_high: Option<f64>,
    #[serde(default)]
    pub confidence_label: String,
    #[serde(default)]
    pub is_quest_only: bool,
    #[serde(default)]
    pub quest_drop_count: i64,
    #[serde(default)]
    pub quest_open_samples: i64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexNpcLootRow {
    pub item_id: i64,
    pub item_name: String,
    pub quality: i64,
    pub item_level: i64,
    pub req_level: i64,
    pub type_label: String,
    pub subtype_label: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_copper: Option<i64>,
    #[serde(default)]
    pub sell_copper: i64,
    pub drop_count: i64,
    pub kill_samples: i64,
    pub drop_pct: Option<f64>,
    #[serde(default)]
    pub drop_pct_ci_low: Option<f64>,
    #[serde(default)]
    pub drop_pct_ci_high: Option<f64>,
    #[serde(default)]
    pub confidence_label: String,
    #[serde(default)]
    pub is_quest_only: bool,
    #[serde(default)]
    pub quest_drop_count: i64,
    #[serde(default)]
    pub quest_kill_samples: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexRecipeReagent {
    pub item_id: i64,
    pub name: String,
    pub quality: i64,
    pub icon: String,
    pub count: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_copper: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexRecipeSummary {
    pub spell_id: i64,
    pub name: String,
    pub profession: String,
    pub output_item_id: i64,
    pub output_name: String,
    pub output_quality: i64,
    pub output_icon: String,
    pub output_count: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_market_copper: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub craft_cost_copper: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profit_copper: Option<i64>,
    pub reagents: Vec<CodexRecipeReagent>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexQuestChainStep {
    pub id: i64,
    pub name: String,
    pub req_level: i64,
    pub quest_level: i64,
    pub zone_name: String,
    pub xp_reward: i64,
    pub money_copper: i64,
    pub is_current: bool,
    pub reward_items: Vec<CodexItemRef>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexVendorSource {
    pub npc_id: i64,
    pub npc_name: String,
    pub sub_name: String,
    pub zone_name: String,
    pub faction: String,
    pub price_copper: i64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexVendorInventoryRow {
    pub item_id: i64,
    pub item_name: String,
    pub quality: i64,
    pub item_level: i64,
    pub req_level: i64,
    pub type_label: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_copper: Option<i64>,
    pub price_copper: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexRealmPriceRow {
    pub realm: String,
    pub ruleset: String,
    pub latest_copper: i64,
    pub low_copper: i64,
    pub high_copper: i64,
    pub day: String,
    pub qty: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexMarketPriceSummary {
    pub realm: String,
    pub latest_copper: i64,
    pub low_copper: i64,
    pub high_copper: i64,
    pub day: String,
    pub qty: Option<i64>,
    #[serde(default)]
    pub candles: Vec<(String, u64, u64, u64)>,
    #[serde(default)]
    pub realms: Vec<CodexRealmPriceRow>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexZoneQuery {
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexZoneMapPin {
    pub kind: String,
    pub id: i64,
    pub name: String,
    pub sub_name: String,
    pub category: String,
    pub rank: i64,
    pub faction: String,
    pub min_level: i64,
    pub max_level: i64,
    pub x: f64,
    pub y: f64,
    pub seen_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexZoneOverview {
    pub flavor: String,
    pub zone_name: String,
    pub min_level: i64,
    pub max_level: i64,
    pub is_custom_forever: bool,
    pub pins: Vec<CodexZoneMapPin>,
    pub quests: Vec<CodexQuestRef>,
    pub npcs: Vec<CodexNpcRef>,
    pub objects: Vec<CodexObjectRef>,
    pub notable_drops: Vec<CodexItemRef>,
    pub comments: Vec<CodexComment>,
}

#[derive(Debug, Clone, Default)]
pub struct CodexMarketItemMeta {
    pub name: String,
    pub quality: i64,
    pub icon: String,
    pub item_level: i64,
    pub req_level: i64,
    pub type_label: String,
    pub subtype_label: String,
    pub equip_loc: String,
    pub sell_copper: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexItemRevision {
    pub version_num: i64,
    pub patch_tag: String,
    pub name: String,
    pub quality: i64,
    pub item_level: i64,
    pub req_level: i64,
    pub sell_copper: i64,
    pub tooltip_lines: Vec<String>,
    pub changed_fields: Vec<String>,
    pub observed_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexItemDetail {
    pub flavor: String,
    pub id: i64,
    pub name: String,
    pub quality: i64,
    pub item_level: i64,
    pub req_level: i64,
    pub item_class: i64,
    pub item_subclass: i64,
    pub type_label: String,
    pub subtype_label: String,
    pub equip_loc: String,
    pub icon: String,
    pub sell_copper: i64,
    pub tooltip_lines: Vec<String>,
    pub is_custom_forever: bool,
    pub crowdsourced: bool,
    pub sample_count: i64,
    pub market: Option<CodexMarketPriceSummary>,
    pub starts_quest: Option<CodexQuestRef>,
    pub reward_from_quests: Vec<CodexQuestRef>,
    #[serde(default)]
    pub objective_of_quests: Vec<CodexQuestRef>,
    pub dropped_by: Vec<CodexDropSource>,
    pub contained_in: Vec<CodexObjectDropSource>,
    pub sold_by: Vec<CodexVendorSource>,
    #[serde(default)]
    pub crafted_by: Vec<CodexRecipeSummary>,
    #[serde(default)]
    pub reagent_for: Vec<CodexRecipeSummary>,
    #[serde(default)]
    pub revisions: Vec<CodexItemRevision>,
    pub comments: Vec<CodexComment>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexObjectiveLink {
    pub kind: String,
    pub id: i64,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<i64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(default)]
    pub quality: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexQuestDetail {
    pub flavor: String,
    pub id: i64,
    pub name: String,
    pub req_level: i64,
    pub quest_level: i64,
    pub zone_id: i64,
    pub zone_name: String,
    pub faction: String,
    pub class_names: Vec<String>,
    pub objectives: String,
    pub description: String,
    pub xp_reward: i64,
    pub money_copper: i64,
    pub is_custom_forever: bool,
    pub crowdsourced: bool,
    pub sample_count: i64,
    pub start_npcs: Vec<CodexNpcRef>,
    pub end_npcs: Vec<CodexNpcRef>,
    pub start_objects: Vec<CodexObjectRef>,
    pub end_objects: Vec<CodexObjectRef>,
    pub pre_quests: Vec<CodexQuestRef>,
    pub next_quest: Option<CodexQuestRef>,
    #[serde(default)]
    pub chain: Vec<CodexQuestChainStep>,
    #[serde(default)]
    pub chain_total_xp: i64,
    #[serde(default)]
    pub chain_total_copper: i64,
    #[serde(default)]
    pub objective_links: Vec<CodexObjectiveLink>,
    pub reward_items: Vec<CodexItemRef>,
    pub choice_items: Vec<CodexItemRef>,
    pub comments: Vec<CodexComment>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexNpcDetail {
    pub flavor: String,
    pub id: i64,
    pub name: String,
    pub sub_name: String,
    pub creature_type: String,
    pub max_health: i64,
    pub min_level: i64,
    pub max_level: i64,
    pub rank: i64,
    pub classification: String,
    pub zone_id: i64,
    pub zone_name: String,
    pub x: f64,
    pub y: f64,
    pub spawns: Vec<CodexSpawnPin>,
    pub faction: String,
    pub kill_samples: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_value_copper: Option<i64>,
    pub is_custom_forever: bool,
    pub crowdsourced: bool,
    pub loot: Vec<CodexNpcLootRow>,
    pub vendor_items: Vec<CodexVendorInventoryRow>,
    pub starts_quests: Vec<CodexQuestRef>,
    pub ends_quests: Vec<CodexQuestRef>,
    pub comments: Vec<CodexComment>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexObjectDetail {
    pub flavor: String,
    pub id: i64,
    pub name: String,
    pub object_type: String,
    pub zone_id: i64,
    pub zone_name: String,
    pub x: f64,
    pub y: f64,
    pub open_samples: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_value_copper: Option<i64>,
    pub spawns: Vec<CodexSpawnPin>,
    pub is_custom_forever: bool,
    pub loot: Vec<CodexNpcLootRow>,
    pub starts_quests: Vec<CodexQuestRef>,
    pub ends_quests: Vec<CodexQuestRef>,
    pub comments: Vec<CodexComment>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSpellRankRow {
    pub id: i64,
    pub rank_text: String,
    pub req_level: i64,
    pub cost_text: String,
    pub cast_time_text: String,
    pub cooldown_text: String,
    pub range_text: String,
    pub is_current: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSpellDetail {
    pub flavor: String,
    pub id: i64,
    pub name: String,
    pub rank_text: String,
    pub school: String,
    pub icon: String,
    pub cast_time_text: String,
    pub range_text: String,
    pub cost_text: String,
    pub cooldown_text: String,
    pub req_level: i64,
    pub class_name: String,
    pub tooltip_lines: Vec<String>,
    pub sample_count: i64,
    pub is_custom_forever: bool,
    pub crowdsourced: bool,
    #[serde(default)]
    pub ranks: Vec<CodexSpellRankRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crafted_recipe: Option<CodexRecipeSummary>,
    pub comments: Vec<CodexComment>,
}

// ============================================================================
// Passive Ingest Batch Schema
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestSpawn {
    #[serde(default)]
    pub zone: String,
    pub x: f64,
    pub y: f64,
    #[serde(default = "default_one")]
    pub count: i64,
}

fn default_one() -> i64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestItem {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub quality: Option<i64>,
    #[serde(default)]
    pub ilvl: Option<i64>,
    #[serde(default)]
    pub rlvl: Option<i64>,
    #[serde(default)]
    pub item_class: Option<i64>,
    #[serde(default)]
    pub item_subclass: Option<i64>,
    #[serde(default)]
    pub type_label: Option<String>,
    #[serde(default)]
    pub subtype_label: Option<String>,
    #[serde(default)]
    pub equip_loc: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub sell_copper: Option<i64>,
    #[serde(default)]
    pub starts_quest_id: Option<i64>,
    #[serde(default)]
    pub tooltip_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestQuest {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub quest_level: Option<i64>,
    #[serde(default)]
    pub req_level: Option<i64>,
    #[serde(default)]
    pub faction: Option<String>,
    #[serde(default)]
    pub zone: Option<String>,
    #[serde(default)]
    pub objectives: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub xp_reward: Option<i64>,
    #[serde(default)]
    pub money_copper: Option<i64>,
    #[serde(default)]
    pub start_npc_id: Option<i64>,
    #[serde(default)]
    pub end_npc_id: Option<i64>,
    #[serde(default)]
    pub start_object_id: Option<i64>,
    #[serde(default)]
    pub end_object_id: Option<i64>,
    #[serde(default)]
    pub reward_items: Vec<i64>,
    #[serde(default)]
    pub choice_items: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestNpc {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub sub_name: Option<String>,
    #[serde(default)]
    pub creature_type: Option<String>,
    #[serde(default)]
    pub max_health: Option<i64>,
    #[serde(default)]
    pub faction: Option<String>,
    #[serde(default)]
    pub min_level: Option<i64>,
    #[serde(default)]
    pub max_level: Option<i64>,
    #[serde(default)]
    pub rank: Option<i64>,
    #[serde(default)]
    pub zone: Option<String>,
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
    #[serde(default)]
    pub spawns: Vec<CodexIngestSpawn>,
    #[serde(default)]
    pub kill_delta: i64,
    #[serde(default)]
    pub quest_kill_delta: i64,
    #[serde(default)]
    pub drop_deltas: HashMap<String, i64>,
    #[serde(default)]
    pub quest_drop_deltas: HashMap<String, i64>,
    #[serde(default)]
    pub vendor_prices: HashMap<String, i64>,
    #[serde(default)]
    pub casts: Vec<i64>,
    #[serde(default)]
    pub teaches: HashMap<String, i64>,
    #[serde(default)]
    pub starts_quests: Vec<i64>,
    #[serde(default)]
    pub ends_quests: Vec<i64>,
    #[serde(default)]
    pub currency_costs: HashMap<String, HashMap<String, i64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestObject {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub object_type: Option<String>,
    #[serde(default)]
    pub zone: Option<String>,
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
    #[serde(default)]
    pub spawns: Vec<CodexIngestSpawn>,
    #[serde(default)]
    pub open_delta: i64,
    #[serde(default)]
    pub quest_open_delta: i64,
    #[serde(default)]
    pub drop_deltas: HashMap<String, i64>,
    #[serde(default)]
    pub quest_drop_deltas: HashMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestSpell {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub rank_text: Option<String>,
    #[serde(default)]
    pub school: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub cast_time_text: Option<String>,
    #[serde(default)]
    pub range_text: Option<String>,
    #[serde(default)]
    pub cost_text: Option<String>,
    #[serde(default)]
    pub cooldown_text: Option<String>,
    #[serde(default)]
    pub req_level: Option<i64>,
    #[serde(default)]
    pub class_name: Option<String>,
    #[serde(default)]
    pub tooltip_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestZoneMap {
    pub zone: String,
    #[serde(default)]
    pub ui_map_id: i64,
    #[serde(default)]
    pub layer_width: i64,
    #[serde(default)]
    pub layer_height: i64,
    #[serde(default)]
    pub tile_width: i64,
    #[serde(default)]
    pub tile_height: i64,
    #[serde(default)]
    pub tiles: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestRecipe {
    pub spell_id: i64,
    pub name: String,
    #[serde(default)]
    pub profession: Option<String>,
    #[serde(default)]
    pub output_item_id: i64,
    #[serde(default = "default_one_i64")]
    pub output_count: i64,
    #[serde(default)]
    pub reagents: std::collections::BTreeMap<String, i64>,
}

fn default_one_i64() -> i64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestPayload {
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
    #[serde(default)]
    pub realm: Option<String>,
    #[serde(default)]
    pub contributor: Option<String>,
    #[serde(default)]
    pub batch_sha256: Option<String>,
    #[serde(default)]
    pub patch_tag: Option<String>,
    #[serde(default)]
    pub items: Vec<CodexIngestItem>,
    #[serde(default)]
    pub quests: Vec<CodexIngestQuest>,
    #[serde(default)]
    pub npcs: Vec<CodexIngestNpc>,
    #[serde(default)]
    pub objects: Vec<CodexIngestObject>,
    #[serde(default)]
    pub spells: Vec<CodexIngestSpell>,
    #[serde(default)]
    pub recipes: Vec<CodexIngestRecipe>,
    #[serde(default)]
    pub zone_maps: Vec<CodexIngestZoneMap>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestResponse {
    pub ok: bool,
    pub items_upserted: usize,
    pub quests_upserted: usize,
    pub npcs_upserted: usize,
    pub objects_upserted: usize,
    pub spells_upserted: usize,
    #[serde(default)]
    pub recipes_upserted: usize,
    pub drop_samples_added: i64,
    #[serde(default)]
    pub duplicate: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_sha256: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexCommentsQuery {
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
    pub kind: String,
    pub id: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostCodexCommentRequest {
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
    pub kind: String,
    pub id: i64,
    pub body: String,
    #[serde(default)]
    pub parent_id: Option<i64>,
    #[serde(default)]
    pub patch_tag: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditCodexCommentRequest {
    pub body: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoteCodexCommentRequest {
    pub vote: i64,
}

/// Directed knowledge-graph edge connecting any two Codex entities.
/// Mirrors Postgres `V006__codex_edges.sql`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct CodexEdge {
    pub flavor: String,
    pub from_type: String,
    pub from_id: i64,
    pub rel: String,
    pub to_type: String,
    pub to_id: i64,
    pub count: i64,
    pub samples: i64,
    pub meta: String,
    pub updated_at: i64,
}

// ============================================================================
// Pure Helpers: JSONB Accessors, Labels, Bitmasks, Wilson CI
// ============================================================================

fn parse_data_json(raw: &str) -> serde_json::Value {
    serde_json::from_str(raw).unwrap_or_else(|_| serde_json::json!({}))
}

fn j_str(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn j_i64(v: &serde_json::Value, key: &str) -> i64 {
    v.get(key)
        .and_then(|x| {
            x.as_i64()
                .or_else(|| x.as_f64().map(|f| f as i64))
                .or_else(|| x.as_str().and_then(|s| s.parse::<i64>().ok()))
        })
        .unwrap_or(0)
}

fn j_i64_or(v: &serde_json::Value, key: &str, default: i64) -> i64 {
    v.get(key)
        .and_then(|x| {
            x.as_i64()
                .or_else(|| x.as_f64().map(|f| f as i64))
                .or_else(|| x.as_str().and_then(|s| s.parse::<i64>().ok()))
        })
        .unwrap_or(default)
}

fn j_f64(v: &serde_json::Value, key: &str) -> f64 {
    v.get(key)
        .and_then(|x| x.as_f64().or_else(|| x.as_i64().map(|i| i as f64)))
        .unwrap_or(0.0)
}

fn j_bool(v: &serde_json::Value, key: &str) -> bool {
    match v.get(key) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(serde_json::Value::String(s)) => s == "true" || s == "1",
        _ => false,
    }
}

fn j_string_vec(v: &serde_json::Value, arr_key: &str, json_str_key: &str) -> Vec<String> {
    if let Some(arr) = v.get(arr_key).and_then(|x| x.as_array()) {
        return arr
            .iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect();
    }
    if let Some(s) = v.get(json_str_key).and_then(|x| x.as_str()) {
        if let Ok(lines) = serde_json::from_str::<Vec<String>>(s) {
            return lines;
        }
    }
    Vec::new()
}

fn j_i64_vec(v: &serde_json::Value, arr_key: &str, json_str_key: &str) -> Vec<i64> {
    if let Some(arr) = v.get(arr_key).and_then(|x| x.as_array()) {
        return arr.iter().filter_map(|x| x.as_i64()).collect();
    }
    if let Some(s) = v.get(json_str_key).and_then(|x| x.as_str()) {
        if let Ok(ids) = serde_json::from_str::<Vec<i64>>(s) {
            return ids;
        }
    }
    Vec::new()
}

fn npc_rank_from_data(v: &serde_json::Value) -> i64 {
    let r = j_i64(v, "rank");
    if r > 0 {
        return r;
    }
    match j_str(v, "classification").to_ascii_lowercase().as_str() {
        "elite" => 1,
        "rare elite" | "rareelite" => 2,
        "boss" | "worldboss" => 3,
        "rare" => 4,
        _ => 0,
    }
}

/// Strips any `#12345` BattleTag discriminator so raw BattleTags are never exposed in public UI or API payloads.
pub fn public_author_handle(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Adventurer".to_string();
    }
    if trimmed == "[deleted]" {
        return "[deleted]".to_string();
    }
    let base = trimmed.split('#').next().unwrap_or(trimmed).trim();
    if base.is_empty() {
        "Adventurer".to_string()
    } else {
        base.chars().take(36).collect()
    }
}

pub fn default_patch_for_flavor(flavor: &str) -> &'static str {
    match flavor {
        "classic_era" => "1.15",
        "classic_anniversary" | "tbc" => "2.5",
        "classic" | "mop" => "5.5",
        "retail" => "12.0",
        _ => "1.60",
    }
}

pub fn item_class_labels(cls: i64, sub: i64) -> (&'static str, &'static str) {
    match cls {
        0 => (
            "Consumable",
            match sub {
                1 => "Potion",
                2 => "Elixir",
                3 => "Flask",
                4 => "Scroll",
                5 => "Food & Drink",
                6 => "Item Enhancement",
                7 => "Bandage",
                _ => "Consumable",
            },
        ),
        1 => (
            "Container",
            match sub {
                1 => "Soul Bag",
                2 => "Herb Bag",
                3 => "Enchanting Bag",
                4 => "Engineering Bag",
                _ => "Bag",
            },
        ),
        2 => (
            "Weapon",
            match sub {
                0 => "One-Handed Axe",
                1 => "Two-Handed Axe",
                2 => "Bow",
                3 => "Gun",
                4 => "One-Handed Mace",
                5 => "Two-Handed Mace",
                6 => "Polearm",
                7 => "One-Handed Sword",
                8 => "Two-Handed Sword",
                10 => "Staff",
                13 => "Fist Weapon",
                14 => "Miscellaneous Weapon",
                15 => "Dagger",
                16 => "Thrown",
                17 => "Spear",
                18 => "Crossbow",
                19 => "Wand",
                20 => "Fishing Pole",
                _ => "Weapon",
            },
        ),
        4 => (
            "Armor",
            match sub {
                0 => "Miscellaneous",
                1 => "Cloth",
                2 => "Leather",
                3 => "Mail",
                4 => "Plate",
                6 => "Shield",
                7 => "Libram",
                8 => "Idol",
                9 => "Totem",
                _ => "Armor",
            },
        ),
        5 => ("Reagent", "Reagent"),
        6 => ("Projectile", if sub == 2 { "Arrow" } else { "Bullet" }),
        7 => (
            "Trade Goods",
            match sub {
                1 => "Parts",
                2 => "Explosives",
                3 => "Devices",
                5 => "Cloth",
                6 => "Leather",
                7 => "Metal & Stone",
                8 => "Meat",
                9 => "Herb",
                10 => "Elemental",
                12 => "Enchanting",
                _ => "Trade Goods",
            },
        ),
        9 => (
            "Recipe",
            match sub {
                0 => "Book",
                1 => "Leatherworking",
                2 => "Tailoring",
                3 => "Engineering",
                4 => "Blacksmithing",
                5 => "Cooking",
                6 => "Alchemy",
                7 => "First Aid",
                8 => "Enchanting",
                9 => "Fishing",
                _ => "Recipe",
            },
        ),
        11 => ("Quiver", if sub == 3 { "Ammo Pouch" } else { "Quiver" }),
        12 => ("Quest", "Quest Item"),
        13 => ("Key", "Key"),
        15 => (
            "Miscellaneous",
            if sub == 2 {
                "Companion Pet"
            } else if sub == 5 {
                "Mount"
            } else {
                "Junk / Misc"
            },
        ),
        _ => ("Item", ""),
    }
}

fn quest_faction_from_races_or_str(races: f64, faction_str: &str) -> String {
    let trimmed = faction_str.trim();
    if !trimmed.is_empty() {
        return match trimmed.to_ascii_lowercase().as_str() {
            "alliance" | "a" => "Alliance".to_string(),
            "horde" | "h" => "Horde".to_string(),
            _ => "Both".to_string(),
        };
    }
    let mask = races as u64;
    if mask == 0 {
        return "Both".to_string();
    }
    let horde_mask: u64 = 2 | 16 | 32 | 128 | 8_589_934_592;
    let alli_mask: u64 = 1 | 4 | 8 | 64 | 4_294_967_296;
    let has_h = (mask & horde_mask) != 0;
    let has_a = (mask & alli_mask) != 0;
    match (has_h, has_a) {
        (true, false) => "Horde".to_string(),
        (false, true) => "Alliance".to_string(),
        _ => "Both".to_string(),
    }
}

fn quest_classes_from_mask(mask: i64) -> Vec<String> {
    if mask <= 0 {
        return Vec::new();
    }
    let pairs = [
        (1, "Warrior"),
        (2, "Paladin"),
        (4, "Hunter"),
        (8, "Rogue"),
        (16, "Priest"),
        (64, "Shaman"),
        (128, "Mage"),
        (256, "Warlock"),
        (1024, "Druid"),
    ];
    pairs
        .iter()
        .filter(|(bit, _)| (mask & *bit) != 0)
        .map(|(_, name)| (*name).to_string())
        .collect()
}

fn npc_rank_label(rank: i64) -> &'static str {
    match rank {
        1 => "Elite",
        2 => "Rare Elite",
        3 => "Boss",
        4 => "Rare",
        _ => "Normal",
    }
}

fn npc_faction_label(raw: &str) -> String {
    match raw.trim() {
        "AH" | "HA" | "Neutral" | "Neutral / Friendly" | "Friendly" => {
            "Neutral / Friendly".to_string()
        }
        "H" | "Horde" => "Horde".to_string(),
        "A" | "Alliance" => "Alliance".to_string(),
        "" => "Hostile".to_string(),
        other => other.to_string(),
    }
}

fn infer_object_type(explicit: Option<&str>, name: &str) -> String {
    if let Some(s) = explicit.map(|x| x.trim()).filter(|x| !x.is_empty()) {
        return s.to_ascii_lowercase();
    }
    let nl = name.to_ascii_lowercase();
    if nl.contains("vein") || nl.contains("deposit") || nl.contains("mineral") {
        "vein".to_string()
    } else if nl.contains("chest")
        || nl.contains("footlocker")
        || nl.contains("crate")
        || nl.contains("cache")
        || nl.contains("coffer")
    {
        "chest".to_string()
    } else if nl.contains("leaf")
        || nl.contains("bloom")
        || nl.contains("root")
        || nl.contains("weed")
        || nl.contains("lotus")
        || nl.contains("moss")
        || nl.contains("herb")
        || nl.contains("thorn")
        || nl.contains("foil")
        || nl.contains("sage")
        || nl.contains("mushroom")
    {
        "herb".to_string()
    } else {
        "object".to_string()
    }
}

fn is_custom_forever_zone(zone: &str) -> bool {
    matches!(
        zone,
        "Mount Hyjal"
            | "Riverglades"
            | "Shen'dralas"
            | "Zephras Isle"
            | "City of Dalaran"
            | "The Drowned City"
            | "Blackmaw Hold"
            | "Ruins of Lordaeron"
            | "Alcaz Prison"
            | "The Shaper's Terrace"
            | "Excavation Site"
            | "Krol'dok Stronghold"
            | "The Hall of Thanes"
            | "Gilneas"
            | "Battle for Gilneas"
    )
}

fn valid_comment_kind(kind: &str) -> Option<&'static str> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "item" => Some("item"),
        "quest" => Some("quest"),
        "npc" => Some("npc"),
        "object" => Some("object"),
        "spell" => Some("spell"),
        "zone" => Some("zone"),
        _ => None,
    }
}

fn archive_codex_batch_gz(
    batches_dir: &Path,
    flavor: &str,
    ts: u64,
    raw_json: &[u8],
) -> Result<String, String> {
    let day = unix_secs_to_ymd(ts as i64);
    let day_dir = batches_dir.join(&day);
    fs::create_dir_all(&day_dir).map_err(|e| format!("Failed creating codex batch dir: {}", e))?;
    let seq = BATCH_SEQ.fetch_add(1, Ordering::Relaxed);
    let filename = format!("{}_{}_{}.json.gz", flavor, ts, seq);
    let full_path = day_dir.join(&filename);
    let file = fs::File::create(&full_path)
        .map_err(|e| format!("Failed creating codex batch archive: {}", e))?;
    let mut enc = GzEncoder::new(file, Compression::fast());
    enc.write_all(raw_json)
        .map_err(|e| format!("Failed writing codex gzip archive: {}", e))?;
    enc.finish()
        .map_err(|e| format!("Failed finalizing codex gzip archive: {}", e))?;
    Ok(format!("{}/{}", day, filename))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn resolve_batch_sha256(payload: &CodexIngestPayload, raw_bytes: Option<&[u8]>) -> String {
    if let Some(explicit) = payload.batch_sha256.as_deref().map(str::trim) {
        if explicit.len() == 64 && explicit.chars().all(|c| c.is_ascii_hexdigit()) {
            return explicit.to_ascii_lowercase();
        }
    }
    if let Some(raw) = raw_bytes {
        return sha256_hex(raw);
    }
    serde_json::to_vec(payload)
        .map(|b| sha256_hex(&b))
        .unwrap_or_default()
}

// ============================================================================
// Core Ingest Logic (Unified Postgres `codex_entries` + `codex_edges` + `codex_spawns`)
// ============================================================================

async fn has_codex_contribution_hash(
    client: &Client,
    flavor: &str,
    contributor: &str,
    batch_sha256: &str,
) -> bool {
    if batch_sha256.is_empty() {
        return false;
    }
    client
        .query_one(
            "SELECT EXISTS(
                SELECT 1 FROM codex_contributions
                WHERE flavor = $1 AND contributor = $2 AND batch_sha256 = $3
             )",
            &[&flavor, &contributor, &batch_sha256],
        )
        .await
        .ok()
        .map(|r| r.get::<_, bool>(0))
        .unwrap_or(false)
}

async fn upsert_spawn_tx(
    tx: &Transaction<'_>,
    flavor: &str,
    entity_type: &str,
    entity_id: i64,
    zone: &str,
    x: f64,
    y: f64,
    count: i64,
    now: i64,
) -> Result<(), String> {
    let xb = (x * 2.0).round() as i32;
    let yb = (y * 2.0).round() as i32;
    tx.execute(
        "INSERT INTO codex_spawns (
            flavor, entity_type, entity_id, zone_name, x_bucket, y_bucket, x_avg, y_avg, samples, updated_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         ON CONFLICT (flavor, entity_type, entity_id, zone_name, x_bucket, y_bucket) DO UPDATE SET
            x_avg      = (codex_spawns.x_avg * codex_spawns.samples + EXCLUDED.x_avg * EXCLUDED.samples)
                         / GREATEST(codex_spawns.samples + EXCLUDED.samples, 1),
            y_avg      = (codex_spawns.y_avg * codex_spawns.samples + EXCLUDED.y_avg * EXCLUDED.samples)
                         / GREATEST(codex_spawns.samples + EXCLUDED.samples, 1),
            samples    = codex_spawns.samples + EXCLUDED.samples,
            updated_at = EXCLUDED.updated_at",
        &[&flavor, &entity_type, &entity_id, &zone, &xb, &yb, &x, &y, &count, &now],
    )
    .await
    .map_err(|e| pg::fmt_pg_err(&e))?;
    Ok(())
}

async fn upsert_edge_generic<C: GenericClient>(
    conn: &C,
    flavor: &str,
    from_type: &str,
    from_id: i64,
    rel: &str,
    to_type: &str,
    to_id: i64,
    count: i64,
    samples: i64,
    meta: &str,
    updated_at: i64,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO codex_edges (
            flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::jsonb, $10)
         ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
            count      = GREATEST(codex_edges.count, EXCLUDED.count),
            samples    = GREATEST(codex_edges.samples, EXCLUDED.samples),
            meta       = CASE WHEN EXCLUDED.meta <> '{}'::jsonb THEN codex_edges.meta || EXCLUDED.meta ELSE codex_edges.meta END,
            updated_at = EXCLUDED.updated_at",
        &[
            &flavor,
            &from_type,
            &from_id,
            &rel,
            &to_type,
            &to_id,
            &count,
            &samples,
            &meta,
            &updated_at,
        ],
    )
    .await
    .map_err(|e| pg::fmt_pg_err(&e))?;
    Ok(())
}

/// Inserts or updates a directed edge in Postgres `codex_edges`.
#[allow(dead_code, clippy::too_many_arguments)]
pub async fn upsert_edge(
    client: &Client,
    flavor: &str,
    from_type: &str,
    from_id: i64,
    rel: &str,
    to_type: &str,
    to_id: i64,
    count: i64,
    samples: i64,
    meta: &str,
    updated_at: i64,
) -> Result<(), String> {
    upsert_edge_generic(
        client,
        flavor,
        from_type,
        from_id,
        rel,
        to_type,
        to_id,
        count,
        samples,
        meta,
        updated_at,
    )
    .await
}

/// Outgoing edges from a node (optionally filtered by `rel`).
#[allow(dead_code)]
pub async fn query_edges_from(
    client: &Client,
    flavor: &str,
    from_type: &str,
    from_id: i64,
    rel: Option<&str>,
    limit: i64,
) -> Vec<CodexEdge> {
    let rows = match rel {
        Some(r) => client
            .query(
                "SELECT flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta::TEXT, updated_at
                 FROM codex_edges
                 WHERE flavor = $1 AND from_type = $2 AND from_id = $3 AND rel = $4
                 ORDER BY count DESC, to_id ASC
                 LIMIT $5",
                &[&flavor, &from_type, &from_id, &r, &limit],
            )
            .await
            .ok(),
        None => client
            .query(
                "SELECT flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta::TEXT, updated_at
                 FROM codex_edges
                 WHERE flavor = $1 AND from_type = $2 AND from_id = $3
                 ORDER BY rel ASC, count DESC, to_id ASC
                 LIMIT $4",
                &[&flavor, &from_type, &from_id, &limit],
            )
            .await
            .ok(),
    };
    rows.unwrap_or_default()
        .into_iter()
        .map(|r| CodexEdge {
            flavor: r.get(0),
            from_type: r.get(1),
            from_id: r.get(2),
            rel: r.get(3),
            to_type: r.get(4),
            to_id: r.get(5),
            count: r.get(6),
            samples: r.get(7),
            meta: r.get(8),
            updated_at: r.get(9),
        })
        .collect()
}

/// Incoming edges to a node (optionally filtered by `rel`).
#[allow(dead_code)]
pub async fn query_edges_to(
    client: &Client,
    flavor: &str,
    to_type: &str,
    to_id: i64,
    rel: Option<&str>,
    limit: i64,
) -> Vec<CodexEdge> {
    let rows = match rel {
        Some(r) => client
            .query(
                "SELECT flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta::TEXT, updated_at
                 FROM codex_edges
                 WHERE flavor = $1 AND to_type = $2 AND to_id = $3 AND rel = $4
                 ORDER BY count DESC, from_id ASC
                 LIMIT $5",
                &[&flavor, &to_type, &to_id, &r, &limit],
            )
            .await
            .ok(),
        None => client
            .query(
                "SELECT flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta::TEXT, updated_at
                 FROM codex_edges
                 WHERE flavor = $1 AND to_type = $2 AND to_id = $3
                 ORDER BY rel ASC, count DESC, from_id ASC
                 LIMIT $4",
                &[&flavor, &to_type, &to_id, &limit],
            )
            .await
            .ok(),
    };
    rows.unwrap_or_default()
        .into_iter()
        .map(|r| CodexEdge {
            flavor: r.get(0),
            from_type: r.get(1),
            from_id: r.get(2),
            rel: r.get(3),
            to_type: r.get(4),
            to_id: r.get(5),
            count: r.get(6),
            samples: r.get(7),
            meta: r.get(8),
            updated_at: r.get(9),
        })
        .collect()
}

pub async fn ingest_codex_payload(
    client: &mut Client,
    payload: &CodexIngestPayload,
    contributor: &str,
    archive_rel: &str,
    now: i64,
) -> Result<CodexIngestResponse, String> {
    let batch_sha = resolve_batch_sha256(payload, None);
    ingest_codex_payload_with_hash(client, payload, contributor, archive_rel, &batch_sha, now).await
}

pub async fn ingest_codex_payload_with_hash(
    client: &mut Client,
    payload: &CodexIngestPayload,
    contributor: &str,
    archive_rel: &str,
    batch_sha256: &str,
    now: i64,
) -> Result<CodexIngestResponse, String> {
    let flavor = sanitize_part(&payload.flavor, 24);
    let clean_contrib = contributor.trim();
    let contrib_name = if clean_contrib.is_empty() {
        "anonymous"
    } else {
        clean_contrib
    };

    if has_codex_contribution_hash(client, &flavor, contrib_name, batch_sha256).await {
        return Ok(CodexIngestResponse {
            ok: true,
            items_upserted: 0,
            quests_upserted: 0,
            npcs_upserted: 0,
            objects_upserted: 0,
            spells_upserted: 0,
            recipes_upserted: 0,
            drop_samples_added: 0,
            duplicate: true,
            batch_sha256: (!batch_sha256.is_empty()).then(|| batch_sha256.to_string()),
        });
    }

    let tx = client
        .transaction()
        .await
        .map_err(|e| pg::fmt_pg_err(&e))?;
    let mut items_upserted = 0usize;
    let mut quests_upserted = 0usize;
    let mut npcs_upserted = 0usize;
    let mut objects_upserted = 0usize;
    let mut spells_upserted = 0usize;
    let mut drop_samples_added = 0i64;

    // 1. Items -> codex_entries (entry_type = 'item')
    for item in payload.items.iter().take(15_000) {
        if item.id <= 0 || item.name.trim().is_empty() {
            continue;
        }
        let clean_name = item.name.trim();
        let lower = clean_name.to_lowercase();
        let cls = item.item_class.unwrap_or(0);
        let sub = item.item_subclass.unwrap_or(0);
        let (def_t, def_st) = item_class_labels(cls, sub);
        let t_lbl = item
            .type_label
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(def_t);
        let st_lbl = item
            .subtype_label
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(def_st);
        let qual = item.quality.unwrap_or(1).clamp(0, 7);
        let ilvl = item.ilvl.unwrap_or(0).max(0);
        let rlvl = item.rlvl.unwrap_or(0).max(0);
        let equip = item.equip_loc.as_deref().unwrap_or("");
        let icon_norm = normalize_wow_icon_slug(item.icon.as_deref().unwrap_or(""));
        let icon = icon_norm.as_str();
        let sell = item.sell_copper.unwrap_or(0).max(0);
        let start_q = item.starts_quest_id.unwrap_or(0).max(0);
        let lines: Vec<String> = item
            .tooltip_lines
            .iter()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .take(32)
            .collect();
        let tooltip_lower = lines.join(" \n ").to_lowercase();
        let has_tooltip = !lines.is_empty();

        let initial_data = serde_json::json!({
            "quality": qual,
            "item_level": ilvl,
            "req_level": rlvl,
            "item_class": cls,
            "item_subclass": sub,
            "type_label": t_lbl,
            "subtype_label": st_lbl,
            "equip_loc": equip,
            "sell_copper": sell,
            "start_quest_id": start_q,
            "tooltip_lines": lines,
            "tooltip_lower": tooltip_lower,
            "crowdsourced": true,
            "sample_count": 1
        })
        .to_string();

        let mut merge_map = serde_json::Map::new();
        if qual > 0 {
            merge_map.insert("quality".into(), serde_json::json!(qual));
        }
        if ilvl > 0 {
            merge_map.insert("item_level".into(), serde_json::json!(ilvl));
        }
        if rlvl > 0 {
            merge_map.insert("req_level".into(), serde_json::json!(rlvl));
        }
        if cls > 0 {
            merge_map.insert("item_class".into(), serde_json::json!(cls));
        }
        if sub > 0 {
            merge_map.insert("item_subclass".into(), serde_json::json!(sub));
        }
        if !t_lbl.is_empty() {
            merge_map.insert("type_label".into(), serde_json::json!(t_lbl));
        }
        if !st_lbl.is_empty() {
            merge_map.insert("subtype_label".into(), serde_json::json!(st_lbl));
        }
        if !equip.is_empty() {
            merge_map.insert("equip_loc".into(), serde_json::json!(equip));
        }
        if sell > 0 {
            merge_map.insert("sell_copper".into(), serde_json::json!(sell));
        }
        if start_q > 0 {
            merge_map.insert("start_quest_id".into(), serde_json::json!(start_q));
        }
        if has_tooltip {
            merge_map.insert("tooltip_lines".into(), serde_json::json!(lines));
            merge_map.insert("tooltip_lower".into(), serde_json::json!(tooltip_lower));
        }
        merge_map.insert("crowdsourced".into(), serde_json::json!(true));
        let merge_json = serde_json::Value::Object(merge_map).to_string();

        tx.execute(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ($1, 'item', $2, $3, $4, $5, '', $6::text::jsonb, $7)
             ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name       = EXCLUDED.name,
                name_lower = EXCLUDED.name_lower,
                icon       = CASE
                    WHEN EXCLUDED.icon <> '' AND (codex_entries.icon = '' OR EXCLUDED.icon ~ '[a-zA-Z_]')
                    THEN EXCLUDED.icon
                    ELSE codex_entries.icon
                END,
                data       = codex_entries.data || $8::text::jsonb || jsonb_build_object(
                    'sample_count', COALESCE((codex_entries.data->>'sample_count')::bigint, 0) + 1
                ),
                updated_at = EXCLUDED.updated_at",
            &[
                &flavor,
                &item.id,
                &clean_name,
                &lower,
                &icon,
                &initial_data,
                &now,
                &merge_json,
            ],
        )
        .await
        .map_err(|e| pg::fmt_pg_err(&e))?;

        if start_q > 0 {
            upsert_edge_generic(&tx, &flavor, "item", item.id, "starts", "quest", start_q, 1, 0, "{}", now).await?;
        }
        record_item_revision_if_changed_generic(
            &tx,
            &flavor,
            item.id,
            payload.patch_tag.as_deref(),
            now,
        )
        .await;
        items_upserted += 1;
    }

    // 2. Quests & Knowledge Graph Edges
    for q in payload.quests.iter().take(8_000) {
        if q.id <= 0 || q.name.trim().is_empty() {
            continue;
        }
        let clean_name = q.name.trim();
        let lower = clean_name.to_lowercase();
        let qlvl = q.quest_level.unwrap_or(0).max(0);
        let rlvl = q.req_level.unwrap_or(0).max(0);
        let fac = q.faction.as_deref().unwrap_or("").trim();
        let zone = q.zone.as_deref().unwrap_or("").trim();
        let obj = q.objectives.as_deref().unwrap_or("").trim();
        let desc = q.description.as_deref().unwrap_or("").trim();
        let xp = q.xp_reward.unwrap_or(0).max(0);
        let money = q.money_copper.unwrap_or(0).max(0);

        let initial_data = serde_json::json!({
            "req_level": rlvl,
            "quest_level": qlvl,
            "faction": fac,
            "objectives": obj,
            "description": desc,
            "xp_reward": xp,
            "money_copper": money,
            "crowdsourced": true,
            "sample_count": 1
        })
        .to_string();

        let mut merge_map = serde_json::Map::new();
        if rlvl > 0 {
            merge_map.insert("req_level".into(), serde_json::json!(rlvl));
        }
        if qlvl > 0 {
            merge_map.insert("quest_level".into(), serde_json::json!(qlvl));
        }
        if !fac.is_empty() {
            merge_map.insert("faction".into(), serde_json::json!(fac));
        }
        if !obj.is_empty() {
            merge_map.insert("objectives".into(), serde_json::json!(obj));
        }
        if !desc.is_empty() {
            merge_map.insert("description".into(), serde_json::json!(desc));
        }
        if xp > 0 {
            merge_map.insert("xp_reward".into(), serde_json::json!(xp));
        }
        if money > 0 {
            merge_map.insert("money_copper".into(), serde_json::json!(money));
        }
        merge_map.insert("crowdsourced".into(), serde_json::json!(true));
        let merge_json = serde_json::Value::Object(merge_map).to_string();

        tx.execute(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ($1, 'quest', $2, $3, $4, '', $5, $6::text::jsonb, $7)
             ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name       = EXCLUDED.name,
                name_lower = EXCLUDED.name_lower,
                zone_name  = CASE WHEN EXCLUDED.zone_name <> '' THEN EXCLUDED.zone_name ELSE codex_entries.zone_name END,
                data       = codex_entries.data || $8::text::jsonb || jsonb_build_object(
                    'sample_count', COALESCE((codex_entries.data->>'sample_count')::bigint, 0) + 1
                ),
                updated_at = EXCLUDED.updated_at",
            &[
                &flavor,
                &q.id,
                &clean_name,
                &lower,
                &zone,
                &initial_data,
                &now,
                &merge_json,
            ],
        )
        .await
        .map_err(|e| pg::fmt_pg_err(&e))?;

        if let Some(nid) = q.start_npc_id.filter(|id| *id > 0) {
            upsert_edge_generic(&tx, &flavor, "npc", nid, "starts", "quest", q.id, 1, 0, "{}", now).await?;
        }
        if let Some(nid) = q.end_npc_id.filter(|id| *id > 0) {
            upsert_edge_generic(&tx, &flavor, "npc", nid, "ends", "quest", q.id, 1, 0, "{}", now).await?;
        }
        if let Some(oid) = q.start_object_id.filter(|id| *id > 0) {
            upsert_edge_generic(&tx, &flavor, "object", oid, "starts", "quest", q.id, 1, 0, "{}", now).await?;
        }
        if let Some(oid) = q.end_object_id.filter(|id| *id > 0) {
            upsert_edge_generic(&tx, &flavor, "object", oid, "ends", "quest", q.id, 1, 0, "{}", now).await?;
        }
        for &iid in q.reward_items.iter().take(16) {
            if iid > 0 {
                upsert_edge_generic(&tx, &flavor, "quest", q.id, "rewards", "item", iid, 1, 0, "{}", now).await?;
            }
        }
        for &iid in q.choice_items.iter().take(16) {
            if iid > 0 {
                upsert_edge_generic(&tx, &flavor, "quest", q.id, "reward_choice", "item", iid, 1, 0, "{}", now).await?;
            }
        }
        quests_upserted += 1;
    }

    // 3. NPCs, Multi-Pin Spawns, Loot Drops & Vendor Inventories
    for npc in payload.npcs.iter().take(1500) {
        if npc.id <= 0 {
            continue;
        }
        let clean_name = npc.name.trim();
        let lower = clean_name.to_lowercase();
        let sub = npc.sub_name.as_deref().unwrap_or("").trim();
        let ctype = npc.creature_type.as_deref().unwrap_or("").trim();
        let max_hp = npc.max_health.unwrap_or(0).max(0);
        let fac = npc.faction.as_deref().unwrap_or("").trim();
        let minl = npc.min_level.unwrap_or(0).max(0);
        let maxl = npc.max_level.unwrap_or(0).max(0);
        let rank = npc.rank.unwrap_or(0).clamp(0, 4);
        let zone = npc.zone.as_deref().unwrap_or("").trim();
        let x = npc.x.unwrap_or(0.0).clamp(0.0, 100.0);
        let y = npc.y.unwrap_or(0.0).clamp(0.0, 100.0);
        let kill_delta = npc.kill_delta.clamp(0, 5000);
        let quest_kill_delta = npc.quest_kill_delta.clamp(0, 5000);

        if !clean_name.is_empty() || kill_delta > 0 || quest_kill_delta > 0 {
            let fallback_name = if clean_name.is_empty() {
                format!("NPC #{}", npc.id)
            } else {
                clean_name.to_string()
            };
            let fallback_lower = fallback_name.to_lowercase();
            let initial_data = serde_json::json!({
                "sub_name": sub,
                "creature_type": ctype,
                "max_health": max_hp,
                "min_level": minl,
                "max_level": maxl,
                "rank": rank,
                "classification": npc_rank_label(rank),
                "is_boss": rank >= 3,
                "x": x,
                "y": y,
                "faction": fac,
                "kill_samples": kill_delta,
                "quest_kill_samples": quest_kill_delta,
                "crowdsourced": true
            })
            .to_string();

            let mut simple_merge = serde_json::Map::new();
            if !sub.is_empty() {
                simple_merge.insert("sub_name".into(), serde_json::json!(sub));
            }
            if !ctype.is_empty() {
                simple_merge.insert("creature_type".into(), serde_json::json!(ctype));
            }
            if !fac.is_empty() {
                simple_merge.insert("faction".into(), serde_json::json!(fac));
            }
            if x > 0.0 {
                simple_merge.insert("x".into(), serde_json::json!(x));
            }
            if y > 0.0 {
                simple_merge.insert("y".into(), serde_json::json!(y));
            }
            simple_merge.insert("crowdsourced".into(), serde_json::json!(true));
            let simple_merge_json = serde_json::Value::Object(simple_merge).to_string();

            tx.execute(
                "INSERT INTO codex_entries (
                    flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
                 ) VALUES ($1, 'npc', $2, $3, $4, '', $5, $6::text::jsonb, $7)
                 ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                    name       = CASE WHEN $8 <> '' THEN $8 ELSE codex_entries.name END,
                    name_lower = CASE WHEN $9 <> '' THEN $9 ELSE codex_entries.name_lower END,
                    zone_name  = CASE WHEN EXCLUDED.zone_name <> '' THEN EXCLUDED.zone_name ELSE codex_entries.zone_name END,
                    data       = codex_entries.data || $10::text::jsonb || jsonb_build_object(
                        'max_health', GREATEST(COALESCE((codex_entries.data->>'max_health')::bigint, 0), $11::bigint),
                        'min_level', CASE
                            WHEN $12::bigint > 0 AND (COALESCE((codex_entries.data->>'min_level')::bigint, 0) = 0 OR $12::bigint < COALESCE((codex_entries.data->>'min_level')::bigint, 0))
                            THEN $12::bigint
                            ELSE COALESCE((codex_entries.data->>'min_level')::bigint, 0)
                        END,
                        'max_level', GREATEST(COALESCE((codex_entries.data->>'max_level')::bigint, 0), $13::bigint),
                        'rank', GREATEST(COALESCE((codex_entries.data->>'rank')::bigint, 0), $14::bigint),
                        'is_boss', (GREATEST(COALESCE((codex_entries.data->>'rank')::bigint, 0), $14::bigint) >= 3 OR COALESCE((codex_entries.data->>'is_boss')::boolean, false)),
                        'kill_samples', COALESCE((codex_entries.data->>'kill_samples')::bigint, 0) + $15::bigint,
                        'quest_kill_samples', COALESCE((codex_entries.data->>'quest_kill_samples')::bigint, 0) + $16::bigint
                    ),
                    updated_at = EXCLUDED.updated_at",
                &[
                    &flavor,
                    &npc.id,
                    &fallback_name,
                    &fallback_lower,
                    &zone,
                    &initial_data,
                    &now,
                    &clean_name,
                    &lower,
                    &simple_merge_json,
                    &max_hp,
                    &minl,
                    &maxl,
                    &rank,
                    &kill_delta,
                    &quest_kill_delta,
                ],
            )
            .await
            .map_err(|e| pg::fmt_pg_err(&e))?;
            npcs_upserted += 1;
        }

        // Record primary spawn pin + any explicit multi-pin spawns
        if !zone.is_empty() && x > 0.0 && y > 0.0 {
            upsert_spawn_tx(&tx, &flavor, "npc", npc.id, zone, x, y, 1, now).await?;
        }
        for sp in npc.spawns.iter().take(24) {
            let sz = if sp.zone.trim().is_empty() {
                zone
            } else {
                sp.zone.trim()
            };
            let sx = sp.x.clamp(0.0, 100.0);
            let sy = sp.y.clamp(0.0, 100.0);
            if !sz.is_empty() && sx > 0.0 && sy > 0.0 {
                upsert_spawn_tx(
                    &tx,
                    &flavor,
                    "npc",
                    npc.id,
                    sz,
                    sx,
                    sy,
                    sp.count.clamp(1, 500),
                    now,
                )
                .await?;
            }
        }

        for (item_key, delta) in npc.drop_deltas.iter().take(80) {
            let Ok(item_id) = item_key.parse::<i64>() else {
                continue;
            };
            let clean_delta = (*delta).clamp(0, 5000);
            let q_delta = npc
                .quest_drop_deltas
                .get(item_key)
                .copied()
                .unwrap_or(0)
                .clamp(0, clean_delta);
            if item_id > 0 && clean_delta > 0 {
                let init_meta = serde_json::json!({
                    "quest_only": false,
                    "quest_drop_count": q_delta,
                    "quest_kill_samples": quest_kill_delta
                })
                .to_string();
                tx.execute(
                    "INSERT INTO codex_edges (
                        flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
                     ) VALUES ($1, 'npc', $2, 'drops', 'item', $3, $4, $5, $6::text::jsonb, $7)
                     ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                        count      = codex_edges.count + EXCLUDED.count,
                        samples    = codex_edges.samples + EXCLUDED.samples,
                        meta       = jsonb_build_object(
                            'quest_only', COALESCE((codex_edges.meta->>'quest_only')::boolean, false),
                            'quest_drop_count', COALESCE((codex_edges.meta->>'quest_drop_count')::bigint, 0) + $8::bigint,
                            'quest_kill_samples', COALESCE((codex_edges.meta->>'quest_kill_samples')::bigint, 0) + $9::bigint
                        ),
                        updated_at = EXCLUDED.updated_at",
                    &[
                        &flavor,
                        &npc.id,
                        &item_id,
                        &clean_delta,
                        &kill_delta,
                        &init_meta,
                        &now,
                        &q_delta,
                        &quest_kill_delta,
                    ],
                )
                .await
                .map_err(|e| pg::fmt_pg_err(&e))?;
                drop_samples_added += clean_delta;
            }
        }

        for (item_key, price) in npc.vendor_prices.iter().take(150) {
            let Ok(item_id) = item_key.parse::<i64>() else {
                continue;
            };
            let clean_price = (*price).clamp(0, 10_000_000_000);
            if item_id > 0 && clean_price >= 0 {
                let init_meta = serde_json::json!({ "price_copper": clean_price }).to_string();
                tx.execute(
                    "INSERT INTO codex_edges (
                        flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
                     ) VALUES ($1, 'npc', $2, 'sells', 'item', $3, 1, 0, $4::text::jsonb, $5)
                     ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                        meta       = CASE
                            WHEN $6::bigint > 0 THEN jsonb_build_object('price_copper', $6::bigint)
                            ELSE codex_edges.meta
                        END,
                        updated_at = EXCLUDED.updated_at",
                    &[&flavor, &npc.id, &item_id, &init_meta, &now, &clean_price],
                )
                .await
                .map_err(|e| pg::fmt_pg_err(&e))?;
            }
        }

        // NPC ability casts (npc --casts--> spell)
        for &spell_id in npc.casts.iter().take(80) {
            if spell_id > 0 {
                let _ = tx
                    .execute(
                        "INSERT INTO codex_edges (
                            flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
                         ) VALUES ($1, 'npc', $2, 'casts', 'spell', $3, 1, 0, '{}'::jsonb, $4)
                         ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                            count = codex_edges.count + 1,
                            updated_at = EXCLUDED.updated_at",
                        &[&flavor, &npc.id, &spell_id, &now],
                    )
                    .await;
            }
        }

        // Trainer taught spells (npc --teaches--> spell)
        for (spell_key, cost) in npc.teaches.iter().take(200) {
            let Ok(spell_id) = spell_key.parse::<i64>() else {
                continue;
            };
            if spell_id > 0 {
                let clean_cost = (*cost).clamp(0, 10_000_000_000);
                let meta = serde_json::json!({ "price_copper": clean_cost }).to_string();
                let _ = tx
                    .execute(
                        "INSERT INTO codex_edges (
                            flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
                         ) VALUES ($1, 'npc', $2, 'teaches', 'spell', $3, 1, 0, $4::text::jsonb, $5)
                         ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                            meta = CASE WHEN $6::bigint > 0 THEN jsonb_build_object('price_copper', $6::bigint) ELSE codex_edges.meta END,
                            updated_at = EXCLUDED.updated_at",
                        &[&flavor, &npc.id, &spell_id, &meta, &now, &clean_cost],
                    )
                    .await;
            }
        }

        // Gossip / Quest giver links (npc --starts--> quest, npc --ends--> quest)
        for &qid in npc.starts_quests.iter().take(60) {
            if qid > 0 {
                let _ = tx
                    .execute(
                        "INSERT INTO codex_edges (
                            flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
                         ) VALUES ($1, 'npc', $2, 'starts', 'quest', $3, 1, 0, '{}'::jsonb, $4)
                         ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                            updated_at = EXCLUDED.updated_at",
                        &[&flavor, &npc.id, &qid, &now],
                    )
                    .await;
            }
        }
        for &qid in npc.ends_quests.iter().take(60) {
            if qid > 0 {
                let _ = tx
                    .execute(
                        "INSERT INTO codex_edges (
                            flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
                         ) VALUES ($1, 'npc', $2, 'ends', 'quest', $3, 1, 0, '{}'::jsonb, $4)
                         ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                            updated_at = EXCLUDED.updated_at",
                        &[&flavor, &npc.id, &qid, &now],
                    )
                    .await;
            }
        }

        // Alternate vendor currency costs (currency_item --currency_for--> reward_item)
        for (reward_key, costs_map) in npc.currency_costs.iter().take(120) {
            let Ok(reward_id) = reward_key.parse::<i64>() else {
                continue;
            };
            if reward_id <= 0 {
                continue;
            }
            for (curr_key, qty) in costs_map.iter().take(5) {
                let Ok(curr_id) = curr_key.parse::<i64>() else {
                    continue;
                };
                if curr_id <= 0 {
                    continue;
                }
                let clean_qty = (*qty).clamp(1, 100_000);
                let _ = tx
                    .execute(
                        "INSERT INTO codex_edges (
                            flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
                         ) VALUES ($1, 'item', $2, 'currency_for', 'item', $3, $4, 0, '{}'::jsonb, $5)
                         ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                            count = GREATEST(codex_edges.count, EXCLUDED.count),
                            updated_at = EXCLUDED.updated_at",
                        &[&flavor, &curr_id, &reward_id, &clean_qty, &now],
                    )
                    .await;
            }
        }
    }

    // 4. World Objects, Gathering Nodes (Herbs / Veins) & Chests
    for obj in payload.objects.iter().take(800) {
        if obj.id <= 0 {
            continue;
        }
        let clean_name = obj.name.trim();
        let fallback_name = if clean_name.is_empty() {
            format!("Object #{}", obj.id)
        } else {
            clean_name.to_string()
        };
        let lower = clean_name.to_lowercase();
        let fallback_lower = fallback_name.to_lowercase();
        let obj_type = infer_object_type(obj.object_type.as_deref(), &fallback_name);
        let zone = obj.zone.as_deref().unwrap_or("").trim();
        let x = obj.x.unwrap_or(0.0).clamp(0.0, 100.0);
        let y = obj.y.unwrap_or(0.0).clamp(0.0, 100.0);
        let open_delta = obj.open_delta.clamp(0, 5000);
        let quest_open_delta = obj.quest_open_delta.clamp(0, 10_000);

        let initial_data = serde_json::json!({
            "object_type": obj_type,
            "x": x,
            "y": y,
            "open_samples": open_delta,
            "quest_open_samples": quest_open_delta
        })
        .to_string();

        let mut simple_merge = serde_json::Map::new();
        if obj_type != "object" {
            simple_merge.insert("object_type".into(), serde_json::json!(obj_type));
        }
        if x > 0.0 {
            simple_merge.insert("x".into(), serde_json::json!(x));
        }
        if y > 0.0 {
            simple_merge.insert("y".into(), serde_json::json!(y));
        }
        let simple_merge_json = serde_json::Value::Object(simple_merge).to_string();

        tx.execute(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ($1, 'object', $2, $3, $4, '', $5, $6::text::jsonb, $7)
             ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name       = CASE WHEN $8 <> '' THEN $8 ELSE codex_entries.name END,
                name_lower = CASE WHEN $9 <> '' THEN $9 ELSE codex_entries.name_lower END,
                zone_name  = CASE WHEN EXCLUDED.zone_name <> '' THEN EXCLUDED.zone_name ELSE codex_entries.zone_name END,
                data       = codex_entries.data || $10::text::jsonb || jsonb_build_object(
                    'open_samples', COALESCE((codex_entries.data->>'open_samples')::bigint, 0) + $11::bigint,
                    'quest_open_samples', COALESCE((codex_entries.data->>'quest_open_samples')::bigint, 0) + $12::bigint
                ),
                updated_at = EXCLUDED.updated_at",
            &[
                &flavor,
                &obj.id,
                &fallback_name,
                &fallback_lower,
                &zone,
                &initial_data,
                &now,
                &clean_name,
                &lower,
                &simple_merge_json,
                &open_delta,
                &quest_open_delta,
            ],
        )
        .await
        .map_err(|e| pg::fmt_pg_err(&e))?;
        objects_upserted += 1;

        if !zone.is_empty() && x > 0.0 && y > 0.0 {
            upsert_spawn_tx(&tx, &flavor, "object", obj.id, zone, x, y, 1, now).await?;
        }
        for sp in obj.spawns.iter().take(24) {
            let sz = if sp.zone.trim().is_empty() {
                zone
            } else {
                sp.zone.trim()
            };
            let sx = sp.x.clamp(0.0, 100.0);
            let sy = sp.y.clamp(0.0, 100.0);
            if !sz.is_empty() && sx > 0.0 && sy > 0.0 {
                upsert_spawn_tx(
                    &tx,
                    &flavor,
                    "object",
                    obj.id,
                    sz,
                    sx,
                    sy,
                    sp.count.clamp(1, 500),
                    now,
                )
                .await?;
            }
        }

        for (item_key, delta) in obj.drop_deltas.iter().take(64) {
            let Ok(item_id) = item_key.parse::<i64>() else {
                continue;
            };
            let clean_delta = (*delta).clamp(0, 5000);
            let q_delta = obj
                .quest_drop_deltas
                .get(item_key)
                .copied()
                .unwrap_or(0)
                .clamp(0, clean_delta);
            if item_id > 0 && clean_delta > 0 {
                let init_meta = serde_json::json!({
                    "quest_only": false,
                    "quest_drop_count": q_delta,
                    "quest_open_samples": quest_open_delta
                })
                .to_string();
                tx.execute(
                    "INSERT INTO codex_edges (
                        flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
                     ) VALUES ($1, 'object', $2, 'contains', 'item', $3, $4, $5, $6::text::jsonb, $7)
                     ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                        count      = codex_edges.count + EXCLUDED.count,
                        samples    = codex_edges.samples + EXCLUDED.samples,
                        meta       = jsonb_build_object(
                            'quest_only', COALESCE((codex_edges.meta->>'quest_only')::boolean, false),
                            'quest_drop_count', COALESCE((codex_edges.meta->>'quest_drop_count')::bigint, 0) + $8::bigint,
                            'quest_open_samples', COALESCE((codex_edges.meta->>'quest_open_samples')::bigint, 0) + $9::bigint
                        ),
                        updated_at = EXCLUDED.updated_at",
                    &[
                        &flavor,
                        &obj.id,
                        &item_id,
                        &clean_delta,
                        &open_delta,
                        &init_meta,
                        &now,
                        &q_delta,
                        &quest_open_delta,
                    ],
                )
                .await
                .map_err(|e| pg::fmt_pg_err(&e))?;
                drop_samples_added += clean_delta;
            }
        }
    }

    // 5. Spells & Abilities
    for sp in payload.spells.iter().take(1200) {
        if sp.id <= 0 || sp.name.trim().is_empty() {
            continue;
        }
        let clean_name = sp.name.trim();
        let lower = clean_name.to_lowercase();
        let rank_text = sp.rank_text.as_deref().unwrap_or("").trim();
        let school = sp.school.as_deref().unwrap_or("").trim();
        let icon_norm = normalize_wow_icon_slug(sp.icon.as_deref().unwrap_or(""));
        let icon = icon_norm.as_str();
        let cast_time = sp.cast_time_text.as_deref().unwrap_or("").trim();
        let range = sp.range_text.as_deref().unwrap_or("").trim();
        let cost = sp.cost_text.as_deref().unwrap_or("").trim();
        let cd = sp.cooldown_text.as_deref().unwrap_or("").trim();
        let rlvl = sp.req_level.unwrap_or(0).max(0);
        let cls_name = sp.class_name.as_deref().unwrap_or("").trim();
        let lines: Vec<String> = sp
            .tooltip_lines
            .iter()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .take(24)
            .collect();
        let tooltip_lower = lines.join(" \n ").to_lowercase();
        let has_tt = !lines.is_empty();

        let initial_data = serde_json::json!({
            "rank_text": rank_text,
            "school": school,
            "cast_time_text": cast_time,
            "range_text": range,
            "cost_text": cost,
            "cooldown_text": cd,
            "req_level": rlvl,
            "class_name": cls_name,
            "tooltip_lines": lines,
            "tooltip_lower": tooltip_lower,
            "crowdsourced": true,
            "sample_count": 1
        })
        .to_string();

        let mut merge_map = serde_json::Map::new();
        if !rank_text.is_empty() {
            merge_map.insert("rank_text".into(), serde_json::json!(rank_text));
        }
        if !school.is_empty() {
            merge_map.insert("school".into(), serde_json::json!(school));
        }
        if !cast_time.is_empty() {
            merge_map.insert("cast_time_text".into(), serde_json::json!(cast_time));
        }
        if !range.is_empty() {
            merge_map.insert("range_text".into(), serde_json::json!(range));
        }
        if !cost.is_empty() {
            merge_map.insert("cost_text".into(), serde_json::json!(cost));
        }
        if !cd.is_empty() {
            merge_map.insert("cooldown_text".into(), serde_json::json!(cd));
        }
        if rlvl > 0 {
            merge_map.insert("req_level".into(), serde_json::json!(rlvl));
        }
        if !cls_name.is_empty() {
            merge_map.insert("class_name".into(), serde_json::json!(cls_name));
        }
        if has_tt {
            merge_map.insert("tooltip_lines".into(), serde_json::json!(lines));
            merge_map.insert("tooltip_lower".into(), serde_json::json!(tooltip_lower));
        }
        merge_map.insert("crowdsourced".into(), serde_json::json!(true));
        let merge_json = serde_json::Value::Object(merge_map).to_string();

        tx.execute(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ($1, 'spell', $2, $3, $4, $5, '', $6::text::jsonb, $7)
             ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name       = EXCLUDED.name,
                name_lower = EXCLUDED.name_lower,
                icon       = CASE WHEN EXCLUDED.icon <> '' THEN EXCLUDED.icon ELSE codex_entries.icon END,
                data       = codex_entries.data || $8::text::jsonb || jsonb_build_object(
                    'sample_count', COALESCE((codex_entries.data->>'sample_count')::bigint, 0) + 1
                ),
                updated_at = EXCLUDED.updated_at",
            &[
                &flavor,
                &sp.id,
                &clean_name,
                &lower,
                &icon,
                &initial_data,
                &now,
                &merge_json,
            ],
        )
        .await
        .map_err(|e| pg::fmt_pg_err(&e))?;
        spells_upserted += 1;
    }

    // 5b. Profession Recipes & Reagents -> codex_edges ('creates' & 'reagent')
    let mut recipes_upserted = 0usize;
    for rec in payload.recipes.iter().take(600) {
        let name = rec.name.trim();
        if rec.spell_id <= 0 || name.is_empty() {
            continue;
        }
        let prof = rec.profession.as_deref().unwrap_or("").trim();
        let out_cnt = rec.output_count.max(1);
        if rec.output_item_id > 0 {
            let mut meta = serde_json::Map::new();
            meta.insert("name".into(), serde_json::json!(name));
            if !prof.is_empty() {
                meta.insert("profession".into(), serde_json::json!(prof));
            }
            let meta_json = serde_json::Value::Object(meta).to_string();
            upsert_edge_generic(
                &tx,
                &flavor,
                "spell",
                rec.spell_id,
                "creates",
                "item",
                rec.output_item_id,
                out_cnt,
                0,
                &meta_json,
                now,
            )
            .await?;
        }
        for (item_key, count) in &rec.reagents {
            if let Ok(item_id) = item_key.parse::<i64>() {
                if item_id > 0 && *count > 0 {
                    upsert_edge_generic(
                        &tx,
                        &flavor,
                        "spell",
                        rec.spell_id,
                        "reagent",
                        "item",
                        item_id,
                        (*count).max(1),
                        0,
                        "{}",
                        now,
                    )
                    .await?;
                }
            }
        }
        recipes_upserted += 1;
    }

    // 5c. Promote any datamined items & spells proven to exist via Companion drops,
    // vendors, trainer lists, creature casts, quests, or recipes to verified (`crowdsourced: true`).
    let mut verified_item_ids: HashSet<i64> = HashSet::new();
    let mut verified_spell_ids: HashSet<i64> = HashSet::new();
    for npc in payload.npcs.iter().take(4_000) {
        for k in npc.drop_deltas.keys().chain(npc.quest_drop_deltas.keys()) {
            if let Ok(id) = k.parse::<i64>() {
                if id > 0 {
                    verified_item_ids.insert(id);
                }
            }
        }
        for k in npc.vendor_prices.keys() {
            if let Ok(id) = k.parse::<i64>() {
                if id > 0 {
                    verified_item_ids.insert(id);
                }
            }
        }
        for (item_key, currencies) in &npc.currency_costs {
            if let Ok(id) = item_key.parse::<i64>() {
                if id > 0 {
                    verified_item_ids.insert(id);
                }
            }
            for curr_key in currencies.keys() {
                if let Ok(id) = curr_key.parse::<i64>() {
                    if id > 0 {
                        verified_item_ids.insert(id);
                    }
                }
            }
        }
        for &sid in &npc.casts {
            if sid > 0 {
                verified_spell_ids.insert(sid);
            }
        }
        for k in npc.teaches.keys() {
            if let Ok(sid) = k.parse::<i64>() {
                if sid > 0 {
                    verified_spell_ids.insert(sid);
                }
            }
        }
    }
    for obj in payload.objects.iter().take(4_000) {
        for k in obj.drop_deltas.keys().chain(obj.quest_drop_deltas.keys()) {
            if let Ok(id) = k.parse::<i64>() {
                if id > 0 {
                    verified_item_ids.insert(id);
                }
            }
        }
    }
    for rec in payload.recipes.iter().take(600) {
        if rec.spell_id > 0 {
            verified_spell_ids.insert(rec.spell_id);
        }
        if rec.output_item_id > 0 {
            verified_item_ids.insert(rec.output_item_id);
        }
        for k in rec.reagents.keys() {
            if let Ok(id) = k.parse::<i64>() {
                if id > 0 {
                    verified_item_ids.insert(id);
                }
            }
        }
    }
    for q in payload.quests.iter().take(4_000) {
        for &id in &q.reward_items {
            if id > 0 {
                verified_item_ids.insert(id);
            }
        }
        for &id in &q.choice_items {
            if id > 0 {
                verified_item_ids.insert(id);
            }
        }
    }
    if !verified_item_ids.is_empty() {
        let ids: Vec<i64> = verified_item_ids.into_iter().collect();
        let _ = tx
            .execute(
                "UPDATE codex_entries
                 SET data = data || '{\"crowdsourced\": true}'::jsonb
                 WHERE flavor = $1 AND entry_type = 'item'
                   AND entry_id = ANY($2)
                   AND COALESCE(data->>'crowdsourced', '') NOT IN ('true', '1')",
                &[&flavor, &ids],
            )
            .await;
    }
    if !verified_spell_ids.is_empty() {
        let ids: Vec<i64> = verified_spell_ids.into_iter().collect();
        let _ = tx
            .execute(
                "UPDATE codex_entries
                 SET data = data || '{\"crowdsourced\": true}'::jsonb
                 WHERE flavor = $1 AND entry_type = 'spell'
                   AND entry_id = ANY($2)
                   AND COALESCE(data->>'crowdsourced', '') NOT IN ('true', '1')",
                &[&flavor, &ids],
            )
            .await;
    }

    // 6. Zone Map Tile Definitions (codex_zone_maps)
    for zm in payload.zone_maps.iter().take(128) {
        let zname = zm.zone.trim();
        let zkey = crate::media::normalize_zone_key(zname);
        let clean_tiles: Vec<i64> = zm
            .tiles
            .iter()
            .copied()
            .filter(|&t| t > 0)
            .take(64)
            .collect();
        if zkey.is_empty() || clean_tiles.is_empty() {
            continue;
        }
        let ui_map_id = zm.ui_map_id.max(0) as i32;
        let lw = zm.layer_width.clamp(256, 4096) as i32;
        let lh = zm.layer_height.clamp(256, 4096) as i32;
        let tw = zm.tile_width.clamp(64, 1024) as i32;
        let th = zm.tile_height.clamp(64, 1024) as i32;
        let tiles_json = serde_json::to_string(&clean_tiles).unwrap_or_else(|_| "[]".into());
        tx.execute(
            "INSERT INTO codex_zone_maps (
                flavor, zone_key, zone_name, ui_map_id, layer_width, layer_height,
                tile_width, tile_height, tiles, updated_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::jsonb, $10)
             ON CONFLICT (flavor, zone_key) DO UPDATE SET
                zone_name    = EXCLUDED.zone_name,
                ui_map_id    = CASE WHEN EXCLUDED.ui_map_id > 0 THEN EXCLUDED.ui_map_id ELSE codex_zone_maps.ui_map_id END,
                layer_width  = EXCLUDED.layer_width,
                layer_height = EXCLUDED.layer_height,
                tile_width   = EXCLUDED.tile_width,
                tile_height  = EXCLUDED.tile_height,
                tiles        = EXCLUDED.tiles,
                updated_at   = EXCLUDED.updated_at",
            &[
                &flavor,
                &zkey,
                &zname,
                &ui_map_id,
                &lw,
                &lh,
                &tw,
                &th,
                &tiles_json,
                &now,
            ],
        )
        .await
        .map_err(|e| pg::fmt_pg_err(&e))?;
    }

    if items_upserted > 0
        || quests_upserted > 0
        || npcs_upserted > 0
        || objects_upserted > 0
        || spells_upserted > 0
        || recipes_upserted > 0
        || drop_samples_added > 0
    {
        let items_i32 = items_upserted.min(i32::MAX as usize) as i32;
        let quests_i32 = quests_upserted.min(i32::MAX as usize) as i32;
        let npcs_i32 = npcs_upserted.min(i32::MAX as usize) as i32;
        let objects_i32 = objects_upserted.min(i32::MAX as usize) as i32;
        let spells_i32 = spells_upserted.min(i32::MAX as usize) as i32;
        let drops_i32 = drop_samples_added.clamp(0, i32::MAX as i64) as i32;
        tx.execute(
            "INSERT INTO codex_contributions (
                flavor, contributor, items_upserted, quests_upserted, npcs_upserted,
                objects_upserted, spells_upserted, drop_samples, archive_file, batch_sha256, created_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            &[
                &flavor,
                &contrib_name,
                &items_i32,
                &quests_i32,
                &npcs_i32,
                &objects_i32,
                &spells_i32,
                &drops_i32,
                &archive_rel,
                &batch_sha256,
                &now,
            ],
        )
        .await
        .map_err(|e| pg::fmt_pg_err(&e))?;
    }

    tx.commit().await.map_err(|e| pg::fmt_pg_err(&e))?;
    Ok(CodexIngestResponse {
        ok: true,
        items_upserted,
        quests_upserted,
        npcs_upserted,
        objects_upserted,
        spells_upserted,
        recipes_upserted,
        drop_samples_added,
        duplicate: false,
        batch_sha256: (!batch_sha256.is_empty()).then(|| batch_sha256.to_string()),
    })
}

// ============================================================================
// Unified Search (`codex_entries`)
// ============================================================================

fn extract_matched_tooltip_line(lines: &[String], q_lower: &str) -> Option<String> {
    if q_lower.is_empty() {
        return None;
    }
    lines
        .iter()
        .find(|l| l.to_lowercase().contains(q_lower))
        .cloned()
}

fn slot_sql_filter(slot: Option<u8>) -> &'static str {
    match slot {
        Some(1) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_HEAD' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'head %' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n head %')))",
        Some(2) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_NECK' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'neck%' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n neck%')))",
        Some(3) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_SHOULDER' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'shoulder %' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n shoulder %')))",
        Some(4) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_BODY' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'shirt%' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n shirt%')))",
        Some(5) => " AND (UPPER(COALESCE(data->>'equip_loc','')) IN ('INVTYPE_CHEST', 'INVTYPE_ROBE') OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'chest %' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n chest %')))",
        Some(6) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_WAIST' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'waist %' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n waist %')))",
        Some(7) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_LEGS' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'legs %' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n legs %')))",
        Some(8) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_FEET' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'feet %' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n feet %')))",
        Some(9) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_WRIST' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'wrist %' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n wrist %')))",
        Some(10) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_HAND' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'hands %' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n hands %')))",
        Some(11 | 12) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_FINGER' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'finger%' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n finger%')))",
        Some(13 | 14) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_TRINKET' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'trinket%' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n trinket%')))",
        Some(15) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_CLOAK' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'back%' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n back%')))",
        Some(16) => " AND (UPPER(COALESCE(data->>'equip_loc','')) IN ('INVTYPE_WEAPON', 'INVTYPE_2HWEAPON', 'INVTYPE_WEAPONMAINHAND') OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE '%one-hand%' OR COALESCE(data->>'tooltip_lower','') LIKE '%two-hand%' OR COALESCE(data->>'tooltip_lower','') LIKE '%main hand%')))",
        Some(17) => " AND (UPPER(COALESCE(data->>'equip_loc','')) IN ('INVTYPE_WEAPON', 'INVTYPE_WEAPONOFFHAND', 'INVTYPE_SHIELD', 'INVTYPE_HOLDABLE') OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE '%off hand%' OR COALESCE(data->>'tooltip_lower','') LIKE '%off-hand%' OR COALESCE(data->>'tooltip_lower','') LIKE '%one-hand%' OR LOWER(COALESCE(data->>'subtype_label','')) = 'shield')))",
        Some(18) => " AND (UPPER(COALESCE(data->>'equip_loc','')) IN ('INVTYPE_RANGED', 'INVTYPE_RANGEDRIGHT', 'INVTYPE_THROWN', 'INVTYPE_RELIC') OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE '%ranged%' OR COALESCE(data->>'tooltip_lower','') LIKE '%thrown%' OR COALESCE(data->>'tooltip_lower','') LIKE '%relic%' OR LOWER(COALESCE(data->>'subtype_label','')) IN ('wand', 'bow', 'gun', 'crossbow', 'thrown', 'libram', 'idol', 'totem'))))",
        Some(19) => " AND (UPPER(COALESCE(data->>'equip_loc','')) = 'INVTYPE_TABARD' OR (COALESCE(data->>'equip_loc','') = '' AND (COALESCE(data->>'tooltip_lower','') LIKE 'tabard%' OR COALESCE(data->>'tooltip_lower','') LIKE '%\n tabard%')))",
        _ => "",
    }
}

fn map_item_search_row(
    r: &tokio_postgres::Row,
    q_lower: &str,
    include_item_tooltips: bool,
) -> CodexSearchHit {
    let fl: String = r.get(0);
    let id: i64 = r.get(1);
    let name: String = r.get(2);
    let icon: String = r.get(3);
    let data_text: String = r.get(5);
    let data = parse_data_json(&data_text);

    let quality = j_i64_or(&data, "quality", 1);
    let ilvl = j_i64(&data, "item_level");
    let rlvl = j_i64(&data, "req_level");
    let t_lbl = j_str(&data, "type_label");
    let st_lbl = j_str(&data, "subtype_label");
    let equip_loc = j_str(&data, "equip_loc");
    let crowdsourced = j_bool(&data, "crowdsourced");
    let lines = j_string_vec(&data, "tooltip_lines", "tooltip_json");

    let subtitle = if !st_lbl.is_empty() && st_lbl != t_lbl {
        if t_lbl.is_empty() {
            st_lbl
        } else {
            format!("{} · {}", t_lbl, st_lbl)
        }
    } else if !t_lbl.is_empty() {
        t_lbl
    } else {
        "Item".to_string()
    };
    let matched_line = if !q_lower.is_empty() && !name.to_lowercase().contains(q_lower) {
        extract_matched_tooltip_line(&lines, q_lower)
    } else {
        None
    };
    let tooltip_lines = if include_item_tooltips { lines } else { Vec::new() };
    CodexSearchHit {
        is_custom_forever: fl == "forever" && id >= 50_000,
        flavor: fl,
        kind: "item".to_string(),
        id,
        name,
        subtitle,
        zone: String::new(),
        level: ilvl,
        req_level: rlvl,
        quality,
        faction: String::new(),
        icon: normalize_wow_icon_slug(&icon),
        equip_loc,
        tooltip_lines,
        matched_line,
        market_copper: None,
        crowdsourced,
    }
}

fn map_spell_search_row(r: &tokio_postgres::Row, q_lower: &str) -> CodexSearchHit {
    let fl: String = r.get(0);
    let id: i64 = r.get(1);
    let name: String = r.get(2);
    let icon: String = r.get(3);
    let data_text: String = r.get(5);
    let data = parse_data_json(&data_text);

    let rank_text = j_str(&data, "rank_text");
    let school = j_str(&data, "school");
    let rlvl = j_i64(&data, "req_level");
    let cls_name = j_str(&data, "class_name");
    let crowdsourced = j_bool(&data, "crowdsourced");
    let lines = j_string_vec(&data, "tooltip_lines", "tooltip_json");

    let mut parts = Vec::new();
    if !cls_name.is_empty() {
        parts.push(cls_name);
    }
    if !rank_text.is_empty() {
        parts.push(rank_text);
    } else if !school.is_empty() {
        parts.push(school);
    }
    let subtitle = if parts.is_empty() {
        "Spell".to_string()
    } else {
        format!("Spell · {}", parts.join(" · "))
    };
    let matched_line = if !q_lower.is_empty() && !name.to_lowercase().contains(q_lower) {
        extract_matched_tooltip_line(&lines, q_lower)
    } else {
        None
    };
    CodexSearchHit {
        is_custom_forever: fl == "forever" && id >= 50_000,
        flavor: fl,
        kind: "spell".to_string(),
        id,
        name,
        subtitle,
        zone: String::new(),
        level: rlvl,
        req_level: rlvl,
        quality: 3,
        faction: String::new(),
        icon: normalize_wow_icon_slug(&icon),
        equip_loc: String::new(),
        tooltip_lines: Vec::new(),
        matched_line,
        market_copper: None,
        crowdsourced,
    }
}

fn map_quest_search_row(r: &tokio_postgres::Row, q_lower: &str) -> CodexSearchHit {
    let fl: String = r.get(0);
    let id: i64 = r.get(1);
    let name: String = r.get(2);
    let zone: String = r.get(4);
    let data_text: String = r.get(5);
    let data = parse_data_json(&data_text);

    let rlvl = j_i64(&data, "req_level");
    let qlvl = j_i64(&data, "quest_level");
    let races = j_f64(&data, "races");
    let fac_str = j_str(&data, "faction");
    let objectives = j_str(&data, "objectives");
    let crowdsourced = j_bool(&data, "crowdsourced");

    let faction = quest_faction_from_races_or_str(races, &fac_str);
    let lv = qlvl.max(rlvl);
    let subtitle = match (zone.is_empty(), lv > 0) {
        (false, true) => format!("{} · Lv {}", zone, lv),
        (false, false) => format!("Quest · {}", zone),
        (true, true) => format!("Quest · Lv {}", lv),
        (true, false) => "Quest".to_string(),
    };
    let matched_line = if !q_lower.is_empty()
        && !name.to_lowercase().contains(q_lower)
        && objectives.to_lowercase().contains(q_lower)
    {
        Some(objectives.chars().take(96).collect())
    } else {
        None
    };
    CodexSearchHit {
        is_custom_forever: fl == "forever" && (id >= 50_000 || is_custom_forever_zone(&zone)),
        flavor: fl,
        kind: "quest".to_string(),
        id,
        name,
        subtitle,
        zone,
        level: qlvl,
        req_level: rlvl,
        quality: 1,
        faction,
        icon: String::new(),
        equip_loc: String::new(),
        tooltip_lines: Vec::new(),
        matched_line,
        market_copper: None,
        crowdsourced,
    }
}

fn map_npc_search_row(r: &tokio_postgres::Row) -> CodexSearchHit {
    let fl: String = r.get(0);
    let id: i64 = r.get(1);
    let name: String = r.get(2);
    let zone: String = r.get(4);
    let data_text: String = r.get(5);
    let data = parse_data_json(&data_text);

    let sub = j_str(&data, "sub_name");
    let ctype = j_str(&data, "creature_type");
    let minl = j_i64(&data, "min_level");
    let maxl = j_i64(&data, "max_level");
    let rank = npc_rank_from_data(&data);
    let fac_raw = j_str(&data, "faction");
    let crowdsourced = j_bool(&data, "crowdsourced");

    let rank_s = npc_rank_label(rank);
    let mut parts = Vec::new();
    if !sub.is_empty() {
        parts.push(format!("<{}>", sub));
    }
    if !ctype.is_empty() {
        parts.push(ctype);
    }
    if rank > 0 {
        parts.push(rank_s.to_string());
    }
    let subtitle = if parts.is_empty() {
        "NPC".to_string()
    } else {
        parts.join(" · ")
    };
    CodexSearchHit {
        is_custom_forever: fl == "forever" && (id >= 190_000 || is_custom_forever_zone(&zone)),
        flavor: fl,
        kind: "npc".to_string(),
        id,
        name,
        subtitle,
        zone,
        level: maxl.max(minl),
        req_level: minl,
        quality: if rank >= 3 {
            4
        } else if rank >= 1 {
            3
        } else {
            1
        },
        faction: npc_faction_label(&fac_raw),
        icon: String::new(),
        equip_loc: String::new(),
        tooltip_lines: Vec::new(),
        matched_line: None,
        market_copper: None,
        crowdsourced,
    }
}

fn map_object_search_row(r: &tokio_postgres::Row) -> CodexSearchHit {
    let fl: String = r.get(0);
    let id: i64 = r.get(1);
    let name: String = r.get(2);
    let zone: String = r.get(4);
    let data_text: String = r.get(5);
    let data = parse_data_json(&data_text);

    let otype = {
        let s = j_str(&data, "object_type");
        if s.is_empty() {
            "object".to_string()
        } else {
            s
        }
    };
    let type_lbl = match otype.as_str() {
        "herb" => "Herb Node",
        "vein" => "Mining Vein",
        "chest" => "Chest / Container",
        _ => "World Object",
    };
    let subtitle = if zone.is_empty() {
        type_lbl.to_string()
    } else {
        format!("{} · {}", type_lbl, zone)
    };
    CodexSearchHit {
        is_custom_forever: fl == "forever" && (id >= 400_000 || is_custom_forever_zone(&zone)),
        flavor: fl,
        kind: "object".to_string(),
        id,
        name,
        subtitle,
        zone,
        level: 0,
        req_level: 0,
        quality: 2,
        faction: String::new(),
        icon: String::new(),
        equip_loc: String::new(),
        tooltip_lines: Vec::new(),
        matched_line: None,
        market_copper: None,
        crowdsourced: true,
    }
}

#[allow(dead_code)]
pub async fn query_codex_search(
    client: &Client,
    flavor: &str,
    raw_query: &str,
    kind: &str,
    zone_filter: &str,
    limit: usize,
) -> Vec<CodexSearchHit> {
    query_codex_search_with_slot(client, flavor, raw_query, kind, zone_filter, None, limit, false)
        .await
}

/// Builds a safe Postgres prefix `tsquery` (`word1:* & word2:*`) so partial-word
/// Codex queries hit the `idx_codex_entries_search_tsv` GIN index in milliseconds
/// instead of falling back to sequential `LIKE '%...%'` full-table scans.
fn build_prefix_tsquery(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .take(8)
        .map(|t| format!("{t}:*"))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" & "))
    }
}

fn map_area_search_row(r: &tokio_postgres::Row) -> CodexSearchHit {
    let fl: String = r.get(0);
    let id: i64 = r.get(1);
    let name: String = r.get(2);
    let zone: String = r.get(4);
    let data: serde_json::Value = r
        .get::<_, String>(5)
        .parse()
        .unwrap_or(serde_json::Value::Null);
    let parent_name = j_str(&data, "parent_name");
    let exploration_level = data
        .get("exploration_level")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let subtitle = if !parent_name.is_empty() {
        format!("Zone · {}", parent_name)
    } else if exploration_level > 0 {
        format!("Zone · Lv {}", exploration_level)
    } else {
        "Zone / Instance".to_string()
    };
    CodexSearchHit {
        is_custom_forever: fl == "forever" && is_custom_forever_zone(&name),
        flavor: fl,
        kind: "area".to_string(),
        id,
        name,
        subtitle,
        zone: if !parent_name.is_empty() { parent_name } else { zone },
        level: exploration_level,
        req_level: 0,
        quality: 3,
        faction: String::new(),
        icon: String::new(),
        equip_loc: String::new(),
        tooltip_lines: Vec::new(),
        matched_line: None,
        market_copper: None,
        crowdsourced: false,
    }
}

fn map_codex_entry_search_row(
    r: &tokio_postgres::Row,
    entry_type: &str,
    q_lower: &str,
    include_item_tooltips: bool,
) -> CodexSearchHit {
    match entry_type {
        "item" => map_item_search_row(r, q_lower, include_item_tooltips),
        "spell" => map_spell_search_row(r, q_lower),
        "quest" => map_quest_search_row(r, q_lower),
        "npc" => map_npc_search_row(r),
        "area" => map_area_search_row(r),
        _ => map_object_search_row(r),
    }
}

const VERIFIED_ENTRY_SQL: &str = " AND COALESCE(data->>'crowdsourced', '') IN ('true', '1')";
const VERIFIED_FTS_SQL: &str = " AND (entry_type NOT IN ('item', 'spell') OR COALESCE(data->>'crowdsourced', '') IN ('true', '1'))";

#[allow(clippy::too_many_arguments)]
pub async fn query_codex_search_with_slot(
    client: &Client,
    flavor: &str,
    raw_query: &str,
    kind: &str,
    zone_filter: &str,
    slot_filter: Option<u8>,
    limit: usize,
    include_unverified: bool,
) -> Vec<CodexSearchHit> {
    let lim = limit.clamp(1, 100);
    let q = raw_query.trim();
    let q_lower = q.trim_start_matches('#').to_lowercase();
    let clean_zone = zone_filter.trim();

    // Never run unbounded full-table browse sorts on empty search queries.
    if q_lower.is_empty() && clean_zone.is_empty() && slot_filter.is_none() {
        return Vec::new();
    }

    let exact_id = q
        .trim_start_matches('#')
        .parse::<i64>()
        .ok()
        .filter(|v| *v > 0);
    let want_all_kinds = (kind.is_empty() || kind == "all") && slot_filter.is_none();
    let all_flavors = flavor.is_empty() || flavor == "all";
    let per_kind_lim = if want_all_kinds {
        (lim / 2).max(16)
    } else {
        lim
    } as i64;
    let prefix_pat = format!("{}%", q_lower.replace('%', "").replace('_', ""));
    let ts_prefix = build_prefix_tsquery(q);
    let include_item_tooltips = !want_all_kinds;
    let slot_clause = slot_sql_filter(slot_filter);
    let target_types: Vec<&str> = if slot_filter.is_some() || kind == "item" {
        vec!["item"]
    } else if want_all_kinds {
        if clean_zone.is_empty() {
            vec!["item", "spell", "quest", "npc", "object", "area"]
        } else {
            vec!["quest", "npc", "object"]
        }
    } else {
        match kind {
            "spell" => vec!["spell"],
            "quest" => vec!["quest"],
            "npc" => vec!["npc"],
            "object" => vec!["object"],
            "area" | "zone" => vec!["area"],
            _ => vec!["item"],
        }
    };

    let mut hits: Vec<(i32, CodexSearchHit)> = Vec::new();
    let mut seen: HashSet<(String, String, i64)> = HashSet::new();

    // Fast path A: empty query with explicit slot filter (CodexUpgradeCard) or zone filter
    if q_lower.is_empty() {
        if slot_filter.is_some() {
            let verified_cond = if include_unverified {
                ""
            } else {
                VERIFIED_ENTRY_SQL
            };
            let (sql, rows) = if all_flavors {
                let s = format!(
                    "SELECT flavor, entry_id, name, icon, zone_name, data::TEXT
                     FROM codex_entries
                     WHERE entry_type = 'item'{slot_clause}{verified_cond}
                     ORDER BY ((data->>'quality')::int) DESC NULLS LAST,
                              ((data->>'item_level')::int) DESC NULLS LAST
                     LIMIT $1"
                );
                let r = client.query(s.as_str(), &[&per_kind_lim]).await.ok();
                (s, r)
            } else {
                let s = format!(
                    "SELECT flavor, entry_id, name, icon, zone_name, data::TEXT
                     FROM codex_entries
                     WHERE flavor = $1 AND entry_type = 'item'{slot_clause}{verified_cond}
                     ORDER BY ((data->>'quality')::int) DESC NULLS LAST,
                              ((data->>'item_level')::int) DESC NULLS LAST
                     LIMIT $2"
                );
                let r = client
                    .query(s.as_str(), &[&flavor, &per_kind_lim])
                    .await
                    .ok();
                (s, r)
            };
            let _ = sql;
            if let Some(rows) = rows {
                for r in rows {
                    let h = map_item_search_row(&r, &q_lower, include_item_tooltips);
                    let score = compute_hit_rank(&h, &q_lower, exact_id);
                    hits.push((score, h));
                }
            }
        } else if !clean_zone.is_empty() {
            for et in &target_types {
                let rows = if all_flavors {
                    client
                        .query(
                            "SELECT flavor, entry_id, name, icon, zone_name, data::TEXT
                             FROM codex_entries
                             WHERE entry_type = $1 AND zone_name = $2
                             ORDER BY updated_at DESC
                             LIMIT $3",
                            &[et, &clean_zone, &per_kind_lim],
                        )
                        .await
                        .ok()
                } else {
                    client
                        .query(
                            "SELECT flavor, entry_id, name, icon, zone_name, data::TEXT
                             FROM codex_entries
                             WHERE flavor = $1 AND entry_type = $2 AND zone_name = $3
                             ORDER BY updated_at DESC
                             LIMIT $4",
                            &[&flavor, et, &clean_zone, &per_kind_lim],
                        )
                        .await
                        .ok()
                };
                if let Some(rows) = rows {
                    for r in rows {
                        let h = map_codex_entry_search_row(&r, et, &q_lower, include_item_tooltips);
                        let score = compute_hit_rank(&h, &q_lower, exact_id);
                        hits.push((score, h));
                    }
                }
            }
        }
        hits.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.quality.cmp(&a.1.quality))
                .then_with(|| b.1.level.cmp(&a.1.level))
        });
        return hits.into_iter().map(|(_, h)| h).take(lim).collect();
    }

    // Fast path B: Exact numeric ID lookup via PK (flavor, entry_type, entry_id) — <1ms
    if let Some(eid) = exact_id {
        for et in &target_types {
            let slot_cond = if *et == "item" { slot_clause } else { "" };
            let rows = if all_flavors {
                let sql = format!(
                    "SELECT flavor, entry_id, name, icon, zone_name, data::TEXT
                     FROM codex_entries
                     WHERE entry_type = $1 AND entry_id = $2{slot_cond}
                     LIMIT 4"
                );
                client.query(sql.as_str(), &[et, &eid]).await.ok()
            } else {
                let sql = format!(
                    "SELECT flavor, entry_id, name, icon, zone_name, data::TEXT
                     FROM codex_entries
                     WHERE flavor = $1 AND entry_type = $2 AND entry_id = $3{slot_cond}
                     LIMIT 4"
                );
                client.query(sql.as_str(), &[&flavor, et, &eid]).await.ok()
            };
            if let Some(rows) = rows {
                for r in rows {
                    let h = map_codex_entry_search_row(&r, et, &q_lower, include_item_tooltips);
                    if seen.insert((h.flavor.clone(), h.kind.clone(), h.id)) {
                        let score = compute_hit_rank(&h, &q_lower, exact_id);
                        hits.push((score, h));
                    }
                }
            }
        }
        // Return immediately on exact numeric ID matches without running prefix/FTS scans.
        if !hits.is_empty() {
            hits.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| b.1.quality.cmp(&a.1.quality))
                    .then_with(|| b.1.level.cmp(&a.1.level))
            });
            return hits.into_iter().map(|(_, h)| h).take(lim).collect();
        }
    }

    // Fast path C: Single round-trip UNION ALL prefix B-tree Index Scan across target types.
    // Using literal `entry_type = '...'` per arm guarantees Postgres uses
    // `idx_codex_entries_type_name (flavor, entry_type, name_lower text_pattern_ops)`.
    {
        let per_arm_lim = if target_types.len() == 1 {
            (lim as i64).max(24)
        } else {
            ((lim as i64) / 2).clamp(8, 24)
        };
        let mut union_arms: Vec<String> = Vec::with_capacity(target_types.len());
        for et in &target_types {
            let slot_cond = if *et == "item" { slot_clause } else { "" };
            let verified_cond = if !include_unverified && (*et == "item" || *et == "spell") {
                VERIFIED_ENTRY_SQL
            } else {
                ""
            };
            if all_flavors {
                union_arms.push(format!(
                    "(SELECT flavor, entry_id, name, icon, zone_name, data::TEXT, entry_type
                      FROM codex_entries
                      WHERE entry_type = '{et}' AND name_lower LIKE $1{slot_cond}{verified_cond}
                      LIMIT $2)"
                ));
            } else if clean_zone.is_empty() {
                union_arms.push(format!(
                    "(SELECT flavor, entry_id, name, icon, zone_name, data::TEXT, entry_type
                      FROM codex_entries
                      WHERE flavor = $1 AND entry_type = '{et}' AND name_lower LIKE $2{slot_cond}{verified_cond}
                      LIMIT $3)"
                ));
            } else {
                union_arms.push(format!(
                    "(SELECT flavor, entry_id, name, icon, zone_name, data::TEXT, entry_type
                      FROM codex_entries
                      WHERE flavor = $1 AND entry_type = '{et}' AND zone_name = $2 AND name_lower LIKE $3{slot_cond}{verified_cond}
                      LIMIT $4)"
                ));
            }
        }
        let sql = union_arms.join(" UNION ALL ");
        let rows = if all_flavors {
            client
                .query(sql.as_str(), &[&prefix_pat, &per_arm_lim])
                .await
                .ok()
        } else if clean_zone.is_empty() {
            client
                .query(sql.as_str(), &[&flavor, &prefix_pat, &per_arm_lim])
                .await
                .ok()
        } else {
            client
                .query(
                    sql.as_str(),
                    &[&flavor, &clean_zone, &prefix_pat, &per_arm_lim],
                )
                .await
                .ok()
        };
        if let Some(rows) = rows {
            for r in rows {
                let et: String = r.get(6);
                let h = map_codex_entry_search_row(&r, &et, &q_lower, include_item_tooltips);
                if !h.crowdsourced
                    && (h.kind == "item" || h.kind == "spell")
                    && crate::wago_sync::is_dev_placeholder_name(&h.name)
                {
                    continue;
                }
                if h.kind == "area" {
                    let low = h.name.to_ascii_lowercase();
                    if low.contains("unused") || low.contains("not used") {
                        continue;
                    }
                }
                if seen.insert((h.flavor.clone(), h.kind.clone(), h.id)) {
                    let score = compute_hit_rank(&h, &q_lower, exact_id);
                    hits.push((score, h));
                }
            }
        }
    }

    // Fast path D: GIN full-text fallback ONLY when prefix scan returned too few hits
    // (never hit the 914k-row GIN index when prefix B-tree already found results).
    let fts_threshold = if lim <= 10 { 1 } else { 4 };
    if let Some(ref tsq) = ts_prefix {
        if q_lower.len() >= 2 && hits.len() < fts_threshold {
            let fts_lim = (lim as i64).max(24);
            let types_arr: Vec<String> = target_types.iter().map(|s| s.to_string()).collect();
            let slot_cond = if target_types.len() == 1 && target_types[0] == "item" {
                slot_clause
            } else {
                ""
            };
            let verified_fts = if include_unverified { "" } else { VERIFIED_FTS_SQL };
            let rows = if all_flavors {
                let sql = format!(
                    "SELECT flavor, entry_id, name, icon, zone_name, data::TEXT, entry_type
                     FROM codex_entries
                     WHERE entry_type = ANY($1)
                       AND search_tsv @@ to_tsquery('english', $2){slot_cond}{verified_fts}
                     LIMIT $3"
                );
                client.query(sql.as_str(), &[&types_arr, tsq, &fts_lim]).await.ok()
            } else if clean_zone.is_empty() {
                let sql = format!(
                    "SELECT flavor, entry_id, name, icon, zone_name, data::TEXT, entry_type
                     FROM codex_entries
                     WHERE flavor = $1 AND entry_type = ANY($2)
                       AND search_tsv @@ to_tsquery('english', $3){slot_cond}{verified_fts}
                     LIMIT $4"
                );
                client
                    .query(sql.as_str(), &[&flavor, &types_arr, tsq, &fts_lim])
                    .await
                    .ok()
            } else {
                let sql = format!(
                    "SELECT flavor, entry_id, name, icon, zone_name, data::TEXT, entry_type
                     FROM codex_entries
                     WHERE flavor = $1 AND entry_type = ANY($2) AND zone_name = $3
                       AND search_tsv @@ to_tsquery('english', $4){slot_cond}{verified_fts}
                     LIMIT $5"
                );
                client
                    .query(
                        sql.as_str(),
                        &[&flavor, &types_arr, &clean_zone, tsq, &fts_lim],
                    )
                    .await
                    .ok()
            };
            if let Some(rows) = rows {
                for r in rows {
                    let et: String = r.get(6);
                    let h = map_codex_entry_search_row(&r, &et, &q_lower, include_item_tooltips);
                    if !h.crowdsourced
                        && (h.kind == "item" || h.kind == "spell")
                        && crate::wago_sync::is_dev_placeholder_name(&h.name)
                    {
                        continue;
                    }
                    if seen.insert((h.flavor.clone(), h.kind.clone(), h.id)) {
                        let score = compute_hit_rank(&h, &q_lower, exact_id);
                        hits.push((score, h));
                    }
                }
            }
        }
    }

    hits.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.quality.cmp(&a.1.quality))
            .then_with(|| b.1.level.cmp(&a.1.level))
            .then_with(|| a.1.name.len().cmp(&b.1.name.len()))
    });
    hits.into_iter().map(|(_, h)| h).take(lim).collect()
}

fn compute_hit_rank(h: &CodexSearchHit, q_lower: &str, exact_id: Option<i64>) -> i32 {
    if exact_id == Some(h.id) {
        return 0;
    }
    let unverified_penalty =
        if !h.crowdsourced && (h.kind == "item" || h.kind == "spell") {
            10
        } else {
            0
        };
    if q_lower.is_empty() {
        let base = match h.kind.as_str() {
            "item" => 0,
            "quest" => 1,
            "npc" => 2,
            "spell" => 3,
            _ => 4,
        };
        return base + unverified_penalty;
    }
    let nl = h.name.to_lowercase();
    let base = if nl == q_lower {
        1
    } else if nl.starts_with(q_lower) {
        2
    } else if nl.contains(q_lower) {
        3
    } else {
        4
    };
    base + unverified_penalty
}

// ============================================================================
// Entity Reference Loaders, Comments, Wilson CI, Chains, Recipes & Revisions
// ============================================================================

async fn load_quest_ref(client: &Client, flavor: &str, qid: i64) -> Option<CodexQuestRef> {
    if qid <= 0 {
        return None;
    }
    let row = client
        .query_opt(
            "SELECT entry_id, name, zone_name, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'quest' AND entry_id = $2",
            &[&flavor, &qid],
        )
        .await
        .ok()
        .flatten();
    if let Some(r) = row {
        let data = parse_data_json(&r.get::<_, String>(3));
        let races = j_f64(&data, "races");
        let fac = j_str(&data, "faction");
        Some(CodexQuestRef {
            id: r.get(0),
            name: r.get(1),
            req_level: j_i64(&data, "req_level"),
            quest_level: j_i64(&data, "quest_level"),
            zone_name: r.get(2),
            faction: quest_faction_from_races_or_str(races, &fac),
        })
    } else {
        Some(CodexQuestRef {
            id: qid,
            name: format!("Quest #{}", qid),
            req_level: 0,
            quest_level: 0,
            zone_name: String::new(),
            faction: "Both".to_string(),
        })
    }
}

async fn load_npc_ref(client: &Client, flavor: &str, nid: i64) -> Option<CodexNpcRef> {
    if nid <= 0 {
        return None;
    }
    let row = client
        .query_opt(
            "SELECT entry_id, name, zone_name, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'npc' AND entry_id = $2",
            &[&flavor, &nid],
        )
        .await
        .ok()
        .flatten();
    if let Some(r) = row {
        let data = parse_data_json(&r.get::<_, String>(3));
        let fac = j_str(&data, "faction");
        Some(CodexNpcRef {
            id: r.get(0),
            name: r.get(1),
            sub_name: j_str(&data, "sub_name"),
            zone_name: r.get(2),
            min_level: j_i64(&data, "min_level"),
            max_level: j_i64(&data, "max_level"),
            rank: npc_rank_from_data(&data),
            faction: npc_faction_label(&fac),
            x: j_f64(&data, "x"),
            y: j_f64(&data, "y"),
        })
    } else {
        Some(CodexNpcRef {
            id: nid,
            name: format!("NPC #{}", nid),
            sub_name: String::new(),
            zone_name: String::new(),
            min_level: 0,
            max_level: 0,
            rank: 0,
            faction: "Neutral / Friendly".to_string(),
            x: 0.0,
            y: 0.0,
        })
    }
}

async fn load_object_ref(client: &Client, flavor: &str, oid: i64) -> Option<CodexObjectRef> {
    if oid <= 0 {
        return None;
    }
    let row = client
        .query_opt(
            "SELECT entry_id, name, zone_name, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'object' AND entry_id = $2",
            &[&flavor, &oid],
        )
        .await
        .ok()
        .flatten();
    if let Some(r) = row {
        let data = parse_data_json(&r.get::<_, String>(3));
        let otype = {
            let s = j_str(&data, "object_type");
            if s.is_empty() {
                "object".to_string()
            } else {
                s
            }
        };
        Some(CodexObjectRef {
            id: r.get(0),
            name: r.get(1),
            object_type: otype,
            zone_name: r.get(2),
            x: j_f64(&data, "x"),
            y: j_f64(&data, "y"),
        })
    } else {
        Some(CodexObjectRef {
            id: oid,
            name: format!("Object #{}", oid),
            object_type: "object".to_string(),
            zone_name: String::new(),
            x: 0.0,
            y: 0.0,
        })
    }
}

async fn load_item_ref(client: &Client, flavor: &str, iid: i64) -> Option<CodexItemRef> {
    if iid <= 0 {
        return None;
    }
    let row = client
        .query_opt(
            "SELECT entry_id, name, icon, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'item' AND entry_id = $2",
            &[&flavor, &iid],
        )
        .await
        .ok()
        .flatten();
    if let Some(r) = row {
        let raw_icon: String = r.get(2);
        let data = parse_data_json(&r.get::<_, String>(3));
        let t_lbl = j_str(&data, "type_label");
        Some(CodexItemRef {
            id: r.get(0),
            name: r.get(1),
            quality: j_i64_or(&data, "quality", 1),
            item_level: j_i64(&data, "item_level"),
            req_level: j_i64(&data, "req_level"),
            type_label: if t_lbl.is_empty() {
                "Item".to_string()
            } else {
                t_lbl
            },
            subtype_label: j_str(&data, "subtype_label"),
            icon: normalize_wow_icon_slug(&raw_icon),
        })
    } else {
        Some(CodexItemRef {
            id: iid,
            name: format!("Item #{}", iid),
            quality: 1,
            item_level: 0,
            req_level: 0,
            type_label: "Item".to_string(),
            subtype_label: String::new(),
            icon: String::new(),
        })
    }
}

pub async fn query_entity_comments(
    client: &Client,
    flavor: &str,
    entity_kind: &str,
    entity_id: i64,
) -> Vec<CodexComment> {
    query_entity_comments_for_viewer(client, flavor, entity_kind, entity_id, None).await
}

pub async fn query_entity_comments_for_viewer(
    client: &Client,
    flavor: &str,
    entity_kind: &str,
    entity_id: i64,
    viewer_user_id: Option<i64>,
) -> Vec<CodexComment> {
    let v_uid = viewer_user_id.unwrap_or(-1);
    let rows = match client
        .query(
            "SELECT c.id, c.flavor, c.entity_kind, c.entity_id, c.parent_id,
                    c.author_user_id, c.author_battletag, c.body,
                    COALESCE(c.patch_tag, ''), c.is_deleted,
                    c.created_at, COALESCE(c.updated_at, 0),
                    COALESCE((SELECT SUM(v.vote)::BIGINT FROM codex_comment_votes v WHERE v.comment_id = c.id), 0::BIGINT),
                    COALESCE((SELECT v.vote FROM codex_comment_votes v WHERE v.comment_id = c.id AND v.user_id = $4), 0::SMALLINT)
             FROM codex_comments c
             WHERE c.flavor = $1 AND c.entity_kind = $2 AND c.entity_id = $3
             ORDER BY c.created_at ASC, c.id ASC
             LIMIT 300",
            &[&flavor, &entity_kind, &entity_id, &v_uid],
        )
        .await
    {
        Ok(rs) => rs,
        Err(_) => return Vec::new(),
    };

    rows.into_iter()
        .map(|r| {
            let fl: String = r.get(1);
            let raw_author: String = r.get(6);
            let raw_body: String = r.get(7);
            let raw_patch: String = r.get(8);
            let is_del: bool = r.get(9);
            let handle = if is_del {
                "[deleted]".to_string()
            } else {
                public_author_handle(&raw_author)
            };
            let patch_tag = if raw_patch.trim().is_empty() {
                default_patch_for_flavor(&fl).to_string()
            } else {
                raw_patch
            };
            CodexComment {
                id: r.get(0),
                flavor: fl,
                entity_kind: r.get(2),
                entity_id: r.get(3),
                parent_id: r.get(4),
                author_user_id: if is_del { 0 } else { r.get(5) },
                author_name: handle.clone(),
                author_battletag: handle,
                body: if is_del {
                    "[Comment deleted by author]".to_string()
                } else {
                    raw_body
                },
                patch_tag,
                score: r.get(12),
                viewer_vote: r.get::<_, i16>(13) as i64,
                is_deleted: is_del,
                created_at: r.get(10),
                updated_at: r.get(11),
            }
        })
        .collect()
}

async fn populate_viewer_votes(
    client: &Client,
    comments: &mut [CodexComment],
    viewer_uid: Option<i64>,
) {
    let Some(uid) = viewer_uid else { return };
    if comments.is_empty() {
        return;
    }
    let cids: Vec<i64> = comments.iter().map(|c| c.id).collect();
    let mut vote_map: HashMap<i64, i64> = HashMap::new();
    if let Ok(rows) = client
        .query(
            "SELECT comment_id, vote FROM codex_comment_votes WHERE user_id = $1 AND comment_id = ANY($2)",
            &[&uid, &cids],
        )
        .await
    {
        for r in rows {
            vote_map.insert(r.get::<_, i64>(0), r.get::<_, i16>(1) as i64);
        }
    }
    for c in comments.iter_mut() {
        if let Some(&v) = vote_map.get(&c.id) {
            c.viewer_vote = v;
        }
    }
}

/// Wilson 95% score interval for a binomial drop rate `successes / trials`.
/// Returns `(pct, ci_low_pct, ci_high_pct, confidence_label)`.
pub fn wilson_drop_ci_95(
    successes: i64,
    trials: i64,
) -> (Option<f64>, Option<f64>, Option<f64>, String) {
    if trials <= 0 || successes < 0 {
        return (None, None, None, "Unverified".to_string());
    }
    let n = trials as f64;
    let k = (successes.min(trials)) as f64;
    let p = k / n;
    let z = 1.96_f64;
    let z2 = z * z;
    let denom = 1.0 + z2 / n;
    let center = (p + z2 / (2.0 * n)) / denom;
    let half = (z * ((p * (1.0 - p) + z2 / (4.0 * n)) / n).sqrt()) / denom;
    let lo = ((center - half).max(0.0) * 1000.0).round() / 10.0;
    let hi = ((center + half).min(1.0) * 1000.0).round() / 10.0;
    let pct = (p * 1000.0).round().min(1000.0) / 10.0;
    let label = if trials >= 200 {
        "Verified"
    } else if trials >= 50 {
        "High"
    } else if trials >= 15 {
        "Moderate"
    } else {
        "Low"
    };
    (Some(pct), Some(lo), Some(hi), label.to_string())
}

/// Computes the effective drop rate & confidence interval.
/// Quest-only items (`item_class == 12` or `is_quest_only_flag != 0` or exclusively dropped on-quest)
/// use `quest_drop_count / quest_samples` when on-quest samples exist so non-quest kills do not dilute them.
pub fn compute_drop_stats(
    item_class: i64,
    drop_count: i64,
    total_samples: i64,
    quest_drop_count: i64,
    quest_samples: i64,
    is_quest_only_flag: i64,
) -> (bool, Option<f64>, Option<f64>, Option<f64>, String) {
    let is_quest_only = item_class == 12
        || is_quest_only_flag != 0
        || (quest_drop_count > 0 && drop_count == quest_drop_count && quest_samples > 0);
    if is_quest_only && quest_drop_count > 0 && quest_samples > 0 {
        let (pct, lo, hi, lbl) = wilson_drop_ci_95(quest_drop_count, quest_samples);
        (true, pct, lo, hi, lbl)
    } else {
        let (pct, lo, hi, lbl) = wilson_drop_ci_95(drop_count, total_samples);
        (is_quest_only, pct, lo, hi, lbl)
    }
}

async fn load_quest_chain_step(
    client: &Client,
    flavor: &str,
    quest_id: i64,
    is_current: bool,
) -> Option<CodexQuestChainStep> {
    let row = client
        .query_opt(
            "SELECT name, zone_name, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'quest' AND entry_id = $2",
            &[&flavor, &quest_id],
        )
        .await
        .ok()
        .flatten()?;
    let data = parse_data_json(&row.get::<_, String>(2));
    let reward_ids: Vec<i64> = client
        .query(
            "SELECT to_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'quest' AND from_id = $2
               AND rel IN ('rewards', 'reward_choice') AND to_type = 'item'
             LIMIT 6",
            &[&flavor, &quest_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get::<_, i64>(0)).collect())
        .unwrap_or_default();
    let mut reward_items = Vec::with_capacity(reward_ids.len());
    for id in reward_ids {
        if let Some(it) = load_item_ref(client, flavor, id).await {
            reward_items.push(it);
        }
    }
    Some(CodexQuestChainStep {
        id: quest_id,
        name: row.get(0),
        req_level: j_i64(&data, "req_level"),
        quest_level: j_i64(&data, "quest_level"),
        zone_name: row.get(1),
        xp_reward: j_i64(&data, "xp_reward"),
        money_copper: j_i64(&data, "money_copper"),
        is_current,
        reward_items,
    })
}

async fn build_quest_chain(
    client: &Client,
    flavor: &str,
    current_quest_id: i64,
) -> (Vec<CodexQuestChainStep>, i64, i64) {
    let mut visited = HashSet::new();
    visited.insert(current_quest_id);

    // Walk backward via pre_quests (up to 8 hops)
    let mut back_ids: Vec<i64> = Vec::new();
    let mut cursor = current_quest_id;
    for _ in 0..8 {
        let data_opt: Option<String> = client
            .query_opt(
                "SELECT data::TEXT FROM codex_entries WHERE flavor = $1 AND entry_type = 'quest' AND entry_id = $2",
                &[&flavor, &cursor],
            )
            .await
            .ok()
            .flatten()
            .map(|r| r.get(0));
        let pre_ids = data_opt
            .as_deref()
            .map(parse_data_json)
            .map(|d| j_i64_vec(&d, "pre_quests", "pre_quests_json"))
            .unwrap_or_default();
        let Some(prev_id) = pre_ids
            .into_iter()
            .find(|id| *id > 0 && !visited.contains(id))
        else {
            break;
        };
        let exists = client
            .query_one(
                "SELECT EXISTS(SELECT 1 FROM codex_entries WHERE flavor = $1 AND entry_type = 'quest' AND entry_id = $2)",
                &[&flavor, &prev_id],
            )
            .await
            .ok()
            .map(|r| r.get::<_, bool>(0))
            .unwrap_or(false);
        if !exists {
            break;
        }
        visited.insert(prev_id);
        back_ids.push(prev_id);
        cursor = prev_id;
    }
    back_ids.reverse();

    // Walk forward via next_quest_id (up to 8 hops)
    let mut fwd_ids: Vec<i64> = Vec::new();
    let mut cursor = current_quest_id;
    for _ in 0..8 {
        let next_id: Option<i64> = client
            .query_opt(
                "SELECT COALESCE((data->>'next_quest_id')::bigint, 0)
                 FROM codex_entries
                 WHERE flavor = $1 AND entry_type = 'quest' AND entry_id = $2",
                &[&flavor, &cursor],
            )
            .await
            .ok()
            .flatten()
            .map(|r| r.get::<_, i64>(0))
            .filter(|id| *id > 0);
        let Some(nid) = next_id else {
            break;
        };
        if visited.contains(&nid) {
            break;
        }
        let exists = client
            .query_one(
                "SELECT EXISTS(SELECT 1 FROM codex_entries WHERE flavor = $1 AND entry_type = 'quest' AND entry_id = $2)",
                &[&flavor, &nid],
            )
            .await
            .ok()
            .map(|r| r.get::<_, bool>(0))
            .unwrap_or(false);
        if !exists {
            break;
        }
        visited.insert(nid);
        fwd_ids.push(nid);
        cursor = nid;
    }

    if back_ids.is_empty() && fwd_ids.is_empty() {
        return (Vec::new(), 0, 0);
    }

    let mut ordered_ids = Vec::with_capacity(back_ids.len() + 1 + fwd_ids.len());
    ordered_ids.extend(back_ids);
    ordered_ids.push(current_quest_id);
    ordered_ids.extend(fwd_ids);

    let mut chain = Vec::with_capacity(ordered_ids.len());
    let mut total_xp = 0i64;
    let mut total_copper = 0i64;
    for qid in ordered_ids {
        if let Some(step) =
            load_quest_chain_step(client, flavor, qid, qid == current_quest_id).await
        {
            total_xp += step.xp_reward.max(0);
            total_copper += step.money_copper.max(0);
            chain.push(step);
        }
    }
    (chain, total_xp, total_copper)
}

async fn load_recipe_summary(
    client: &Client,
    include_market: bool,
    flavor: &str,
    spell_id: i64,
    name: String,
    profession: String,
    output_item_id: i64,
    output_count: i64,
) -> CodexRecipeSummary {
    let out_item = load_item_ref(client, flavor, output_item_id).await;
    let mut reagents = Vec::new();
    let mut reagent_ids = vec![output_item_id];

    if let Ok(rows) = client
        .query(
            "SELECT e.to_id, COALESCE(i.name, 'Item #' || e.to_id),
                    COALESCE((i.data->>'quality')::bigint, 1),
                    COALESCE(i.icon, ''), e.count
             FROM codex_edges e
             LEFT JOIN codex_entries i
               ON i.flavor = e.flavor AND i.entry_type = 'item' AND i.entry_id = e.to_id
             WHERE e.flavor = $1 AND e.from_type = 'spell' AND e.from_id = $2
               AND e.rel = 'reagent' AND e.to_type = 'item'
             ORDER BY e.count DESC",
            &[&flavor, &spell_id],
        )
        .await
    {
        for r in rows {
            let iid: i64 = r.get(0);
            reagent_ids.push(iid);
            reagents.push(CodexRecipeReagent {
                item_id: iid,
                name: r.get(1),
                quality: r.get(2),
                icon: normalize_wow_icon_slug(&r.get::<_, String>(3)),
                count: r.get(4),
                unit_copper: None,
            });
        }
    }

    let prices = if include_market {
        lookup_latest_market_prices(client, flavor, &reagent_ids).await
    } else {
        HashMap::new()
    };

    let output_market_copper = prices.get(&output_item_id).copied();
    let mut total_cost = 0i64;
    let mut all_priced = !reagents.is_empty();
    for rg in reagents.iter_mut() {
        if let Some(&u) = prices.get(&rg.item_id) {
            rg.unit_copper = Some(u);
            total_cost += u * rg.count.max(1);
        } else {
            all_priced = false;
        }
    }
    let craft_cost_copper = if all_priced && total_cost > 0 {
        Some(total_cost)
    } else {
        None
    };
    let profit_copper = match (output_market_copper, craft_cost_copper) {
        (Some(out_p), Some(cost)) => Some(out_p * output_count.max(1) - cost),
        _ => None,
    };

    CodexRecipeSummary {
        spell_id,
        name,
        profession,
        output_item_id,
        output_name: out_item
            .as_ref()
            .map(|i| i.name.clone())
            .unwrap_or_else(|| format!("Item #{}", output_item_id)),
        output_quality: out_item.as_ref().map(|i| i.quality).unwrap_or(1),
        output_icon: out_item.as_ref().map(|i| i.icon.clone()).unwrap_or_default(),
        output_count: output_count.max(1),
        output_market_copper,
        craft_cost_copper,
        profit_copper,
        reagents,
    }
}

async fn query_item_recipes(
    client: &Client,
    flavor: &str,
    item_id: i64,
) -> (Vec<CodexRecipeSummary>, Vec<CodexRecipeSummary>) {
    let (mut crafted_by, mut reagent_for) =
        query_item_recipes_for_flavor(client, flavor, item_id).await;
    // Fallback: for non-custom WoW Forever items (< 50,000), inherit Classic Era DB2 recipes
    // when Forever-specific crowdsourced recipe observations haven't been logged yet.
    if flavor == "forever" && item_id < 50_000 && (crafted_by.is_empty() || reagent_for.is_empty()) {
        let (era_crafted, era_reagent) =
            query_item_recipes_for_flavor(client, "classic_era", item_id).await;
        if crafted_by.is_empty() && !era_crafted.is_empty() {
            crafted_by = era_crafted;
        }
        if reagent_for.is_empty() && !era_reagent.is_empty() {
            reagent_for = era_reagent;
        }
    }
    (crafted_by, reagent_for)
}

async fn query_item_recipes_for_flavor(
    client: &Client,
    flavor: &str,
    item_id: i64,
) -> (Vec<CodexRecipeSummary>, Vec<CodexRecipeSummary>) {
    let mut crafted_by = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT e.from_id,
                    COALESCE(NULLIF(e.meta->>'name', ''), sp.name, 'Recipe #' || e.from_id),
                    COALESCE(e.meta->>'profession', ''),
                    e.to_id,
                    GREATEST(e.count, 1)
             FROM codex_edges e
             LEFT JOIN codex_entries sp
               ON sp.flavor = e.flavor AND sp.entry_type = 'spell' AND sp.entry_id = e.from_id
             WHERE e.flavor = $1 AND e.from_type = 'spell' AND e.rel = 'creates'
               AND e.to_type = 'item' AND e.to_id = $2
             LIMIT 12",
            &[&flavor, &item_id],
        )
        .await
    {
        for r in rows {
            crafted_by.push(
                load_recipe_summary(
                    client,
                    true,
                    flavor,
                    r.get(0),
                    r.get(1),
                    r.get(2),
                    r.get(3),
                    r.get(4),
                )
                .await,
            );
        }
    }

    let mut reagent_for = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT cr.from_id,
                    COALESCE(NULLIF(cr.meta->>'name', ''), sp.name, 'Recipe #' || cr.from_id),
                    COALESCE(cr.meta->>'profession', ''),
                    cr.to_id,
                    GREATEST(cr.count, 1)
             FROM codex_edges rg
             JOIN codex_edges cr
               ON cr.flavor = rg.flavor
              AND cr.from_type = 'spell'
              AND cr.from_id = rg.from_id
              AND cr.rel = 'creates'
              AND cr.to_type = 'item'
             LEFT JOIN codex_entries sp
               ON sp.flavor = cr.flavor AND sp.entry_type = 'spell' AND sp.entry_id = cr.from_id
             WHERE rg.flavor = $1 AND rg.from_type = 'spell' AND rg.rel = 'reagent'
               AND rg.to_type = 'item' AND rg.to_id = $2
             LIMIT 20",
            &[&flavor, &item_id],
        )
        .await
    {
        for r in rows {
            reagent_for.push(
                load_recipe_summary(
                    client,
                    true,
                    flavor,
                    r.get(0),
                    r.get(1),
                    r.get(2),
                    r.get(3),
                    r.get(4),
                )
                .await,
            );
        }
    }

    (crafted_by, reagent_for)
}

fn default_patch_tag_for_flavor(flavor: &str) -> &'static str {
    match flavor {
        "forever" => "1.60",
        "classic_era" => "1.15",
        "classic_anniversary" => "2.5",
        "classic" => "5.5",
        "retail" => "11.x",
        _ => "unknown",
    }
}

async fn record_item_revision_if_changed_generic<C: GenericClient>(
    conn: &C,
    flavor: &str,
    item_id: i64,
    explicit_patch_tag: Option<&str>,
    observed_at: i64,
) {
    let cur = conn
        .query_opt(
            "SELECT name, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'item' AND entry_id = $2",
            &[&flavor, &item_id],
        )
        .await
        .ok()
        .flatten();
    let Some(row) = cur else { return };
    let name: String = row.get(0);
    let data = parse_data_json(&row.get::<_, String>(1));
    let quality = j_i64_or(&data, "quality", 1);
    let ilvl = j_i64(&data, "item_level");
    let rlvl = j_i64(&data, "req_level");
    let sell = j_i64(&data, "sell_copper");
    let lines = j_string_vec(&data, "tooltip_lines", "tooltip_json");
    let tooltip_json = serde_json::to_string(&lines).unwrap_or_else(|_| "[]".into());

    let mut hasher = Sha256::new();
    hasher.update(format!("{name}|{quality}|{ilvl}|{rlvl}|{sell}|{tooltip_json}").as_bytes());
    let content_hash = format!("{:x}", hasher.finalize());

    let prev = conn
        .query_opt(
            "SELECT version_num, content_hash, name, quality, item_level, req_level, sell_copper, tooltip::TEXT
             FROM codex_item_revisions
             WHERE flavor = $1 AND item_id = $2
             ORDER BY version_num DESC
             LIMIT 1",
            &[&flavor, &item_id],
        )
        .await
        .ok()
        .flatten();

    let (version_num, changed_fields): (i32, Vec<&'static str>) = match prev {
        Some(r) => {
            let prev_hash: String = r.get(1);
            if prev_hash == content_hash {
                return;
            }
            let p_ver: i32 = r.get(0);
            let p_name: String = r.get(2);
            let p_qual = r.get::<_, i32>(3) as i64;
            let p_ilvl = r.get::<_, i32>(4) as i64;
            let p_rlvl = r.get::<_, i32>(5) as i64;
            let p_sell: i64 = r.get(6);
            let p_tip_raw: String = r.get(7);
            let p_tip_lines: Vec<String> = serde_json::from_str(&p_tip_raw).unwrap_or_default();
            let p_tip_norm = serde_json::to_string(&p_tip_lines).unwrap_or_else(|_| "[]".into());
            let mut ch = Vec::new();
            if p_name != name {
                ch.push("name");
            }
            if p_qual != quality {
                ch.push("quality");
            }
            if p_ilvl != ilvl {
                ch.push("itemLevel");
            }
            if p_rlvl != rlvl {
                ch.push("reqLevel");
            }
            if p_sell != sell {
                ch.push("sellPrice");
            }
            if p_tip_norm != tooltip_json {
                ch.push("tooltip");
            }
            (p_ver + 1, ch)
        }
        None => (1, vec!["initial"]),
    };

    let patch_tag = explicit_patch_tag
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_patch_tag_for_flavor(flavor));
    let changed_json = serde_json::to_string(&changed_fields).unwrap_or_else(|_| "[]".into());
    let q_i32 = quality as i32;
    let ilvl_i32 = ilvl as i32;
    let rlvl_i32 = rlvl as i32;

    let _ = conn
        .execute(
            "INSERT INTO codex_item_revisions (
                flavor, item_id, version_num, patch_tag, content_hash,
                name, quality, item_level, req_level, sell_copper,
                tooltip, changed_fields, observed_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11::text::jsonb, $12::text::jsonb, $13)
             ON CONFLICT (flavor, item_id, content_hash) DO NOTHING",
            &[
                &flavor,
                &item_id,
                &version_num,
                &patch_tag,
                &content_hash,
                &name,
                &q_i32,
                &ilvl_i32,
                &rlvl_i32,
                &sell,
                &tooltip_json,
                &changed_json,
                &observed_at,
            ],
        )
        .await;
}

#[allow(dead_code)]
pub async fn record_item_revision_if_changed(
    client: &Client,
    flavor: &str,
    item_id: i64,
    explicit_patch_tag: Option<&str>,
    observed_at: i64,
) {
    record_item_revision_if_changed_generic(client, flavor, item_id, explicit_patch_tag, observed_at)
        .await;
}

/// Batched revision tracker used by `wago_sync` (2 reads + 1 batched insert per 100 items).
pub async fn record_item_revisions_batch(
    client: &Client,
    flavor: &str,
    item_ids: &[i64],
    explicit_patch_tag: Option<&str>,
    observed_at: i64,
) {
    if item_ids.is_empty() {
        return;
    }
    let Ok(cur_rows) = client
        .query(
            "SELECT entry_id, name, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'item' AND entry_id = ANY($2)",
            &[&flavor, &item_ids],
        )
        .await
    else {
        return;
    };
    if cur_rows.is_empty() {
        return;
    }

    let mut prev_map: HashMap<i64, (i32, String, String, i64, i64, i64, i64, String)> =
        HashMap::new();
    if let Ok(prev_rows) = client
        .query(
            "SELECT DISTINCT ON (item_id)
                    item_id, version_num, content_hash, name, quality, item_level, req_level,
                    sell_copper, tooltip::TEXT
             FROM codex_item_revisions
             WHERE flavor = $1 AND item_id = ANY($2)
             ORDER BY item_id, version_num DESC",
            &[&flavor, &item_ids],
        )
        .await
    {
        for r in prev_rows {
            let iid: i64 = r.get(0);
            let p_tip_raw: String = r.get(8);
            let p_tip_lines: Vec<String> = serde_json::from_str(&p_tip_raw).unwrap_or_default();
            let p_tip_norm = serde_json::to_string(&p_tip_lines).unwrap_or_else(|_| "[]".into());
            prev_map.insert(
                iid,
                (
                    r.get::<_, i32>(1),
                    r.get::<_, String>(2),
                    r.get::<_, String>(3),
                    r.get::<_, i32>(4) as i64,
                    r.get::<_, i32>(5) as i64,
                    r.get::<_, i32>(6) as i64,
                    r.get::<_, i64>(7),
                    p_tip_norm,
                ),
            );
        }
    }

    let patch_tag = explicit_patch_tag
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_patch_tag_for_flavor(flavor));

    struct RevInsert {
        item_id: i64,
        version_num: i32,
        content_hash: String,
        name: String,
        quality: i32,
        item_level: i32,
        req_level: i32,
        sell_copper: i64,
        tooltip_json: String,
        changed_json: String,
    }
    let mut inserts: Vec<RevInsert> = Vec::new();

    for r in cur_rows {
        let item_id: i64 = r.get(0);
        let name: String = r.get(1);
        let data = parse_data_json(&r.get::<_, String>(2));
        let quality = j_i64_or(&data, "quality", 1);
        let ilvl = j_i64(&data, "item_level");
        let rlvl = j_i64(&data, "req_level");
        let sell = j_i64(&data, "sell_copper");
        let lines = j_string_vec(&data, "tooltip_lines", "tooltip_json");
        let tooltip_json = serde_json::to_string(&lines).unwrap_or_else(|_| "[]".into());

        let mut hasher = Sha256::new();
        hasher.update(format!("{name}|{quality}|{ilvl}|{rlvl}|{sell}|{tooltip_json}").as_bytes());
        let content_hash = format!("{:x}", hasher.finalize());

        let (version_num, changed_fields): (i32, Vec<&'static str>) = match prev_map.get(&item_id) {
            Some((_, prev_hash, ..)) if prev_hash == &content_hash => continue,
            Some((p_ver, _, p_name, p_qual, p_ilvl, p_rlvl, p_sell, p_tip)) => {
                let mut ch = Vec::new();
                if p_name != &name {
                    ch.push("name");
                }
                if *p_qual != quality {
                    ch.push("quality");
                }
                if *p_ilvl != ilvl {
                    ch.push("itemLevel");
                }
                if *p_rlvl != rlvl {
                    ch.push("reqLevel");
                }
                if *p_sell != sell {
                    ch.push("sellPrice");
                }
                if p_tip != &tooltip_json {
                    ch.push("tooltip");
                }
                (p_ver + 1, ch)
            }
            None => (1, vec!["initial"]),
        };
        let changed_json = serde_json::to_string(&changed_fields).unwrap_or_else(|_| "[]".into());
        inserts.push(RevInsert {
            item_id,
            version_num,
            content_hash,
            name,
            quality: quality as i32,
            item_level: ilvl as i32,
            req_level: rlvl as i32,
            sell_copper: sell,
            tooltip_json,
            changed_json,
        });
    }

    if inserts.is_empty() {
        return;
    }

    let mut sql = String::from(
        "INSERT INTO codex_item_revisions (
            flavor, item_id, version_num, patch_tag, content_hash,
            name, quality, item_level, req_level, sell_copper,
            tooltip, changed_fields, observed_at
         ) VALUES ",
    );
    let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(3 + inserts.len() * 10);
    params.push(&flavor);
    params.push(&patch_tag);
    params.push(&observed_at);
    for (i, ins) in inserts.iter().enumerate() {
        if i > 0 {
            sql.push(',');
        }
        let b = 4 + i * 10;
        sql.push_str(&format!(
            "($1,${},${},$2,${},${},${},${},${},${},${}::text::jsonb,${}::text::jsonb,$3)",
            b,
            b + 1,
            b + 2,
            b + 3,
            b + 4,
            b + 5,
            b + 6,
            b + 7,
            b + 8,
            b + 9
        ));
        params.push(&ins.item_id);
        params.push(&ins.version_num);
        params.push(&ins.content_hash);
        params.push(&ins.name);
        params.push(&ins.quality);
        params.push(&ins.item_level);
        params.push(&ins.req_level);
        params.push(&ins.sell_copper);
        params.push(&ins.tooltip_json);
        params.push(&ins.changed_json);
    }
    sql.push_str(" ON CONFLICT (flavor, item_id, content_hash) DO NOTHING");
    let _ = client.execute(sql.as_str(), &params).await;
}

async fn query_item_revisions(
    client: &Client,
    flavor: &str,
    item_id: i64,
) -> Vec<CodexItemRevision> {
    client
        .query(
            "SELECT version_num, patch_tag, name, quality, item_level, req_level,
                    sell_copper, tooltip::TEXT, changed_fields::TEXT, observed_at
             FROM codex_item_revisions
             WHERE flavor = $1 AND item_id = $2
             ORDER BY version_num DESC
             LIMIT 20",
            &[&flavor, &item_id],
        )
        .await
        .ok()
        .map(|rs| {
            rs.into_iter()
                .map(|r| {
                    let tip_json: String = r.get(7);
                    let ch_json: String = r.get(8);
                    CodexItemRevision {
                        version_num: r.get::<_, i32>(0) as i64,
                        patch_tag: r.get(1),
                        name: r.get(2),
                        quality: r.get::<_, i32>(3) as i64,
                        item_level: r.get::<_, i32>(4) as i64,
                        req_level: r.get::<_, i32>(5) as i64,
                        sell_copper: r.get(6),
                        tooltip_lines: serde_json::from_str(&tip_json).unwrap_or_default(),
                        changed_fields: serde_json::from_str(&ch_json).unwrap_or_default(),
                        observed_at: r.get(9),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

// ============================================================================
// Entity Detail Queries
// ============================================================================

pub async fn query_item_detail(
    client: &Client,
    flavor: &str,
    item_id: i64,
) -> Option<CodexItemDetail> {
    let row = client
        .query_opt(
            "SELECT name, icon, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'item' AND entry_id = $2",
            &[&flavor, &item_id],
        )
        .await
        .ok()
        .flatten()?;

    let name: String = row.get(0);
    let raw_icon: String = row.get(1);
    let data = parse_data_json(&row.get::<_, String>(2));

    let quality = j_i64_or(&data, "quality", 1);
    let item_level = j_i64(&data, "item_level");
    let req_level = j_i64(&data, "req_level");
    let item_class = j_i64(&data, "item_class");
    let item_subclass = j_i64(&data, "item_subclass");
    let (def_t, def_st) = item_class_labels(item_class, item_subclass);
    let type_label = {
        let s = j_str(&data, "type_label");
        if s.is_empty() && item_class > 0 {
            def_t.to_string()
        } else {
            s
        }
    };
    let subtype_label = {
        let s = j_str(&data, "subtype_label");
        if s.is_empty() && item_class > 0 {
            def_st.to_string()
        } else {
            s
        }
    };
    let equip_loc = j_str(&data, "equip_loc");
    let sell_copper = j_i64(&data, "sell_copper");
    let start_quest_id = j_i64(&data, "start_quest_id");
    let crowdsourced = j_bool(&data, "crowdsourced");
    let sample_count = j_i64_or(&data, "sample_count", 1);
    let tooltip_lines = j_string_vec(&data, "tooltip_lines", "tooltip_json");

    let resolved_start_qid = if start_quest_id > 0 {
        start_quest_id
    } else {
        client
            .query_opt(
                "SELECT to_id FROM codex_edges
                 WHERE flavor = $1 AND from_type = 'item' AND from_id = $2
                   AND rel = 'starts' AND to_type = 'quest'
                 LIMIT 1",
                &[&flavor, &item_id],
            )
            .await
            .ok()
            .flatten()
            .map(|r| r.get::<_, i64>(0))
            .unwrap_or(0)
    };
    let starts_quest = if resolved_start_qid > 0 {
        load_quest_ref(client, flavor, resolved_start_qid).await
    } else {
        None
    };

    // Bidirectional lookup: quests rewarding this item
    let reward_qids: Vec<i64> = client
        .query(
            "SELECT DISTINCT from_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'quest'
               AND rel IN ('rewards', 'reward_choice')
               AND to_type = 'item' AND to_id = $2
             LIMIT 25",
            &[&flavor, &item_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get::<_, i64>(0)).collect())
        .unwrap_or_default();
    let mut reward_from_quests = Vec::with_capacity(reward_qids.len());
    for qid in reward_qids {
        if let Some(qr) = load_quest_ref(client, flavor, qid).await {
            reward_from_quests.push(qr);
        }
    }

    // Bidirectional lookup: quests requiring this item
    let mut obj_qids: Vec<i64> = client
        .query(
            "SELECT DISTINCT from_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'quest' AND rel = 'requires'
               AND to_type = 'item' AND to_id = $2
             LIMIT 25",
            &[&flavor, &item_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get::<_, i64>(0)).collect())
        .unwrap_or_default();
    let item_name_trimmed = name.trim();
    if obj_qids.len() < 25 && item_name_trimmed.len() >= 5 {
        let like_pat = format!(
            "%{}%",
            item_name_trimmed.replace('%', "\\%").replace('_', "\\_")
        );
        if let Ok(rows) = client
            .query(
                "SELECT entry_id FROM codex_entries
                 WHERE flavor = $1 AND entry_type = 'quest'
                   AND COALESCE(data->>'objectives', '') LIKE $2 ESCAPE '\\'
                 LIMIT 25",
                &[&flavor, &like_pat],
            )
            .await
        {
            for r in rows {
                let qid: i64 = r.get(0);
                if !obj_qids.contains(&qid) {
                    obj_qids.push(qid);
                    if obj_qids.len() >= 25 {
                        break;
                    }
                }
            }
        }
    }
    let mut objective_of_quests = Vec::with_capacity(obj_qids.len());
    for qid in obj_qids {
        if let Some(qr) = load_quest_ref(client, flavor, qid).await {
            objective_of_quests.push(qr);
        }
    }

    let market = query_codex_item_market_summary(client, flavor, item_id).await;

    // Dropped by NPCs
    let mut dropped_by = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT e.from_id, COALESCE(n.name, 'NPC #' || e.from_id), COALESCE(n.zone_name, ''),
                    COALESCE(n.data::TEXT, '{}'), e.count, e.samples, e.meta::TEXT
             FROM codex_edges e
             LEFT JOIN codex_entries n
               ON n.flavor = e.flavor AND n.entry_type = 'npc' AND n.entry_id = e.from_id
             WHERE e.flavor = $1 AND e.from_type = 'npc' AND e.rel = 'drops'
               AND e.to_type = 'item' AND e.to_id = $2
             ORDER BY e.count DESC,
                      COALESCE((n.data->>'rank')::int, 0) DESC,
                      COALESCE((n.data->>'max_level')::int, 0) DESC
             LIMIT 35",
            &[&flavor, &item_id],
        )
        .await
    {
        for r in rows {
            let n_data = parse_data_json(&r.get::<_, String>(3));
            let e_meta = parse_data_json(&r.get::<_, String>(6));
            let drop_count: i64 = r.get(4);
            let edge_samples: i64 = r.get(5);
            let kill_samples = j_i64(&n_data, "kill_samples").max(edge_samples);
            let quest_drop_count = j_i64(&e_meta, "quest_drop_count");
            let quest_kill_samples = j_i64(&e_meta, "quest_kill_samples");
            let is_q_flag = if j_bool(&e_meta, "quest_only") { 1 } else { 0 };
            let (is_quest_only, drop_pct, drop_pct_ci_low, drop_pct_ci_high, confidence_label) =
                compute_drop_stats(
                    item_class,
                    drop_count,
                    kill_samples,
                    quest_drop_count,
                    quest_kill_samples,
                    is_q_flag,
                );
            dropped_by.push(CodexDropSource {
                npc_id: r.get(0),
                npc_name: r.get(1),
                zone_name: r.get(2),
                min_level: j_i64(&n_data, "min_level"),
                max_level: j_i64(&n_data, "max_level"),
                rank: npc_rank_from_data(&n_data),
                drop_count,
                kill_samples,
                drop_pct,
                drop_pct_ci_low,
                drop_pct_ci_high,
                confidence_label,
                is_quest_only,
                quest_drop_count,
                quest_kill_samples,
                x: j_f64(&n_data, "x"),
                y: j_f64(&n_data, "y"),
            });
        }
    }

    // Contained in Objects
    let mut contained_in = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT e.from_id, COALESCE(o.name, 'Object #' || e.from_id), COALESCE(o.zone_name, ''),
                    COALESCE(o.data::TEXT, '{}'), e.count, e.samples, e.meta::TEXT
             FROM codex_edges e
             LEFT JOIN codex_entries o
               ON o.flavor = e.flavor AND o.entry_type = 'object' AND o.entry_id = e.from_id
             WHERE e.flavor = $1 AND e.from_type = 'object' AND e.rel = 'contains'
               AND e.to_type = 'item' AND e.to_id = $2
             ORDER BY e.count DESC
             LIMIT 25",
            &[&flavor, &item_id],
        )
        .await
    {
        for r in rows {
            let o_data = parse_data_json(&r.get::<_, String>(3));
            let e_meta = parse_data_json(&r.get::<_, String>(6));
            let drop_count: i64 = r.get(4);
            let edge_samples: i64 = r.get(5);
            let open_samples = j_i64(&o_data, "open_samples").max(edge_samples);
            let quest_drop_count = j_i64(&e_meta, "quest_drop_count");
            let quest_open_samples = j_i64(&e_meta, "quest_open_samples");
            let is_q_flag = if j_bool(&e_meta, "quest_only") { 1 } else { 0 };
            let (is_quest_only, drop_pct, drop_pct_ci_low, drop_pct_ci_high, confidence_label) =
                compute_drop_stats(
                    item_class,
                    drop_count,
                    open_samples,
                    quest_drop_count,
                    quest_open_samples,
                    is_q_flag,
                );
            let otype = {
                let s = j_str(&o_data, "object_type");
                if s.is_empty() {
                    "object".to_string()
                } else {
                    s
                }
            };
            contained_in.push(CodexObjectDropSource {
                object_id: r.get(0),
                object_name: r.get(1),
                object_type: otype,
                zone_name: r.get(2),
                drop_count,
                open_samples,
                drop_pct,
                drop_pct_ci_low,
                drop_pct_ci_high,
                confidence_label,
                is_quest_only,
                quest_drop_count,
                quest_open_samples,
                x: j_f64(&o_data, "x"),
                y: j_f64(&o_data, "y"),
            });
        }
    }

    // Sold by Vendors
    let mut sold_by = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT e.from_id, COALESCE(n.name, 'Vendor #' || e.from_id), COALESCE(n.zone_name, ''),
                    COALESCE(n.data::TEXT, '{}'), COALESCE((e.meta->>'price_copper')::bigint, 0)
             FROM codex_edges e
             LEFT JOIN codex_entries n
               ON n.flavor = e.flavor AND n.entry_type = 'npc' AND n.entry_id = e.from_id
             WHERE e.flavor = $1 AND e.from_type = 'npc' AND e.rel = 'sells'
               AND e.to_type = 'item' AND e.to_id = $2
             ORDER BY CASE WHEN COALESCE((e.meta->>'price_copper')::bigint, 0) > 0 THEN 0 ELSE 1 END,
                      COALESCE((e.meta->>'price_copper')::bigint, 0) ASC
             LIMIT 25",
            &[&flavor, &item_id],
        )
        .await
    {
        for r in rows {
            let n_data = parse_data_json(&r.get::<_, String>(3));
            let fac = j_str(&n_data, "faction");
            sold_by.push(CodexVendorSource {
                npc_id: r.get(0),
                npc_name: r.get(1),
                sub_name: j_str(&n_data, "sub_name"),
                zone_name: r.get(2),
                faction: npc_faction_label(&fac),
                price_copper: r.get(4),
                x: j_f64(&n_data, "x"),
                y: j_f64(&n_data, "y"),
            });
        }
    }

    let (crafted_by, reagent_for) = query_item_recipes(client, flavor, item_id).await;
    let revisions = query_item_revisions(client, flavor, item_id).await;
    let comments = query_entity_comments(client, flavor, "item", item_id).await;

    Some(CodexItemDetail {
        flavor: flavor.to_string(),
        id: item_id,
        name,
        quality,
        item_level,
        req_level,
        item_class,
        item_subclass,
        type_label,
        subtype_label,
        equip_loc,
        icon: normalize_wow_icon_slug(&raw_icon),
        sell_copper,
        tooltip_lines,
        is_custom_forever: flavor == "forever" && item_id >= 50_000,
        crowdsourced,
        sample_count,
        market,
        starts_quest,
        reward_from_quests,
        objective_of_quests,
        dropped_by,
        contained_in,
        sold_by,
        crafted_by,
        reagent_for,
        revisions,
        comments,
    })
}

fn parse_requirement_candidate(raw: &str) -> Option<(Option<i64>, String)> {
    let mut s = raw
        .trim()
        .trim_start_matches('-')
        .trim_start_matches('•')
        .trim_start_matches('*')
        .trim();
    if s.len() < 3 {
        return None;
    }

    let mut count: Option<i64> = None;

    // Leading "0/5 Stratholme Holy Water" or "5/5 ..."
    if let Some((ratio, rest)) = s.split_once(' ') {
        if let Some((_, tot_s)) = ratio.split_once('/') {
            if let Ok(tot) = tot_s.parse::<i64>() {
                if tot > 0 {
                    count = Some(tot);
                    s = rest.trim();
                }
            }
        }
    }

    // Leading "5 x Stratholme Holy Water" or "5x Stratholme Holy Water"
    if count.is_none() {
        let bytes = s.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i > 0 {
            if let Ok(num) = s[..i].parse::<i64>() {
                let tail = s[i..].trim_start();
                if let Some(after_x) = tail.strip_prefix('x').or_else(|| tail.strip_prefix('X')) {
                    if num > 0 && after_x.starts_with(char::is_whitespace) {
                        count = Some(num);
                        s = after_x.trim();
                    }
                }
            }
        }
    }

    // Trailing ": 0/5" or " slain"
    if let Some((left, right)) = s.rsplit_once(':') {
        let r_trim = right.trim();
        if let Some((_, tot_s)) = r_trim.split_once('/') {
            if let Ok(tot) = tot_s.trim().parse::<i64>() {
                if tot > 0 {
                    count = count.or(Some(tot));
                    s = left.trim();
                }
            }
        }
    }
    if let Some(stripped) = s
        .strip_suffix(" slain")
        .or_else(|| s.strip_suffix(" killed"))
    {
        s = stripped.trim();
    }

    if s.len() < 3 || s.len() > 80 {
        return None;
    }
    Some((count, s.to_string()))
}

async fn resolve_quest_objective_links(
    client: &Client,
    flavor: &str,
    objectives: &str,
    description: &str,
) -> Vec<CodexObjectiveLink> {
    let mut raw_lines: Vec<&str> = Vec::new();
    for part in objectives.split(['•', '\n', ';']) {
        let t = part.trim();
        if !t.is_empty() {
            raw_lines.push(t);
        }
    }
    let mut in_req = false;
    for line in description.lines() {
        let t = line.trim();
        let low = t.to_ascii_lowercase();
        if low.starts_with("requirements:") {
            in_req = true;
            continue;
        }
        if in_req && t.is_empty() {
            in_req = false;
            continue;
        }
        if in_req || t.starts_with("- ") {
            raw_lines.push(t);
        }
    }

    let mut seen: HashSet<(String, i64)> = HashSet::new();
    let mut out: Vec<CodexObjectiveLink> = Vec::new();
    for line in raw_lines {
        let Some((count, name)) = parse_requirement_candidate(line) else {
            continue;
        };
        let low = name.to_ascii_lowercase();
        // 1. Exact item match (preferred — carries icon + quality)
        if let Ok(Some(r)) = client
            .query_opt(
                "SELECT entry_id, name, icon, COALESCE((data->>'quality')::bigint, 1)
                 FROM codex_entries
                 WHERE flavor = $1 AND entry_type = 'item' AND name_lower = $2
                 ORDER BY COALESCE((data->>'item_level')::int, 0) DESC
                 LIMIT 1",
                &[&flavor, &low],
            )
            .await
        {
            let id: i64 = r.get(0);
            if seen.insert(("item".to_string(), id)) {
                out.push(CodexObjectiveLink {
                    kind: "item".to_string(),
                    id,
                    name: r.get(1),
                    count,
                    icon: normalize_wow_icon_slug(&r.get::<_, String>(2)),
                    quality: r.get(3),
                });
            }
            continue;
        }
        // 2. Exact NPC match
        if let Ok(Some(r)) = client
            .query_opt(
                "SELECT entry_id, name
                 FROM codex_entries
                 WHERE flavor = $1 AND entry_type = 'npc' AND name_lower = $2
                 ORDER BY updated_at DESC
                 LIMIT 1",
                &[&flavor, &low],
            )
            .await
        {
            let id: i64 = r.get(0);
            if seen.insert(("npc".to_string(), id)) {
                out.push(CodexObjectiveLink {
                    kind: "npc".to_string(),
                    id,
                    name: r.get(1),
                    count,
                    icon: String::new(),
                    quality: 0,
                });
            }
            continue;
        }
        // 3. Exact GameObject match
        if let Ok(Some(r)) = client
            .query_opt(
                "SELECT entry_id, name
                 FROM codex_entries
                 WHERE flavor = $1 AND entry_type = 'object' AND name_lower = $2
                 ORDER BY updated_at DESC
                 LIMIT 1",
                &[&flavor, &low],
            )
            .await
        {
            let id: i64 = r.get(0);
            if seen.insert(("object".to_string(), id)) {
                out.push(CodexObjectiveLink {
                    kind: "object".to_string(),
                    id,
                    name: r.get(1),
                    count,
                    icon: String::new(),
                    quality: 0,
                });
            }
        }
    }
    out
}

pub async fn query_quest_detail(
    client: &Client,
    flavor: &str,
    quest_id: i64,
) -> Option<CodexQuestDetail> {
    let row = client
        .query_opt(
            "SELECT name, zone_name, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'quest' AND entry_id = $2",
            &[&flavor, &quest_id],
        )
        .await
        .ok()
        .flatten()?;

    let name: String = row.get(0);
    let zone_name: String = row.get(1);
    let data = parse_data_json(&row.get::<_, String>(2));

    let req_level = j_i64(&data, "req_level");
    let quest_level = j_i64(&data, "quest_level");
    let zone_id = j_i64(&data, "zone_id");
    let races = j_f64(&data, "races");
    let fac_raw = j_str(&data, "faction");
    let classes = j_i64(&data, "classes");
    let objectives = j_str(&data, "objectives");
    let description = j_str(&data, "description");
    let pre_ids = j_i64_vec(&data, "pre_quests", "pre_quests_json");
    let next_quest_id = j_i64(&data, "next_quest_id");
    let xp_reward = j_i64(&data, "xp_reward");
    let money_copper = j_i64(&data, "money_copper");
    let crowdsourced = j_bool(&data, "crowdsourced");
    let sample_count = j_i64_or(&data, "sample_count", 1);

    let start_npc_ids: Vec<i64> = client
        .query(
            "SELECT from_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'npc' AND rel = 'starts'
               AND to_type = 'quest' AND to_id = $2",
            &[&flavor, &quest_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get(0)).collect())
        .unwrap_or_default();
    let end_npc_ids: Vec<i64> = client
        .query(
            "SELECT from_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'npc' AND rel = 'ends'
               AND to_type = 'quest' AND to_id = $2",
            &[&flavor, &quest_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get(0)).collect())
        .unwrap_or_default();
    let start_obj_ids: Vec<i64> = client
        .query(
            "SELECT from_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'object' AND rel = 'starts'
               AND to_type = 'quest' AND to_id = $2",
            &[&flavor, &quest_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get(0)).collect())
        .unwrap_or_default();
    let end_obj_ids: Vec<i64> = client
        .query(
            "SELECT from_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'object' AND rel = 'ends'
               AND to_type = 'quest' AND to_id = $2",
            &[&flavor, &quest_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get(0)).collect())
        .unwrap_or_default();
    let reward_ids: Vec<i64> = client
        .query(
            "SELECT to_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'quest' AND from_id = $2
               AND rel = 'rewards' AND to_type = 'item'",
            &[&flavor, &quest_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get(0)).collect())
        .unwrap_or_default();
    let choice_ids: Vec<i64> = client
        .query(
            "SELECT to_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'quest' AND from_id = $2
               AND rel = 'reward_choice' AND to_type = 'item'",
            &[&flavor, &quest_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get(0)).collect())
        .unwrap_or_default();

    let next_quest = if next_quest_id > 0 {
        load_quest_ref(client, flavor, next_quest_id).await
    } else {
        None
    };
    let (chain, chain_total_xp, chain_total_copper) =
        build_quest_chain(client, flavor, quest_id).await;
    let objective_links =
        resolve_quest_objective_links(client, flavor, &objectives, &description).await;
    let comments = query_entity_comments(client, flavor, "quest", quest_id).await;

    let mut start_npcs = Vec::with_capacity(start_npc_ids.len());
    for id in start_npc_ids {
        if let Some(v) = load_npc_ref(client, flavor, id).await {
            start_npcs.push(v);
        }
    }
    let mut end_npcs = Vec::with_capacity(end_npc_ids.len());
    for id in end_npc_ids {
        if let Some(v) = load_npc_ref(client, flavor, id).await {
            end_npcs.push(v);
        }
    }
    let mut start_objects = Vec::with_capacity(start_obj_ids.len());
    for id in start_obj_ids {
        if let Some(v) = load_object_ref(client, flavor, id).await {
            start_objects.push(v);
        }
    }
    let mut end_objects = Vec::with_capacity(end_obj_ids.len());
    for id in end_obj_ids {
        if let Some(v) = load_object_ref(client, flavor, id).await {
            end_objects.push(v);
        }
    }
    let mut pre_quests = Vec::with_capacity(pre_ids.len());
    for id in pre_ids {
        if let Some(v) = load_quest_ref(client, flavor, id).await {
            pre_quests.push(v);
        }
    }
    let mut reward_items = Vec::with_capacity(reward_ids.len());
    for id in reward_ids {
        if let Some(v) = load_item_ref(client, flavor, id).await {
            reward_items.push(v);
        }
    }
    let mut choice_items = Vec::with_capacity(choice_ids.len());
    for id in choice_ids {
        if let Some(v) = load_item_ref(client, flavor, id).await {
            choice_items.push(v);
        }
    }

    Some(CodexQuestDetail {
        flavor: flavor.to_string(),
        id: quest_id,
        name,
        req_level,
        quest_level,
        zone_id,
        is_custom_forever: flavor == "forever"
            && (quest_id >= 50_000 || is_custom_forever_zone(&zone_name)),
        zone_name,
        faction: quest_faction_from_races_or_str(races, &fac_raw),
        class_names: quest_classes_from_mask(classes),
        objectives,
        description,
        xp_reward,
        money_copper,
        crowdsourced,
        sample_count,
        start_npcs,
        end_npcs,
        start_objects,
        end_objects,
        pre_quests,
        next_quest,
        chain,
        chain_total_xp,
        chain_total_copper,
        objective_links,
        reward_items,
        choice_items,
        comments,
    })
}

pub async fn query_npc_detail(
    client: &Client,
    flavor: &str,
    npc_id: i64,
) -> Option<CodexNpcDetail> {
    let row = client
        .query_opt(
            "SELECT name, zone_name, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'npc' AND entry_id = $2",
            &[&flavor, &npc_id],
        )
        .await
        .ok()
        .flatten()?;

    let name: String = row.get(0);
    let zone_name: String = row.get(1);
    let data = parse_data_json(&row.get::<_, String>(2));

    let sub_name = j_str(&data, "sub_name");
    let creature_type = j_str(&data, "creature_type");
    let max_health = j_i64(&data, "max_health");
    let min_level = j_i64(&data, "min_level");
    let max_level = j_i64(&data, "max_level");
    let rank = npc_rank_from_data(&data);
    let zone_id = j_i64(&data, "zone_id");
    let x = j_f64(&data, "x");
    let y = j_f64(&data, "y");
    let faction_raw = j_str(&data, "faction");
    let kill_samples = j_i64(&data, "kill_samples");
    let crowdsourced = j_bool(&data, "crowdsourced");

    let spawns: Vec<CodexSpawnPin> = client
        .query(
            "SELECT zone_name, x_avg, y_avg, samples
             FROM codex_spawns
             WHERE flavor = $1 AND entity_type = 'npc' AND entity_id = $2
             ORDER BY samples DESC
             LIMIT 60",
            &[&flavor, &npc_id],
        )
        .await
        .ok()
        .map(|rs| {
            rs.into_iter()
                .map(|r| CodexSpawnPin {
                    zone_name: r.get(0),
                    x: r.get(1),
                    y: r.get(2),
                    seen_count: r.get(3),
                })
                .collect()
        })
        .unwrap_or_default();

    let mut loot = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT e.to_id, COALESCE(i.name, 'Item #' || e.to_id),
                    COALESCE(i.icon, ''), COALESCE(i.data::TEXT, '{}'),
                    e.count, e.samples, e.meta::TEXT
             FROM codex_edges e
             LEFT JOIN codex_entries i
               ON i.flavor = e.flavor AND i.entry_type = 'item' AND i.entry_id = e.to_id
             WHERE e.flavor = $1 AND e.from_type = 'npc' AND e.from_id = $2
               AND e.rel = 'drops' AND e.to_type = 'item'
             ORDER BY e.count DESC,
                      COALESCE((i.data->>'quality')::int, 1) DESC,
                      COALESCE((i.data->>'item_level')::int, 0) DESC
             LIMIT 60",
            &[&flavor, &npc_id],
        )
        .await
    {
        for r in rows {
            let raw_icon: String = r.get(2);
            let i_data = parse_data_json(&r.get::<_, String>(3));
            let e_meta = parse_data_json(&r.get::<_, String>(6));
            let drop_count: i64 = r.get(4);
            let eff_kills = kill_samples.max(r.get::<_, i64>(5));
            let item_class = j_i64(&i_data, "item_class");
            let sell_copper = j_i64(&i_data, "sell_copper");
            let quest_drop_count = j_i64(&e_meta, "quest_drop_count");
            let quest_kill_samples = j_i64(&e_meta, "quest_kill_samples");
            let is_q_flag = if j_bool(&e_meta, "quest_only") { 1 } else { 0 };
            let (is_quest_only, drop_pct, drop_pct_ci_low, drop_pct_ci_high, confidence_label) =
                compute_drop_stats(
                    item_class,
                    drop_count,
                    eff_kills,
                    quest_drop_count,
                    quest_kill_samples,
                    is_q_flag,
                );
            loot.push(CodexNpcLootRow {
                item_id: r.get(0),
                item_name: r.get(1),
                quality: j_i64_or(&i_data, "quality", 1),
                item_level: j_i64(&i_data, "item_level"),
                req_level: j_i64(&i_data, "req_level"),
                type_label: j_str(&i_data, "type_label"),
                subtype_label: j_str(&i_data, "subtype_label"),
                icon: normalize_wow_icon_slug(&raw_icon),
                market_copper: None,
                sell_copper,
                drop_count,
                kill_samples: eff_kills,
                drop_pct,
                drop_pct_ci_low,
                drop_pct_ci_high,
                confidence_label,
                is_quest_only,
                quest_drop_count,
                quest_kill_samples,
            });
        }
    }

    let mut vendor_items = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT e.to_id, COALESCE(i.name, 'Item #' || e.to_id),
                    COALESCE(i.icon, ''), COALESCE(i.data::TEXT, '{}'),
                    COALESCE((e.meta->>'price_copper')::bigint, 0)
             FROM codex_edges e
             LEFT JOIN codex_entries i
               ON i.flavor = e.flavor AND i.entry_type = 'item' AND i.entry_id = e.to_id
             WHERE e.flavor = $1 AND e.from_type = 'npc' AND e.from_id = $2
               AND e.rel = 'sells' AND e.to_type = 'item'
             ORDER BY COALESCE((i.data->>'quality')::int, 1) DESC,
                      COALESCE((i.data->>'item_level')::int, 0) DESC
             LIMIT 100",
            &[&flavor, &npc_id],
        )
        .await
    {
        for r in rows {
            let raw_icon: String = r.get(2);
            let i_data = parse_data_json(&r.get::<_, String>(3));
            vendor_items.push(CodexVendorInventoryRow {
                item_id: r.get(0),
                item_name: r.get(1),
                quality: j_i64_or(&i_data, "quality", 1),
                item_level: j_i64(&i_data, "item_level"),
                req_level: j_i64(&i_data, "req_level"),
                type_label: j_str(&i_data, "type_label"),
                icon: normalize_wow_icon_slug(&raw_icon),
                market_copper: None,
                price_copper: r.get(4),
            });
        }
    }

    let qs_ids: Vec<i64> = client
        .query(
            "SELECT to_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'npc' AND from_id = $2
               AND rel = 'starts' AND to_type = 'quest'
             LIMIT 50",
            &[&flavor, &npc_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get(0)).collect())
        .unwrap_or_default();
    let qe_ids: Vec<i64> = client
        .query(
            "SELECT to_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'npc' AND from_id = $2
               AND rel = 'ends' AND to_type = 'quest'
             LIMIT 50",
            &[&flavor, &npc_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get(0)).collect())
        .unwrap_or_default();

    let mut starts_quests = Vec::with_capacity(qs_ids.len());
    for id in qs_ids {
        if let Some(q) = load_quest_ref(client, flavor, id).await {
            starts_quests.push(q);
        }
    }
    let mut ends_quests = Vec::with_capacity(qe_ids.len());
    for id in qe_ids {
        if let Some(q) = load_quest_ref(client, flavor, id).await {
            ends_quests.push(q);
        }
    }

    let comments = query_entity_comments(client, flavor, "npc", npc_id).await;

    Some(CodexNpcDetail {
        flavor: flavor.to_string(),
        id: npc_id,
        name,
        sub_name,
        creature_type,
        max_health,
        min_level,
        max_level,
        rank,
        classification: npc_rank_label(rank).to_string(),
        zone_id,
        is_custom_forever: flavor == "forever"
            && (npc_id >= 190_000 || is_custom_forever_zone(&zone_name)),
        zone_name,
        x,
        y,
        spawns,
        faction: npc_faction_label(&faction_raw),
        kill_samples,
        avg_value_copper: None,
        crowdsourced,
        loot,
        vendor_items,
        starts_quests,
        ends_quests,
        comments,
    })
}

pub async fn query_object_detail(
    client: &Client,
    flavor: &str,
    object_id: i64,
) -> Option<CodexObjectDetail> {
    let row = client
        .query_opt(
            "SELECT name, zone_name, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'object' AND entry_id = $2",
            &[&flavor, &object_id],
        )
        .await
        .ok()
        .flatten()?;

    let name: String = row.get(0);
    let zone_name: String = row.get(1);
    let data = parse_data_json(&row.get::<_, String>(2));

    let object_type = {
        let s = j_str(&data, "object_type");
        if s.is_empty() {
            "object".to_string()
        } else {
            s
        }
    };
    let zone_id = j_i64(&data, "zone_id");
    let x = j_f64(&data, "x");
    let y = j_f64(&data, "y");
    let open_samples = j_i64(&data, "open_samples");

    let spawns: Vec<CodexSpawnPin> = client
        .query(
            "SELECT zone_name, x_avg, y_avg, samples
             FROM codex_spawns
             WHERE flavor = $1 AND entity_type = 'object' AND entity_id = $2
             ORDER BY samples DESC
             LIMIT 60",
            &[&flavor, &object_id],
        )
        .await
        .ok()
        .map(|rs| {
            rs.into_iter()
                .map(|r| CodexSpawnPin {
                    zone_name: r.get(0),
                    x: r.get(1),
                    y: r.get(2),
                    seen_count: r.get(3),
                })
                .collect()
        })
        .unwrap_or_default();

    let mut loot = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT e.to_id, COALESCE(i.name, 'Item #' || e.to_id),
                    COALESCE(i.icon, ''), COALESCE(i.data::TEXT, '{}'),
                    e.count, e.samples, e.meta::TEXT
             FROM codex_edges e
             LEFT JOIN codex_entries i
               ON i.flavor = e.flavor AND i.entry_type = 'item' AND i.entry_id = e.to_id
             WHERE e.flavor = $1 AND e.from_type = 'object' AND e.from_id = $2
               AND e.rel = 'contains' AND e.to_type = 'item'
             ORDER BY e.count DESC
             LIMIT 50",
            &[&flavor, &object_id],
        )
        .await
    {
        for r in rows {
            let raw_icon: String = r.get(2);
            let i_data = parse_data_json(&r.get::<_, String>(3));
            let e_meta = parse_data_json(&r.get::<_, String>(6));
            let drop_count: i64 = r.get(4);
            let eff_opens = open_samples.max(r.get::<_, i64>(5));
            let item_class = j_i64(&i_data, "item_class");
            let sell_copper = j_i64(&i_data, "sell_copper");
            let quest_drop_count = j_i64(&e_meta, "quest_drop_count");
            let quest_open_samples = j_i64(&e_meta, "quest_open_samples");
            let is_q_flag = if j_bool(&e_meta, "quest_only") { 1 } else { 0 };
            let (is_quest_only, drop_pct, drop_pct_ci_low, drop_pct_ci_high, confidence_label) =
                compute_drop_stats(
                    item_class,
                    drop_count,
                    eff_opens,
                    quest_drop_count,
                    quest_open_samples,
                    is_q_flag,
                );
            loot.push(CodexNpcLootRow {
                item_id: r.get(0),
                item_name: r.get(1),
                quality: j_i64_or(&i_data, "quality", 1),
                item_level: j_i64(&i_data, "item_level"),
                req_level: j_i64(&i_data, "req_level"),
                type_label: j_str(&i_data, "type_label"),
                subtype_label: j_str(&i_data, "subtype_label"),
                icon: normalize_wow_icon_slug(&raw_icon),
                market_copper: None,
                sell_copper,
                drop_count,
                kill_samples: eff_opens,
                drop_pct,
                drop_pct_ci_low,
                drop_pct_ci_high,
                confidence_label,
                is_quest_only,
                quest_drop_count,
                quest_kill_samples: quest_open_samples,
            });
        }
    }

    let qs_ids: Vec<i64> = client
        .query(
            "SELECT to_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'object' AND from_id = $2
               AND rel = 'starts' AND to_type = 'quest'
             LIMIT 30",
            &[&flavor, &object_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get(0)).collect())
        .unwrap_or_default();
    let qe_ids: Vec<i64> = client
        .query(
            "SELECT to_id FROM codex_edges
             WHERE flavor = $1 AND from_type = 'object' AND from_id = $2
               AND rel = 'ends' AND to_type = 'quest'
             LIMIT 30",
            &[&flavor, &object_id],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get(0)).collect())
        .unwrap_or_default();

    let mut starts_quests = Vec::with_capacity(qs_ids.len());
    for id in qs_ids {
        if let Some(q) = load_quest_ref(client, flavor, id).await {
            starts_quests.push(q);
        }
    }
    let mut ends_quests = Vec::with_capacity(qe_ids.len());
    for id in qe_ids {
        if let Some(q) = load_quest_ref(client, flavor, id).await {
            ends_quests.push(q);
        }
    }

    let comments = query_entity_comments(client, flavor, "object", object_id).await;

    Some(CodexObjectDetail {
        flavor: flavor.to_string(),
        id: object_id,
        name,
        object_type,
        zone_id,
        is_custom_forever: flavor == "forever"
            && (object_id >= 400_000 || is_custom_forever_zone(&zone_name)),
        zone_name,
        x,
        y,
        open_samples,
        avg_value_copper: None,
        spawns,
        loot,
        starts_quests,
        ends_quests,
        comments,
    })
}

pub async fn query_spell_detail(
    client: &Client,
    flavor: &str,
    spell_id: i64,
) -> Option<CodexSpellDetail> {
    let row = client
        .query_opt(
            "SELECT name, icon, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'spell' AND entry_id = $2",
            &[&flavor, &spell_id],
        )
        .await
        .ok()
        .flatten()?;

    let name: String = row.get(0);
    let raw_icon: String = row.get(1);
    let data = parse_data_json(&row.get::<_, String>(2));

    let rank_text = j_str(&data, "rank_text");
    let school = j_str(&data, "school");
    let cast_time_text = j_str(&data, "cast_time_text");
    let range_text = j_str(&data, "range_text");
    let cost_text = j_str(&data, "cost_text");
    let cooldown_text = j_str(&data, "cooldown_text");
    let req_level = j_i64(&data, "req_level");
    let class_name = j_str(&data, "class_name");
    let crowdsourced = j_bool(&data, "crowdsourced");
    let sample_count = j_i64_or(&data, "sample_count", 1);
    let tooltip_lines = j_string_vec(&data, "tooltip_lines", "tooltip_json");

    let comments = query_entity_comments(client, flavor, "spell", spell_id).await;

    // Sibling ranks sharing the same spell name (case-insensitive)
    let name_lower = name.to_ascii_lowercase();
    let ranks: Vec<CodexSpellRankRow> = client
        .query(
            "SELECT entry_id, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'spell' AND name_lower = $2
             ORDER BY COALESCE((data->>'req_level')::int, 0) ASC, entry_id ASC
             LIMIT 25",
            &[&flavor, &name_lower],
        )
        .await
        .ok()
        .map(|rs| {
            rs.into_iter()
                .map(|r| {
                    let sid: i64 = r.get(0);
                    let rd = parse_data_json(&r.get::<_, String>(1));
                    CodexSpellRankRow {
                        id: sid,
                        rank_text: j_str(&rd, "rank_text"),
                        req_level: j_i64(&rd, "req_level"),
                        cost_text: j_str(&rd, "cost_text"),
                        cast_time_text: j_str(&rd, "cast_time_text"),
                        cooldown_text: j_str(&rd, "cooldown_text"),
                        range_text: j_str(&rd, "range_text"),
                        is_current: sid == spell_id,
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    // Cross-link to profession recipe if this spell crafts an item
    let crafted_recipe = if let Ok(Some(rec_row)) = client
        .query_opt(
            "SELECT to_id, GREATEST(count, 1), meta::TEXT
             FROM codex_edges
             WHERE flavor = $1 AND from_type = 'spell' AND from_id = $2
               AND rel = 'creates' AND to_type = 'item'
             LIMIT 1",
            &[&flavor, &spell_id],
        )
        .await
    {
        let out_id: i64 = rec_row.get(0);
        let out_cnt: i64 = rec_row.get(1);
        let meta = parse_data_json(&rec_row.get::<_, String>(2));
        let rname = {
            let m = j_str(&meta, "name");
            if m.is_empty() {
                name.clone()
            } else {
                m
            }
        };
        let prof = j_str(&meta, "profession");
        Some(
            load_recipe_summary(client, false, flavor, spell_id, rname, prof, out_id, out_cnt)
                .await,
        )
    } else {
        None
    };

    Some(CodexSpellDetail {
        flavor: flavor.to_string(),
        id: spell_id,
        name,
        rank_text,
        school,
        icon: normalize_wow_icon_slug(&raw_icon),
        cast_time_text,
        range_text,
        cost_text,
        cooldown_text,
        req_level,
        class_name,
        tooltip_lines,
        sample_count,
        is_custom_forever: flavor == "forever" && spell_id >= 50_000,
        crowdsourced,
        ranks,
        crafted_recipe,
        comments,
    })
}

// ============================================================================
// Axum HTTP Handlers
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexFactionEntry {
    pub slug: String,
    pub name: String,
    pub sample_count: i64,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct ListFactionsQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub q: String,
    #[serde(default = "default_factions_limit")]
    pub limit: i64,
}

fn default_factions_limit() -> i64 {
    120
}

fn faction_slug(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

pub async fn ingest_factions(client: &Client, flavor: &str, names: &[String], now: i64) {
    for raw in names {
        let name = raw.trim();
        if name.is_empty() || name.len() > 80 {
            continue;
        }
        let slug = faction_slug(name);
        if slug.is_empty() {
            continue;
        }
        let fid = hash_zone_entity_id(&slug);
        let name_lower = name.to_lowercase();
        let data_json = serde_json::json!({
            "slug": slug,
            "sample_count": 1
        })
        .to_string();
        let _ = client
            .execute(
                "INSERT INTO codex_entries (
                    flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
                 ) VALUES ($1, 'faction', $2, $3, $4, '', '', $5::text::jsonb, $6)
                 ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                    name       = EXCLUDED.name,
                    name_lower = EXCLUDED.name_lower,
                    data       = codex_entries.data || jsonb_build_object(
                        'slug', $7::text,
                        'sample_count', COALESCE((codex_entries.data->>'sample_count')::bigint, 0) + 1
                    ),
                    updated_at = EXCLUDED.updated_at",
                &[&flavor, &fid, &name, &name_lower, &data_json, &now, &slug],
            )
            .await;
    }
}

pub async fn list_codex_factions(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<ListFactionsQuery>,
) -> impl IntoResponse {
    let flavor = if q.flavor.trim().is_empty() || q.flavor == "all" {
        "forever".to_string()
    } else {
        sanitize_part(&q.flavor, 24)
    };
    let search = q.q.trim().to_lowercase();
    let pattern = format!("%{search}%");
    let limit = q.limit.clamp(1, 300);

    let rows: Vec<CodexFactionEntry> = match pg::get_client().await {
        Some(client) => client
            .query(
                "SELECT COALESCE(data->>'slug', ''), name,
                        COALESCE((data->>'sample_count')::bigint, 1), updated_at
                 FROM codex_entries
                 WHERE flavor = $1 AND entry_type = 'faction'
                   AND ($2 = '' OR name_lower LIKE $3)
                 ORDER BY COALESCE((data->>'sample_count')::bigint, 1) DESC, name_lower ASC
                 LIMIT $4",
                &[&flavor, &search, &pattern, &limit],
            )
            .await
            .ok()
            .map(|rs| {
                rs.into_iter()
                    .map(|r| {
                        let name: String = r.get(1);
                        let raw_slug: String = r.get(0);
                        CodexFactionEntry {
                            slug: if raw_slug.is_empty() {
                                faction_slug(&name)
                            } else {
                                raw_slug
                            },
                            name,
                            sample_count: r.get(2),
                            updated_at: r.get(3),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
        None => Vec::new(),
    };

    (
        StatusCode::OK,
        [(
            axum::http::header::CACHE_CONTROL,
            "public, max-age=120, stale-while-revalidate=300",
        )],
        Json(serde_json::json!({
            "flavor": flavor,
            "factions": rows,
        })),
    )
        .into_response()
}

pub async fn get_codex_stats(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let cache_key = if flavor.is_empty() {
        "forever".to_string()
    } else {
        flavor.clone()
    };

    static STATS_CACHE: std::sync::OnceLock<
        std::sync::Mutex<HashMap<String, (std::time::Instant, CodexStatsResponse)>>,
    > = std::sync::OnceLock::new();
    let cache = STATS_CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some((at, cached)) = guard.get(&cache_key) {
            if at.elapsed() < std::time::Duration::from_secs(300) {
                return (
                    StatusCode::OK,
                    [(
                        axum::http::header::CACHE_CONTROL,
                        "public, max-age=300, stale-while-revalidate=600",
                    )],
                    Json(cached.clone()),
                );
            }
        }
    }

    let fl = cache_key.clone();
    let all_fl = fl == "all";
    let mut resp = CodexStatsResponse {
        flavor: fl.clone(),
        item_count: 0,
        quest_count: 0,
        npc_count: 0,
        object_count: 0,
        spell_count: 0,
        comment_count: 0,
        crowdsourced_items: 0,
        crowdsourced_quests: 0,
        crowdsourced_npcs: 0,
        drop_samples: 0,
        contribution_batches: 0,
        recent_contributors: Vec::new(),
    };

    if let Some(client) = pg::get_client().await {
        if let Ok(rows) = client
            .query(
                "SELECT entry_type,
                        COUNT(*)::BIGINT,
                        COUNT(*) FILTER (WHERE COALESCE(data->>'crowdsourced', '') IN ('true', '1'))::BIGINT
                 FROM codex_entries
                 WHERE ($1 OR flavor = $2)
                 GROUP BY entry_type",
                &[&all_fl, &fl],
            )
            .await
        {
            for r in rows {
                let et: String = r.get(0);
                let cnt: i64 = r.get(1);
                let cs: i64 = r.get(2);
                match et.as_str() {
                    "item" => {
                        resp.item_count = cnt;
                        resp.crowdsourced_items = cs;
                    }
                    "quest" => {
                        resp.quest_count = cnt;
                        resp.crowdsourced_quests = cs;
                    }
                    "npc" => {
                        resp.npc_count = cnt;
                        resp.crowdsourced_npcs = cs;
                    }
                    "object" => resp.object_count = cnt,
                    "spell" => resp.spell_count = cnt,
                    _ => {}
                }
            }
        }
        resp.comment_count = crate::db::codex_repo::count_by_flavor(
            &client,
            "SELECT COUNT(*)::BIGINT FROM codex_comments WHERE ($1 OR flavor = $2)",
            all_fl,
            &fl,
        )
        .await;
        resp.drop_samples = crate::db::codex_repo::count_by_flavor(
            &client,
            "SELECT COALESCE(SUM(count), 0)::BIGINT FROM codex_edges WHERE ($1 OR flavor = $2) AND rel IN ('drops', 'contains')",
            all_fl,
            &fl,
        )
        .await;
        resp.contribution_batches = crate::db::codex_repo::count_by_flavor(
            &client,
            "SELECT COUNT(*)::BIGINT FROM codex_contributions WHERE ($1 OR flavor = $2)",
            all_fl,
            &fl,
        )
        .await;
    }

    if let Ok(mut guard) = cache.lock() {
        guard.insert(cache_key, (std::time::Instant::now(), resp.clone()));
    }

    (
        StatusCode::OK,
        [(
            axum::http::header::CACHE_CONTROL,
            "public, max-age=300, stale-while-revalidate=600",
        )],
        Json(resp),
    )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexRaidInstance {
    pub name: String,
    pub max_players: i64,
    pub kind: String,
}

/// Infers active raid & boss instances strictly from indexed data scoped by flavor
/// (`log_reports` zones and boss NPCs in `codex_entries`). Zero hardcoded lists or denylists.
pub async fn list_codex_raid_instances(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let all_fl = flavor == "all";

    let mut instances: Vec<CodexRaidInstance> = Vec::new();
    let mut known: HashSet<String> = HashSet::new();

    if let Some(client) = pg::get_client().await {
        // 1. Infer from logged raid reports (highest signal for active raids)
        if let Ok(rows) = client
            .query(
                "SELECT zone_name, COUNT(*)::BIGINT AS cnt
                 FROM log_reports
                 WHERE ($1 OR flavor = $2) AND zone_name <> ''
                 GROUP BY zone_name
                 ORDER BY cnt DESC, zone_name ASC",
                &[&all_fl, &flavor],
            )
            .await
        {
            for r in rows {
                let z: String = r.get(0);
                let low = z.trim().to_ascii_lowercase();
                if !low.is_empty() && known.insert(low) {
                    instances.push(CodexRaidInstance {
                        name: z.trim().to_string(),
                        max_players: 40,
                        kind: "raid".into(),
                    });
                }
            }
        }

        // 2. Infer from observed boss NPCs indexed in codex_entries
        if let Ok(rows) = client
            .query(
                "SELECT zone_name, COUNT(*)::BIGINT AS cnt
                 FROM codex_entries
                 WHERE ($1 OR flavor = $2) AND entry_type = 'npc' AND zone_name <> ''
                   AND (
                        COALESCE((data->>'rank')::int, 0) >= 3
                     OR LOWER(COALESCE(data->>'classification', '')) IN ('boss', 'worldboss')
                     OR COALESCE(data->>'is_boss', '') IN ('true', '1')
                   )
                 GROUP BY zone_name
                 ORDER BY cnt DESC, zone_name ASC",
                &[&all_fl, &flavor],
            )
            .await
        {
            for r in rows {
                let z: String = r.get(0);
                let low = z.trim().to_ascii_lowercase();
                if !low.is_empty() && known.insert(low) {
                    instances.push(CodexRaidInstance {
                        name: z.trim().to_string(),
                        max_players: 40,
                        kind: "raid".into(),
                    });
                }
            }
        }
    }

    (
        StatusCode::OK,
        [(
            axum::http::header::CACHE_CONTROL,
            "public, max-age=300, stale-while-revalidate=600",
        )],
        Json(serde_json::json!({ "instances": instances })),
    )
}

pub async fn list_codex_zones(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let all_fl = flavor == "all";

    let mut list: Vec<CodexZoneSummary> = Vec::new();
    if let Some(client) = pg::get_client().await {
        let rows_res = if all_fl {
            client
                .query(
                    "SELECT zone_name,
                            COUNT(*) FILTER (WHERE entry_type = 'quest')::BIGINT AS q_cnt,
                            COUNT(*) FILTER (WHERE entry_type = 'npc')::BIGINT AS n_cnt,
                            COUNT(*) FILTER (WHERE entry_type = 'object')::BIGINT AS o_cnt,
                            MIN(CASE
                                WHEN entry_type = 'quest' AND COALESCE((data->>'req_level')::int, 0) > 0 THEN (data->>'req_level')::bigint
                                WHEN entry_type = 'npc' AND COALESCE((data->>'min_level')::int, 0) > 0 THEN (data->>'min_level')::bigint
                                ELSE NULL
                            END) AS min_lvl,
                            MAX(CASE
                                WHEN entry_type = 'quest' THEN COALESCE((data->>'quest_level')::bigint, 0)
                                WHEN entry_type = 'npc' THEN COALESCE((data->>'max_level')::bigint, 0)
                                ELSE 0
                            END) AS max_lvl
                     FROM codex_entries
                     WHERE entry_type IN ('quest', 'npc', 'object')
                       AND zone_name <> ''
                     GROUP BY zone_name
                     ORDER BY COUNT(*) DESC
                     LIMIT 80",
                    &[],
                )
                .await
        } else {
            client
                .query(
                    "SELECT zone_name,
                            COUNT(*) FILTER (WHERE entry_type = 'quest')::BIGINT AS q_cnt,
                            COUNT(*) FILTER (WHERE entry_type = 'npc')::BIGINT AS n_cnt,
                            COUNT(*) FILTER (WHERE entry_type = 'object')::BIGINT AS o_cnt,
                            MIN(CASE
                                WHEN entry_type = 'quest' AND COALESCE((data->>'req_level')::int, 0) > 0 THEN (data->>'req_level')::bigint
                                WHEN entry_type = 'npc' AND COALESCE((data->>'min_level')::int, 0) > 0 THEN (data->>'min_level')::bigint
                                ELSE NULL
                            END) AS min_lvl,
                            MAX(CASE
                                WHEN entry_type = 'quest' THEN COALESCE((data->>'quest_level')::bigint, 0)
                                WHEN entry_type = 'npc' THEN COALESCE((data->>'max_level')::bigint, 0)
                                ELSE 0
                            END) AS max_lvl
                     FROM codex_entries
                     WHERE flavor = $1
                       AND entry_type IN ('quest', 'npc', 'object')
                       AND zone_name <> ''
                     GROUP BY zone_name
                     ORDER BY COUNT(*) DESC
                     LIMIT 80",
                    &[&flavor],
                )
                .await
        };
        if let Ok(rows) = rows_res {
            for r in rows {
                let z: String = r.get(0);
                list.push(CodexZoneSummary {
                    is_custom_forever: is_custom_forever_zone(&z),
                    zone_name: z,
                    quest_count: r.get(1),
                    npc_count: r.get(2),
                    object_count: r.get(3),
                    min_level: r.get::<_, Option<i64>>(4).unwrap_or(0),
                    max_level: r.get::<_, Option<i64>>(5).unwrap_or(0),
                });
            }
        }
    }

    (
        StatusCode::OK,
        [(
            axum::http::header::CACHE_CONTROL,
            "public, max-age=120, stale-while-revalidate=300",
        )],
        Json(list),
    )
}

pub async fn search_codex(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<CodexSearchQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let kind = q.kind.trim().to_ascii_lowercase();
    let limit = q.limit.unwrap_or(48).clamp(1, 100);
    let is_browse = q.q.trim().is_empty();
    let cache_key = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        flavor,
        kind,
        q.zone.trim().to_ascii_lowercase(),
        q.slot.map(|s| s.to_string()).unwrap_or_default(),
        limit,
        if q.include_unverified { "u1" } else { "u0" },
        q.q.trim().to_ascii_lowercase()
    );

    static SEARCH_CACHE: std::sync::OnceLock<crate::ttl_cache::TtlCache<CodexSearchResponse>> =
        std::sync::OnceLock::new();
    let cache = SEARCH_CACHE.get_or_init(|| {
        crate::ttl_cache::TtlCache::new(256, std::time::Duration::from_secs(120))
    });

    if let Some(cached) = cache.get(&cache_key) {
        let hdr = if is_browse {
            "public, max-age=60, stale-while-revalidate=180"
        } else {
            "public, max-age=60, stale-while-revalidate=120"
        };
        return (
            StatusCode::OK,
            [(axum::http::header::CACHE_CONTROL, hdr)],
            Json(cached),
        );
    }

    let Some(client) = pg::get_client().await else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            [(axum::http::header::CACHE_CONTROL, "no-store")],
            Json(CodexSearchResponse {
                flavor,
                query: q.q,
                kind,
                results: Vec::new(),
            }),
        );
    };

    let mut results = query_codex_search_with_slot(
        &client,
        &flavor,
        &q.q,
        &kind,
        &q.zone,
        q.slot,
        limit,
        q.include_unverified,
    )
    .await;
    // Skip extra market price query for tiny autocomplete dropdowns (Omnibar `limit <= 10`).
    if limit > 10 {
        let item_ids: Vec<i64> = results
            .iter()
            .filter(|h| h.kind == "item")
            .map(|h| h.id)
            .collect();
        if !item_ids.is_empty() {
            let price_map = lookup_latest_market_prices(&client, &flavor, &item_ids).await;
            for h in results.iter_mut() {
                if h.kind == "item" {
                    h.market_copper = price_map.get(&h.id).copied();
                }
            }
        }
    }

    let resp = CodexSearchResponse {
        flavor,
        query: q.q,
        kind,
        results,
    };

    cache.insert(cache_key, resp.clone());

    let cache_hdr = if is_browse {
        "public, max-age=60, stale-while-revalidate=180"
    } else {
        "public, max-age=60, stale-while-revalidate=120"
    };

    (
        StatusCode::OK,
        [(axum::http::header::CACHE_CONTROL, cache_hdr)],
        Json(resp),
    )
}

pub async fn get_codex_zone_overview(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<CodexZoneQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let zone_name = q.name.trim();
    if zone_name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Zone name is required" })),
        )
            .into_response();
    }
    let viewer_uid = pg_auth::authenticate_headers_pg(&headers)
        .await
        .map(|u| u.id);
    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(resp) => return resp.into_response(),
    };
    let mut overview = query_zone_overview(&client, &flavor, zone_name).await;
    populate_viewer_votes(&client, &mut overview.comments, viewer_uid).await;
    (StatusCode::OK, Json(serde_json::to_value(overview).unwrap())).into_response()
}

fn codex_detail_cache() -> &'static crate::ttl_cache::TtlCache<serde_json::Value> {
    static CACHE: std::sync::OnceLock<crate::ttl_cache::TtlCache<serde_json::Value>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        crate::ttl_cache::TtlCache::new(512, std::time::Duration::from_secs(5 * 60))
    })
}

pub fn invalidate_codex_entity(flavor: &str, kind: &str, id: i64) {
    codex_detail_cache().remove(&format!("{kind}|{flavor}|{id}"));
}

#[allow(dead_code)]
pub fn clear_codex_detail_cache() {
    codex_detail_cache().clear();
}

fn codex_detail_cache_header(has_viewer_personalized_votes: bool) -> &'static str {
    if has_viewer_personalized_votes {
        "private, no-cache"
    } else {
        "public, max-age=300, stale-while-revalidate=600"
    }
}

fn cached_detail_has_comments(val: &serde_json::Value) -> bool {
    val.get("comments")
        .and_then(|c| c.as_array())
        .map(|a| !a.is_empty())
        .unwrap_or(false)
}

pub async fn get_codex_item(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(item_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let has_auth = headers.contains_key(axum::http::header::AUTHORIZATION)
        || headers.contains_key(axum::http::header::COOKIE);
    let cache_key = format!("item|{flavor}|{item_id}");
    if let Some(cached) = codex_detail_cache().get(&cache_key) {
        if !has_auth || !cached_detail_has_comments(&cached) {
            return (
                StatusCode::OK,
                [(
                    axum::http::header::CACHE_CONTROL,
                    codex_detail_cache_header(false),
                )],
                Json(cached),
            )
                .into_response();
        }
    }

    let viewer_uid = if has_auth {
        pg_auth::authenticate_headers_pg(&headers)
            .await
            .map(|u| u.id)
    } else {
        None
    };

    let existing = if let Some(client) = pg::get_client().await {
        let mut d_opt = query_item_detail(&client, &flavor, item_id).await;
        if let (Some(ref mut d), Some(_)) = (&mut d_opt, viewer_uid) {
            if !d.comments.is_empty() {
                populate_viewer_votes(&client, &mut d.comments, viewer_uid).await;
            }
        }
        d_opt
    } else {
        None
    };

    if let Some(detail) = existing {
        if detail.icon.is_empty()
            && !detail.crowdsourced
            && !(flavor == "forever" && item_id >= 50_000)
        {
            let st_bg = Arc::clone(&state);
            let fl_bg = flavor.clone();
            tokio::spawn(async move {
                let _ = hydrate_single_item_into_codex(&st_bg, &fl_bg, item_id).await;
                invalidate_codex_entity(&fl_bg, "item", item_id);
            });
        }
        let has_personalized = viewer_uid.is_some() && !detail.comments.is_empty();
        let val = serde_json::to_value(detail).unwrap();
        if !has_personalized {
            codex_detail_cache().insert(cache_key, val.clone());
        }
        return (
            StatusCode::OK,
            [(
                axum::http::header::CACHE_CONTROL,
                codex_detail_cache_header(has_personalized),
            )],
            Json(val),
        )
            .into_response();
    }

    // Only await on-demand hydration when the item is completely absent from codex_entries.
    let _ = hydrate_single_item_into_codex(&state, &flavor, item_id).await;

    let hydrated = if let Some(client) = pg::get_client().await {
        let mut d_opt = query_item_detail(&client, &flavor, item_id).await;
        if let (Some(ref mut d), Some(_)) = (&mut d_opt, viewer_uid) {
            populate_viewer_votes(&client, &mut d.comments, viewer_uid).await;
        }
        d_opt
    } else {
        None
    };

    match hydrated {
        Some(detail) => (
            StatusCode::OK,
            [(
                axum::http::header::CACHE_CONTROL,
                codex_detail_cache_header(viewer_uid.is_some()),
            )],
            Json(serde_json::to_value(detail).unwrap()),
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            [(axum::http::header::CACHE_CONTROL, "public, max-age=60")],
            Json(serde_json::json!({ "error": format!("Item #{} not yet discovered in {} Codex", item_id, flavor) })),
        )
            .into_response(),
    }
}

pub async fn get_codex_quest(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(quest_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let has_auth = headers.contains_key(axum::http::header::AUTHORIZATION)
        || headers.contains_key(axum::http::header::COOKIE);
    let cache_key = format!("quest|{flavor}|{quest_id}");
    if let Some(cached) = codex_detail_cache().get(&cache_key) {
        if !has_auth || !cached_detail_has_comments(&cached) {
            return (
                StatusCode::OK,
                [(
                    axum::http::header::CACHE_CONTROL,
                    codex_detail_cache_header(false),
                )],
                Json(cached),
            )
                .into_response();
        }
    }
    let viewer_uid = if has_auth {
        pg_auth::authenticate_headers_pg(&headers)
            .await
            .map(|u| u.id)
    } else {
        None
    };
    let detail_opt = if let Some(client) = pg::get_client().await {
        let mut d_opt = query_quest_detail(&client, &flavor, quest_id).await;
        if let (Some(ref mut d), Some(_)) = (&mut d_opt, viewer_uid) {
            if !d.comments.is_empty() {
                populate_viewer_votes(&client, &mut d.comments, viewer_uid).await;
            }
        }
        d_opt
    } else {
        None
    };
    match detail_opt {
        Some(detail) => {
            let has_personalized = viewer_uid.is_some() && !detail.comments.is_empty();
            let val = serde_json::to_value(detail).unwrap();
            if !has_personalized {
                codex_detail_cache().insert(cache_key, val.clone());
            }
            (
                StatusCode::OK,
                [(
                    axum::http::header::CACHE_CONTROL,
                    codex_detail_cache_header(has_personalized),
                )],
                Json(val),
            )
                .into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            [(axum::http::header::CACHE_CONTROL, "public, max-age=60")],
            Json(serde_json::json!({ "error": format!("Quest #{} not yet discovered in {} Codex", quest_id, flavor) })),
        )
            .into_response(),
    }
}

pub async fn get_codex_npc(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(npc_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let has_auth = headers.contains_key(axum::http::header::AUTHORIZATION)
        || headers.contains_key(axum::http::header::COOKIE);
    let cache_key = format!("npc|{flavor}|{npc_id}");
    if let Some(cached) = codex_detail_cache().get(&cache_key) {
        if !has_auth || !cached_detail_has_comments(&cached) {
            return (
                StatusCode::OK,
                [(
                    axum::http::header::CACHE_CONTROL,
                    codex_detail_cache_header(false),
                )],
                Json(cached),
            )
                .into_response();
        }
    }
    let viewer_uid = if has_auth {
        pg_auth::authenticate_headers_pg(&headers)
            .await
            .map(|u| u.id)
    } else {
        None
    };
    let (market_prices, detail_opt) = if let Some(client) = pg::get_client().await {
        let mut d_opt = query_npc_detail(&client, &flavor, npc_id).await;
        let mut ids: Vec<i64> = Vec::new();
        if let Some(ref mut d) = d_opt {
            if viewer_uid.is_some() && !d.comments.is_empty() {
                populate_viewer_votes(&client, &mut d.comments, viewer_uid).await;
            }
            ids.extend(d.loot.iter().map(|l| l.item_id));
            ids.extend(d.vendor_items.iter().map(|v| v.item_id));
        }
        let prices = if ids.is_empty() {
            HashMap::new()
        } else {
            lookup_latest_market_prices(&client, &flavor, &ids).await
        };
        (prices, d_opt)
    } else {
        (HashMap::new(), None)
    };

    match detail_opt {
        Some(mut detail) => {
            let mut ev_sum = 0.0_f64;
            for l in detail.loot.iter_mut() {
                l.market_copper = market_prices.get(&l.item_id).copied();
                if !l.is_quest_only {
                    if let Some(pct) = l.drop_pct {
                        let unit_val = l.market_copper.unwrap_or(0).max(l.sell_copper);
                        if unit_val > 0 {
                            ev_sum += (pct / 100.0) * (unit_val as f64);
                        }
                    }
                }
            }
            detail.avg_value_copper = if ev_sum > 0.0 {
                Some(ev_sum.round() as i64)
            } else {
                None
            };
            for v in detail.vendor_items.iter_mut() {
                v.market_copper = market_prices.get(&v.item_id).copied();
            }
            let has_personalized = viewer_uid.is_some() && !detail.comments.is_empty();
            let val = serde_json::to_value(detail).unwrap();
            if !has_personalized {
                codex_detail_cache().insert(cache_key, val.clone());
            }
            (
                StatusCode::OK,
                [(
                    axum::http::header::CACHE_CONTROL,
                    codex_detail_cache_header(has_personalized),
                )],
                Json(val),
            )
                .into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            [(axum::http::header::CACHE_CONTROL, "public, max-age=60")],
            Json(serde_json::json!({ "error": format!("NPC #{} not yet discovered in {} Codex", npc_id, flavor) })),
        )
            .into_response(),
    }
}

pub async fn get_codex_object(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(object_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let has_auth = headers.contains_key(axum::http::header::AUTHORIZATION)
        || headers.contains_key(axum::http::header::COOKIE);
    let cache_key = format!("object|{flavor}|{object_id}");
    if let Some(cached) = codex_detail_cache().get(&cache_key) {
        if !has_auth || !cached_detail_has_comments(&cached) {
            return (
                StatusCode::OK,
                [(
                    axum::http::header::CACHE_CONTROL,
                    codex_detail_cache_header(false),
                )],
                Json(cached),
            )
                .into_response();
        }
    }
    let viewer_uid = if has_auth {
        pg_auth::authenticate_headers_pg(&headers)
            .await
            .map(|u| u.id)
    } else {
        None
    };
    let (prices, detail_opt) = if let Some(client) = pg::get_client().await {
        let mut d_opt = query_object_detail(&client, &flavor, object_id).await;
        let mut ids: Vec<i64> = Vec::new();
        if let Some(ref mut d) = d_opt {
            if viewer_uid.is_some() && !d.comments.is_empty() {
                populate_viewer_votes(&client, &mut d.comments, viewer_uid).await;
            }
            ids.extend(d.loot.iter().map(|l| l.item_id));
        }
        let prices = if ids.is_empty() {
            HashMap::new()
        } else {
            lookup_latest_market_prices(&client, &flavor, &ids).await
        };
        (prices, d_opt)
    } else {
        (HashMap::new(), None)
    };

    match detail_opt {
        Some(mut detail) => {
            let mut ev_sum = 0.0_f64;
            for l in detail.loot.iter_mut() {
                l.market_copper = prices.get(&l.item_id).copied();
                if !l.is_quest_only {
                    if let Some(pct) = l.drop_pct {
                        let unit_val = l.market_copper.unwrap_or(0).max(l.sell_copper);
                        if unit_val > 0 {
                            ev_sum += (pct / 100.0) * (unit_val as f64);
                        }
                    }
                }
            }
            detail.avg_value_copper = if ev_sum > 0.0 {
                Some(ev_sum.round() as i64)
            } else {
                None
            };
            let has_personalized = viewer_uid.is_some() && !detail.comments.is_empty();
            let val = serde_json::to_value(detail).unwrap();
            if !has_personalized {
                codex_detail_cache().insert(cache_key, val.clone());
            }
            (
                StatusCode::OK,
                [(
                    axum::http::header::CACHE_CONTROL,
                    codex_detail_cache_header(has_personalized),
                )],
                Json(val),
            )
                .into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            [(axum::http::header::CACHE_CONTROL, "public, max-age=60")],
            Json(serde_json::json!({ "error": format!("Object #{} not yet discovered in {} Codex", object_id, flavor) })),
        )
            .into_response(),
    }
}

pub async fn get_codex_spell(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(spell_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let has_auth = headers.contains_key(axum::http::header::AUTHORIZATION)
        || headers.contains_key(axum::http::header::COOKIE);
    let cache_key = format!("spell|{flavor}|{spell_id}");
    if let Some(cached) = codex_detail_cache().get(&cache_key) {
        if !has_auth || !cached_detail_has_comments(&cached) {
            return (
                StatusCode::OK,
                [(
                    axum::http::header::CACHE_CONTROL,
                    codex_detail_cache_header(false),
                )],
                Json(cached),
            )
                .into_response();
        }
    }
    let viewer_uid = if has_auth {
        pg_auth::authenticate_headers_pg(&headers)
            .await
            .map(|u| u.id)
    } else {
        None
    };

    let existing = if let Some(client) = pg::get_client().await {
        let mut d_opt = query_spell_detail(&client, &flavor, spell_id).await;
        if let (Some(ref mut d), Some(_)) = (&mut d_opt, viewer_uid) {
            if !d.comments.is_empty() {
                populate_viewer_votes(&client, &mut d.comments, viewer_uid).await;
            }
        }
        d_opt
    } else {
        None
    };

    if let Some(detail) = existing {
        if detail.icon.is_empty() && !(flavor == "forever" && spell_id >= 50_000) {
            let st_bg = Arc::clone(&state);
            let fl_bg = flavor.clone();
            tokio::spawn(async move {
                let _ = hydrate_single_spell_into_codex(&st_bg, &fl_bg, spell_id).await;
                invalidate_codex_entity(&fl_bg, "spell", spell_id);
            });
        }
        let has_personalized = viewer_uid.is_some() && !detail.comments.is_empty();
        let val = serde_json::to_value(detail).unwrap();
        if !has_personalized {
            codex_detail_cache().insert(cache_key, val.clone());
        }
        return (
            StatusCode::OK,
            [(
                axum::http::header::CACHE_CONTROL,
                codex_detail_cache_header(has_personalized),
            )],
            Json(val),
        )
            .into_response();
    }

    let _ = hydrate_single_spell_into_codex(&state, &flavor, spell_id).await;

    let hydrated = if let Some(client) = pg::get_client().await {
        let mut d_opt = query_spell_detail(&client, &flavor, spell_id).await;
        if let (Some(ref mut d), Some(_)) = (&mut d_opt, viewer_uid) {
            populate_viewer_votes(&client, &mut d.comments, viewer_uid).await;
        }
        d_opt
    } else {
        None
    };

    match hydrated {
        Some(detail) => (
            StatusCode::OK,
            [(
                axum::http::header::CACHE_CONTROL,
                codex_detail_cache_header(viewer_uid.is_some()),
            )],
            Json(serde_json::to_value(detail).unwrap()),
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            [(axum::http::header::CACHE_CONTROL, "public, max-age=60")],
            Json(serde_json::json!({ "error": format!("Spell #{} not yet discovered in {} Codex", spell_id, flavor) })),
        )
            .into_response(),
    }
}

// ============================================================================
// Comment HTTP Handlers
// ============================================================================

pub async fn list_codex_comments(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<CodexCommentsQuery>,
) -> impl IntoResponse {
    let Some(kind) = valid_comment_kind(&q.kind) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid entity kind" })),
        )
            .into_response();
    };
    let viewer_uid = pg_auth::authenticate_headers_pg(&headers)
        .await
        .map(|u| u.id);
    let flavor = sanitize_part(&q.flavor, 24);
    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(resp) => return resp.into_response(),
    };
    let comments = query_entity_comments_for_viewer(&client, &flavor, kind, q.id, viewer_uid).await;
    (StatusCode::OK, Json(serde_json::json!({ "comments": comments }))).into_response()
}

pub async fn post_codex_comment(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<PostCodexCommentRequest>,
) -> impl IntoResponse {
    let Some(user) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to post Codex comments." })),
        )
            .into_response();
    };
    let Some(kind) = valid_comment_kind(&req.kind) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid entity kind" })),
        )
            .into_response();
    };
    let body = req.body.trim();
    if body.len() < 3 || body.len() > 4000 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Comment must be between 3 and 4,000 characters." })),
        )
            .into_response();
    }
    if req.id <= 0 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid entity ID" })),
        )
            .into_response();
    }

    let flavor = sanitize_part(&req.flavor, 24);
    let patch_tag = req
        .patch_tag
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                .take(16)
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_patch_for_flavor(&flavor).to_string());
    let handle = public_author_handle(&user.battletag);
    let now = now_secs() as i64;
    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(resp) => return resp.into_response(),
    };

    if let Some(pid) = req.parent_id {
        let parent_exists: bool = client
            .query_one(
                "SELECT EXISTS(
                    SELECT 1 FROM codex_comments
                    WHERE id = $1 AND flavor = $2 AND entity_kind = $3 AND entity_id = $4
                 )",
                &[&pid, &flavor, &kind, &req.id],
            )
            .await
            .ok()
            .map(|r| r.get::<_, bool>(0))
            .unwrap_or(false);
        if !parent_exists {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Parent comment thread not found on this Codex entry." })),
            )
                .into_response();
        }
    }

    let row = match client
        .query_one(
            "INSERT INTO codex_comments (
                flavor, entity_kind, entity_id, parent_id, author_user_id,
                author_battletag, body, patch_tag, updated_at, is_deleted, created_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 0, FALSE, $9)
             RETURNING id",
            &[
                &flavor,
                &kind,
                &req.id,
                &req.parent_id,
                &user.id,
                &handle,
                &body,
                &patch_tag,
                &now,
            ],
        )
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("Failed saving comment: {}", pg::fmt_pg_err(&e)) })),
            )
                .into_response();
        }
    };
    let id: i64 = row.get(0);
    invalidate_codex_entity(&flavor, kind, req.id);
    let comment = CodexComment {
        id,
        flavor,
        entity_kind: kind.to_string(),
        entity_id: req.id,
        parent_id: req.parent_id,
        author_user_id: user.id,
        author_name: handle.clone(),
        author_battletag: handle,
        body: body.to_string(),
        patch_tag,
        score: 0,
        viewer_vote: 0,
        is_deleted: false,
        created_at: now,
        updated_at: 0,
    };
    (StatusCode::OK, Json(serde_json::to_value(comment).unwrap())).into_response()
}

pub async fn edit_codex_comment(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(comment_id): AxumPath<i64>,
    Json(req): Json<EditCodexCommentRequest>,
) -> impl IntoResponse {
    let Some(user) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        )
            .into_response();
    };
    let body = req.body.trim();
    if body.len() < 3 || body.len() > 4000 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Comment must be between 3 and 4,000 characters." })),
        )
            .into_response();
    }
    let now = now_secs() as i64;
    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(resp) => return resp.into_response(),
    };
    let changed = client
        .execute(
            "UPDATE codex_comments
             SET body = $1, updated_at = $2
             WHERE id = $3 AND author_user_id = $4 AND NOT is_deleted",
            &[&body, &now, &comment_id, &user.id],
        )
        .await
        .unwrap_or(0);
    if changed == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Comment not found or not owned by you." })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "id": comment_id,
            "body": body,
            "updatedAt": now,
        })),
    )
        .into_response()
}

pub async fn vote_codex_comment(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(comment_id): AxumPath<i64>,
    Json(req): Json<VoteCodexCommentRequest>,
) -> impl IntoResponse {
    let Some(user) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to vote on Codex comments." })),
        )
            .into_response();
    };
    let desired = req.vote.clamp(-1, 1) as i16;
    let now = now_secs() as i64;
    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(resp) => return resp.into_response(),
    };

    let exists = crate::db::codex_repo::comment_exists_active(&client, comment_id).await;
    if !exists {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Comment not found." })),
        )
            .into_response();
    }

    let current_vote: i16 = client
        .query_opt(
            "SELECT vote FROM codex_comment_votes WHERE comment_id = $1 AND user_id = $2",
            &[&comment_id, &user.id],
        )
        .await
        .ok()
        .flatten()
        .map(|r| r.get::<_, i16>(0))
        .unwrap_or(0);

    let effective_vote: i64 = if desired == 0 || desired == current_vote {
        let _ = crate::db::codex_repo::delete_comment_vote(&client, comment_id, user.id).await;
        0
    } else {
        let _ = client
            .execute(
                "INSERT INTO codex_comment_votes (comment_id, user_id, vote, created_at)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (comment_id, user_id) DO UPDATE SET
                    vote = EXCLUDED.vote,
                    created_at = EXCLUDED.created_at",
                &[&comment_id, &user.id, &desired, &now],
            )
            .await;
        desired as i64
    };

    let score: i64 = client
        .query_one(
            "SELECT COALESCE(SUM(vote), 0)::BIGINT FROM codex_comment_votes WHERE comment_id = $1",
            &[&comment_id],
        )
        .await
        .ok()
        .map(|r| r.get::<_, i64>(0))
        .unwrap_or(0);

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "commentId": comment_id,
            "score": score,
            "viewerVote": effective_vote,
        })),
    )
        .into_response()
}

pub async fn delete_codex_comment(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(comment_id): AxumPath<i64>,
) -> impl IntoResponse {
    let Some(user) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Authentication required" })),
        )
            .into_response();
    };

    let now = now_secs() as i64;
    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(resp) => return resp.into_response(),
    };
    let has_replies = crate::db::codex_repo::comment_has_replies(&client, comment_id).await;

    if has_replies {
        let changed = client
            .execute(
                "UPDATE codex_comments
                 SET is_deleted = TRUE, body = '[deleted]', author_battletag = '[deleted]', updated_at = $3
                 WHERE id = $1 AND author_user_id = $2",
                &[&comment_id, &user.id, &now],
            )
            .await
            .unwrap_or(0);
        if changed == 0 {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "Comment not found or not owned by you" })),
            )
                .into_response();
        }
        return (
            StatusCode::OK,
            Json(serde_json::json!({ "ok": true, "softDeleted": true })),
        )
            .into_response();
    }

    let changed = client
        .execute(
            "DELETE FROM codex_comments WHERE id = $1 AND author_user_id = $2",
            &[&comment_id, &user.id],
        )
        .await
        .unwrap_or(0);
    if changed == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Comment not found or not owned by you" })),
        )
            .into_response();
    }
    let _ = crate::db::codex_repo::delete_comment_votes_for_comment(&client, comment_id).await;
    (
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "softDeleted": false })),
    )
        .into_response()
}

pub async fn ingest_codex_batch(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let Some(authed) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": "Sign in with Battle.net to sync Codex discoveries."
            })),
        )
            .into_response();
    };

    let json_bytes = match crate::security::maybe_decompress_gzip_bounded(
        &headers,
        &body,
        crate::security::MAX_DECOMPRESSED_INGEST_BYTES,
    ) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response();
        }
    };

    let payload: CodexIngestPayload = match serde_json::from_slice(&json_bytes) {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": format!("Invalid JSON: {}", e) })),
            )
                .into_response();
        }
    };

    let ts = now_secs();
    let flavor = sanitize_part(&payload.flavor, 24);
    let batch_sha = resolve_batch_sha256(&payload, Some(&json_bytes));

    let mut client = match pg::require_client().await {
        Ok(c) => c,
        Err(resp) => return resp.into_response(),
    };

    if has_codex_contribution_hash(&client, &flavor, &authed.battletag, &batch_sha).await {
        let dup_resp = CodexIngestResponse {
            ok: true,
            items_upserted: 0,
            quests_upserted: 0,
            npcs_upserted: 0,
            objects_upserted: 0,
            spells_upserted: 0,
            recipes_upserted: 0,
            drop_samples_added: 0,
            duplicate: true,
            batch_sha256: Some(batch_sha),
        };
        return (StatusCode::OK, Json(serde_json::to_value(dup_resp).unwrap())).into_response();
    }

    let archive_rel = archive_codex_batch_gz(&state.codex_batches_dir, &flavor, ts, &json_bytes)
        .unwrap_or_default();

    match ingest_codex_payload_with_hash(
        &mut client,
        &payload,
        &authed.battletag,
        &archive_rel,
        &batch_sha,
        ts as i64,
    )
    .await
    {
        Ok(res) => {
            notify_market_codex_bridge();
            (StatusCode::OK, Json(serde_json::to_value(res).unwrap())).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Ingest failed: {}", e) })),
        )
            .into_response(),
    }
}

// ============================================================================
// Market <-> Codex Bidirectional Bridge, Icon Normalizer, Zone Minimap & Hydrator
// ============================================================================

static BRIDGE_WAKE_FLAG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn notify_market_codex_bridge() {
    BRIDGE_WAKE_FLAG.store(true, Ordering::Relaxed);
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingMarketItemsQuery {
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn list_missing_market_items(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<MissingMarketItemsQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let max_out = q.limit.unwrap_or(15_000).clamp(1, 25_000);

    let (market_ids, verified_ids): (Vec<i64>, HashSet<i64>) = match pg::get_client().await {
        Some(client) => {
            let m_ids: Vec<i64> = client
                .query(
                    "SELECT item_id
                     FROM candles
                     WHERE flavor = $1 AND item_id > 0
                     GROUP BY item_id
                     ORDER BY MAX(last_seen_ts) DESC
                     LIMIT 30000",
                    &[&flavor],
                )
                .await
                .ok()
                .map(|rs| rs.into_iter().map(|r| r.get::<_, i64>(0)).collect())
                .unwrap_or_default();

            let v_ids: HashSet<i64> = client
                .query(
                    "SELECT entry_id
                     FROM codex_entries
                     WHERE flavor = $1 AND entry_type = 'item'
                       AND COALESCE(data->>'crowdsourced', '') IN ('true', '1')
                       AND name <> ''
                       AND COALESCE(data->>'tooltip_lower', '') <> ''",
                    &[&flavor],
                )
                .await
                .ok()
                .map(|rs| rs.into_iter().map(|r| r.get::<_, i64>(0)).collect())
                .unwrap_or_default();
            (m_ids, v_ids)
        }
        None => (Vec::new(), HashSet::new()),
    };

    let total_market = market_ids.len();
    let all_missing: Vec<i64> = market_ids
        .into_iter()
        .filter(|id| !verified_ids.contains(id))
        .collect();
    let missing_count = all_missing.len();
    let item_ids: Vec<i64> = all_missing.into_iter().take(max_out).collect();

    Json(serde_json::json!({
        "flavor": flavor,
        "totalMarketItems": total_market,
        "missingCount": missing_count,
        "itemIds": item_ids,
    }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexItemsBriefQuery {
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
    #[serde(default)]
    pub ids: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexItemBrief {
    pub id: i64,
    pub name: String,
    pub quality: i64,
    pub item_level: i64,
    pub req_level: i64,
    pub type_label: String,
    pub subtype_label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    pub crowdsourced: bool,
}

pub async fn get_codex_items_brief(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<CodexItemsBriefQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let parsed_ids: Vec<i64> = q
        .ids
        .split(',')
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .filter(|&id| id > 0)
        .take(400)
        .collect();

    let mut out: HashMap<String, CodexItemBrief> = HashMap::new();
    if parsed_ids.is_empty() {
        return (
            StatusCode::OK,
            [(
                axum::http::header::CACHE_CONTROL,
                "public, max-age=300, stale-while-revalidate=600",
            )],
            Json(serde_json::json!({ "flavor": flavor, "items": out })),
        );
    }

    if let Some(client) = pg::get_client().await {
        if let Ok(rows) = client
            .query(
                "SELECT entry_id, name, icon, data::TEXT
                 FROM codex_entries
                 WHERE flavor = $1 AND entry_type = 'item' AND entry_id = ANY($2)",
                &[&flavor, &parsed_ids],
            )
            .await
        {
            for r in rows {
                let id: i64 = r.get(0);
                let raw_icon: String = r.get(2);
                let data = parse_data_json(&r.get::<_, String>(3));
                out.insert(
                    id.to_string(),
                    CodexItemBrief {
                        id,
                        name: r.get(1),
                        quality: j_i64_or(&data, "quality", 1),
                        item_level: j_i64(&data, "item_level"),
                        req_level: j_i64(&data, "req_level"),
                        type_label: j_str(&data, "type_label"),
                        subtype_label: j_str(&data, "subtype_label"),
                        icon: normalize_wow_icon_slug(&raw_icon),
                        crowdsourced: j_bool(&data, "crowdsourced"),
                    },
                );
            }
        }
    }

    (
        StatusCode::OK,
        [(
            axum::http::header::CACHE_CONTROL,
            "public, max-age=300, stale-while-revalidate=600",
        )],
        Json(serde_json::json!({
            "flavor": flavor,
            "items": out,
        })),
    )
}

/// Normalizes WoW icon texture paths (`Interface\Icons\INV_Sword_39`, `inv_sword_39.blp`, etc.)
/// into lowercase canonical icon slugs (`inv_sword_39`).
pub fn normalize_wow_icon_slug(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/");
    if s.is_empty() {
        return String::new();
    }
    if let Some(idx) = s.rfind('/') {
        s = s[idx + 1..].to_string();
    }
    for ext in [".blp", ".BLP", ".tga", ".TGA", ".jpg", ".JPG", ".png", ".PNG"] {
        if let Some(stripped) = s.strip_suffix(ext) {
            s = stripped.to_string();
            break;
        }
    }
    s.trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(64)
        .collect()
}

pub fn hash_zone_entity_id(zone_name: &str) -> i64 {
    let mut hash: u32 = 0x811c_9dc5;
    let clean = zone_name.trim().to_lowercase();
    for ch in clean.encode_utf16() {
        hash ^= ch as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let shifted = hash >> 1;
    (if shifted == 0 { 1 } else { shifted }) as i64
}

/// Batch PK-indexed lookup of Codex item metadata for `/api/v1/market` enrichment.
/// Queries ONLY the requested `item_ids` in `flavor` (with `classic_era` fallback
/// solely for missing Forever IDs < 50_000) instead of scanning all 313k items.
pub async fn lookup_codex_market_metas(
    client: &Client,
    flavor: &str,
    item_ids: &[i64],
) -> HashMap<u32, CodexMarketItemMeta> {
    let mut out: HashMap<u32, CodexMarketItemMeta> = HashMap::new();
    if item_ids.is_empty() {
        return out;
    }
    if let Ok(rows) = client
        .query(
            "SELECT entry_id, name, icon, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'item' AND entry_id = ANY($2)",
            &[&flavor, &item_ids],
        )
        .await
    {
        for r in rows {
            let iid: i64 = r.get(0);
            let Ok(id_u32) = u32::try_from(iid) else {
                continue;
            };
            let raw_icon: String = r.get(2);
            let data = parse_data_json(&r.get::<_, String>(3));
            out.insert(
                id_u32,
                CodexMarketItemMeta {
                    name: r.get(1),
                    quality: j_i64_or(&data, "quality", 1),
                    icon: normalize_wow_icon_slug(&raw_icon),
                    item_level: j_i64(&data, "item_level"),
                    req_level: j_i64(&data, "req_level"),
                    type_label: j_str(&data, "type_label"),
                    subtype_label: j_str(&data, "subtype_label"),
                    equip_loc: j_str(&data, "equip_loc"),
                    sell_copper: j_i64(&data, "sell_copper"),
                },
            );
        }
    }
    // For Forever realms, fill any missing pre-50k vanilla item metadata from classic_era.
    if flavor == "forever" {
        let missing: Vec<i64> = item_ids
            .iter()
            .copied()
            .filter(|&id| id > 0 && id < 50_000 && !out.contains_key(&(id as u32)))
            .collect();
        if !missing.is_empty() {
            if let Ok(rows) = client
                .query(
                    "SELECT entry_id, name, icon, data::TEXT
                     FROM codex_entries
                     WHERE flavor = 'classic_era' AND entry_type = 'item' AND entry_id = ANY($1)",
                    &[&missing],
                )
                .await
            {
                for r in rows {
                    let iid: i64 = r.get(0);
                    let Ok(id_u32) = u32::try_from(iid) else {
                        continue;
                    };
                    let raw_icon: String = r.get(2);
                    let data = parse_data_json(&r.get::<_, String>(3));
                    out.entry(id_u32).or_insert_with(|| CodexMarketItemMeta {
                        name: r.get(1),
                        quality: j_i64_or(&data, "quality", 1),
                        icon: normalize_wow_icon_slug(&raw_icon),
                        item_level: j_i64(&data, "item_level"),
                        req_level: j_i64(&data, "req_level"),
                        type_label: j_str(&data, "type_label"),
                        subtype_label: j_str(&data, "subtype_label"),
                        equip_loc: j_str(&data, "equip_loc"),
                        sell_copper: j_i64(&data, "sell_copper"),
                    });
                }
            }
        }
    }
    out
}

/// Batch lookup of latest AH buyout price in copper for a slice of item IDs.
pub async fn lookup_latest_market_prices(
    client: &Client,
    flavor: &str,
    item_ids: &[i64],
) -> HashMap<i64, i64> {
    let mut out = HashMap::new();
    let clean_ids: Vec<i64> = item_ids
        .iter()
        .copied()
        .filter(|&id| id > 0)
        .take(150)
        .collect();
    if clean_ids.is_empty() {
        return out;
    }
    let all_fl = flavor.is_empty() || flavor == "all";
    if let Ok(rows) = client
        .query(
            "SELECT DISTINCT ON (item_id) item_id, close_copper
             FROM candles
             WHERE ($1 OR flavor = $2) AND item_id = ANY($3)
             ORDER BY item_id, last_seen_ts DESC, day DESC",
            &[&all_fl, &flavor, &clean_ids],
        )
        .await
    {
        for r in rows {
            let iid: i64 = r.get(0);
            let copper: i64 = r.get(1);
            if copper > 0 {
                out.insert(iid, copper);
            }
        }
    }
    out
}

async fn query_codex_item_market_summary(
    client: &Client,
    flavor: &str,
    item_id: i64,
) -> Option<CodexMarketPriceSummary> {
    let row = client
        .query_opt(
            "SELECT region, ruleset, realm, close_copper, low_copper, high_copper, day, volume_qty
             FROM candles
             WHERE flavor = $1 AND item_id = $2
             ORDER BY last_seen_ts DESC, day DESC
             LIMIT 1",
            &[&flavor, &item_id],
        )
        .await
        .ok()
        .flatten()?;

    let p_region: String = row.get(0);
    let p_ruleset: String = row.get(1);
    let p_realm: String = row.get(2);
    let p_close: i64 = row.get(3);
    let p_low: i64 = row.get(4);
    let p_high: i64 = row.get(5);
    let p_day: String = row.get(6);
    let p_qty: Option<i64> = row.get(7);

    let mut candles: Vec<(String, u64, u64, u64)> = client
        .query(
            "SELECT day, low_copper, high_copper, close_copper
             FROM candles
             WHERE flavor = $1 AND region = $2 AND ruleset = $3 AND realm = $4 AND item_id = $5
             ORDER BY day DESC
             LIMIT 30",
            &[&flavor, &p_region, &p_ruleset, &p_realm, &item_id],
        )
        .await
        .ok()
        .map(|rs| {
            rs.into_iter()
                .map(|r| {
                    (
                        r.get::<_, String>(0),
                        r.get::<_, i64>(1).max(0) as u64,
                        r.get::<_, i64>(2).max(0) as u64,
                        r.get::<_, i64>(3).max(0) as u64,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    candles.reverse();

    let (min_30d, max_30d) = if !candles.is_empty() {
        let lo = candles.iter().map(|c| c.1).min().unwrap_or(p_low as u64) as i64;
        let hi = candles.iter().map(|c| c.2).max().unwrap_or(p_high as u64) as i64;
        (lo, hi)
    } else {
        (p_low, p_high)
    };

    let realms: Vec<CodexRealmPriceRow> = client
        .query(
            "SELECT c.realm, c.ruleset, c.close_copper, c.low_copper, c.high_copper, c.day, c.volume_qty
             FROM candles c
             INNER JOIN (
                 SELECT region, ruleset, realm, MAX(day) AS max_day
                 FROM candles
                 WHERE flavor = $1 AND item_id = $2
                 GROUP BY region, ruleset, realm
             ) latest
               ON c.region = latest.region
              AND c.ruleset = latest.ruleset
              AND c.realm = latest.realm
              AND c.day = latest.max_day
             WHERE c.flavor = $1 AND c.item_id = $2
             ORDER BY c.last_seen_ts DESC
             LIMIT 16",
            &[&flavor, &item_id],
        )
        .await
        .ok()
        .map(|rs| {
            rs.into_iter()
                .map(|r| CodexRealmPriceRow {
                    realm: r.get(0),
                    ruleset: r.get(1),
                    latest_copper: r.get(2),
                    low_copper: r.get(3),
                    high_copper: r.get(4),
                    day: r.get(5),
                    qty: r.get(6),
                })
                .collect()
        })
        .unwrap_or_default();

    Some(CodexMarketPriceSummary {
        realm: p_realm,
        latest_copper: p_close,
        low_copper: min_30d,
        high_copper: max_30d,
        day: p_day,
        qty: p_qty,
        candles,
        realms,
    })
}

pub async fn query_zone_overview(
    client: &Client,
    flavor: &str,
    raw_zone: &str,
) -> CodexZoneOverview {
    let zone_trim = raw_zone.trim();
    let all_fl = flavor.is_empty() || flavor == "all";

    let canonical_zone: String = client
        .query_opt(
            "SELECT zone_name FROM codex_entries
             WHERE ($1 OR flavor = $2)
               AND entry_type IN ('npc', 'quest', 'object')
               AND LOWER(zone_name) = LOWER($3)
             LIMIT 1",
            &[&all_fl, &flavor, &zone_trim],
        )
        .await
        .ok()
        .flatten()
        .map(|r| r.get::<_, String>(0))
        .unwrap_or_else(|| zone_trim.to_string());

    let quest_giver_npcs: HashSet<i64> = client
        .query(
            "SELECT DISTINCT from_id FROM codex_edges
             WHERE ($1 OR flavor = $2) AND from_type = 'npc'
               AND rel IN ('starts', 'ends') AND to_type = 'quest'",
            &[&all_fl, &flavor],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get::<_, i64>(0)).collect())
        .unwrap_or_default();

    let vendor_npcs: HashSet<i64> = client
        .query(
            "SELECT DISTINCT from_id FROM codex_edges
             WHERE ($1 OR flavor = $2) AND from_type = 'npc'
               AND rel = 'sells' AND to_type = 'item'",
            &[&all_fl, &flavor],
        )
        .await
        .ok()
        .map(|rs| rs.into_iter().map(|r| r.get::<_, i64>(0)).collect())
        .unwrap_or_default();

    let mut min_level: i64 = 0;
    let mut max_level: i64 = 0;
    let mut update_bounds = |lo: i64, hi: i64| {
        if lo > 0 && (min_level == 0 || lo < min_level) {
            min_level = lo;
        }
        if hi > max_level {
            max_level = hi;
        }
    };

    let mut npcs: Vec<CodexNpcRef> = Vec::new();
    let mut pins: Vec<CodexZoneMapPin> = Vec::new();

    if let Ok(rows) = client
        .query(
            "SELECT entry_id, name, zone_name, data::TEXT
             FROM codex_entries
             WHERE ($1 OR flavor = $2) AND entry_type = 'npc'
               AND LOWER(zone_name) = LOWER($3)
             ORDER BY COALESCE((data->>'rank')::int, 0) DESC,
                      COALESCE((data->>'kill_samples')::bigint, 0) DESC,
                      COALESCE((data->>'max_level')::int, 0) DESC
             LIMIT 120",
            &[&all_fl, &flavor, &canonical_zone],
        )
        .await
    {
        for r in rows {
            let data = parse_data_json(&r.get::<_, String>(3));
            let minl = j_i64(&data, "min_level");
            let maxl = j_i64(&data, "max_level");
            let fac = j_str(&data, "faction");
            update_bounds(minl, maxl);
            npcs.push(CodexNpcRef {
                id: r.get(0),
                name: r.get(1),
                sub_name: j_str(&data, "sub_name"),
                zone_name: r.get(2),
                min_level: minl,
                max_level: maxl,
                rank: npc_rank_from_data(&data),
                faction: npc_faction_label(&fac),
                x: j_f64(&data, "x"),
                y: j_f64(&data, "y"),
            });
        }
    }

    // Gather multi-spawn NPC pins in this zone
    let mut pinned_npc_ids = HashSet::new();
    if let Ok(rows) = client
        .query(
            "SELECT s.entity_id, COALESCE(n.name, 'NPC #' || s.entity_id),
                    COALESCE(n.data::TEXT, '{}'), s.x_avg, s.y_avg, s.samples
             FROM codex_spawns s
             LEFT JOIN codex_entries n
               ON n.flavor = s.flavor AND n.entry_type = 'npc' AND n.entry_id = s.entity_id
             WHERE ($1 OR s.flavor = $2) AND s.entity_type = 'npc'
               AND LOWER(s.zone_name) = LOWER($3) AND s.x_avg > 0 AND s.y_avg > 0
             ORDER BY COALESCE((n.data->>'rank')::int, 0) DESC, s.samples DESC
             LIMIT 180",
            &[&all_fl, &flavor, &canonical_zone],
        )
        .await
    {
        for r in rows {
            let nid: i64 = r.get(0);
            let data = parse_data_json(&r.get::<_, String>(2));
            let rank = npc_rank_from_data(&data);
            let fac = j_str(&data, "faction");
            let cat = if quest_giver_npcs.contains(&nid) {
                "quest"
            } else if rank >= 3 {
                "boss"
            } else if rank == 2 || rank == 4 {
                "rare"
            } else if vendor_npcs.contains(&nid) {
                "vendor"
            } else {
                "npc"
            };
            pinned_npc_ids.insert(nid);
            pins.push(CodexZoneMapPin {
                kind: "npc".to_string(),
                id: nid,
                name: r.get(1),
                sub_name: j_str(&data, "sub_name"),
                category: cat.to_string(),
                rank,
                faction: npc_faction_label(&fac),
                min_level: j_i64(&data, "min_level"),
                max_level: j_i64(&data, "max_level"),
                x: r.get(3),
                y: r.get(4),
                seen_count: r.get(5),
            });
        }
    }

    // Fallback to primary (x, y) on codex_entries if no spawn-cell rows exist yet
    for n in &npcs {
        if !pinned_npc_ids.contains(&n.id) && n.x > 0.0 && n.y > 0.0 {
            let cat = if quest_giver_npcs.contains(&n.id) {
                "quest"
            } else if n.rank >= 3 {
                "boss"
            } else if n.rank == 2 || n.rank == 4 {
                "rare"
            } else if vendor_npcs.contains(&n.id) {
                "vendor"
            } else {
                "npc"
            };
            pins.push(CodexZoneMapPin {
                kind: "npc".to_string(),
                id: n.id,
                name: n.name.clone(),
                sub_name: n.sub_name.clone(),
                category: cat.to_string(),
                rank: n.rank,
                faction: n.faction.clone(),
                min_level: n.min_level,
                max_level: n.max_level,
                x: n.x,
                y: n.y,
                seen_count: 1,
            });
        }
    }

    let mut objects: Vec<CodexObjectRef> = Vec::new();
    let mut pinned_obj_ids = HashSet::new();
    if let Ok(rows) = client
        .query(
            "SELECT entry_id, name, zone_name, data::TEXT
             FROM codex_entries
             WHERE ($1 OR flavor = $2) AND entry_type = 'object'
               AND LOWER(zone_name) = LOWER($3)
             ORDER BY COALESCE((data->>'open_samples')::bigint, 0) DESC
             LIMIT 80",
            &[&all_fl, &flavor, &canonical_zone],
        )
        .await
    {
        for r in rows {
            let data = parse_data_json(&r.get::<_, String>(3));
            let otype = {
                let s = j_str(&data, "object_type");
                if s.is_empty() {
                    "object".to_string()
                } else {
                    s
                }
            };
            objects.push(CodexObjectRef {
                id: r.get(0),
                name: r.get(1),
                object_type: otype,
                zone_name: r.get(2),
                x: j_f64(&data, "x"),
                y: j_f64(&data, "y"),
            });
        }
    }

    if let Ok(rows) = client
        .query(
            "SELECT s.entity_id, COALESCE(o.name, 'Object #' || s.entity_id),
                    COALESCE(o.data->>'object_type', 'object'),
                    s.x_avg, s.y_avg, s.samples
             FROM codex_spawns s
             LEFT JOIN codex_entries o
               ON o.flavor = s.flavor AND o.entry_type = 'object' AND o.entry_id = s.entity_id
             WHERE ($1 OR s.flavor = $2) AND s.entity_type = 'object'
               AND LOWER(s.zone_name) = LOWER($3) AND s.x_avg > 0 AND s.y_avg > 0
             ORDER BY s.samples DESC
             LIMIT 100",
            &[&all_fl, &flavor, &canonical_zone],
        )
        .await
    {
        for r in rows {
            let oid: i64 = r.get(0);
            pinned_obj_ids.insert(oid);
            pins.push(CodexZoneMapPin {
                kind: "object".to_string(),
                id: oid,
                name: r.get(1),
                sub_name: r.get(2),
                category: "object".to_string(),
                rank: 0,
                faction: String::new(),
                min_level: 0,
                max_level: 0,
                x: r.get(3),
                y: r.get(4),
                seen_count: r.get(5),
            });
        }
    }
    for o in &objects {
        if !pinned_obj_ids.contains(&o.id) && o.x > 0.0 && o.y > 0.0 {
            pins.push(CodexZoneMapPin {
                kind: "object".to_string(),
                id: o.id,
                name: o.name.clone(),
                sub_name: o.object_type.clone(),
                category: "object".to_string(),
                rank: 0,
                faction: String::new(),
                min_level: 0,
                max_level: 0,
                x: o.x,
                y: o.y,
                seen_count: 1,
            });
        }
    }

    let mut quests: Vec<CodexQuestRef> = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT entry_id, name, zone_name, data::TEXT
             FROM codex_entries
             WHERE ($1 OR flavor = $2) AND entry_type = 'quest'
               AND LOWER(zone_name) = LOWER($3)
             ORDER BY COALESCE((data->>'quest_level')::int, 0) ASC,
                      COALESCE((data->>'req_level')::int, 0) ASC
             LIMIT 120",
            &[&all_fl, &flavor, &canonical_zone],
        )
        .await
    {
        for r in rows {
            let data = parse_data_json(&r.get::<_, String>(3));
            let rlvl = j_i64(&data, "req_level");
            let qlvl = j_i64(&data, "quest_level");
            let races = j_f64(&data, "races");
            let fac = j_str(&data, "faction");
            update_bounds(rlvl, qlvl);
            quests.push(CodexQuestRef {
                id: r.get(0),
                name: r.get(1),
                req_level: rlvl,
                quest_level: qlvl,
                zone_name: r.get(2),
                faction: quest_faction_from_races_or_str(races, &fac),
            });
        }
    }

    // Notable drops observed in this zone
    let notable_drops: Vec<CodexItemRef> = client
        .query(
            "SELECT i.entry_id, i.name, i.icon, i.data::TEXT
             FROM codex_edges e
             INNER JOIN codex_entries n
               ON n.flavor = e.flavor AND n.entry_type = 'npc' AND n.entry_id = e.from_id
             INNER JOIN codex_entries i
               ON i.flavor = e.flavor AND i.entry_type = 'item' AND i.entry_id = e.to_id
             WHERE ($1 OR e.flavor = $2)
               AND e.from_type = 'npc' AND e.rel = 'drops' AND e.to_type = 'item'
               AND LOWER(n.zone_name) = LOWER($3)
             GROUP BY i.entry_id, i.name, i.icon, i.data
             ORDER BY COALESCE((i.data->>'quality')::int, 1) DESC,
                      COALESCE((i.data->>'item_level')::int, 0) DESC,
                      MAX(e.count) DESC
             LIMIT 24",
            &[&all_fl, &flavor, &canonical_zone],
        )
        .await
        .ok()
        .map(|rs| {
            rs.into_iter()
                .map(|r| {
                    let raw_icon: String = r.get(2);
                    let data = parse_data_json(&r.get::<_, String>(3));
                    CodexItemRef {
                        id: r.get(0),
                        name: r.get(1),
                        quality: j_i64_or(&data, "quality", 1),
                        item_level: j_i64(&data, "item_level"),
                        req_level: j_i64(&data, "req_level"),
                        type_label: j_str(&data, "type_label"),
                        subtype_label: j_str(&data, "subtype_label"),
                        icon: normalize_wow_icon_slug(&raw_icon),
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let comments_flavor = if flavor.is_empty() || flavor == "all" {
        "forever"
    } else {
        flavor
    };
    let comments = query_entity_comments(
        client,
        comments_flavor,
        "zone",
        hash_zone_entity_id(&canonical_zone),
    )
    .await;

    CodexZoneOverview {
        flavor: comments_flavor.to_string(),
        is_custom_forever: is_custom_forever_zone(&canonical_zone),
        zone_name: canonical_zone,
        min_level,
        max_level,
        pins,
        quests,
        npcs,
        objects,
        notable_drops,
        comments,
    }
}

// ============================================================================
// Upstream Tooltip Parsers & Market <-> Codex Hydration Worker
// ============================================================================

#[derive(Debug, Clone)]
pub struct HydratedTooltipItem {
    pub id: i64,
    pub name: String,
    pub quality: i64,
    pub icon: String,
    pub item_level: i64,
    pub req_level: i64,
    pub item_class: i64,
    pub item_subclass: i64,
    pub type_label: String,
    pub subtype_label: String,
    pub equip_loc: String,
    pub sell_copper: i64,
    pub tooltip_lines: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct HydratedTooltipSpell {
    pub id: i64,
    pub name: String,
    pub icon: String,
    pub req_level: i64,
    pub cost_text: String,
    pub range_text: String,
    pub cast_time_text: String,
    pub cooldown_text: String,
    pub tooltip_lines: Vec<String>,
}

fn extract_comment_number(html: &str, marker: &str) -> Option<i64> {
    let idx = html.find(marker)?;
    let rest = &html[idx + marker.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<i64>().ok()
}

fn extract_span_class_number(html: &str, cls: &str) -> i64 {
    let pat1 = format!("class=\"{}\">", cls);
    let pat2 = format!("class='{}'>", cls);
    let start = html
        .find(&pat1)
        .map(|i| i + pat1.len())
        .or_else(|| html.find(&pat2).map(|i| i + pat2.len()));
    let Some(s) = start else { return 0 };
    let digits: String = html[s..]
        .chars()
        .filter(|c| *c != ',')
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<i64>().unwrap_or(0)
}

fn extract_scstart_pair(html: &str) -> Option<(i64, i64)> {
    let idx = html.find("<!--scstart")?;
    let rest = &html[idx + "<!--scstart".len()..];
    let end = rest.find("-->")?;
    let inner = &rest[..end];
    let mut sp = inner.split(':');
    let c = sp.next()?.parse::<i64>().ok()?;
    let sc = sp.next()?.parse::<i64>().ok()?;
    Some((c, sc))
}

fn decode_html_entities(raw: &str) -> String {
    raw.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn strip_tags_and_comments(raw: &str) -> String {
    let mut no_comments = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(s) = rest.find("<!--") {
        no_comments.push_str(&rest[..s]);
        if let Some(e) = rest[s + 4..].find("-->") {
            rest = &rest[s + 4 + e + 3..];
        } else {
            rest = "";
            break;
        }
    }
    no_comments.push_str(rest);

    let mut out = String::with_capacity(no_comments.len());
    let mut in_tag = false;
    for ch in no_comments.chars() {
        if ch == '<' {
            in_tag = true;
        } else if ch == '>' {
            in_tag = false;
        } else if !in_tag {
            out.push(ch);
        }
    }
    decode_html_entities(&out)
}

fn tooltip_html_to_lines(html: &str, skip_title: &str) -> Vec<String> {
    let mut working = html.to_string();
    if let Some(sp_idx) = working.find("<div class=\"whtt-sellprice\">") {
        if let Some(end_div) = working[sp_idx..].find("</div>") {
            working.replace_range(sp_idx..sp_idx + end_div + 6, "");
        }
    }

    let mut normalized = String::with_capacity(working.len());
    let mut cursor = working.as_str();
    while let Some(th_open) = cursor.find("<th") {
        normalized.push_str(&cursor[..th_open]);
        if let Some(gt) = cursor[th_open..].find('>') {
            normalized.push_str("   ");
            cursor = &cursor[th_open + gt + 1..];
        } else {
            break;
        }
    }
    normalized.push_str(cursor);

    normalized = normalized
        .replace("<table", "\n<table")
        .replace("<div", "\n<div");
    for br in [
        "</table>",
        "</th>",
        "</tr>",
        "<br>",
        "<br/>",
        "<br />",
        "</div>",
        "</p>",
    ] {
        normalized = normalized.replace(br, "\n");
    }

    let plain = strip_tags_and_comments(&normalized);
    let mut lines: Vec<String> = Vec::new();
    let title_low = skip_title.trim().to_lowercase();

    for raw_line in plain.lines() {
        let mut cols: Vec<String> = raw_line
            .split("   ")
            .map(|c| c.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|c| {
                if c.is_empty() {
                    return false;
                }
                let cl = c.to_lowercase();
                !(cl.starts_with("sod phase ") || cl.starts_with("phase ") && cl.len() <= 10)
            })
            .collect();
        if cols.is_empty() {
            continue;
        }
        if lines.is_empty() && cols[0].to_lowercase() == title_low {
            cols.remove(0);
            if cols.is_empty() {
                continue;
            }
        }
        let line = if cols.len() >= 2 {
            format!("{}   {}", cols[0], cols[1..].join(" "))
        } else {
            cols[0].clone()
        };
        let low = line.to_lowercase();
        if low.starts_with("item level ") || low.starts_with("sell price:") {
            continue;
        }
        if let Some(prev) = lines.last_mut() {
            if !prev.contains("   ")
                && prev.to_lowercase().ends_with(" damage")
                && low.starts_with("speed ")
            {
                *prev = format!("{}   {}", prev, line);
                continue;
            }
            if prev == &line {
                continue;
            }
        }
        lines.push(line);
        if lines.len() >= 28 {
            break;
        }
    }
    lines
}

fn infer_equip_loc_from_lines(lines: &[String]) -> &'static str {
    for ln in lines.iter().take(6) {
        let left = ln.split("   ").next().unwrap_or(ln).trim();
        match left {
            "Head" => return "INVTYPE_HEAD",
            "Neck" => return "INVTYPE_NECK",
            "Shoulder" => return "INVTYPE_SHOULDER",
            "Back" => return "INVTYPE_CLOAK",
            "Chest" => return "INVTYPE_CHEST",
            "Wrist" => return "INVTYPE_WRIST",
            "Hands" => return "INVTYPE_HAND",
            "Waist" => return "INVTYPE_WAIST",
            "Legs" => return "INVTYPE_LEGS",
            "Feet" => return "INVTYPE_FEET",
            "Finger" => return "INVTYPE_FINGER",
            "Trinket" => return "INVTYPE_TRINKET",
            "One-Hand" => return "INVTYPE_WEAPON",
            "Two-Hand" => return "INVTYPE_2HWEAPON",
            "Main Hand" => return "INVTYPE_WEAPONMAINHAND",
            "Off Hand" | "Held In Off-hand" => return "INVTYPE_WEAPONOFFHAND",
            "Ranged" | "Thrown" => return "INVTYPE_RANGED",
            "Bag" => return "INVTYPE_BAG",
            _ => {}
        }
    }
    ""
}

pub fn parse_hydrated_item_tooltip(
    item_id: i64,
    json: &serde_json::Value,
) -> Option<HydratedTooltipItem> {
    let name = json.get("name")?.as_str()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let quality = json
        .get("quality")
        .and_then(|v| v.as_i64())
        .unwrap_or(1)
        .clamp(0, 7);
    let icon = normalize_wow_icon_slug(json.get("icon").and_then(|v| v.as_str()).unwrap_or(""));
    let html = json.get("tooltip").and_then(|v| v.as_str()).unwrap_or("");

    let item_level = extract_comment_number(html, "<!--ilvl-->").unwrap_or(0);
    let req_level = extract_comment_number(html, "<!--rlvl-->").unwrap_or(0);
    let gold = extract_span_class_number(html, "moneygold");
    let silver = extract_span_class_number(html, "moneysilver");
    let copper = extract_span_class_number(html, "moneycopper");
    let sell_copper = gold * 10_000 + silver * 100 + copper;

    let tooltip_lines = tooltip_html_to_lines(html, &name);
    let equip_loc = infer_equip_loc_from_lines(&tooltip_lines).to_string();

    let (item_class, item_subclass, type_label, subtype_label) =
        if let Some((cls, sub)) = extract_scstart_pair(html) {
            let (t, st) = item_class_labels(cls, sub);
            (cls, sub, t.to_string(), st.to_string())
        } else if !equip_loc.is_empty() {
            let slot_lbl = tooltip_lines
                .iter()
                .take(4)
                .find_map(|l| {
                    let parts: Vec<&str> = l.split("   ").collect();
                    if parts.len() == 2 {
                        Some((parts[0].to_string(), parts[1].to_string()))
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| ("Equipment".to_string(), String::new()));
            (4, 0, slot_lbl.0, slot_lbl.1)
        } else {
            let joined = tooltip_lines.join("\n");
            let low_name = name.to_lowercase();
            if low_name.starts_with("recipe:")
                || low_name.starts_with("pattern:")
                || low_name.starts_with("plans:")
                || low_name.starts_with("formula:")
                || low_name.starts_with("schematic:")
                || low_name.starts_with("manual:")
            {
                (9, 0, "Recipe".to_string(), "Schematic".to_string())
            } else if joined.contains("Quest Item") {
                (12, 0, "Quest".to_string(), "Quest Item".to_string())
            } else if joined.contains("Use: Restores")
                || joined.contains("Use: Increases")
                || joined.contains("Use: Absorbs")
                || joined.contains("Use: Heals")
            {
                (0, 0, "Consumable".to_string(), "Consumable".to_string())
            } else if joined.contains("Max Stack:") || joined.contains("Crafting Reagent") {
                (7, 0, "Trade Goods".to_string(), "Materials".to_string())
            } else {
                (15, 0, "Miscellaneous".to_string(), String::new())
            }
        };

    Some(HydratedTooltipItem {
        id: item_id,
        name,
        quality,
        icon,
        item_level,
        req_level,
        item_class,
        item_subclass,
        type_label,
        subtype_label,
        equip_loc,
        sell_copper,
        tooltip_lines,
    })
}

pub fn parse_hydrated_spell_tooltip(
    spell_id: i64,
    json: &serde_json::Value,
) -> Option<HydratedTooltipSpell> {
    let name = json.get("name")?.as_str()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let icon = normalize_wow_icon_slug(json.get("icon").and_then(|v| v.as_str()).unwrap_or(""));
    let html = json.get("tooltip").and_then(|v| v.as_str()).unwrap_or("");
    let req_level = extract_comment_number(html, "Requires Level ")
        .or_else(|| extract_comment_number(html, "<!--lvl-->"))
        .unwrap_or(0);
    let raw_lines = tooltip_html_to_lines(html, &name);

    let mut cost_text = String::new();
    let mut range_text = String::new();
    let mut cast_time_text = String::new();
    let mut cooldown_text = String::new();
    let mut desc_lines = Vec::new();

    for ln in raw_lines {
        if ln.starts_with("Level ") && ln.len() <= 14 {
            continue;
        }
        let cols: Vec<&str> = ln.split("   ").collect();
        let mut matched_header = false;
        for c in &cols {
            let cl = c.to_lowercase();
            if cost_text.is_empty()
                && (cl.contains("mana")
                    || cl.contains("rage")
                    || cl.contains("energy")
                    || cl.contains("focus")
                    || cl.contains("runic"))
                && c.len() <= 32
            {
                cost_text = (*c).to_string();
                matched_header = true;
            } else if range_text.is_empty() && (cl.contains("yd range") || cl == "melee range") {
                range_text = (*c).to_string();
                matched_header = true;
            } else if cast_time_text.is_empty()
                && (cl.contains("sec cast")
                    || cl == "instant"
                    || cl == "instant cast"
                    || cl == "channeled")
            {
                cast_time_text = (*c).to_string();
                matched_header = true;
            } else if cooldown_text.is_empty() && cl.contains("cooldown") && c.len() <= 36 {
                cooldown_text = (*c).to_string();
                matched_header = true;
            }
        }
        if !matched_header && !ln.starts_with("Requires Level ") {
            desc_lines.push(ln);
        }
    }

    Some(HydratedTooltipSpell {
        id: spell_id,
        name,
        icon,
        req_level,
        cost_text,
        range_text,
        cast_time_text,
        cooldown_text,
        tooltip_lines: desc_lines,
    })
}

fn data_envs_for_flavor(flavor: &str) -> &'static [u8] {
    match flavor {
        "forever" | "classic_era" => &[4, 1],
        "classic_anniversary" => &[5, 4, 1],
        "classic" => &[8, 1],
        "retail" => &[1, 4],
        _ => &[4, 1],
    }
}

static BNET_DATA_TOKEN_CACHE: std::sync::OnceLock<tokio::sync::RwLock<Option<(String, u64)>>> =
    std::sync::OnceLock::new();

fn bnet_token_lock() -> &'static tokio::sync::RwLock<Option<(String, u64)>> {
    BNET_DATA_TOKEN_CACHE.get_or_init(|| tokio::sync::RwLock::new(None))
}

pub fn bnet_static_namespace_for_flavor(flavor: &str) -> &'static str {
    match flavor {
        "forever" | "classic_era" => "static-classic1x-us",
        "classic_anniversary" | "classic" => "static-classic-us",
        "retail" => "static-us",
        _ => "static-classic1x-us",
    }
}

pub async fn get_or_refresh_bnet_data_token(http: &reqwest::Client) -> Option<String> {
    let (client_id, client_secret) = packs_auth::server_bnet_credentials()?;
    let now = now_secs();
    {
        let r = bnet_token_lock().read().await;
        if let Some((tok, exp)) = r.as_ref() {
            if *exp > now + 120 {
                return Some(tok.clone());
            }
        }
    }
    let mut w = bnet_token_lock().write().await;
    if let Some((tok, exp)) = w.as_ref() {
        if *exp > now + 120 {
            return Some(tok.clone());
        }
    }
    let resp = http
        .post("https://oauth.battle.net/token")
        .basic_auth(&client_id, Some(&client_secret))
        .form(&[("grant_type", "client_credentials")])
        .timeout(std::time::Duration::from_secs(12))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    let tok = val.get("access_token")?.as_str()?.trim().to_string();
    let ttl = val
        .get("expires_in")
        .and_then(|v| v.as_u64())
        .unwrap_or(3600);
    if tok.is_empty() {
        return None;
    }
    *w = Some((tok.clone(), now + ttl));
    Some(tok)
}

fn bnet_quality_to_num(qtype: &str) -> i64 {
    match qtype.to_ascii_uppercase().as_str() {
        "POOR" => 0,
        "COMMON" => 1,
        "UNCOMMON" => 2,
        "RARE" => 3,
        "EPIC" => 4,
        "LEGENDARY" => 5,
        "ARTIFACT" => 6,
        "HEIRLOOM" => 7,
        _ => 1,
    }
}

fn extract_bnet_preview_tooltip_lines(v: &serde_json::Value) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(p) = v.get("preview_item") else {
        return lines;
    };
    let push_str = |lines: &mut Vec<String>, s: Option<&str>| {
        if let Some(txt) = s.map(str::trim).filter(|t| !t.is_empty()) {
            lines.push(txt.to_string());
        }
    };
    push_str(&mut lines, p.pointer("/binding/name").and_then(|x| x.as_str()));
    push_str(&mut lines, p.get("unique_equipped").and_then(|x| x.as_str()));

    let inv_name = p
        .pointer("/inventory_type/name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim();
    let sub_name = p
        .pointer("/item_subclass/name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim();
    if !inv_name.is_empty() && !sub_name.is_empty() && sub_name != "Miscellaneous" {
        lines.push(format!("{}   {}", inv_name, sub_name));
    } else if !inv_name.is_empty() {
        lines.push(inv_name.to_string());
    }
    push_str(
        &mut lines,
        p.pointer("/armor/display/display_string")
            .and_then(|x| x.as_str()),
    );
    let dmg = p
        .pointer("/weapon/damage/display_string")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim();
    let spd = p
        .pointer("/weapon/attack_speed/display_string")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim();
    if !dmg.is_empty() && !spd.is_empty() {
        lines.push(format!("{}   {}", dmg, spd));
    } else if !dmg.is_empty() {
        lines.push(dmg.to_string());
    }
    push_str(
        &mut lines,
        p.pointer("/weapon/dps/display_string")
            .and_then(|x| x.as_str()),
    );
    if let Some(stats) = p.get("stats").and_then(|x| x.as_array()) {
        for st in stats {
            push_str(
                &mut lines,
                st.pointer("/display/display_string")
                    .and_then(|x| x.as_str()),
            );
        }
    }
    push_str(
        &mut lines,
        p.pointer("/durability/display_string")
            .and_then(|x| x.as_str()),
    );
    push_str(
        &mut lines,
        p.pointer("/requirements/playable_classes/display_string")
            .and_then(|x| x.as_str()),
    );
    push_str(
        &mut lines,
        p.pointer("/requirements/level/display_string")
            .and_then(|x| x.as_str()),
    );
    if let Some(spells) = p.get("spells").and_then(|x| x.as_array()) {
        for sp in spells {
            push_str(&mut lines, sp.get("description").and_then(|x| x.as_str()));
        }
    }
    if let Some(desc) = p
        .get("description")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("\"{}\"", desc));
    }
    lines
}

async fn fetch_bnet_official_item_tooltip(
    http: &reqwest::Client,
    flavor: &str,
    item_id: i64,
) -> Option<HydratedTooltipItem> {
    let token = get_or_refresh_bnet_data_token(http).await?;
    let ns = bnet_static_namespace_for_flavor(flavor);
    let url = format!(
        "https://us.api.blizzard.com/data/wow/item/{}?namespace={}&locale=en_US",
        item_id, ns
    );
    let resp = http
        .get(&url)
        .bearer_auth(&token)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let v: serde_json::Value = resp.json().await.ok()?;
    let name = v.get("name")?.as_str()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let quality = v
        .pointer("/quality/type")
        .and_then(|x| x.as_str())
        .map(bnet_quality_to_num)
        .unwrap_or(1);
    let item_level = v.get("level").and_then(|x| x.as_i64()).unwrap_or(0);
    let req_level = v
        .get("required_level")
        .and_then(|x| x.as_i64())
        .unwrap_or(0);
    let item_class = v
        .pointer("/item_class/id")
        .and_then(|x| x.as_i64())
        .unwrap_or(0);
    let item_subclass = v
        .pointer("/item_subclass/id")
        .and_then(|x| x.as_i64())
        .unwrap_or(0);
    let (def_t, def_st) = item_class_labels(item_class, item_subclass);
    let type_label = v
        .pointer("/item_class/name")
        .and_then(|x| x.as_str())
        .unwrap_or(def_t)
        .to_string();
    let subtype_label = v
        .pointer("/item_subclass/name")
        .and_then(|x| x.as_str())
        .unwrap_or(def_st)
        .to_string();
    let sell_copper = v
        .get("sell_price")
        .and_then(|x| x.as_i64())
        .or_else(|| {
            v.pointer("/preview_item/sell_price/value")
                .and_then(|x| x.as_i64())
        })
        .unwrap_or(0);
    let tooltip_lines = extract_bnet_preview_tooltip_lines(&v);
    let equip_loc = infer_equip_loc_from_lines(&tooltip_lines).to_string();

    let media_url = format!(
        "https://us.api.blizzard.com/data/wow/media/item/{}?namespace={}&locale=en_US",
        item_id, ns
    );
    let mut icon = String::new();
    if let Ok(mresp) = http
        .get(&media_url)
        .bearer_auth(&token)
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await
    {
        if mresp.status().is_success() {
            if let Ok(mv) = mresp.json::<serde_json::Value>().await {
                if let Some(assets) = mv.get("assets").and_then(|a| a.as_array()) {
                    for asset in assets {
                        if asset.get("key").and_then(|k| k.as_str()) == Some("icon") {
                            if let Some(val_url) = asset.get("value").and_then(|u| u.as_str()) {
                                icon = normalize_wow_icon_slug(val_url);
                                if !icon.is_empty() {
                                    break;
                                }
                            }
                            if let Some(fdid) =
                                asset.get("file_data_id").and_then(|f| f.as_i64())
                            {
                                if fdid > 0 {
                                    icon = fdid.to_string();
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Some(HydratedTooltipItem {
        id: item_id,
        name,
        quality,
        icon,
        item_level,
        req_level,
        item_class,
        item_subclass,
        type_label,
        subtype_label,
        equip_loc,
        sell_copper,
        tooltip_lines,
    })
}

async fn fetch_upstream_item_tooltip(
    http: &reqwest::Client,
    flavor: &str,
    item_id: i64,
) -> Option<HydratedTooltipItem> {
    if item_id <= 0 || (flavor == "forever" && item_id >= 50_000) {
        return None;
    }
    if let Some(official) = fetch_bnet_official_item_tooltip(http, flavor, item_id).await {
        return Some(official);
    }
    for &env in data_envs_for_flavor(flavor) {
        let url = format!(
            "https://nether.wowhead.com/tooltip/item/{}?dataEnv={}&locale=0",
            item_id, env
        );
        let Ok(resp) = http.get(&url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(json) = resp.json::<serde_json::Value>().await else {
            continue;
        };
        if let Some(parsed) = parse_hydrated_item_tooltip(item_id, &json) {
            return Some(parsed);
        }
    }
    None
}

async fn fetch_upstream_spell_tooltip(
    http: &reqwest::Client,
    flavor: &str,
    spell_id: i64,
) -> Option<HydratedTooltipSpell> {
    if spell_id <= 0 || (flavor == "forever" && spell_id >= 50_000) {
        return None;
    }
    for &env in data_envs_for_flavor(flavor) {
        let url = format!(
            "https://nether.wowhead.com/tooltip/spell/{}?dataEnv={}&locale=0",
            spell_id, env
        );
        let Ok(resp) = http.get(&url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(json) = resp.json::<serde_json::Value>().await else {
            continue;
        };
        if let Some(parsed) = parse_hydrated_spell_tooltip(spell_id, &json) {
            return Some(parsed);
        }
    }
    None
}

async fn upsert_hydrated_items_batch(
    client: &Client,
    flavor: &str,
    items: &[HydratedTooltipItem],
    now: i64,
) {
    for it in items {
        let lower = it.name.to_lowercase();
        let tt_lower = it.tooltip_lines.join(" \n ").to_lowercase();
        let init_data = serde_json::json!({
            "quality": it.quality,
            "item_level": it.item_level,
            "req_level": it.req_level,
            "item_class": it.item_class,
            "item_subclass": it.item_subclass,
            "type_label": it.type_label,
            "subtype_label": it.subtype_label,
            "equip_loc": it.equip_loc,
            "sell_copper": it.sell_copper,
            "tooltip_lines": it.tooltip_lines,
            "tooltip_lower": tt_lower,
            "crowdsourced": false,
            "sample_count": 1
        })
        .to_string();
        let tt_arr_json = serde_json::to_string(&it.tooltip_lines).unwrap_or_else(|_| "[]".into());
        let _ = client
            .execute(
                "INSERT INTO codex_entries (
                    flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
                 ) VALUES ($1, 'item', $2, $3, $4, $5, '', $6::text::jsonb, $7)
                 ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                    name = CASE WHEN COALESCE(codex_entries.data->>'crowdsourced', '') NOT IN ('true', '1') THEN EXCLUDED.name ELSE codex_entries.name END,
                    name_lower = CASE WHEN COALESCE(codex_entries.data->>'crowdsourced', '') NOT IN ('true', '1') THEN EXCLUDED.name_lower ELSE codex_entries.name_lower END,
                    icon = CASE WHEN codex_entries.icon = '' OR codex_entries.icon !~ '[a-zA-Z_]' THEN EXCLUDED.icon ELSE codex_entries.icon END,
                    data = codex_entries.data || jsonb_strip_nulls(jsonb_build_object(
                        'quality', CASE WHEN COALESCE(codex_entries.data->>'crowdsourced', '') NOT IN ('true', '1') AND $8::bigint > 0 THEN to_jsonb($8::bigint) ELSE NULL END,
                        'item_level', CASE WHEN COALESCE((codex_entries.data->>'item_level')::bigint, 0) = 0 AND $9::bigint > 0 THEN to_jsonb($9::bigint) ELSE NULL END,
                        'req_level', CASE WHEN COALESCE((codex_entries.data->>'req_level')::bigint, 0) = 0 AND $10::bigint > 0 THEN to_jsonb($10::bigint) ELSE NULL END,
                        'item_class', CASE WHEN COALESCE((codex_entries.data->>'item_class')::bigint, 0) = 0 AND $11::bigint > 0 THEN to_jsonb($11::bigint) ELSE NULL END,
                        'item_subclass', CASE WHEN COALESCE((codex_entries.data->>'item_subclass')::bigint, 0) = 0 AND $12::bigint > 0 THEN to_jsonb($12::bigint) ELSE NULL END,
                        'type_label', CASE WHEN COALESCE(codex_entries.data->>'type_label', '') = '' AND $13::text <> '' THEN to_jsonb($13::text) ELSE NULL END,
                        'subtype_label', CASE WHEN COALESCE(codex_entries.data->>'subtype_label', '') = '' AND $14::text <> '' THEN to_jsonb($14::text) ELSE NULL END,
                        'equip_loc', CASE WHEN COALESCE(codex_entries.data->>'equip_loc', '') = '' AND $15::text <> '' THEN to_jsonb($15::text) ELSE NULL END,
                        'sell_copper', CASE WHEN COALESCE((codex_entries.data->>'sell_copper')::bigint, 0) = 0 AND $16::bigint > 0 THEN to_jsonb($16::bigint) ELSE NULL END,
                        'tooltip_lines', CASE WHEN COALESCE(codex_entries.data->>'tooltip_lower', '') = '' AND $18::text <> '' THEN $17::text::jsonb ELSE NULL END,
                        'tooltip_lower', CASE WHEN COALESCE(codex_entries.data->>'tooltip_lower', '') = '' AND $18::text <> '' THEN to_jsonb($18::text) ELSE NULL END
                    )),
                    updated_at = EXCLUDED.updated_at",
                &[
                    &flavor,
                    &it.id,
                    &it.name,
                    &lower,
                    &it.icon,
                    &init_data,
                    &now,
                    &it.quality,
                    &it.item_level,
                    &it.req_level,
                    &it.item_class,
                    &it.item_subclass,
                    &it.type_label,
                    &it.subtype_label,
                    &it.equip_loc,
                    &it.sell_copper,
                    &tt_arr_json,
                    &tt_lower,
                ],
            )
            .await;
    }
}

async fn hydrate_single_item_into_codex(
    state: &Arc<AppState>,
    flavor: &str,
    item_id: i64,
) -> Option<()> {
    let parsed = fetch_upstream_item_tooltip(&state.http, flavor, item_id).await?;
    let client = pg::get_client().await?;
    upsert_hydrated_items_batch(&client, flavor, &[parsed], now_secs() as i64).await;
    Some(())
}

async fn hydrate_single_spell_into_codex(
    state: &Arc<AppState>,
    flavor: &str,
    spell_id: i64,
) -> Option<()> {
    let sp = fetch_upstream_spell_tooltip(&state.http, flavor, spell_id).await?;
    let client = pg::get_client().await?;
    let lower = sp.name.to_lowercase();
    let tt_lower = sp.tooltip_lines.join(" \n ").to_lowercase();
    let tt_arr_json = serde_json::to_string(&sp.tooltip_lines).unwrap_or_else(|_| "[]".into());
    let init_data = serde_json::json!({
        "rank_text": "",
        "school": "",
        "cast_time_text": sp.cast_time_text,
        "range_text": sp.range_text,
        "cost_text": sp.cost_text,
        "cooldown_text": sp.cooldown_text,
        "req_level": sp.req_level,
        "class_name": "",
        "tooltip_lines": sp.tooltip_lines,
        "tooltip_lower": tt_lower,
        "sample_count": 1
    })
    .to_string();
    let now = now_secs() as i64;
    let _ = client
        .execute(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ($1, 'spell', $2, $3, $4, $5, '', $6::text::jsonb, $7)
             ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                icon = CASE WHEN codex_entries.icon = '' OR codex_entries.icon !~ '[a-zA-Z_]' THEN EXCLUDED.icon ELSE codex_entries.icon END,
                data = codex_entries.data || jsonb_strip_nulls(jsonb_build_object(
                    'cast_time_text', CASE WHEN COALESCE(codex_entries.data->>'cast_time_text', '') = '' AND $8::text <> '' THEN to_jsonb($8::text) ELSE NULL END,
                    'range_text', CASE WHEN COALESCE(codex_entries.data->>'range_text', '') = '' AND $9::text <> '' THEN to_jsonb($9::text) ELSE NULL END,
                    'cost_text', CASE WHEN COALESCE(codex_entries.data->>'cost_text', '') = '' AND $10::text <> '' THEN to_jsonb($10::text) ELSE NULL END,
                    'cooldown_text', CASE WHEN COALESCE(codex_entries.data->>'cooldown_text', '') = '' AND $11::text <> '' THEN to_jsonb($11::text) ELSE NULL END,
                    'tooltip_lines', CASE WHEN COALESCE(codex_entries.data->>'tooltip_lower', '') = '' AND $13::text <> '' THEN $12::text::jsonb ELSE NULL END,
                    'tooltip_lower', CASE WHEN COALESCE(codex_entries.data->>'tooltip_lower', '') = '' AND $13::text <> '' THEN to_jsonb($13::text) ELSE NULL END
                )),
                updated_at = EXCLUDED.updated_at",
            &[
                &flavor,
                &sp.id,
                &sp.name,
                &lower,
                &sp.icon,
                &init_data,
                &now,
                &sp.cast_time_text,
                &sp.range_text,
                &sp.cost_text,
                &sp.cooldown_text,
                &tt_arr_json,
                &tt_lower,
            ],
        )
        .await;
    Some(())
}

async fn collect_unhydrated_market_and_codex_items(
    client: &Client,
    failed_cache: &HashSet<(String, i64)>,
    batch_limit: usize,
) -> Vec<(String, i64)> {
    let mut missing: Vec<(String, i64)> = Vec::new();
    let mut queued: HashSet<(String, i64)> = HashSet::new();

    let mut try_push = |fl: String, iid: i64| -> bool {
        if iid <= 0 || (fl == "forever" && iid >= 50_000) {
            return missing.len() >= batch_limit;
        }
        let key = (fl, iid);
        if !failed_cache.contains(&key) && queued.insert(key.clone()) {
            missing.push(key);
        }
        missing.len() >= batch_limit
    };

    let fetch_lim = (batch_limit as i64) * 3;

    // 1. Priority 1: Market `candles` items missing a text icon in codex_entries
    if let Ok(rows) = client
        .query(
            "SELECT c.flavor, c.item_id
             FROM (
                 SELECT flavor, item_id, COUNT(*) AS cnt, MAX(last_seen_ts) AS last_ts
                 FROM candles
                 WHERE item_id > 0
                 GROUP BY flavor, item_id
             ) c
             LEFT JOIN codex_entries e
               ON e.flavor = c.flavor AND e.entry_type = 'item' AND e.entry_id = c.item_id
             WHERE e.entry_id IS NULL OR e.icon = '' OR e.icon !~ '[a-zA-Z_]'
             ORDER BY c.cnt DESC, c.last_ts DESC
             LIMIT $1",
            &[&fetch_lim],
        )
        .await
    {
        for r in rows {
            if try_push(r.get(0), r.get(1)) {
                return missing;
            }
        }
    }

    // 2. Priority 2: Referenced item edges (drops/sells/rewards/contains) missing text icons
    if let Ok(rows) = client
        .query(
            "SELECT DISTINCT ed.flavor, ed.to_id
             FROM codex_edges ed
             LEFT JOIN codex_entries e
               ON e.flavor = ed.flavor AND e.entry_type = 'item' AND e.entry_id = ed.to_id
             WHERE ed.to_type = 'item'
               AND ed.rel IN ('drops', 'sells', 'rewards', 'reward_choice', 'contains')
               AND (e.entry_id IS NULL OR e.icon = '' OR e.icon !~ '[a-zA-Z_]')
             LIMIT $1",
            &[&fetch_lim],
        )
        .await
    {
        for r in rows {
            if try_push(r.get(0), r.get(1)) {
                return missing;
            }
        }
    }

    // 3. Priority 3: Items in codex_entries with empty icons
    if let Ok(rows) = client
        .query(
            "SELECT flavor, entry_id
             FROM codex_entries
             WHERE entry_type = 'item' AND icon = ''
             LIMIT $1",
            &[&fetch_lim],
        )
        .await
    {
        for r in rows {
            if try_push(r.get(0), r.get(1)) {
                return missing;
            }
        }
    }

    missing
}

/// Supervised background worker that bridges Market <-> Codex so every Auction House item
/// and drop reference gets hydrated with full name, quality, WoW icon slug, stats, and tooltip lines.
pub fn spawn_market_codex_bridge_worker(state: Arc<AppState>) {
    if std::env::var("LITEFORGE_CODEX_BRIDGE")
        .map(|v| v.trim() == "0" || v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
    {
        return;
    }
    tokio::spawn(async move {
        let mut failed_cache: HashSet<(String, i64)> = HashSet::new();
        let mut pending_queue: std::collections::VecDeque<(String, i64)> =
            std::collections::VecDeque::new();
        let mut last_scan_at = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_secs(600))
            .unwrap_or_else(std::time::Instant::now);

        tokio::time::sleep(std::time::Duration::from_secs(15)).await;

        loop {
            let wake_requested = BRIDGE_WAKE_FLAG.swap(false, Ordering::Relaxed);
            if pending_queue.is_empty()
                && (wake_requested
                    || last_scan_at.elapsed() >= std::time::Duration::from_secs(600))
            {
                if let Some(client) = pg::get_client().await {
                    let scanned =
                        collect_unhydrated_market_and_codex_items(&client, &failed_cache, 128)
                            .await;
                    last_scan_at = std::time::Instant::now();
                    pending_queue.extend(scanned);
                }
            }

            if pending_queue.is_empty() {
                for _ in 0..30 {
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    if BRIDGE_WAKE_FLAG.load(Ordering::Relaxed) {
                        break;
                    }
                }
                continue;
            }

            let mut chunk: Vec<(String, i64)> = Vec::with_capacity(4);
            for _ in 0..4 {
                if let Some(item) = pending_queue.pop_front() {
                    chunk.push(item);
                }
            }

            let mut set = tokio::task::JoinSet::new();
            for (fl, iid) in chunk {
                let http = state.http.clone();
                set.spawn(async move {
                    let res = fetch_upstream_item_tooltip(&http, &fl, iid).await;
                    (fl, iid, res)
                });
            }

            let mut by_flavor: HashMap<String, Vec<HydratedTooltipItem>> = HashMap::new();
            while let Some(joined) = set.join_next().await {
                if let Ok((fl, iid, maybe_item)) = joined {
                    if let Some(parsed) = maybe_item {
                        by_flavor.entry(fl).or_default().push(parsed);
                    } else if failed_cache.len() < 25_000 {
                        failed_cache.insert((fl, iid));
                    }
                }
            }

            if !by_flavor.is_empty() {
                if let Some(client) = pg::get_client().await {
                    let now = now_secs() as i64;
                    for (fl, items) in &by_flavor {
                        upsert_hydrated_items_batch(&client, fl, items, now).await;
                    }
                }
            }

            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hydrated_wow_tooltips_and_normalizes_icons() {
        assert_eq!(
            normalize_wow_icon_slug(r"Interface\Icons\INV_Sword_39.blp"),
            "inv_sword_39"
        );
        let tf_json = serde_json::json!({
            "name": "Thunderfury, Blessed Blade of the Windseeker",
            "quality": 5,
            "icon": "inv_sword_39",
            "tooltip": "<table><tr><td><!--nstart--><b class=\"q5\">Thunderfury, Blessed Blade of the Windseeker</b><!--nend--><span class=\"q\"><br>Item Level <!--ilvl-->80</span><br>Binds when picked up<br>Unique<table width=\"100%\"><tr><td>One-Hand</td><th><!--scstart2:7--><span class=\"q1\">Sword</span><!--scend--></th></tr></table><table width=\"100%\"><tr><td><span>44 - 115 Damage</span></td><th>Speed 1.90</th></tr></table><br><span>+5 Agility</span></td></tr></table><table><tr><td>Requires Level <!--rlvl-->60<br><div class=\"whtt-sellprice\">Sell Price: <span class=\"moneygold\">25</span> <span class=\"moneysilver\">60</span></div></td></tr></table>"
        });
        let parsed = parse_hydrated_item_tooltip(19019, &tf_json).unwrap();
        assert_eq!(parsed.name, "Thunderfury, Blessed Blade of the Windseeker");
        assert_eq!(parsed.quality, 5);
        assert_eq!(parsed.icon, "inv_sword_39");
        assert_eq!(parsed.item_level, 80);
        assert_eq!(parsed.req_level, 60);
        assert_eq!(parsed.equip_loc, "INVTYPE_WEAPON");
        assert_eq!(parsed.sell_copper, 256_000);
        assert!(parsed.tooltip_lines.iter().any(|l| l == "One-Hand   Sword"));
        assert!(parsed
            .tooltip_lines
            .iter()
            .any(|l| l == "44 - 115 Damage   Speed 1.90"));
    }

    #[test]
    fn wilson_ci_and_quest_only_drop_isolation() {
        // 1. Wilson 95% CI sanity + confidence tiers
        let (is_q, pct, lo, hi, label) = compute_drop_stats(0, 10, 50, 0, 0, 0);
        assert!(!is_q);
        let (pct, lo, hi) = (pct.unwrap(), lo.unwrap(), hi.unwrap());
        assert!((pct - 20.0).abs() < 0.1);
        assert!(lo < pct && hi > pct);
        assert_eq!(label, "High");

        // 2. Quest-only drop isolates on-quest denominator (non-quest kills do NOT dilute it)
        let (q_only, q_pct, q_lo, q_hi, q_label) = compute_drop_stats(
            12,  // item_class == Quest
            18,  // total drops
            200, // total kills (180 off-quest kills!)
            18,  // on-quest drops
            24,  // on-quest kills
            1,
        );
        assert!(q_only);
        let (q_pct, q_lo, q_hi) = (q_pct.unwrap(), q_lo.unwrap(), q_hi.unwrap());
        assert!((q_pct - 75.0).abs() < 0.1);
        assert!(q_lo < q_pct && q_hi > q_pct);
        assert_eq!(q_label, "Moderate");
    }

    #[test]
    fn strips_battletag_discriminators_and_parses_requirement_candidates() {
        assert_eq!(public_author_handle("Kaizoku#11304"), "Kaizoku");
        assert_eq!(public_author_handle("[deleted]"), "[deleted]");
        assert_eq!(public_author_handle("   "), "Adventurer");

        assert_eq!(
            parse_requirement_candidate("0/5 Stratholme Holy Water"),
            Some((Some(5), "Stratholme Holy Water".to_string()))
        );
        assert_eq!(
            parse_requirement_candidate("- 3x Black Lotus"),
            Some((Some(3), "Black Lotus".to_string()))
        );
        assert_eq!(
            parse_requirement_candidate("Ragnaros slain: 0/1"),
            Some((Some(1), "Ragnaros".to_string()))
        );
    }

    #[test]
    fn infers_object_types_and_slugs_cleanly() {
        assert_eq!(infer_object_type(None, "Rich Thorium Vein"), "vein");
        assert_eq!(infer_object_type(None, "Scorched Hyjal Coffer"), "chest");
        assert_eq!(infer_object_type(None, "Black Lotus"), "herb");
        assert_eq!(faction_slug("Argent Dawn"), "argent-dawn");
        assert_eq!(hash_zone_entity_id("Elwynn Forest"), hash_zone_entity_id("elwynn forest"));
    }
}
