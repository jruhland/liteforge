use axum::{
    body::Bytes,
    extract::{Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use flate2::{write::GzEncoder, Compression};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::{now_secs, packs_auth, sanitize_part, unix_secs_to_ymd, AppState};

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

// ============================================================================
// Helpers: Item Class / Subclass, Faction, Rank & Class Bitmasks
// ============================================================================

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

// ============================================================================
// Persistent Server Storage Initialization (/data/codex.db)
// ============================================================================

pub fn init_codex_db(
    codex_db_path: &Path,
    legacy_market_conn: Option<&mut Connection>,
) -> rusqlite::Result<Connection> {
    if let Some(parent) = codex_db_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut conn = Connection::open(codex_db_path)?;
    init_codex_tables(&mut conn)?;
    if let Some(market_conn) = legacy_market_conn {
        let _ = migrate_crowdsourced_from_legacy_market_db(&mut conn, market_conn);
    }
    Ok(conn)
}

pub fn init_codex_tables(conn: &mut Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA busy_timeout = 5000;
        PRAGMA temp_store = MEMORY;
        PRAGMA cache_size = -32000;
        PRAGMA mmap_size = 268435456;

        CREATE TABLE IF NOT EXISTS codex_meta (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS codex_items (
            flavor             TEXT NOT NULL,
            item_id            INTEGER NOT NULL,
            name               TEXT NOT NULL,
            name_lower         TEXT NOT NULL,
            quality            INTEGER NOT NULL DEFAULT 1,
            item_level         INTEGER NOT NULL DEFAULT 0,
            req_level          INTEGER NOT NULL DEFAULT 0,
            item_class         INTEGER NOT NULL DEFAULT 0,
            item_subclass      INTEGER NOT NULL DEFAULT 0,
            type_label         TEXT NOT NULL DEFAULT '',
            subtype_label      TEXT NOT NULL DEFAULT '',
            equip_loc          TEXT NOT NULL DEFAULT '',
            icon               TEXT NOT NULL DEFAULT '',
            sell_copper        INTEGER NOT NULL DEFAULT 0,
            start_quest_id     INTEGER NOT NULL DEFAULT 0,
            tooltip_json       TEXT NOT NULL DEFAULT '[]',
            tooltip_lower      TEXT NOT NULL DEFAULT '',
            crowdsourced       INTEGER NOT NULL DEFAULT 1,
            sample_count       INTEGER NOT NULL DEFAULT 1,
            updated_at         INTEGER NOT NULL,
            PRIMARY KEY (flavor, item_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_items_name ON codex_items (flavor, name_lower);
        CREATE INDEX IF NOT EXISTS idx_codex_items_quality ON codex_items (flavor, quality DESC, item_level DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_items_equip_loc ON codex_items (flavor, equip_loc, item_level DESC);
        CREATE INDEX IF NOT EXISTS idx_codex_items_updated ON codex_items (flavor, updated_at DESC);

        CREATE TABLE IF NOT EXISTS codex_spells (
            flavor         TEXT NOT NULL,
            spell_id       INTEGER NOT NULL,
            name           TEXT NOT NULL,
            name_lower     TEXT NOT NULL,
            rank_text      TEXT NOT NULL DEFAULT '',
            school         TEXT NOT NULL DEFAULT '',
            icon           TEXT NOT NULL DEFAULT '',
            cast_time_text TEXT NOT NULL DEFAULT '',
            range_text     TEXT NOT NULL DEFAULT '',
            cost_text      TEXT NOT NULL DEFAULT '',
            cooldown_text  TEXT NOT NULL DEFAULT '',
            req_level      INTEGER NOT NULL DEFAULT 0,
            class_name     TEXT NOT NULL DEFAULT '',
            tooltip_json   TEXT NOT NULL DEFAULT '[]',
            tooltip_lower  TEXT NOT NULL DEFAULT '',
            sample_count   INTEGER NOT NULL DEFAULT 1,
            updated_at     INTEGER NOT NULL,
            PRIMARY KEY (flavor, spell_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_spells_name ON codex_spells (flavor, name_lower);

        CREATE TABLE IF NOT EXISTS codex_quests (
            flavor            TEXT NOT NULL,
            quest_id          INTEGER NOT NULL,
            name              TEXT NOT NULL,
            name_lower        TEXT NOT NULL,
            req_level         INTEGER NOT NULL DEFAULT 0,
            quest_level       INTEGER NOT NULL DEFAULT 0,
            zone_id           INTEGER NOT NULL DEFAULT 0,
            zone_name         TEXT NOT NULL DEFAULT '',
            faction           TEXT NOT NULL DEFAULT '',
            races             REAL NOT NULL DEFAULT 0,
            classes           INTEGER NOT NULL DEFAULT 0,
            objectives        TEXT NOT NULL DEFAULT '',
            description       TEXT NOT NULL DEFAULT '',
            pre_quests_json   TEXT NOT NULL DEFAULT '[]',
            next_quest_id     INTEGER NOT NULL DEFAULT 0,
            xp_reward         INTEGER NOT NULL DEFAULT 0,
            money_copper      INTEGER NOT NULL DEFAULT 0,
            crowdsourced      INTEGER NOT NULL DEFAULT 1,
            sample_count      INTEGER NOT NULL DEFAULT 1,
            updated_at        INTEGER NOT NULL,
            PRIMARY KEY (flavor, quest_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_quests_name ON codex_quests (flavor, name_lower);
        CREATE INDEX IF NOT EXISTS idx_codex_quests_zone ON codex_quests (flavor, zone_name, quest_level);

        CREATE TABLE IF NOT EXISTS codex_quest_npcs (
            flavor   TEXT NOT NULL,
            quest_id INTEGER NOT NULL,
            npc_id   INTEGER NOT NULL,
            role     TEXT NOT NULL, -- 'start' | 'end'
            PRIMARY KEY (flavor, quest_id, npc_id, role)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_quest_npcs_npc ON codex_quest_npcs (flavor, npc_id, role);

        CREATE TABLE IF NOT EXISTS codex_quest_objects (
            flavor    TEXT NOT NULL,
            quest_id  INTEGER NOT NULL,
            object_id INTEGER NOT NULL,
            role      TEXT NOT NULL, -- 'start' | 'end'
            PRIMARY KEY (flavor, quest_id, object_id, role)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_quest_objects_obj ON codex_quest_objects (flavor, object_id, role);

        CREATE TABLE IF NOT EXISTS codex_quest_items (
            flavor   TEXT NOT NULL,
            quest_id INTEGER NOT NULL,
            item_id  INTEGER NOT NULL,
            role     TEXT NOT NULL, -- 'reward' | 'choice' | 'starts'
            PRIMARY KEY (flavor, quest_id, item_id, role)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_quest_items_item ON codex_quest_items (flavor, item_id, role);

        CREATE TABLE IF NOT EXISTS codex_npcs (
            flavor        TEXT NOT NULL,
            npc_id        INTEGER NOT NULL,
            name          TEXT NOT NULL,
            name_lower    TEXT NOT NULL,
            sub_name      TEXT NOT NULL DEFAULT '',
            creature_type TEXT NOT NULL DEFAULT '',
            max_health    INTEGER NOT NULL DEFAULT 0,
            min_level     INTEGER NOT NULL DEFAULT 0,
            max_level     INTEGER NOT NULL DEFAULT 0,
            rank          INTEGER NOT NULL DEFAULT 0,
            zone_id       INTEGER NOT NULL DEFAULT 0,
            zone_name     TEXT NOT NULL DEFAULT '',
            x             REAL NOT NULL DEFAULT 0,
            y             REAL NOT NULL DEFAULT 0,
            faction       TEXT NOT NULL DEFAULT '',
            npc_flags     INTEGER NOT NULL DEFAULT 0,
            kill_samples  INTEGER NOT NULL DEFAULT 0,
            crowdsourced  INTEGER NOT NULL DEFAULT 1,
            updated_at    INTEGER NOT NULL,
            PRIMARY KEY (flavor, npc_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_npcs_name ON codex_npcs (flavor, name_lower);
        CREATE INDEX IF NOT EXISTS idx_codex_npcs_zone ON codex_npcs (flavor, zone_name, min_level);

        CREATE TABLE IF NOT EXISTS codex_npc_spawns (
            flavor     TEXT NOT NULL,
            npc_id     INTEGER NOT NULL,
            zone_name  TEXT NOT NULL,
            grid_x     INTEGER NOT NULL,
            grid_y     INTEGER NOT NULL,
            x          REAL NOT NULL,
            y          REAL NOT NULL,
            seen_count INTEGER NOT NULL DEFAULT 1,
            updated_at INTEGER NOT NULL,
            PRIMARY KEY (flavor, npc_id, zone_name, grid_x, grid_y)
        );

        CREATE TABLE IF NOT EXISTS codex_objects (
            flavor       TEXT NOT NULL,
            object_id    INTEGER NOT NULL,
            name         TEXT NOT NULL,
            name_lower   TEXT NOT NULL,
            object_type  TEXT NOT NULL DEFAULT 'object',
            zone_id      INTEGER NOT NULL DEFAULT 0,
            zone_name    TEXT NOT NULL DEFAULT '',
            x            REAL NOT NULL DEFAULT 0,
            y            REAL NOT NULL DEFAULT 0,
            open_samples INTEGER NOT NULL DEFAULT 0,
            updated_at   INTEGER NOT NULL,
            PRIMARY KEY (flavor, object_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_objects_name ON codex_objects (flavor, name_lower);
        CREATE INDEX IF NOT EXISTS idx_codex_objects_zone ON codex_objects (flavor, zone_name);

        CREATE TABLE IF NOT EXISTS codex_object_spawns (
            flavor     TEXT NOT NULL,
            object_id  INTEGER NOT NULL,
            zone_name  TEXT NOT NULL,
            grid_x     INTEGER NOT NULL,
            grid_y     INTEGER NOT NULL,
            x          REAL NOT NULL,
            y          REAL NOT NULL,
            seen_count INTEGER NOT NULL DEFAULT 1,
            updated_at INTEGER NOT NULL,
            PRIMARY KEY (flavor, object_id, zone_name, grid_x, grid_y)
        );

        CREATE TABLE IF NOT EXISTS codex_object_drops (
            flavor     TEXT NOT NULL,
            object_id  INTEGER NOT NULL,
            item_id    INTEGER NOT NULL,
            drop_count INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL,
            PRIMARY KEY (flavor, object_id, item_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_object_drops_item ON codex_object_drops (flavor, item_id);

        CREATE TABLE IF NOT EXISTS codex_npc_drops (
            flavor     TEXT NOT NULL,
            npc_id     INTEGER NOT NULL,
            item_id    INTEGER NOT NULL,
            drop_count INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL,
            PRIMARY KEY (flavor, npc_id, item_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_drops_item ON codex_npc_drops (flavor, item_id);

        CREATE TABLE IF NOT EXISTS codex_vendor_items (
            flavor       TEXT NOT NULL,
            npc_id       INTEGER NOT NULL,
            item_id      INTEGER NOT NULL,
            price_copper INTEGER NOT NULL DEFAULT 0,
            updated_at   INTEGER NOT NULL,
            PRIMARY KEY (flavor, npc_id, item_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_vendor_item ON codex_vendor_items (flavor, item_id);

        CREATE TABLE IF NOT EXISTS codex_contributions (
            id               INTEGER PRIMARY KEY AUTOINCREMENT,
            flavor           TEXT NOT NULL,
            contributor      TEXT NOT NULL,
            items_upserted   INTEGER NOT NULL,
            quests_upserted  INTEGER NOT NULL,
            npcs_upserted    INTEGER NOT NULL,
            objects_upserted INTEGER NOT NULL DEFAULT 0,
            spells_upserted  INTEGER NOT NULL DEFAULT 0,
            drop_samples     INTEGER NOT NULL,
            archive_file     TEXT NOT NULL DEFAULT '',
            batch_sha256     TEXT NOT NULL DEFAULT '',
            created_at       INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS codex_comments (
            id               INTEGER PRIMARY KEY AUTOINCREMENT,
            flavor           TEXT NOT NULL,
            entity_kind      TEXT NOT NULL,
            entity_id        INTEGER NOT NULL,
            parent_id        INTEGER,
            author_user_id   INTEGER NOT NULL,
            author_battletag TEXT NOT NULL,
            body             TEXT NOT NULL,
            patch_tag        TEXT NOT NULL DEFAULT '',
            updated_at       INTEGER NOT NULL DEFAULT 0,
            is_deleted       INTEGER NOT NULL DEFAULT 0,
            created_at       INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_codex_comments_entity
            ON codex_comments (flavor, entity_kind, entity_id, created_at DESC);

        CREATE TABLE IF NOT EXISTS codex_comment_votes (
            comment_id INTEGER NOT NULL,
            user_id    INTEGER NOT NULL,
            vote       INTEGER NOT NULL,
            created_at INTEGER NOT NULL,
            PRIMARY KEY (comment_id, user_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_comment_votes_cid
            ON codex_comment_votes (comment_id);

        CREATE TABLE IF NOT EXISTS codex_zone_maps (
            flavor       TEXT NOT NULL,
            zone_key     TEXT NOT NULL,
            zone_name    TEXT NOT NULL,
            ui_map_id    INTEGER NOT NULL DEFAULT 0,
            layer_width  INTEGER NOT NULL DEFAULT 1002,
            layer_height INTEGER NOT NULL DEFAULT 668,
            tile_width   INTEGER NOT NULL DEFAULT 256,
            tile_height  INTEGER NOT NULL DEFAULT 256,
            tiles_json   TEXT NOT NULL DEFAULT '[]',
            updated_at   INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (flavor, zone_key)
        );

        CREATE TABLE IF NOT EXISTS codex_recipes (
            flavor          TEXT NOT NULL,
            spell_id        INTEGER NOT NULL,
            name            TEXT NOT NULL,
            profession      TEXT NOT NULL DEFAULT '',
            output_item_id  INTEGER NOT NULL DEFAULT 0,
            output_count    INTEGER NOT NULL DEFAULT 1,
            updated_at      INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (flavor, spell_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_recipes_output
            ON codex_recipes (flavor, output_item_id);

        CREATE TABLE IF NOT EXISTS codex_recipe_reagents (
            flavor      TEXT NOT NULL,
            spell_id    INTEGER NOT NULL,
            item_id     INTEGER NOT NULL,
            count       INTEGER NOT NULL DEFAULT 1,
            PRIMARY KEY (flavor, spell_id, item_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_recipe_reagents_item
            ON codex_recipe_reagents (flavor, item_id);

        CREATE TABLE IF NOT EXISTS codex_edges (
            flavor      TEXT    NOT NULL,
            from_type   TEXT    NOT NULL,
            from_id     INTEGER NOT NULL,
            rel         TEXT    NOT NULL,
            to_type     TEXT    NOT NULL,
            to_id       INTEGER NOT NULL,
            count       INTEGER NOT NULL DEFAULT 1,
            samples     INTEGER NOT NULL DEFAULT 0,
            meta        TEXT    NOT NULL DEFAULT '{}',
            updated_at  INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (flavor, from_type, from_id, rel, to_type, to_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_edges_to
            ON codex_edges (flavor, to_type, to_id, rel, from_type, from_id);
        CREATE INDEX IF NOT EXISTS idx_codex_edges_rel
            ON codex_edges (flavor, rel, from_type);

        CREATE TABLE IF NOT EXISTS codex_item_revisions (
            id                  INTEGER PRIMARY KEY AUTOINCREMENT,
            flavor              TEXT NOT NULL,
            item_id             INTEGER NOT NULL,
            version_num         INTEGER NOT NULL,
            patch_tag           TEXT NOT NULL DEFAULT '',
            content_hash        TEXT NOT NULL,
            name                TEXT NOT NULL,
            quality             INTEGER NOT NULL DEFAULT 1,
            item_level          INTEGER NOT NULL DEFAULT 0,
            req_level           INTEGER NOT NULL DEFAULT 0,
            sell_copper         INTEGER NOT NULL DEFAULT 0,
            tooltip_json        TEXT NOT NULL DEFAULT '[]',
            changed_fields_json TEXT NOT NULL DEFAULT '[]',
            observed_at         INTEGER NOT NULL DEFAULT 0,
            UNIQUE(flavor, item_id, content_hash)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_item_revisions_lookup
            ON codex_item_revisions (flavor, item_id, version_num DESC);

        CREATE TABLE IF NOT EXISTS codex_factions (
            flavor       TEXT NOT NULL,
            faction_slug TEXT NOT NULL,
            name         TEXT NOT NULL,
            name_lower   TEXT NOT NULL,
            sample_count INTEGER NOT NULL DEFAULT 1,
            updated_at   INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (flavor, faction_slug)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_factions_name
            ON codex_factions (flavor, name_lower);
        ",
    )?;
    // Safe migrations for existing Codex databases
    for col_sql in [
        "ALTER TABLE codex_npc_drops ADD COLUMN quest_drop_count INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE codex_npc_drops ADD COLUMN quest_kill_samples INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE codex_npc_drops ADD COLUMN is_quest_only INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE codex_object_drops ADD COLUMN quest_drop_count INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE codex_object_drops ADD COLUMN quest_open_samples INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE codex_object_drops ADD COLUMN is_quest_only INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE codex_npcs ADD COLUMN quest_kill_samples INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE codex_objects ADD COLUMN quest_open_samples INTEGER NOT NULL DEFAULT 0",
    ] {
        let _ = conn.execute(col_sql, []);
    }
    // One-time idempotent backfill from legacy SQLite join tables into unified codex_edges
    let edges_empty: bool = conn
        .query_row("SELECT NOT EXISTS (SELECT 1 FROM codex_edges LIMIT 1)", [], |r| r.get(0))
        .unwrap_or(false);
    if edges_empty {
        let _ = backfill_codex_edges(&conn);
    }
    let _ = conn.execute(
        "ALTER TABLE codex_contributions ADD COLUMN batch_sha256 TEXT NOT NULL DEFAULT ''",
        [],
    );
    let _ = conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_codex_contrib_sha256
         ON codex_contributions (flavor, contributor, batch_sha256)",
        [],
    );
    for col_sql in [
        "ALTER TABLE codex_comments ADD COLUMN parent_id INTEGER",
        "ALTER TABLE codex_comments ADD COLUMN patch_tag TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE codex_comments ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE codex_comments ADD COLUMN is_deleted INTEGER NOT NULL DEFAULT 0",
    ] {
        let _ = conn.execute(col_sql, []);
    }
    let _ = conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_codex_comments_parent ON codex_comments (parent_id)",
        [],
    );
    Ok(())
}

/// One-time clean migration that preserves ONLY genuine crowdsourced player telemetry
/// (`crowdsourced = 1` / `drop_count > 0`) from legacy `market.db` while purging all
/// old hardcoded seed tables from `market.db`.
pub fn migrate_crowdsourced_from_legacy_market_db(
    codex_conn: &mut Connection,
    market_conn: &mut Connection,
) -> rusqlite::Result<()> {
    let migrated: Option<String> = codex_conn
        .query_row(
            "SELECT value FROM codex_meta WHERE key = 'migrated_crowdsourced_v1'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if migrated.as_deref() == Some("1") {
        return Ok(());
    }

    let has_legacy_items: bool = market_conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'codex_items'",
            [],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);

    if has_legacy_items {
        let tx = codex_conn.transaction()?;

        // 1. Real crowdsourced items only (crowdsourced = 1)
        if let Ok(mut stmt) = market_conn.prepare(
            "SELECT flavor, item_id, name, name_lower, quality, item_level, req_level,
                    item_class, item_subclass, type_label, subtype_label, equip_loc,
                    icon, sell_copper, start_quest_id, tooltip_json, sample_count, updated_at
             FROM codex_items WHERE crowdsourced = 1",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, String>(11)?,
                    r.get::<_, String>(12)?,
                    r.get::<_, i64>(13)?,
                    r.get::<_, i64>(14)?,
                    r.get::<_, String>(15)?,
                    r.get::<_, i64>(16)?,
                    r.get::<_, i64>(17)?,
                ))
            }) {
                for row in rows.flatten() {
                    let lines: Vec<String> = serde_json::from_str(&row.15).unwrap_or_default();
                    let tt_lower = lines.join(" \n ").to_lowercase();
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO codex_items (
                            flavor, item_id, name, name_lower, quality, item_level, req_level,
                            item_class, item_subclass, type_label, subtype_label, equip_loc,
                            icon, sell_copper, start_quest_id, tooltip_json, tooltip_lower,
                            crowdsourced, sample_count, updated_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, 1, ?18, ?19)",
                        params![
                            row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8,
                            row.9, row.10, row.11, row.12, row.13, row.14, row.15, tt_lower,
                            row.16.max(1), row.17
                        ],
                    );
                }
            }
        }

        // 2. Real crowdsourced quests only (crowdsourced = 1)
        if let Ok(mut stmt) = market_conn.prepare(
            "SELECT flavor, quest_id, name, name_lower, req_level, quest_level, zone_id, zone_name,
                    races, classes, objectives, description, start_npcs_json, end_npcs_json,
                    xp_reward, money_copper, reward_items_json, choice_items_json, updated_at
             FROM codex_quests WHERE crowdsourced = 1",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, f64>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, String>(11)?,
                    r.get::<_, String>(12)?,
                    r.get::<_, String>(13)?,
                    r.get::<_, i64>(14)?,
                    r.get::<_, i64>(15)?,
                    r.get::<_, String>(16)?,
                    r.get::<_, String>(17)?,
                    r.get::<_, i64>(18)?,
                ))
            }) {
                for row in rows.flatten() {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO codex_quests (
                            flavor, quest_id, name, name_lower, req_level, quest_level, zone_id,
                            zone_name, races, classes, objectives, description, xp_reward,
                            money_copper, crowdsourced, sample_count, updated_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 1, 1, ?15)",
                        params![
                            row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8,
                            row.9, row.10, row.11, row.14, row.15, row.18
                        ],
                    );
                    for nid in serde_json::from_str::<Vec<i64>>(&row.12).unwrap_or_default() {
                        if nid > 0 {
                            let _ = tx.execute(
                                "INSERT OR IGNORE INTO codex_quest_npcs (flavor, quest_id, npc_id, role) VALUES (?1, ?2, ?3, 'start')",
                                params![row.0, row.1, nid],
                            );
                        }
                    }
                    for nid in serde_json::from_str::<Vec<i64>>(&row.13).unwrap_or_default() {
                        if nid > 0 {
                            let _ = tx.execute(
                                "INSERT OR IGNORE INTO codex_quest_npcs (flavor, quest_id, npc_id, role) VALUES (?1, ?2, ?3, 'end')",
                                params![row.0, row.1, nid],
                            );
                        }
                    }
                    for iid in serde_json::from_str::<Vec<i64>>(&row.16).unwrap_or_default() {
                        if iid > 0 {
                            let _ = tx.execute(
                                "INSERT OR IGNORE INTO codex_quest_items (flavor, quest_id, item_id, role) VALUES (?1, ?2, ?3, 'reward')",
                                params![row.0, row.1, iid],
                            );
                        }
                    }
                    for iid in serde_json::from_str::<Vec<i64>>(&row.17).unwrap_or_default() {
                        if iid > 0 {
                            let _ = tx.execute(
                                "INSERT OR IGNORE INTO codex_quest_items (flavor, quest_id, item_id, role) VALUES (?1, ?2, ?3, 'choice')",
                                params![row.0, row.1, iid],
                            );
                        }
                    }
                }
            }
        }

        // 3. Real crowdsourced NPCs only (crowdsourced = 1)
        if let Ok(mut stmt) = market_conn.prepare(
            "SELECT flavor, npc_id, name, name_lower, sub_name, min_level, max_level, rank,
                    zone_id, zone_name, x, y, faction, kill_samples, updated_at
             FROM codex_npcs WHERE crowdsourced = 1",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, f64>(10)?,
                    r.get::<_, f64>(11)?,
                    r.get::<_, String>(12)?,
                    r.get::<_, i64>(13)?,
                    r.get::<_, i64>(14)?,
                ))
            }) {
                for row in rows.flatten() {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO codex_npcs (
                            flavor, npc_id, name, name_lower, sub_name, min_level, max_level, rank,
                            zone_id, zone_name, x, y, faction, kill_samples, crowdsourced, updated_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 1, ?15)",
                        params![
                            row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8,
                            row.9, row.10, row.11, row.12, row.13, row.14
                        ],
                    );
                    if !row.9.is_empty() && row.10 > 0.0 && row.11 > 0.0 {
                        let gx = (row.10 * 2.0).round() as i64;
                        let gy = (row.11 * 2.0).round() as i64;
                        let _ = tx.execute(
                            "INSERT OR IGNORE INTO codex_npc_spawns (
                                flavor, npc_id, zone_name, grid_x, grid_y, x, y, seen_count, updated_at
                             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)",
                            params![row.0, row.1, row.9, gx, gy, row.10, row.11, row.14],
                        );
                    }
                }
            }
        }

        // 4. Real drop observations only (drop_count > 0)
        if let Ok(mut stmt) = market_conn.prepare(
            "SELECT flavor, npc_id, item_id, drop_count, updated_at
             FROM codex_npc_drops WHERE drop_count > 0",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            }) {
                for row in rows.flatten() {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO codex_npc_drops (flavor, npc_id, item_id, drop_count, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![row.0, row.1, row.2, row.3, row.4],
                    );
                }
            }
        }

        // 5. Real vendor price observations only (price_copper > 0)
        if let Ok(mut stmt) = market_conn.prepare(
            "SELECT flavor, npc_id, item_id, price_copper, updated_at
             FROM codex_vendor_items WHERE price_copper > 0",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            }) {
                for row in rows.flatten() {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO codex_vendor_items (flavor, npc_id, item_id, price_copper, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![row.0, row.1, row.2, row.3, row.4],
                    );
                }
            }
        }

        // 6. Contributions log
        if let Ok(mut stmt) = market_conn.prepare(
            "SELECT flavor, contributor, items_upserted, quests_upserted, npcs_upserted, drop_samples, created_at
             FROM codex_contributions",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            }) {
                for row in rows.flatten() {
                    let _ = tx.execute(
                        "INSERT INTO codex_contributions (
                            flavor, contributor, items_upserted, quests_upserted, npcs_upserted, drop_samples, created_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![row.0, row.1, row.2, row.3, row.4, row.5, row.6],
                    );
                }
            }
        }

        tx.commit()?;

        // Purge legacy hardcoded-seed tables from market.db
        let _ = market_conn.execute_batch(
            "
            DROP TABLE IF EXISTS codex_items;
            DROP TABLE IF EXISTS codex_quests;
            DROP TABLE IF EXISTS codex_npcs;
            DROP TABLE IF EXISTS codex_objects;
            DROP TABLE IF EXISTS codex_npc_drops;
            DROP TABLE IF EXISTS codex_vendor_items;
            DROP TABLE IF EXISTS codex_contributions;
            DROP TABLE IF EXISTS codex_meta;
            ",
        );
    }

    codex_conn.execute(
        "INSERT INTO codex_meta (key, value) VALUES ('migrated_crowdsourced_v1', '1')
         ON CONFLICT(key) DO UPDATE SET value = '1'",
        [],
    )?;
    Ok(())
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

// ============================================================================
// Core Ingest & Query Logic
// ============================================================================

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

fn has_codex_contribution_hash(
    conn: &Connection,
    flavor: &str,
    contributor: &str,
    batch_sha256: &str,
) -> bool {
    if batch_sha256.is_empty() {
        return false;
    }
    conn.query_row(
        "SELECT 1 FROM codex_contributions
         WHERE flavor = ?1 AND contributor = ?2 AND batch_sha256 = ?3
         LIMIT 1",
        params![flavor, contributor, batch_sha256],
        |_| Ok(true),
    )
    .optional()
    .ok()
    .flatten()
    .unwrap_or(false)
}

pub fn ingest_codex_payload(
    conn: &mut Connection,
    payload: &CodexIngestPayload,
    contributor: &str,
    archive_rel: &str,
    now: i64,
) -> rusqlite::Result<CodexIngestResponse> {
    let batch_sha = resolve_batch_sha256(payload, None);
    ingest_codex_payload_with_hash(conn, payload, contributor, archive_rel, &batch_sha, now)
}

pub fn ingest_codex_payload_with_hash(
    conn: &mut Connection,
    payload: &CodexIngestPayload,
    contributor: &str,
    archive_rel: &str,
    batch_sha256: &str,
    now: i64,
) -> rusqlite::Result<CodexIngestResponse> {
    let flavor = sanitize_part(&payload.flavor, 24);
    let clean_contrib = contributor.trim();
    let contrib_name = if clean_contrib.is_empty() {
        "anonymous"
    } else {
        clean_contrib
    };

    if has_codex_contribution_hash(conn, &flavor, contrib_name, batch_sha256) {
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

    let tx = conn.transaction()?;
    let mut items_upserted = 0usize;
    let mut quests_upserted = 0usize;
    let mut npcs_upserted = 0usize;
    let mut objects_upserted = 0usize;
    let mut spells_upserted = 0usize;
    let mut drop_samples_added = 0i64;

    // 1. Items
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
        let tooltip_json = serde_json::to_string(&lines).unwrap_or_else(|_| "[]".into());
        let tooltip_lower = lines.join(" \n ").to_lowercase();
        let has_tooltip = !lines.is_empty();

        tx.execute(
            "INSERT INTO codex_items (
                flavor, item_id, name, name_lower, quality, item_level, req_level,
                item_class, item_subclass, type_label, subtype_label, equip_loc,
                icon, sell_copper, start_quest_id, tooltip_json, tooltip_lower,
                crowdsourced, sample_count, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, 1, 1, ?18)
             ON CONFLICT(flavor, item_id) DO UPDATE SET
                name = excluded.name,
                name_lower = excluded.name_lower,
                quality = CASE WHEN excluded.quality > 0 THEN excluded.quality ELSE codex_items.quality END,
                item_level = CASE WHEN excluded.item_level > 0 THEN excluded.item_level ELSE codex_items.item_level END,
                req_level = CASE WHEN excluded.req_level > 0 THEN excluded.req_level ELSE codex_items.req_level END,
                item_class = CASE WHEN excluded.item_class > 0 THEN excluded.item_class ELSE codex_items.item_class END,
                item_subclass = CASE WHEN excluded.item_subclass > 0 THEN excluded.item_subclass ELSE codex_items.item_subclass END,
                type_label = CASE WHEN excluded.type_label != '' THEN excluded.type_label ELSE codex_items.type_label END,
                subtype_label = CASE WHEN excluded.subtype_label != '' THEN excluded.subtype_label ELSE codex_items.subtype_label END,
                equip_loc = CASE WHEN excluded.equip_loc != '' THEN excluded.equip_loc ELSE codex_items.equip_loc END,
                icon = CASE
                    WHEN excluded.icon != '' AND (codex_items.icon = '' OR excluded.icon GLOB '*[a-zA-Z_]*')
                    THEN excluded.icon
                    ELSE codex_items.icon
                END,
                sell_copper = CASE WHEN excluded.sell_copper > 0 THEN excluded.sell_copper ELSE codex_items.sell_copper END,
                start_quest_id = CASE WHEN excluded.start_quest_id > 0 THEN excluded.start_quest_id ELSE codex_items.start_quest_id END,
                tooltip_json = CASE WHEN ?19 THEN excluded.tooltip_json ELSE codex_items.tooltip_json END,
                tooltip_lower = CASE WHEN ?19 THEN excluded.tooltip_lower ELSE codex_items.tooltip_lower END,
                crowdsourced = 1,
                sample_count = codex_items.sample_count + 1,
                updated_at = excluded.updated_at",
            params![
                flavor,
                item.id,
                clean_name,
                lower,
                qual,
                ilvl,
                rlvl,
                cls,
                sub,
                t_lbl,
                st_lbl,
                equip,
                icon,
                sell,
                start_q,
                tooltip_json,
                tooltip_lower,
                now,
                has_tooltip
            ],
        )?;
        if start_q > 0 {
            tx.execute(
                "INSERT OR IGNORE INTO codex_quest_items (flavor, quest_id, item_id, role)
                 VALUES (?1, ?2, ?3, 'starts')",
                params![flavor, start_q, item.id],
            )?;
        }
        record_item_revision_if_changed(
            &tx,
            &flavor,
            item.id,
            payload.patch_tag.as_deref(),
            now,
        );
        items_upserted += 1;
    }

    // 2. Quests & Normalized Relations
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

        tx.execute(
            "INSERT INTO codex_quests (
                flavor, quest_id, name, name_lower, req_level, quest_level, zone_name,
                faction, objectives, description, xp_reward, money_copper,
                crowdsourced, sample_count, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1, 1, ?13)
             ON CONFLICT(flavor, quest_id) DO UPDATE SET
                name = excluded.name,
                name_lower = excluded.name_lower,
                req_level = CASE WHEN excluded.req_level > 0 THEN excluded.req_level ELSE codex_quests.req_level END,
                quest_level = CASE WHEN excluded.quest_level > 0 THEN excluded.quest_level ELSE codex_quests.quest_level END,
                zone_name = CASE WHEN excluded.zone_name != '' THEN excluded.zone_name ELSE codex_quests.zone_name END,
                faction = CASE WHEN excluded.faction != '' THEN excluded.faction ELSE codex_quests.faction END,
                objectives = CASE WHEN excluded.objectives != '' THEN excluded.objectives ELSE codex_quests.objectives END,
                description = CASE WHEN excluded.description != '' THEN excluded.description ELSE codex_quests.description END,
                xp_reward = CASE WHEN excluded.xp_reward > 0 THEN excluded.xp_reward ELSE codex_quests.xp_reward END,
                money_copper = CASE WHEN excluded.money_copper > 0 THEN excluded.money_copper ELSE codex_quests.money_copper END,
                crowdsourced = 1,
                sample_count = codex_quests.sample_count + 1,
                updated_at = excluded.updated_at",
            params![
                flavor, q.id, clean_name, lower, rlvl, qlvl, zone, fac, obj, desc, xp, money, now
            ],
        )?;

        if let Some(nid) = q.start_npc_id.filter(|id| *id > 0) {
            tx.execute(
                "INSERT OR IGNORE INTO codex_quest_npcs (flavor, quest_id, npc_id, role)
                 VALUES (?1, ?2, ?3, 'start')",
                params![flavor, q.id, nid],
            )?;
        }
        if let Some(nid) = q.end_npc_id.filter(|id| *id > 0) {
            tx.execute(
                "INSERT OR IGNORE INTO codex_quest_npcs (flavor, quest_id, npc_id, role)
                 VALUES (?1, ?2, ?3, 'end')",
                params![flavor, q.id, nid],
            )?;
        }
        if let Some(oid) = q.start_object_id.filter(|id| *id > 0) {
            tx.execute(
                "INSERT OR IGNORE INTO codex_quest_objects (flavor, quest_id, object_id, role)
                 VALUES (?1, ?2, ?3, 'start')",
                params![flavor, q.id, oid],
            )?;
        }
        if let Some(oid) = q.end_object_id.filter(|id| *id > 0) {
            tx.execute(
                "INSERT OR IGNORE INTO codex_quest_objects (flavor, quest_id, object_id, role)
                 VALUES (?1, ?2, ?3, 'end')",
                params![flavor, q.id, oid],
            )?;
        }
        for &iid in q.reward_items.iter().take(16) {
            if iid > 0 {
                tx.execute(
                    "INSERT OR IGNORE INTO codex_quest_items (flavor, quest_id, item_id, role)
                     VALUES (?1, ?2, ?3, 'reward')",
                    params![flavor, q.id, iid],
                )?;
            }
        }
        for &iid in q.choice_items.iter().take(16) {
            if iid > 0 {
                tx.execute(
                    "INSERT OR IGNORE INTO codex_quest_items (flavor, quest_id, item_id, role)
                     VALUES (?1, ?2, ?3, 'choice')",
                    params![flavor, q.id, iid],
                )?;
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
            tx.execute(
                "INSERT INTO codex_npcs (
                    flavor, npc_id, name, name_lower, sub_name, creature_type, max_health,
                    min_level, max_level, rank, zone_name, x, y, faction,
                    kill_samples, quest_kill_samples, crowdsourced, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?19, 1, ?16)
                 ON CONFLICT(flavor, npc_id) DO UPDATE SET
                    name = CASE WHEN ?17 != '' THEN ?17 ELSE codex_npcs.name END,
                    name_lower = CASE WHEN ?18 != '' THEN ?18 ELSE codex_npcs.name_lower END,
                    sub_name = CASE WHEN excluded.sub_name != '' THEN excluded.sub_name ELSE codex_npcs.sub_name END,
                    creature_type = CASE WHEN excluded.creature_type != '' THEN excluded.creature_type ELSE codex_npcs.creature_type END,
                    max_health = CASE WHEN excluded.max_health > codex_npcs.max_health THEN excluded.max_health ELSE codex_npcs.max_health END,
                    min_level = CASE
                        WHEN excluded.min_level > 0 AND (codex_npcs.min_level = 0 OR excluded.min_level < codex_npcs.min_level)
                        THEN excluded.min_level ELSE codex_npcs.min_level END,
                    max_level = CASE
                        WHEN excluded.max_level > codex_npcs.max_level
                        THEN excluded.max_level ELSE codex_npcs.max_level END,
                    rank = CASE WHEN excluded.rank > codex_npcs.rank THEN excluded.rank ELSE codex_npcs.rank END,
                    zone_name = CASE WHEN excluded.zone_name != '' THEN excluded.zone_name ELSE codex_npcs.zone_name END,
                    x = CASE WHEN excluded.x > 0 THEN excluded.x ELSE codex_npcs.x END,
                    y = CASE WHEN excluded.y > 0 THEN excluded.y ELSE codex_npcs.y END,
                    faction = CASE WHEN excluded.faction != '' THEN excluded.faction ELSE codex_npcs.faction END,
                    kill_samples = codex_npcs.kill_samples + excluded.kill_samples,
                    quest_kill_samples = codex_npcs.quest_kill_samples + excluded.quest_kill_samples,
                    crowdsourced = 1,
                    updated_at = excluded.updated_at",
                params![
                    flavor,
                    npc.id,
                    fallback_name,
                    fallback_lower,
                    sub,
                    ctype,
                    max_hp,
                    minl,
                    maxl,
                    rank,
                    zone,
                    x,
                    y,
                    fac,
                    kill_delta,
                    now,
                    clean_name,
                    lower,
                    quest_kill_delta
                ],
            )?;
            npcs_upserted += 1;
        }

        // Record primary spawn pin + any explicit multi-pin spawns
        if !zone.is_empty() && x > 0.0 && y > 0.0 {
            upsert_npc_spawn(&tx, &flavor, npc.id, zone, x, y, 1, now)?;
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
                upsert_npc_spawn(&tx, &flavor, npc.id, sz, sx, sy, sp.count.clamp(1, 500), now)?;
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
                tx.execute(
                    "INSERT INTO codex_npc_drops (
                        flavor, npc_id, item_id, drop_count, quest_drop_count,
                        quest_kill_samples, is_quest_only, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)
                     ON CONFLICT(flavor, npc_id, item_id) DO UPDATE SET
                        drop_count = codex_npc_drops.drop_count + excluded.drop_count,
                        quest_drop_count = codex_npc_drops.quest_drop_count + excluded.quest_drop_count,
                        quest_kill_samples = codex_npc_drops.quest_kill_samples + excluded.quest_kill_samples,
                        updated_at = excluded.updated_at",
                    params![flavor, npc.id, item_id, clean_delta, q_delta, quest_kill_delta, now],
                )?;
                drop_samples_added += clean_delta;
            }
        }

        for (item_key, price) in npc.vendor_prices.iter().take(150) {
            let Ok(item_id) = item_key.parse::<i64>() else {
                continue;
            };
            let clean_price = (*price).clamp(0, 10_000_000_000);
            if item_id > 0 && clean_price >= 0 {
                tx.execute(
                    "INSERT INTO codex_vendor_items (flavor, npc_id, item_id, price_copper, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(flavor, npc_id, item_id) DO UPDATE SET
                        price_copper = CASE WHEN excluded.price_copper > 0 THEN excluded.price_copper ELSE codex_vendor_items.price_copper END,
                        updated_at = excluded.updated_at",
                    params![flavor, npc.id, item_id, clean_price, now],
                )?;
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

        tx.execute(
            "INSERT INTO codex_objects (
                flavor, object_id, name, name_lower, object_type, zone_name, x, y, open_samples, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(flavor, object_id) DO UPDATE SET
                name = CASE WHEN ?11 != '' THEN ?11 ELSE codex_objects.name END,
                name_lower = CASE WHEN ?12 != '' THEN ?12 ELSE codex_objects.name_lower END,
                object_type = CASE WHEN excluded.object_type != 'object' THEN excluded.object_type ELSE codex_objects.object_type END,
                zone_name = CASE WHEN excluded.zone_name != '' THEN excluded.zone_name ELSE codex_objects.zone_name END,
                x = CASE WHEN excluded.x > 0 THEN excluded.x ELSE codex_objects.x END,
                y = CASE WHEN excluded.y > 0 THEN excluded.y ELSE codex_objects.y END,
                open_samples = codex_objects.open_samples + excluded.open_samples,
                updated_at = excluded.updated_at",
            params![
                flavor,
                obj.id,
                fallback_name,
                fallback_lower,
                obj_type,
                zone,
                x,
                y,
                open_delta,
                now,
                clean_name,
                lower
            ],
        )?;
        objects_upserted += 1;

        if !zone.is_empty() && x > 0.0 && y > 0.0 {
            upsert_object_spawn(&tx, &flavor, obj.id, zone, x, y, 1, now)?;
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
                upsert_object_spawn(&tx, &flavor, obj.id, sz, sx, sy, sp.count.clamp(1, 500), now)?;
            }
        }

        let quest_open_delta = obj.quest_open_delta.clamp(0, 10_000);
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
                tx.execute(
                    "INSERT INTO codex_object_drops (
                        flavor, object_id, item_id, drop_count, quest_drop_count,
                        quest_open_samples, is_quest_only, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)
                     ON CONFLICT(flavor, object_id, item_id) DO UPDATE SET
                        drop_count = codex_object_drops.drop_count + excluded.drop_count,
                        quest_drop_count = codex_object_drops.quest_drop_count + excluded.quest_drop_count,
                        quest_open_samples = codex_object_drops.quest_open_samples + excluded.quest_open_samples,
                        updated_at = excluded.updated_at",
                    params![flavor, obj.id, item_id, clean_delta, q_delta, quest_open_delta, now],
                )?;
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
        let tooltip_json = serde_json::to_string(&lines).unwrap_or_else(|_| "[]".into());
        let tooltip_lower = lines.join(" \n ").to_lowercase();
        let has_tt = !lines.is_empty();

        tx.execute(
            "INSERT INTO codex_spells (
                flavor, spell_id, name, name_lower, rank_text, school, icon,
                cast_time_text, range_text, cost_text, cooldown_text, req_level,
                class_name, tooltip_json, tooltip_lower, sample_count, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 1, ?16)
             ON CONFLICT(flavor, spell_id) DO UPDATE SET
                name = excluded.name,
                name_lower = excluded.name_lower,
                rank_text = CASE WHEN excluded.rank_text != '' THEN excluded.rank_text ELSE codex_spells.rank_text END,
                school = CASE WHEN excluded.school != '' THEN excluded.school ELSE codex_spells.school END,
                icon = CASE WHEN excluded.icon != '' THEN excluded.icon ELSE codex_spells.icon END,
                cast_time_text = CASE WHEN excluded.cast_time_text != '' THEN excluded.cast_time_text ELSE codex_spells.cast_time_text END,
                range_text = CASE WHEN excluded.range_text != '' THEN excluded.range_text ELSE codex_spells.range_text END,
                cost_text = CASE WHEN excluded.cost_text != '' THEN excluded.cost_text ELSE codex_spells.cost_text END,
                cooldown_text = CASE WHEN excluded.cooldown_text != '' THEN excluded.cooldown_text ELSE codex_spells.cooldown_text END,
                req_level = CASE WHEN excluded.req_level > 0 THEN excluded.req_level ELSE codex_spells.req_level END,
                class_name = CASE WHEN excluded.class_name != '' THEN excluded.class_name ELSE codex_spells.class_name END,
                tooltip_json = CASE WHEN ?17 THEN excluded.tooltip_json ELSE codex_spells.tooltip_json END,
                tooltip_lower = CASE WHEN ?17 THEN excluded.tooltip_lower ELSE codex_spells.tooltip_lower END,
                sample_count = codex_spells.sample_count + 1,
                updated_at = excluded.updated_at",
            params![
                flavor,
                sp.id,
                clean_name,
                lower,
                rank_text,
                school,
                icon,
                cast_time,
                range,
                cost,
                cd,
                rlvl,
                cls_name,
                tooltip_json,
                tooltip_lower,
                now,
                has_tt
            ],
        )?;
        spells_upserted += 1;
    }

    // 5b. Profession Recipes & Reagents
    let mut recipes_upserted = 0usize;
    for rec in payload.recipes.iter().take(600) {
        let name = rec.name.trim();
        if rec.spell_id <= 0 || name.is_empty() {
            continue;
        }
        let prof = rec.profession.as_deref().unwrap_or("").trim();
        let out_cnt = rec.output_count.max(1);
        tx.execute(
            "INSERT INTO codex_recipes (flavor, spell_id, name, profession, output_item_id, output_count, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(flavor, spell_id) DO UPDATE SET
                name = excluded.name,
                profession = CASE WHEN excluded.profession != '' THEN excluded.profession ELSE codex_recipes.profession END,
                output_item_id = CASE WHEN excluded.output_item_id > 0 THEN excluded.output_item_id ELSE codex_recipes.output_item_id END,
                output_count = CASE WHEN excluded.output_count > 0 THEN excluded.output_count ELSE codex_recipes.output_count END,
                updated_at = excluded.updated_at",
            params![flavor, rec.spell_id, name, prof, rec.output_item_id.max(0), out_cnt, now],
        )?;
        for (item_key, count) in &rec.reagents {
            if let Ok(item_id) = item_key.parse::<i64>() {
                if item_id > 0 && *count > 0 {
                    tx.execute(
                        "INSERT INTO codex_recipe_reagents (flavor, spell_id, item_id, count)
                         VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(flavor, spell_id, item_id) DO UPDATE SET count = excluded.count",
                        params![flavor, rec.spell_id, item_id, (*count).max(1)],
                    )?;
                }
            }
        }
        recipes_upserted += 1;
    }

    // 6. Zone Map Tile Definitions (supports custom WoW Forever & live client map art)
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
        let lw = zm.layer_width.clamp(256, 4096);
        let lh = zm.layer_height.clamp(256, 4096);
        let tw = zm.tile_width.clamp(64, 1024);
        let th = zm.tile_height.clamp(64, 1024);
        let tiles_json = serde_json::to_string(&clean_tiles).unwrap_or_else(|_| "[]".into());
        tx.execute(
            "INSERT INTO codex_zone_maps (
                flavor, zone_key, zone_name, ui_map_id, layer_width, layer_height,
                tile_width, tile_height, tiles_json, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(flavor, zone_key) DO UPDATE SET
                zone_name = excluded.zone_name,
                ui_map_id = CASE WHEN excluded.ui_map_id > 0 THEN excluded.ui_map_id ELSE codex_zone_maps.ui_map_id END,
                layer_width = excluded.layer_width,
                layer_height = excluded.layer_height,
                tile_width = excluded.tile_width,
                tile_height = excluded.tile_height,
                tiles_json = excluded.tiles_json,
                updated_at = excluded.updated_at",
            params![
                flavor,
                zkey,
                zname,
                zm.ui_map_id.max(0),
                lw,
                lh,
                tw,
                th,
                tiles_json,
                now
            ],
        )?;
    }

    if items_upserted > 0
        || quests_upserted > 0
        || npcs_upserted > 0
        || objects_upserted > 0
        || spells_upserted > 0
        || recipes_upserted > 0
        || drop_samples_added > 0
    {
        tx.execute(
            "INSERT INTO codex_contributions (
                flavor, contributor, items_upserted, quests_upserted, npcs_upserted,
                objects_upserted, spells_upserted, drop_samples, archive_file, batch_sha256, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                flavor,
                contrib_name,
                items_upserted as i64,
                quests_upserted as i64,
                npcs_upserted as i64,
                objects_upserted as i64,
                spells_upserted as i64,
                drop_samples_added,
                archive_rel,
                batch_sha256,
                now
            ],
        )?;
    }

    tx.commit()?;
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

fn upsert_npc_spawn(
    tx: &rusqlite::Transaction<'_>,
    flavor: &str,
    npc_id: i64,
    zone: &str,
    x: f64,
    y: f64,
    count: i64,
    now: i64,
) -> rusqlite::Result<()> {
    let gx = (x * 2.0).round() as i64;
    let gy = (y * 2.0).round() as i64;
    tx.execute(
        "INSERT INTO codex_npc_spawns (
            flavor, npc_id, zone_name, grid_x, grid_y, x, y, seen_count, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(flavor, npc_id, zone_name, grid_x, grid_y) DO UPDATE SET
            seen_count = codex_npc_spawns.seen_count + excluded.seen_count,
            updated_at = excluded.updated_at",
        params![flavor, npc_id, zone, gx, gy, x, y, count, now],
    )?;
    Ok(())
}

fn upsert_object_spawn(
    tx: &rusqlite::Transaction<'_>,
    flavor: &str,
    object_id: i64,
    zone: &str,
    x: f64,
    y: f64,
    count: i64,
    now: i64,
) -> rusqlite::Result<()> {
    let gx = (x * 2.0).round() as i64;
    let gy = (y * 2.0).round() as i64;
    tx.execute(
        "INSERT INTO codex_object_spawns (
            flavor, object_id, zone_name, grid_x, grid_y, x, y, seen_count, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(flavor, object_id, zone_name, grid_x, grid_y) DO UPDATE SET
            seen_count = codex_object_spawns.seen_count + excluded.seen_count,
            updated_at = excluded.updated_at",
        params![flavor, object_id, zone, gx, gy, x, y, count, now],
    )?;
    Ok(())
}

fn extract_matched_tooltip_line(tooltip_json: &str, q_lower: &str) -> Option<String> {
    if q_lower.is_empty() {
        return None;
    }
    let lines: Vec<String> = serde_json::from_str(tooltip_json).unwrap_or_default();
    lines
        .into_iter()
        .find(|l| l.to_lowercase().contains(q_lower))
}

fn slot_sql_filter(slot: Option<u8>) -> &'static str {
    match slot {
        Some(1) => " AND (UPPER(equip_loc) = 'INVTYPE_HEAD' OR (equip_loc = '' AND (tooltip_lower LIKE 'head %' OR tooltip_lower LIKE '%\n head %')))",
        Some(2) => " AND (UPPER(equip_loc) = 'INVTYPE_NECK' OR (equip_loc = '' AND (tooltip_lower LIKE 'neck%' OR tooltip_lower LIKE '%\n neck%')))",
        Some(3) => " AND (UPPER(equip_loc) = 'INVTYPE_SHOULDER' OR (equip_loc = '' AND (tooltip_lower LIKE 'shoulder %' OR tooltip_lower LIKE '%\n shoulder %')))",
        Some(4) => " AND (UPPER(equip_loc) = 'INVTYPE_BODY' OR (equip_loc = '' AND (tooltip_lower LIKE 'shirt%' OR tooltip_lower LIKE '%\n shirt%')))",
        Some(5) => " AND (UPPER(equip_loc) IN ('INVTYPE_CHEST', 'INVTYPE_ROBE') OR (equip_loc = '' AND (tooltip_lower LIKE 'chest %' OR tooltip_lower LIKE '%\n chest %')))",
        Some(6) => " AND (UPPER(equip_loc) = 'INVTYPE_WAIST' OR (equip_loc = '' AND (tooltip_lower LIKE 'waist %' OR tooltip_lower LIKE '%\n waist %')))",
        Some(7) => " AND (UPPER(equip_loc) = 'INVTYPE_LEGS' OR (equip_loc = '' AND (tooltip_lower LIKE 'legs %' OR tooltip_lower LIKE '%\n legs %')))",
        Some(8) => " AND (UPPER(equip_loc) = 'INVTYPE_FEET' OR (equip_loc = '' AND (tooltip_lower LIKE 'feet %' OR tooltip_lower LIKE '%\n feet %')))",
        Some(9) => " AND (UPPER(equip_loc) = 'INVTYPE_WRIST' OR (equip_loc = '' AND (tooltip_lower LIKE 'wrist %' OR tooltip_lower LIKE '%\n wrist %')))",
        Some(10) => " AND (UPPER(equip_loc) = 'INVTYPE_HAND' OR (equip_loc = '' AND (tooltip_lower LIKE 'hands %' OR tooltip_lower LIKE '%\n hands %')))",
        Some(11 | 12) => " AND (UPPER(equip_loc) = 'INVTYPE_FINGER' OR (equip_loc = '' AND (tooltip_lower LIKE 'finger%' OR tooltip_lower LIKE '%\n finger%')))",
        Some(13 | 14) => " AND (UPPER(equip_loc) = 'INVTYPE_TRINKET' OR (equip_loc = '' AND (tooltip_lower LIKE 'trinket%' OR tooltip_lower LIKE '%\n trinket%')))",
        Some(15) => " AND (UPPER(equip_loc) = 'INVTYPE_CLOAK' OR (equip_loc = '' AND (tooltip_lower LIKE 'back%' OR tooltip_lower LIKE '%\n back%')))",
        Some(16) => " AND (UPPER(equip_loc) IN ('INVTYPE_WEAPON', 'INVTYPE_2HWEAPON', 'INVTYPE_WEAPONMAINHAND') OR (equip_loc = '' AND (tooltip_lower LIKE '%one-hand%' OR tooltip_lower LIKE '%two-hand%' OR tooltip_lower LIKE '%main hand%')))",
        Some(17) => " AND (UPPER(equip_loc) IN ('INVTYPE_WEAPON', 'INVTYPE_WEAPONOFFHAND', 'INVTYPE_SHIELD', 'INVTYPE_HOLDABLE') OR (equip_loc = '' AND (tooltip_lower LIKE '%off hand%' OR tooltip_lower LIKE '%off-hand%' OR tooltip_lower LIKE '%one-hand%' OR LOWER(subtype_label) = 'shield')))",
        Some(18) => " AND (UPPER(equip_loc) IN ('INVTYPE_RANGED', 'INVTYPE_RANGEDRIGHT', 'INVTYPE_THROWN', 'INVTYPE_RELIC') OR (equip_loc = '' AND (tooltip_lower LIKE '%ranged%' OR tooltip_lower LIKE '%thrown%' OR tooltip_lower LIKE '%relic%' OR LOWER(subtype_label) IN ('wand', 'bow', 'gun', 'crossbow', 'thrown', 'libram', 'idol', 'totem'))))",
        Some(19) => " AND (UPPER(equip_loc) = 'INVTYPE_TABARD' OR (equip_loc = '' AND (tooltip_lower LIKE 'tabard%' OR tooltip_lower LIKE '%\n tabard%')))",
        _ => "",
    }
}

pub fn query_codex_search(
    conn: &Connection,
    flavor: &str,
    raw_query: &str,
    kind: &str,
    zone_filter: &str,
    limit: usize,
) -> Vec<CodexSearchHit> {
    query_codex_search_with_slot(conn, flavor, raw_query, kind, zone_filter, None, limit)
}

pub fn query_codex_search_with_slot(
    conn: &Connection,
    flavor: &str,
    raw_query: &str,
    kind: &str,
    zone_filter: &str,
    slot_filter: Option<u8>,
    limit: usize,
) -> Vec<CodexSearchHit> {
    let lim = limit.clamp(1, 100);
    let q = raw_query.trim();
    let q_lower = q.trim_start_matches('#').to_lowercase();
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
    };
    let like_pat = format!("%{}%", q_lower.replace('%', "").replace('_', ""));
    let prefix_pat = format!("{}%", q_lower.replace('%', "").replace('_', ""));
    let clean_zone = zone_filter.trim();
    let include_item_tooltips = !want_all_kinds;
    let slot_clause = slot_sql_filter(slot_filter);

    let prefix_end = format!("{}\u{10ffff}", q_lower);
    let mut hits: Vec<(i32, CodexSearchHit)> = Vec::new();

    // 1. Items (index-first prefix range scan on (flavor, name_lower), PK lookup for exact ID)
    if (want_all_kinds || kind == "item" || slot_filter.is_some()) && clean_zone.is_empty() {
        let map_fn = |r: &rusqlite::Row<'_>| -> rusqlite::Result<CodexSearchHit> {
            let fl: String = r.get(0)?;
            let id: i64 = r.get(1)?;
            let name: String = r.get(2)?;
            let quality: i64 = r.get(3)?;
            let ilvl: i64 = r.get(4)?;
            let rlvl: i64 = r.get(5)?;
            let t_lbl: String = r.get(6)?;
            let st_lbl: String = r.get(7)?;
            let icon: String = r.get(8)?;
            let equip_loc: String = r.get(9)?;
            let tt_json: String = r.get(10)?;
            let crowd: i64 = r.get(11)?;
            let subtitle = if !st_lbl.is_empty() && st_lbl != t_lbl {
                format!("{} · {}", t_lbl, st_lbl)
            } else if !t_lbl.is_empty() {
                t_lbl
            } else {
                "Item".to_string()
            };
            let matched_line = if !q_lower.is_empty() && !name.to_lowercase().contains(&q_lower) {
                extract_matched_tooltip_line(&tt_json, &q_lower)
            } else {
                None
            };
            let tooltip_lines = if include_item_tooltips {
                serde_json::from_str::<Vec<String>>(&tt_json).unwrap_or_default()
            } else {
                Vec::new()
            };
            Ok(CodexSearchHit {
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
                crowdsourced: crowd != 0,
            })
        };

        let mut item_hits_added = 0usize;
        let mut seen_item_ids: std::collections::HashSet<i64> = std::collections::HashSet::new();

        if q_lower.is_empty() {
            let sql = if all_flavors {
                format!(
                    "SELECT flavor, item_id, name, quality, item_level, req_level, type_label, subtype_label, icon, equip_loc, tooltip_json, crowdsourced
                     FROM codex_items
                     WHERE 1 = 1{}
                     ORDER BY quality DESC, item_level DESC, sample_count DESC, updated_at DESC
                     LIMIT ?1",
                    slot_clause
                )
            } else {
                format!(
                    "SELECT flavor, item_id, name, quality, item_level, req_level, type_label, subtype_label, icon, equip_loc, tooltip_json, crowdsourced
                     FROM codex_items
                     WHERE flavor = ?1{}
                     ORDER BY quality DESC, item_level DESC, sample_count DESC, updated_at DESC
                     LIMIT ?2",
                    slot_clause
                )
            };
            if let Ok(mut stmt) = conn.prepare_cached(&sql) {
                let rows = if all_flavors {
                    stmt.query_map(params![per_kind_lim as i64], map_fn)
                } else {
                    stmt.query_map(params![flavor, per_kind_lim as i64], map_fn)
                };
                if let Ok(iter) = rows {
                    for h in iter.flatten() {
                        let score = compute_hit_rank(&h, &q_lower, exact_id);
                        hits.push((score, h));
                    }
                }
            }
        } else {
            // Fast path A: exact primary-key lookup
            if let Some(eid) = exact_id {
                let pk_sql = if all_flavors {
                    format!(
                        "SELECT flavor, item_id, name, quality, item_level, req_level, type_label, subtype_label, icon, equip_loc, tooltip_json, crowdsourced
                         FROM codex_items WHERE item_id = ?1{} LIMIT 4",
                        slot_clause
                    )
                } else {
                    format!(
                        "SELECT flavor, item_id, name, quality, item_level, req_level, type_label, subtype_label, icon, equip_loc, tooltip_json, crowdsourced
                         FROM codex_items WHERE flavor = ?1 AND item_id = ?2{} LIMIT 1",
                        slot_clause
                    )
                };
                if let Ok(mut stmt) = conn.prepare_cached(&pk_sql) {
                    let rows = if all_flavors {
                        stmt.query_map(params![eid], map_fn)
                    } else {
                        stmt.query_map(params![flavor, eid], map_fn)
                    };
                    if let Ok(iter) = rows {
                        for h in iter.flatten() {
                            if seen_item_ids.insert(h.id) {
                                let score = compute_hit_rank(&h, &q_lower, exact_id);
                                hits.push((score, h));
                                item_hits_added += 1;
                            }
                        }
                    }
                }
            }

            // Fast path B: B-tree range scan on idx_codex_items_name (flavor, name_lower)
            if !all_flavors && item_hits_added < per_kind_lim {
                let pref_sql = format!(
                    "SELECT flavor, item_id, name, quality, item_level, req_level, type_label, subtype_label, icon, equip_loc, tooltip_json, crowdsourced
                     FROM codex_items
                     WHERE flavor = ?1 AND name_lower >= ?2 AND name_lower < ?3{}
                     LIMIT ?4",
                    slot_clause
                );
                if let Ok(mut stmt) = conn.prepare_cached(&pref_sql) {
                    if let Ok(iter) = stmt.query_map(
                        params![flavor, q_lower, prefix_end, per_kind_lim as i64],
                        map_fn,
                    ) {
                        for h in iter.flatten() {
                            if seen_item_ids.insert(h.id) {
                                let score = compute_hit_rank(&h, &q_lower, exact_id);
                                hits.push((score, h));
                                item_hits_added += 1;
                            }
                        }
                    }
                }
            }

            // Fallback C: substring match on name_lower ONLY (never scans giant tooltip_lower blobs)
            if item_hits_added < per_kind_lim && q_lower.len() >= 2 {
                let need = (per_kind_lim - item_hits_added) as i64;
                let sub_sql = if all_flavors {
                    format!(
                        "SELECT flavor, item_id, name, quality, item_level, req_level, type_label, subtype_label, icon, equip_loc, tooltip_json, crowdsourced
                         FROM codex_items
                         WHERE name_lower LIKE ?1{}
                         LIMIT ?2",
                        slot_clause
                    )
                } else {
                    format!(
                        "SELECT flavor, item_id, name, quality, item_level, req_level, type_label, subtype_label, icon, equip_loc, tooltip_json, crowdsourced
                         FROM codex_items
                         WHERE flavor = ?1 AND name_lower LIKE ?2{}
                         LIMIT ?3",
                        slot_clause
                    )
                };
                if let Ok(mut stmt) = conn.prepare_cached(&sub_sql) {
                    let rows = if all_flavors {
                        stmt.query_map(params![like_pat, need], map_fn)
                    } else {
                        stmt.query_map(params![flavor, like_pat, need], map_fn)
                    };
                    if let Ok(iter) = rows {
                        for h in iter.flatten() {
                            if seen_item_ids.insert(h.id) {
                                let score = compute_hit_rank(&h, &q_lower, exact_id);
                                hits.push((score, h));
                                item_hits_added += 1;
                            }
                        }
                    }
                }
            }

            // Fallback D: tooltip stat/effect search ONLY when name search returned 0 hits
            // on an explicit item search (keeps normal name searches ~500x faster).
            if item_hits_added == 0 && !want_all_kinds && q_lower.len() >= 3 {
                let tt_sql = if all_flavors {
                    format!(
                        "SELECT flavor, item_id, name, quality, item_level, req_level, type_label, subtype_label, icon, equip_loc, tooltip_json, crowdsourced
                         FROM codex_items
                         WHERE tooltip_lower LIKE ?1{}
                         LIMIT ?2",
                        slot_clause
                    )
                } else {
                    format!(
                        "SELECT flavor, item_id, name, quality, item_level, req_level, type_label, subtype_label, icon, equip_loc, tooltip_json, crowdsourced
                         FROM codex_items
                         WHERE flavor = ?1 AND tooltip_lower LIKE ?2{}
                         LIMIT ?3",
                        slot_clause
                    )
                };
                if let Ok(mut stmt) = conn.prepare_cached(&tt_sql) {
                    let rows = if all_flavors {
                        stmt.query_map(params![like_pat, per_kind_lim as i64], map_fn)
                    } else {
                        stmt.query_map(params![flavor, like_pat, per_kind_lim as i64], map_fn)
                    };
                    if let Ok(iter) = rows {
                        for h in iter.flatten() {
                            if seen_item_ids.insert(h.id) {
                                let score = compute_hit_rank(&h, &q_lower, exact_id);
                                hits.push((score, h));
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Spells & Abilities (index-first prefix scan on (flavor, name_lower), PK for exact ID)
    if (want_all_kinds || kind == "spell") && clean_zone.is_empty() {
        let map_fn = |r: &rusqlite::Row<'_>| -> rusqlite::Result<CodexSearchHit> {
            let fl: String = r.get(0)?;
            let id: i64 = r.get(1)?;
            let name: String = r.get(2)?;
            let rank_text: String = r.get(3)?;
            let school: String = r.get(4)?;
            let icon: String = r.get(5)?;
            let rlvl: i64 = r.get(6)?;
            let cls_name: String = r.get(7)?;
            let tt_json: String = r.get(8)?;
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
            let matched_line = if !q_lower.is_empty() && !name.to_lowercase().contains(&q_lower) {
                extract_matched_tooltip_line(&tt_json, &q_lower)
            } else {
                None
            };
            Ok(CodexSearchHit {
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
                crowdsourced: true,
            })
        };
        let mut spell_hits_added = 0usize;
        let mut seen_spell_ids: std::collections::HashSet<i64> = std::collections::HashSet::new();

        if q_lower.is_empty() {
            let sql = if all_flavors {
                "SELECT flavor, spell_id, name, rank_text, school, icon, req_level, class_name, tooltip_json
                 FROM codex_spells ORDER BY req_level DESC, sample_count DESC, spell_id DESC LIMIT ?1"
            } else {
                "SELECT flavor, spell_id, name, rank_text, school, icon, req_level, class_name, tooltip_json
                 FROM codex_spells WHERE flavor = ?1 ORDER BY req_level DESC, sample_count DESC, spell_id DESC LIMIT ?2"
            };
            if let Ok(mut stmt) = conn.prepare_cached(sql) {
                let rows = if all_flavors {
                    stmt.query_map(params![per_kind_lim as i64], map_fn)
                } else {
                    stmt.query_map(params![flavor, per_kind_lim as i64], map_fn)
                };
                if let Ok(iter) = rows {
                    for h in iter.flatten() {
                        let score = compute_hit_rank(&h, &q_lower, exact_id);
                        hits.push((score, h));
                    }
                }
            }
        } else {
            if let Some(eid) = exact_id {
                let pk_sql = if all_flavors {
                    "SELECT flavor, spell_id, name, rank_text, school, icon, req_level, class_name, tooltip_json
                     FROM codex_spells WHERE spell_id = ?1 LIMIT 4"
                } else {
                    "SELECT flavor, spell_id, name, rank_text, school, icon, req_level, class_name, tooltip_json
                     FROM codex_spells WHERE flavor = ?1 AND spell_id = ?2 LIMIT 1"
                };
                if let Ok(mut stmt) = conn.prepare_cached(pk_sql) {
                    let rows = if all_flavors {
                        stmt.query_map(params![eid], map_fn)
                    } else {
                        stmt.query_map(params![flavor, eid], map_fn)
                    };
                    if let Ok(iter) = rows {
                        for h in iter.flatten() {
                            if seen_spell_ids.insert(h.id) {
                                let score = compute_hit_rank(&h, &q_lower, exact_id);
                                hits.push((score, h));
                                spell_hits_added += 1;
                            }
                        }
                    }
                }
            }
            if !all_flavors && spell_hits_added < per_kind_lim {
                if let Ok(mut stmt) = conn.prepare_cached(
                    "SELECT flavor, spell_id, name, rank_text, school, icon, req_level, class_name, tooltip_json
                     FROM codex_spells
                     WHERE flavor = ?1 AND name_lower >= ?2 AND name_lower < ?3
                     LIMIT ?4",
                ) {
                    if let Ok(iter) = stmt.query_map(
                        params![flavor, q_lower, prefix_end, per_kind_lim as i64],
                        map_fn,
                    ) {
                        for h in iter.flatten() {
                            if seen_spell_ids.insert(h.id) {
                                let score = compute_hit_rank(&h, &q_lower, exact_id);
                                hits.push((score, h));
                                spell_hits_added += 1;
                            }
                        }
                    }
                }
            }
            if spell_hits_added < per_kind_lim && q_lower.len() >= 2 {
                let need = (per_kind_lim - spell_hits_added) as i64;
                let sub_sql = if all_flavors {
                    "SELECT flavor, spell_id, name, rank_text, school, icon, req_level, class_name, tooltip_json
                     FROM codex_spells WHERE name_lower LIKE ?1 LIMIT ?2"
                } else {
                    "SELECT flavor, spell_id, name, rank_text, school, icon, req_level, class_name, tooltip_json
                     FROM codex_spells WHERE flavor = ?1 AND name_lower LIKE ?2 LIMIT ?3"
                };
                if let Ok(mut stmt) = conn.prepare_cached(sub_sql) {
                    let rows = if all_flavors {
                        stmt.query_map(params![like_pat, need], map_fn)
                    } else {
                        stmt.query_map(params![flavor, like_pat, need], map_fn)
                    };
                    if let Ok(iter) = rows {
                        for h in iter.flatten() {
                            if seen_spell_ids.insert(h.id) {
                                let score = compute_hit_rank(&h, &q_lower, exact_id);
                                hits.push((score, h));
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Quests (title + zone + objectives + description search!)
    if want_all_kinds || kind == "quest" {
        let sql = if q_lower.is_empty() {
            "SELECT flavor, quest_id, name, req_level, quest_level, zone_name, races, faction, objectives, crowdsourced
             FROM codex_quests
             WHERE (?1 = 1 OR flavor = ?2)
               AND (?4 = '' OR LOWER(zone_name) = LOWER(?4))
             ORDER BY quest_level DESC, sample_count DESC, updated_at DESC
             LIMIT ?3"
        } else {
            "SELECT flavor, quest_id, name, req_level, quest_level, zone_name, races, faction, objectives, crowdsourced
             FROM codex_quests
             WHERE (?1 = 1 OR flavor = ?2)
               AND (?8 = '' OR LOWER(zone_name) = LOWER(?8))
               AND (quest_id = ?4 OR name_lower LIKE ?5 OR LOWER(zone_name) LIKE ?5)
             ORDER BY
                CASE
                    WHEN quest_id = ?4 THEN 0
                    WHEN name_lower = ?6 THEN 1
                    WHEN name_lower LIKE ?7 THEN 2
                    ELSE 3
                END,
                quest_level DESC
             LIMIT ?3"
        };
        if let Ok(mut stmt) = conn.prepare(sql) {
            let map_fn = |r: &rusqlite::Row<'_>| -> rusqlite::Result<CodexSearchHit> {
                let fl: String = r.get(0)?;
                let id: i64 = r.get(1)?;
                let name: String = r.get(2)?;
                let rlvl: i64 = r.get(3)?;
                let qlvl: i64 = r.get(4)?;
                let zone: String = r.get(5)?;
                let races: f64 = r.get(6)?;
                let fac_str: String = r.get(7)?;
                let objectives: String = r.get(8)?;
                let crowd: i64 = r.get(9)?;
                let faction = quest_faction_from_races_or_str(races, &fac_str);
                let lv = qlvl.max(rlvl);
                let subtitle = match (zone.is_empty(), lv > 0) {
                    (false, true) => format!("{} · Lv {}", zone, lv),
                    (false, false) => format!("Quest · {}", zone),
                    (true, true) => format!("Quest · Lv {}", lv),
                    (true, false) => "Quest".to_string(),
                };
                let matched_line = if !q_lower.is_empty()
                    && !name.to_lowercase().contains(&q_lower)
                    && objectives.to_lowercase().contains(&q_lower)
                {
                    Some(objectives.chars().take(96).collect())
                } else {
                    None
                };
                Ok(CodexSearchHit {
                    is_custom_forever: fl == "forever"
                        && (id >= 50_000 || is_custom_forever_zone(&zone)),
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
                    crowdsourced: crowd != 0,
                })
            };
            let rows = if q_lower.is_empty() {
                stmt.query_map(
                    params![all_flavors as i64, flavor, per_kind_lim as i64, clean_zone],
                    map_fn,
                )
            } else {
                stmt.query_map(
                    params![
                        all_flavors as i64,
                        flavor,
                        per_kind_lim as i64,
                        exact_id.unwrap_or(-1),
                        like_pat,
                        q_lower,
                        prefix_pat,
                        clean_zone
                    ],
                    map_fn,
                )
            };
            if let Ok(iter) = rows {
                for h in iter.flatten() {
                    let score = compute_hit_rank(&h, &q_lower, exact_id);
                    hits.push((score, h));
                }
            }
        }
    }

    // 4. NPCs (name + title/subname + creature type + zone)
    if want_all_kinds || kind == "npc" {
        let sql = if q_lower.is_empty() {
            "SELECT flavor, npc_id, name, sub_name, creature_type, min_level, max_level, rank, zone_name, faction, crowdsourced
             FROM codex_npcs
             WHERE (?1 = 1 OR flavor = ?2)
               AND (?4 = '' OR LOWER(zone_name) = LOWER(?4))
             ORDER BY kill_samples DESC, rank DESC, max_level DESC
             LIMIT ?3"
        } else {
            "SELECT flavor, npc_id, name, sub_name, creature_type, min_level, max_level, rank, zone_name, faction, crowdsourced
             FROM codex_npcs
             WHERE (?1 = 1 OR flavor = ?2)
               AND (?8 = '' OR LOWER(zone_name) = LOWER(?8))
               AND (npc_id = ?4 OR name_lower LIKE ?5 OR LOWER(sub_name) LIKE ?5 OR LOWER(creature_type) LIKE ?5 OR LOWER(zone_name) LIKE ?5)
             ORDER BY
                CASE
                    WHEN npc_id = ?4 THEN 0
                    WHEN name_lower = ?6 THEN 1
                    WHEN name_lower LIKE ?7 THEN 2
                    WHEN name_lower LIKE ?5 THEN 3
                    ELSE 4
                END,
                rank DESC,
                max_level DESC
             LIMIT ?3"
        };
        if let Ok(mut stmt) = conn.prepare(sql) {
            let map_fn = |r: &rusqlite::Row<'_>| -> rusqlite::Result<CodexSearchHit> {
                let fl: String = r.get(0)?;
                let id: i64 = r.get(1)?;
                let name: String = r.get(2)?;
                let sub: String = r.get(3)?;
                let ctype: String = r.get(4)?;
                let minl: i64 = r.get(5)?;
                let maxl: i64 = r.get(6)?;
                let rank: i64 = r.get(7)?;
                let zone: String = r.get(8)?;
                let fac_raw: String = r.get(9)?;
                let crowd: i64 = r.get(10)?;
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
                Ok(CodexSearchHit {
                    is_custom_forever: fl == "forever"
                        && (id >= 190_000 || is_custom_forever_zone(&zone)),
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
                    crowdsourced: crowd != 0,
                })
            };
            let rows = if q_lower.is_empty() {
                stmt.query_map(
                    params![all_flavors as i64, flavor, per_kind_lim as i64, clean_zone],
                    map_fn,
                )
            } else {
                stmt.query_map(
                    params![
                        all_flavors as i64,
                        flavor,
                        per_kind_lim as i64,
                        exact_id.unwrap_or(-1),
                        like_pat,
                        q_lower,
                        prefix_pat,
                        clean_zone
                    ],
                    map_fn,
                )
            };
            if let Ok(iter) = rows {
                for h in iter.flatten() {
                    let score = compute_hit_rank(&h, &q_lower, exact_id);
                    hits.push((score, h));
                }
            }
        }
    }

    // 5. World Objects / Nodes / Chests
    if want_all_kinds || kind == "object" {
        let sql = if q_lower.is_empty() {
            "SELECT flavor, object_id, name, object_type, zone_name
             FROM codex_objects
             WHERE (?1 = 1 OR flavor = ?2)
               AND (?4 = '' OR LOWER(zone_name) = LOWER(?4))
             ORDER BY open_samples DESC, object_id DESC
             LIMIT ?3"
        } else {
            "SELECT flavor, object_id, name, object_type, zone_name
             FROM codex_objects
             WHERE (?1 = 1 OR flavor = ?2)
               AND (?8 = '' OR LOWER(zone_name) = LOWER(?8))
               AND (object_id = ?4 OR name_lower LIKE ?5 OR LOWER(object_type) LIKE ?5 OR LOWER(zone_name) LIKE ?5)
             ORDER BY
                CASE
                    WHEN object_id = ?4 THEN 0
                    WHEN name_lower = ?6 THEN 1
                    WHEN name_lower LIKE ?7 THEN 2
                    ELSE 3
                END
             LIMIT ?3"
        };
        if let Ok(mut stmt) = conn.prepare(sql) {
            let map_fn = |r: &rusqlite::Row<'_>| -> rusqlite::Result<CodexSearchHit> {
                let fl: String = r.get(0)?;
                let id: i64 = r.get(1)?;
                let name: String = r.get(2)?;
                let otype: String = r.get(3)?;
                let zone: String = r.get(4)?;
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
                Ok(CodexSearchHit {
                    is_custom_forever: fl == "forever"
                        && (id >= 400_000 || is_custom_forever_zone(&zone)),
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
                })
            };
            let rows = if q_lower.is_empty() {
                stmt.query_map(
                    params![
                        all_flavors as i64,
                        flavor,
                        (per_kind_lim / 2).max(12) as i64,
                        clean_zone
                    ],
                    map_fn,
                )
            } else {
                stmt.query_map(
                    params![
                        all_flavors as i64,
                        flavor,
                        (per_kind_lim / 2).max(12) as i64,
                        exact_id.unwrap_or(-1),
                        like_pat,
                        q_lower,
                        prefix_pat,
                        clean_zone
                    ],
                    map_fn,
                )
            };
            if let Ok(iter) = rows {
                for h in iter.flatten() {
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
    hits.into_iter().map(|(_, h)| h).take(lim).collect()
}

fn compute_hit_rank(h: &CodexSearchHit, q_lower: &str, exact_id: Option<i64>) -> i32 {
    if q_lower.is_empty() {
        return match h.kind.as_str() {
            "item" => 0,
            "quest" => 1,
            "npc" => 2,
            "spell" => 3,
            _ => 4,
        };
    }
    if exact_id == Some(h.id) {
        return 0;
    }
    let nl = h.name.to_lowercase();
    if nl == q_lower {
        return 1;
    }
    if nl.starts_with(q_lower) {
        return 2;
    }
    if nl.contains(q_lower) {
        return 3;
    }
    4
}

fn load_quest_ref(conn: &Connection, flavor: &str, qid: i64) -> Option<CodexQuestRef> {
    if qid <= 0 {
        return None;
    }
    conn.query_row(
        "SELECT quest_id, name, req_level, quest_level, zone_name, races, faction
         FROM codex_quests WHERE flavor = ?1 AND quest_id = ?2",
        params![flavor, qid],
        |r| {
            let races: f64 = r.get(5)?;
            let fac: String = r.get(6)?;
            Ok(CodexQuestRef {
                id: r.get(0)?,
                name: r.get(1)?,
                req_level: r.get(2)?,
                quest_level: r.get(3)?,
                zone_name: r.get(4)?,
                faction: quest_faction_from_races_or_str(races, &fac),
            })
        },
    )
    .ok()
    .or_else(|| {
        Some(CodexQuestRef {
            id: qid,
            name: format!("Quest #{}", qid),
            req_level: 0,
            quest_level: 0,
            zone_name: String::new(),
            faction: "Both".to_string(),
        })
    })
}

fn load_npc_ref(conn: &Connection, flavor: &str, nid: i64) -> Option<CodexNpcRef> {
    if nid <= 0 {
        return None;
    }
    conn.query_row(
        "SELECT npc_id, name, sub_name, zone_name, min_level, max_level, rank, faction, x, y
         FROM codex_npcs WHERE flavor = ?1 AND npc_id = ?2",
        params![flavor, nid],
        |r| {
            let fac: String = r.get(7)?;
            Ok(CodexNpcRef {
                id: r.get(0)?,
                name: r.get(1)?,
                sub_name: r.get(2)?,
                zone_name: r.get(3)?,
                min_level: r.get(4)?,
                max_level: r.get(5)?,
                rank: r.get(6)?,
                faction: npc_faction_label(&fac),
                x: r.get(8)?,
                y: r.get(9)?,
            })
        },
    )
    .ok()
    .or_else(|| {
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
    })
}

fn load_object_ref(conn: &Connection, flavor: &str, oid: i64) -> Option<CodexObjectRef> {
    if oid <= 0 {
        return None;
    }
    conn.query_row(
        "SELECT object_id, name, object_type, zone_name, x, y
         FROM codex_objects WHERE flavor = ?1 AND object_id = ?2",
        params![flavor, oid],
        |r| {
            Ok(CodexObjectRef {
                id: r.get(0)?,
                name: r.get(1)?,
                object_type: r.get(2)?,
                zone_name: r.get(3)?,
                x: r.get(4)?,
                y: r.get(5)?,
            })
        },
    )
    .ok()
    .or_else(|| {
        Some(CodexObjectRef {
            id: oid,
            name: format!("Object #{}", oid),
            object_type: "object".to_string(),
            zone_name: String::new(),
            x: 0.0,
            y: 0.0,
        })
    })
}

fn load_item_ref(conn: &Connection, flavor: &str, iid: i64) -> Option<CodexItemRef> {
    if iid <= 0 {
        return None;
    }
    conn.query_row(
        "SELECT item_id, name, quality, item_level, req_level, type_label, subtype_label, icon
         FROM codex_items WHERE flavor = ?1 AND item_id = ?2",
        params![flavor, iid],
        |r| {
            Ok(CodexItemRef {
                id: r.get(0)?,
                name: r.get(1)?,
                quality: r.get(2)?,
                item_level: r.get(3)?,
                req_level: r.get(4)?,
                type_label: r.get(5)?,
                subtype_label: r.get(6)?,
                icon: normalize_wow_icon_slug(&r.get::<_, String>(7)?),
            })
        },
    )
    .ok()
    .or_else(|| {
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
    })
}

pub fn query_entity_comments(
    conn: &Connection,
    flavor: &str,
    entity_kind: &str,
    entity_id: i64,
) -> Vec<CodexComment> {
    query_entity_comments_for_viewer(conn, flavor, entity_kind, entity_id, None)
}

pub fn query_entity_comments_for_viewer(
    conn: &Connection,
    flavor: &str,
    entity_kind: &str,
    entity_id: i64,
    viewer_user_id: Option<i64>,
) -> Vec<CodexComment> {
    let mut out = Vec::new();
    let v_uid = viewer_user_id.unwrap_or(-1);
    if let Ok(mut stmt) = conn.prepare(
        "SELECT c.id, c.flavor, c.entity_kind, c.entity_id, c.parent_id,
                c.author_user_id, c.author_battletag, c.body,
                COALESCE(c.patch_tag, ''), COALESCE(c.is_deleted, 0),
                c.created_at, COALESCE(c.updated_at, 0),
                COALESCE((SELECT SUM(v.vote) FROM codex_comment_votes v WHERE v.comment_id = c.id), 0),
                COALESCE((SELECT v.vote FROM codex_comment_votes v WHERE v.comment_id = c.id AND v.user_id = ?4), 0)
         FROM codex_comments c
         WHERE c.flavor = ?1 AND c.entity_kind = ?2 AND c.entity_id = ?3
         ORDER BY c.created_at ASC, c.id ASC
         LIMIT 300",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, entity_kind, entity_id, v_uid], |r| {
            let fl: String = r.get(1)?;
            let raw_author: String = r.get(6)?;
            let raw_body: String = r.get(7)?;
            let raw_patch: String = r.get(8)?;
            let is_del = r.get::<_, i64>(9).unwrap_or(0) != 0;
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
            Ok(CodexComment {
                id: r.get(0)?,
                flavor: fl,
                entity_kind: r.get(2)?,
                entity_id: r.get(3)?,
                parent_id: r.get(4)?,
                author_user_id: if is_del { 0 } else { r.get(5)? },
                author_name: handle.clone(),
                author_battletag: handle,
                body: if is_del {
                    "[Comment deleted by author]".to_string()
                } else {
                    raw_body
                },
                patch_tag,
                score: r.get(12)?,
                viewer_vote: r.get(13)?,
                is_deleted: is_del,
                created_at: r.get(10)?,
                updated_at: r.get(11)?,
            })
        }) {
            out = rows.flatten().collect();
        }
    }
    out
}

fn populate_viewer_votes(conn: &Connection, comments: &mut [CodexComment], viewer_uid: Option<i64>) {
    let Some(uid) = viewer_uid else { return };
    if comments.is_empty() {
        return;
    }
    let mut vote_map: HashMap<i64, i64> = HashMap::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT comment_id, vote FROM codex_comment_votes WHERE user_id = ?1")
    {
        if let Ok(rows) = stmt.query_map(params![uid], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))) {
            for (cid, v) in rows.flatten() {
                vote_map.insert(cid, v);
            }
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

fn load_quest_chain_step(
    conn: &Connection,
    flavor: &str,
    quest_id: i64,
    is_current: bool,
) -> Option<CodexQuestChainStep> {
    let row = conn
        .query_row(
            "SELECT name, req_level, quest_level, zone_name, xp_reward, money_copper
             FROM codex_quests WHERE flavor = ?1 AND quest_id = ?2",
            params![flavor, quest_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten()?;
    let reward_ids: Vec<i64> = conn
        .prepare(
            "SELECT item_id FROM codex_quest_items
             WHERE flavor = ?1 AND quest_id = ?2 AND role IN ('reward', 'choice')
             LIMIT 6",
        )
        .ok()
        .and_then(|mut st| {
            st.query_map(params![flavor, quest_id], |r| r.get::<_, i64>(0))
                .ok()
                .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();
    let reward_items = reward_ids
        .into_iter()
        .filter_map(|id| load_item_ref(conn, flavor, id))
        .collect();
    Some(CodexQuestChainStep {
        id: quest_id,
        name: row.0,
        req_level: row.1,
        quest_level: row.2,
        zone_name: row.3,
        xp_reward: row.4,
        money_copper: row.5,
        is_current,
        reward_items,
    })
}

fn build_quest_chain(
    conn: &Connection,
    flavor: &str,
    current_quest_id: i64,
) -> (Vec<CodexQuestChainStep>, i64, i64) {
    let mut visited = std::collections::HashSet::new();
    visited.insert(current_quest_id);

    // Walk backward via pre_quests_json (up to 8 hops)
    let mut back_ids: Vec<i64> = Vec::new();
    let mut cursor = current_quest_id;
    for _ in 0..8 {
        let pre_json: Option<String> = conn
            .query_row(
                "SELECT pre_quests_json FROM codex_quests WHERE flavor = ?1 AND quest_id = ?2",
                params![flavor, cursor],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        let pre_ids: Vec<i64> = pre_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let Some(prev_id) = pre_ids
            .into_iter()
            .find(|id| *id > 0 && !visited.contains(id))
        else {
            break;
        };
        if !conn
            .query_row(
                "SELECT 1 FROM codex_quests WHERE flavor = ?1 AND quest_id = ?2",
                params![flavor, prev_id],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .ok()
            .flatten()
            .is_some()
        {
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
        let next_id: Option<i64> = conn
            .query_row(
                "SELECT next_quest_id FROM codex_quests WHERE flavor = ?1 AND quest_id = ?2",
                params![flavor, cursor],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
            .filter(|id| *id > 0);
        let Some(nid) = next_id else {
            break;
        };
        if visited.contains(&nid) {
            break;
        }
        if !conn
            .query_row(
                "SELECT 1 FROM codex_quests WHERE flavor = ?1 AND quest_id = ?2",
                params![flavor, nid],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .ok()
            .flatten()
            .is_some()
        {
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
        if let Some(step) = load_quest_chain_step(conn, flavor, qid, qid == current_quest_id) {
            total_xp += step.xp_reward.max(0);
            total_copper += step.money_copper.max(0);
            chain.push(step);
        }
    }
    (chain, total_xp, total_copper)
}

fn load_recipe_summary(
    codex_conn: &Connection,
    market_conn: Option<&Connection>,
    flavor: &str,
    spell_id: i64,
    name: String,
    profession: String,
    output_item_id: i64,
    output_count: i64,
) -> CodexRecipeSummary {
    let out_item = load_item_ref(codex_conn, flavor, output_item_id);
    let mut reagents = Vec::new();
    let mut reagent_ids = vec![output_item_id];
    if let Ok(mut stmt) = codex_conn.prepare(
        "SELECT r.item_id, COALESCE(i.name, 'Item #' || r.item_id), COALESCE(i.quality, 1),
                COALESCE(i.icon, ''), r.count
         FROM codex_recipe_reagents r
         LEFT JOIN codex_items i ON i.flavor = r.flavor AND i.item_id = r.item_id
         WHERE r.flavor = ?1 AND r.spell_id = ?2
         ORDER BY r.count DESC",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, spell_id], |r| {
            let iid: i64 = r.get(0)?;
            reagent_ids.push(iid);
            Ok(CodexRecipeReagent {
                item_id: iid,
                name: r.get(1)?,
                quality: r.get(2)?,
                icon: normalize_wow_icon_slug(&r.get::<_, String>(3)?),
                count: r.get(4)?,
                unit_copper: None,
            })
        }) {
            reagents = rows.flatten().collect();
        }
    }

    let prices = market_conn
        .map(|mconn| lookup_latest_market_prices(mconn, flavor, &reagent_ids))
        .unwrap_or_default();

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

/// Idempotently backfills existing legacy SQLite join tables (`codex_npc_drops`,
/// `codex_object_drops`, `codex_vendor_items`, `codex_quest_items`, `codex_recipes`,
/// `codex_recipe_reagents`, and `codex_items.start_quest_id`) into the unified
/// `codex_edges` knowledge graph table.
pub fn backfill_codex_edges(conn: &Connection) -> rusqlite::Result<usize> {
    let mut total = 0usize;
    total += conn.execute(
        "INSERT OR IGNORE INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
         SELECT d.flavor, 'npc', d.npc_id, 'drops', 'item', d.item_id,
                d.drop_count, COALESCE(n.kill_samples, 0),
                CASE WHEN COALESCE(d.is_quest_only, 0) != 0 THEN '{\"quest_only\":true}' ELSE '{}' END,
                0
         FROM codex_npc_drops d
         LEFT JOIN codex_npcs n ON n.flavor = d.flavor AND n.npc_id = d.npc_id",
        [],
    ).unwrap_or(0);
    total += conn.execute(
        "INSERT OR IGNORE INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
         SELECT d.flavor, 'object', d.object_id, 'contains', 'item', d.item_id,
                d.drop_count, COALESCE(o.open_samples, 0),
                CASE WHEN COALESCE(d.is_quest_only, 0) != 0 THEN '{\"quest_only\":true}' ELSE '{}' END,
                0
         FROM codex_object_drops d
         LEFT JOIN codex_objects o ON o.flavor = d.flavor AND o.object_id = d.object_id",
        [],
    ).unwrap_or(0);
    total += conn.execute(
        "INSERT OR IGNORE INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
         SELECT flavor, 'npc', npc_id, 'sells', 'item', item_id, 1, 0,
                CASE WHEN price_copper > 0 THEN '{\"price_copper\":' || price_copper || '}' ELSE '{}' END,
                0
         FROM codex_vendor_items",
        [],
    ).unwrap_or(0);
    total += conn.execute(
        "INSERT OR IGNORE INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
         SELECT flavor, 'quest', quest_id,
                CASE role
                    WHEN 'reward' THEN 'rewards'
                    WHEN 'choice' THEN 'reward_choice'
                    WHEN 'objective' THEN 'requires'
                    ELSE role
                END,
                'item', item_id, 1, 0, '{}', 0
         FROM codex_quest_items",
        [],
    ).unwrap_or(0);
    total += conn.execute(
        "INSERT OR IGNORE INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
         SELECT flavor, 'spell', spell_id, 'creates', 'item', output_item_id,
                CASE WHEN output_count > 0 THEN output_count ELSE 1 END,
                0,
                CASE WHEN profession != '' THEN '{\"profession\":\"' || REPLACE(profession, '\"', '') || '\"}' ELSE '{}' END,
                updated_at
         FROM codex_recipes
         WHERE output_item_id > 0",
        [],
    ).unwrap_or(0);
    total += conn.execute(
        "INSERT OR IGNORE INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
         SELECT flavor, 'spell', spell_id, 'reagent', 'item', item_id,
                CASE WHEN count > 0 THEN count ELSE 1 END,
                0, '{}', 0
         FROM codex_recipe_reagents",
        [],
    ).unwrap_or(0);
    total += conn.execute(
        "INSERT OR IGNORE INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
         SELECT flavor, 'item', item_id, 'starts', 'quest', start_quest_id, 1, 0, '{}', 0
         FROM codex_items
         WHERE start_quest_id > 0",
        [],
    ).unwrap_or(0);
    Ok(total)
}

/// Inserts or updates a directed edge in `codex_edges`.
#[allow(dead_code, clippy::too_many_arguments)]
pub fn upsert_edge(
    conn: &Connection,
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
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO codex_edges (
            flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
            count = MAX(codex_edges.count, excluded.count),
            samples = MAX(codex_edges.samples, excluded.samples),
            meta = CASE WHEN excluded.meta != '{}' THEN excluded.meta ELSE codex_edges.meta END,
            updated_at = excluded.updated_at",
        params![
            flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
        ],
    )?;
    Ok(())
}

/// Outgoing edges from a node (optionally filtered by `rel`).
#[allow(dead_code)]
pub fn query_edges_from(
    conn: &Connection,
    flavor: &str,
    from_type: &str,
    from_id: i64,
    rel: Option<&str>,
    limit: i64,
) -> Vec<CodexEdge> {
    let sql = if rel.is_some() {
        "SELECT flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
         FROM codex_edges
         WHERE flavor = ?1 AND from_type = ?2 AND from_id = ?3 AND rel = ?4
         ORDER BY count DESC, to_id ASC
         LIMIT ?5"
    } else {
        "SELECT flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
         FROM codex_edges
         WHERE flavor = ?1 AND from_type = ?2 AND from_id = ?3
         ORDER BY rel ASC, count DESC, to_id ASC
         LIMIT ?4"
    };
    let Ok(mut stmt) = conn.prepare(sql) else {
        return Vec::new();
    };
    let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<CodexEdge> {
        Ok(CodexEdge {
            flavor: r.get(0)?,
            from_type: r.get(1)?,
            from_id: r.get(2)?,
            rel: r.get(3)?,
            to_type: r.get(4)?,
            to_id: r.get(5)?,
            count: r.get(6)?,
            samples: r.get(7)?,
            meta: r.get(8)?,
            updated_at: r.get(9)?,
        })
    };
    match rel {
        Some(r) => stmt
            .query_map(params![flavor, from_type, from_id, r, limit], map_row)
            .ok()
            .map(|it| it.flatten().collect())
            .unwrap_or_default(),
        None => stmt
            .query_map(params![flavor, from_type, from_id, limit], map_row)
            .ok()
            .map(|it| it.flatten().collect())
            .unwrap_or_default(),
    }
}

/// Incoming edges to a node (optionally filtered by `rel`).
#[allow(dead_code)]
pub fn query_edges_to(
    conn: &Connection,
    flavor: &str,
    to_type: &str,
    to_id: i64,
    rel: Option<&str>,
    limit: i64,
) -> Vec<CodexEdge> {
    let sql = if rel.is_some() {
        "SELECT flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
         FROM codex_edges
         WHERE flavor = ?1 AND to_type = ?2 AND to_id = ?3 AND rel = ?4
         ORDER BY count DESC, from_id ASC
         LIMIT ?5"
    } else {
        "SELECT flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
         FROM codex_edges
         WHERE flavor = ?1 AND to_type = ?2 AND to_id = ?3
         ORDER BY rel ASC, count DESC, from_id ASC
         LIMIT ?4"
    };
    let Ok(mut stmt) = conn.prepare(sql) else {
        return Vec::new();
    };
    let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<CodexEdge> {
        Ok(CodexEdge {
            flavor: r.get(0)?,
            from_type: r.get(1)?,
            from_id: r.get(2)?,
            rel: r.get(3)?,
            to_type: r.get(4)?,
            to_id: r.get(5)?,
            count: r.get(6)?,
            samples: r.get(7)?,
            meta: r.get(8)?,
            updated_at: r.get(9)?,
        })
    };
    match rel {
        Some(r) => stmt
            .query_map(params![flavor, to_type, to_id, r, limit], map_row)
            .ok()
            .map(|it| it.flatten().collect())
            .unwrap_or_default(),
        None => stmt
            .query_map(params![flavor, to_type, to_id, limit], map_row)
            .ok()
            .map(|it| it.flatten().collect())
            .unwrap_or_default(),
    }
}

fn query_item_recipes(
    codex_conn: &Connection,
    market_conn: Option<&Connection>,
    flavor: &str,
    item_id: i64,
) -> (Vec<CodexRecipeSummary>, Vec<CodexRecipeSummary>) {
    let (mut crafted_by, mut reagent_for) = query_item_recipes_for_flavor(codex_conn, market_conn, flavor, item_id);
    // Fallback: for non-custom WoW Forever items (< 50,000), inherit Classic Era DB2 recipes
    // when Forever-specific crowdsourced recipe observations haven't been logged yet.
    if flavor == "forever" && item_id < 50_000 && (crafted_by.is_empty() || reagent_for.is_empty()) {
        let (era_crafted, era_reagent) =
            query_item_recipes_for_flavor(codex_conn, market_conn, "classic_era", item_id);
        if crafted_by.is_empty() && !era_crafted.is_empty() {
            crafted_by = era_crafted;
        }
        if reagent_for.is_empty() && !era_reagent.is_empty() {
            reagent_for = era_reagent;
        }
    }
    (crafted_by, reagent_for)
}

fn query_item_recipes_for_flavor(
    codex_conn: &Connection,
    market_conn: Option<&Connection>,
    flavor: &str,
    item_id: i64,
) -> (Vec<CodexRecipeSummary>, Vec<CodexRecipeSummary>) {
    let mut crafted_by = Vec::new();
    if let Ok(mut stmt) = codex_conn.prepare(
        "SELECT spell_id, name, profession, output_item_id, output_count
         FROM codex_recipes
         WHERE flavor = ?1 AND output_item_id = ?2
         LIMIT 12",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, item_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        }) {
            for (sid, nm, prof, oid, ocnt) in rows.flatten() {
                crafted_by.push(load_recipe_summary(
                    codex_conn,
                    market_conn,
                    flavor,
                    sid,
                    nm,
                    prof,
                    oid,
                    ocnt,
                ));
            }
        }
    }

    let mut reagent_for = Vec::new();
    if let Ok(mut stmt) = codex_conn.prepare(
        "SELECT r.spell_id, r.name, r.profession, r.output_item_id, r.output_count
         FROM codex_recipe_reagents rg
         JOIN codex_recipes r ON r.flavor = rg.flavor AND r.spell_id = rg.spell_id
         WHERE rg.flavor = ?1 AND rg.item_id = ?2
         LIMIT 20",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, item_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        }) {
            for (sid, nm, prof, oid, ocnt) in rows.flatten() {
                reagent_for.push(load_recipe_summary(
                    codex_conn,
                    market_conn,
                    flavor,
                    sid,
                    nm,
                    prof,
                    oid,
                    ocnt,
                ));
            }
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

pub fn record_item_revision_if_changed(
    conn: &Connection,
    flavor: &str,
    item_id: i64,
    explicit_patch_tag: Option<&str>,
    observed_at: i64,
) {
    let cur = conn
        .query_row(
            "SELECT name, quality, item_level, req_level, sell_copper, tooltip_json
             FROM codex_items WHERE flavor = ?1 AND item_id = ?2",
            params![flavor, item_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten();
    let Some((name, quality, ilvl, rlvl, sell, tooltip_json)) = cur else {
        return;
    };

    let mut hasher = Sha256::new();
    hasher.update(format!("{name}|{quality}|{ilvl}|{rlvl}|{sell}|{tooltip_json}").as_bytes());
    let content_hash = format!("{:x}", hasher.finalize());

    let prev: Option<(i64, String, String, i64, i64, i64, i64, String)> = conn
        .query_row(
            "SELECT version_num, content_hash, name, quality, item_level, req_level, sell_copper, tooltip_json
             FROM codex_item_revisions
             WHERE flavor = ?1 AND item_id = ?2
             ORDER BY version_num DESC
             LIMIT 1",
            params![flavor, item_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten();

    let (version_num, changed_fields): (i64, Vec<&'static str>) = match prev {
        Some((_, prev_hash, ..)) if prev_hash == content_hash => return,
        Some((p_ver, _, p_name, p_qual, p_ilvl, p_rlvl, p_sell, p_tip)) => {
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
            if p_tip != tooltip_json {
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

    let _ = conn.execute(
        "INSERT OR IGNORE INTO codex_item_revisions (
            flavor, item_id, version_num, patch_tag, content_hash,
            name, quality, item_level, req_level, sell_copper,
            tooltip_json, changed_fields_json, observed_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            flavor,
            item_id,
            version_num,
            patch_tag,
            content_hash,
            name,
            quality,
            ilvl,
            rlvl,
            sell,
            tooltip_json,
            changed_json,
            observed_at,
        ],
    );
}

fn query_item_revisions(conn: &Connection, flavor: &str, item_id: i64) -> Vec<CodexItemRevision> {
    conn.prepare(
        "SELECT version_num, patch_tag, name, quality, item_level, req_level,
                sell_copper, tooltip_json, changed_fields_json, observed_at
         FROM codex_item_revisions
         WHERE flavor = ?1 AND item_id = ?2
         ORDER BY version_num DESC
         LIMIT 20",
    )
    .ok()
    .and_then(|mut st| {
        st.query_map(params![flavor, item_id], |r| {
            let tip_json: String = r.get(7)?;
            let ch_json: String = r.get(8)?;
            Ok(CodexItemRevision {
                version_num: r.get(0)?,
                patch_tag: r.get(1)?,
                name: r.get(2)?,
                quality: r.get(3)?,
                item_level: r.get(4)?,
                req_level: r.get(5)?,
                sell_copper: r.get(6)?,
                tooltip_lines: serde_json::from_str(&tip_json).unwrap_or_default(),
                changed_fields: serde_json::from_str(&ch_json).unwrap_or_default(),
                observed_at: r.get(9)?,
            })
        })
        .ok()
        .map(|it| it.flatten().collect())
    })
    .unwrap_or_default()
}

pub fn query_item_detail(
    conn: &Connection,
    market_conn: Option<&Connection>,
    flavor: &str,
    item_id: i64,
) -> Option<CodexItemDetail> {
    let row = conn
        .query_row(
            "SELECT name, quality, item_level, req_level, item_class, item_subclass,
                    type_label, subtype_label, equip_loc, icon, sell_copper,
                    start_quest_id, tooltip_json, crowdsourced, sample_count
             FROM codex_items WHERE flavor = ?1 AND item_id = ?2",
            params![flavor, item_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, i64>(10)?,
                    r.get::<_, i64>(11)?,
                    r.get::<_, String>(12)?,
                    r.get::<_, i64>(13)?,
                    r.get::<_, i64>(14)?,
                ))
            },
        )
        .ok()?;

    let tooltip_lines: Vec<String> = serde_json::from_str(&row.12).unwrap_or_default();
    let starts_quest = if row.11 > 0 {
        load_quest_ref(conn, flavor, row.11)
    } else {
        None
    };

    // Normalized bidirectional lookup: quests rewarding this item
    let mut reward_qids: Vec<i64> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT DISTINCT quest_id FROM codex_quest_items
         WHERE flavor = ?1 AND item_id = ?2 AND role IN ('reward', 'choice')
         LIMIT 25",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, item_id], |r| r.get::<_, i64>(0)) {
            reward_qids = rows.flatten().collect();
        }
    }
    let reward_from_quests: Vec<CodexQuestRef> = reward_qids
        .into_iter()
        .filter_map(|qid| load_quest_ref(conn, flavor, qid))
        .collect();

    // Normalized bidirectional lookup: quests where this item is an objective / required item
    let mut obj_qids: Vec<i64> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT DISTINCT quest_id FROM codex_quest_items
         WHERE flavor = ?1 AND item_id = ?2 AND role = 'objective'
         LIMIT 25",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, item_id], |r| r.get::<_, i64>(0)) {
            obj_qids = rows.flatten().collect();
        }
    }
    let item_name_trimmed = row.0.trim();
    if obj_qids.len() < 25 && item_name_trimmed.len() >= 5 {
        let like_pat = format!("%{}%", item_name_trimmed.replace('%', "\\%").replace('_', "\\_"));
        if let Ok(mut stmt) = conn.prepare(
            "SELECT quest_id FROM codex_quests
             WHERE flavor = ?1 AND objectives LIKE ?2 ESCAPE '\\'
             LIMIT 25",
        ) {
            if let Ok(rows) = stmt.query_map(params![flavor, like_pat], |r| r.get::<_, i64>(0)) {
                for qid in rows.flatten() {
                    if !obj_qids.contains(&qid) {
                        obj_qids.push(qid);
                        if obj_qids.len() >= 25 {
                            break;
                        }
                    }
                }
            }
        }
    }
    let objective_of_quests: Vec<CodexQuestRef> = obj_qids
        .into_iter()
        .filter_map(|qid| load_quest_ref(conn, flavor, qid))
        .collect();

    // Join latest Market AH candles & multi-realm prices from persistent market.db if available
    let market = market_conn.and_then(|mconn| query_codex_item_market_summary(mconn, flavor, item_id));

    let item_class = row.4;
    let mut dropped_by = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT d.npc_id, COALESCE(n.name, 'NPC #' || d.npc_id), COALESCE(n.zone_name, ''),
                COALESCE(n.min_level, 0), COALESCE(n.max_level, 0), COALESCE(n.rank, 0),
                d.drop_count, COALESCE(n.kill_samples, 0), COALESCE(n.x, 0), COALESCE(n.y, 0),
                COALESCE(d.quest_drop_count, 0), COALESCE(d.quest_kill_samples, 0),
                COALESCE(d.is_quest_only, 0)
         FROM codex_npc_drops d
         LEFT JOIN codex_npcs n ON n.flavor = d.flavor AND n.npc_id = d.npc_id
         WHERE d.flavor = ?1 AND d.item_id = ?2
         ORDER BY d.drop_count DESC, COALESCE(n.rank, 0) DESC, COALESCE(n.max_level, 0) DESC
         LIMIT 35",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, item_id], |r| {
            let drop_count: i64 = r.get(6)?;
            let kill_samples: i64 = r.get(7)?;
            let quest_drop_count: i64 = r.get(10)?;
            let quest_kill_samples: i64 = r.get(11)?;
            let is_q_flag: i64 = r.get(12)?;
            let (is_quest_only, drop_pct, drop_pct_ci_low, drop_pct_ci_high, confidence_label) =
                compute_drop_stats(
                    item_class,
                    drop_count,
                    kill_samples,
                    quest_drop_count,
                    quest_kill_samples,
                    is_q_flag,
                );
            Ok(CodexDropSource {
                npc_id: r.get(0)?,
                npc_name: r.get(1)?,
                zone_name: r.get(2)?,
                min_level: r.get(3)?,
                max_level: r.get(4)?,
                rank: r.get(5)?,
                drop_count,
                kill_samples,
                drop_pct,
                drop_pct_ci_low,
                drop_pct_ci_high,
                confidence_label,
                is_quest_only,
                quest_drop_count,
                quest_kill_samples,
                x: r.get(8)?,
                y: r.get(9)?,
            })
        }) {
            dropped_by = rows.flatten().collect();
        }
    }

    let mut contained_in = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT d.object_id, COALESCE(o.name, 'Object #' || d.object_id), COALESCE(o.object_type, 'object'),
                COALESCE(o.zone_name, ''), d.drop_count, COALESCE(o.open_samples, 0),
                COALESCE(o.x, 0), COALESCE(o.y, 0),
                COALESCE(d.quest_drop_count, 0), COALESCE(d.quest_open_samples, 0),
                COALESCE(d.is_quest_only, 0)
         FROM codex_object_drops d
         LEFT JOIN codex_objects o ON o.flavor = d.flavor AND o.object_id = d.object_id
         WHERE d.flavor = ?1 AND d.item_id = ?2
         ORDER BY d.drop_count DESC
         LIMIT 25",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, item_id], |r| {
            let drop_count: i64 = r.get(4)?;
            let open_samples: i64 = r.get(5)?;
            let quest_drop_count: i64 = r.get(8)?;
            let quest_open_samples: i64 = r.get(9)?;
            let is_q_flag: i64 = r.get(10)?;
            let (is_quest_only, drop_pct, drop_pct_ci_low, drop_pct_ci_high, confidence_label) =
                compute_drop_stats(
                    item_class,
                    drop_count,
                    open_samples,
                    quest_drop_count,
                    quest_open_samples,
                    is_q_flag,
                );
            Ok(CodexObjectDropSource {
                object_id: r.get(0)?,
                object_name: r.get(1)?,
                object_type: r.get(2)?,
                zone_name: r.get(3)?,
                drop_count,
                open_samples,
                drop_pct,
                drop_pct_ci_low,
                drop_pct_ci_high,
                confidence_label,
                is_quest_only,
                quest_drop_count,
                quest_open_samples,
                x: r.get(6)?,
                y: r.get(7)?,
            })
        }) {
            contained_in = rows.flatten().collect();
        }
    }

    let mut sold_by = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT v.npc_id, COALESCE(n.name, 'Vendor #' || v.npc_id), COALESCE(n.sub_name, ''),
                COALESCE(n.zone_name, ''), COALESCE(n.faction, ''), v.price_copper,
                COALESCE(n.x, 0), COALESCE(n.y, 0)
         FROM codex_vendor_items v
         LEFT JOIN codex_npcs n ON n.flavor = v.flavor AND n.npc_id = v.npc_id
         WHERE v.flavor = ?1 AND v.item_id = ?2
         ORDER BY CASE WHEN v.price_copper > 0 THEN 0 ELSE 1 END, v.price_copper ASC
         LIMIT 25",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, item_id], |r| {
            let fac: String = r.get(4)?;
            Ok(CodexVendorSource {
                npc_id: r.get(0)?,
                npc_name: r.get(1)?,
                sub_name: r.get(2)?,
                zone_name: r.get(3)?,
                faction: npc_faction_label(&fac),
                price_copper: r.get(5)?,
                x: r.get(6)?,
                y: r.get(7)?,
            })
        }) {
            sold_by = rows.flatten().collect();
        }
    }

    let (crafted_by, reagent_for) = query_item_recipes(conn, market_conn, flavor, item_id);
    let revisions = query_item_revisions(conn, flavor, item_id);
    let comments = query_entity_comments(conn, flavor, "item", item_id);

    Some(CodexItemDetail {
        flavor: flavor.to_string(),
        id: item_id,
        name: row.0,
        quality: row.1,
        item_level: row.2,
        req_level: row.3,
        item_class: row.4,
        item_subclass: row.5,
        type_label: row.6,
        subtype_label: row.7,
        equip_loc: row.8,
        icon: normalize_wow_icon_slug(&row.9),
        sell_copper: row.10,
        tooltip_lines,
        is_custom_forever: flavor == "forever" && item_id >= 50_000,
        crowdsourced: row.13 != 0,
        sample_count: row.14,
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
    if let Some(stripped) = s.strip_suffix(" slain").or_else(|| s.strip_suffix(" killed")) {
        s = stripped.trim();
    }

    if s.len() < 3 || s.len() > 80 {
        return None;
    }
    Some((count, s.to_string()))
}

fn resolve_quest_objective_links(
    conn: &Connection,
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

    let mut seen: std::collections::HashSet<(String, i64)> = std::collections::HashSet::new();
    let mut out: Vec<CodexObjectiveLink> = Vec::new();
    for line in raw_lines {
        let Some((count, name)) = parse_requirement_candidate(line) else {
            continue;
        };
        let low = name.to_ascii_lowercase();
        // 1. Exact item match (preferred — carries icon + quality)
        let item_match: Option<(i64, String, String, i64)> = conn
            .query_row(
                "SELECT item_id, name, COALESCE(icon, ''), quality
                 FROM codex_items
                 WHERE flavor = ?1 AND name_lower = ?2
                 ORDER BY crowdsourced DESC, item_level DESC
                 LIMIT 1",
                params![flavor, low],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .ok();
        if let Some((id, real_name, icon, quality)) = item_match {
            if seen.insert(("item".to_string(), id)) {
                out.push(CodexObjectiveLink {
                    kind: "item".to_string(),
                    id,
                    name: real_name,
                    count,
                    icon,
                    quality,
                });
            }
            continue;
        }
        // 2. Exact NPC match
        let npc_match: Option<(i64, String)> = conn
            .query_row(
                "SELECT npc_id, name
                 FROM codex_npcs
                 WHERE flavor = ?1 AND name_lower = ?2
                 ORDER BY sample_count DESC
                 LIMIT 1",
                params![flavor, low],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        if let Some((id, real_name)) = npc_match {
            if seen.insert(("npc".to_string(), id)) {
                out.push(CodexObjectiveLink {
                    kind: "npc".to_string(),
                    id,
                    name: real_name,
                    count,
                    icon: String::new(),
                    quality: 0,
                });
            }
            continue;
        }
        // 3. Exact GameObject match
        let obj_match: Option<(i64, String)> = conn
            .query_row(
                "SELECT object_id, name
                 FROM codex_objects
                 WHERE flavor = ?1 AND name_lower = ?2
                 ORDER BY sample_count DESC
                 LIMIT 1",
                params![flavor, low],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        if let Some((id, real_name)) = obj_match {
            if seen.insert(("object".to_string(), id)) {
                out.push(CodexObjectiveLink {
                    kind: "object".to_string(),
                    id,
                    name: real_name,
                    count,
                    icon: String::new(),
                    quality: 0,
                });
            }
        }
    }
    out
}

pub fn query_quest_detail(
    conn: &Connection,
    flavor: &str,
    quest_id: i64,
) -> Option<CodexQuestDetail> {
    let row = conn
        .query_row(
            "SELECT name, req_level, quest_level, zone_id, zone_name, races, faction, classes,
                    objectives, description, pre_quests_json, next_quest_id, xp_reward,
                    money_copper, crowdsourced, sample_count
             FROM codex_quests WHERE flavor = ?1 AND quest_id = ?2",
            params![flavor, quest_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, f64>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, i64>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, i64>(13)?,
                    r.get::<_, i64>(14)?,
                    r.get::<_, i64>(15)?,
                ))
            },
        )
        .ok()?;

    let pre_ids: Vec<i64> = serde_json::from_str(&row.10).unwrap_or_default();

    let query_rel_ids = |sql: &str| -> Vec<i64> {
        conn.prepare(sql)
            .ok()
            .and_then(|mut st| {
                st.query_map(params![flavor, quest_id], |r| r.get::<_, i64>(0))
                    .ok()
                    .map(|it| it.flatten().collect())
            })
            .unwrap_or_default()
    };

    let start_npc_ids = query_rel_ids(
        "SELECT npc_id FROM codex_quest_npcs WHERE flavor = ?1 AND quest_id = ?2 AND role = 'start'",
    );
    let end_npc_ids = query_rel_ids(
        "SELECT npc_id FROM codex_quest_npcs WHERE flavor = ?1 AND quest_id = ?2 AND role = 'end'",
    );
    let start_obj_ids = query_rel_ids(
        "SELECT object_id FROM codex_quest_objects WHERE flavor = ?1 AND quest_id = ?2 AND role = 'start'",
    );
    let end_obj_ids = query_rel_ids(
        "SELECT object_id FROM codex_quest_objects WHERE flavor = ?1 AND quest_id = ?2 AND role = 'end'",
    );
    let reward_ids = query_rel_ids(
        "SELECT item_id FROM codex_quest_items WHERE flavor = ?1 AND quest_id = ?2 AND role = 'reward'",
    );
    let choice_ids = query_rel_ids(
        "SELECT item_id FROM codex_quest_items WHERE flavor = ?1 AND quest_id = ?2 AND role = 'choice'",
    );

    let zone_name = row.4;
    let next_quest = if row.11 > 0 {
        load_quest_ref(conn, flavor, row.11)
    } else {
        None
    };
    let (chain, chain_total_xp, chain_total_copper) = build_quest_chain(conn, flavor, quest_id);
    let objective_links = resolve_quest_objective_links(conn, flavor, &row.8, &row.9);
    let comments = query_entity_comments(conn, flavor, "quest", quest_id);

    Some(CodexQuestDetail {
        flavor: flavor.to_string(),
        id: quest_id,
        name: row.0,
        req_level: row.1,
        quest_level: row.2,
        zone_id: row.3,
        is_custom_forever: flavor == "forever"
            && (quest_id >= 50_000 || is_custom_forever_zone(&zone_name)),
        zone_name,
        faction: quest_faction_from_races_or_str(row.5, &row.6),
        class_names: quest_classes_from_mask(row.7),
        objectives: row.8,
        description: row.9,
        xp_reward: row.12,
        money_copper: row.13,
        crowdsourced: row.14 != 0,
        sample_count: row.15,
        start_npcs: start_npc_ids
            .into_iter()
            .filter_map(|id| load_npc_ref(conn, flavor, id))
            .collect(),
        end_npcs: end_npc_ids
            .into_iter()
            .filter_map(|id| load_npc_ref(conn, flavor, id))
            .collect(),
        start_objects: start_obj_ids
            .into_iter()
            .filter_map(|id| load_object_ref(conn, flavor, id))
            .collect(),
        end_objects: end_obj_ids
            .into_iter()
            .filter_map(|id| load_object_ref(conn, flavor, id))
            .collect(),
        pre_quests: pre_ids
            .into_iter()
            .filter_map(|id| load_quest_ref(conn, flavor, id))
            .collect(),
        next_quest,
        chain,
        chain_total_xp,
        chain_total_copper,
        objective_links,
        reward_items: reward_ids
            .into_iter()
            .filter_map(|id| load_item_ref(conn, flavor, id))
            .collect(),
        choice_items: choice_ids
            .into_iter()
            .filter_map(|id| load_item_ref(conn, flavor, id))
            .collect(),
        comments,
    })
}

pub fn query_npc_detail(conn: &Connection, flavor: &str, npc_id: i64) -> Option<CodexNpcDetail> {
    let row = conn
        .query_row(
            "SELECT name, sub_name, creature_type, max_health, min_level, max_level, rank,
                    zone_id, zone_name, x, y, faction, kill_samples, crowdsourced
             FROM codex_npcs WHERE flavor = ?1 AND npc_id = ?2",
            params![flavor, npc_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, f64>(9)?,
                    r.get::<_, f64>(10)?,
                    r.get::<_, String>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, i64>(13)?,
                ))
            },
        )
        .ok()?;

    let kill_samples = row.12;

    let mut spawns = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT zone_name, x, y, seen_count FROM codex_npc_spawns
         WHERE flavor = ?1 AND npc_id = ?2
         ORDER BY seen_count DESC
         LIMIT 60",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, npc_id], |r| {
            Ok(CodexSpawnPin {
                zone_name: r.get(0)?,
                x: r.get(1)?,
                y: r.get(2)?,
                seen_count: r.get(3)?,
            })
        }) {
            spawns = rows.flatten().collect();
        }
    }

    let mut loot = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT d.item_id, COALESCE(i.name, 'Item #' || d.item_id), COALESCE(i.quality, 1),
                COALESCE(i.item_level, 0), COALESCE(i.req_level, 0), COALESCE(i.type_label, ''),
                COALESCE(i.subtype_label, ''), COALESCE(i.icon, ''), d.drop_count,
                COALESCE(i.item_class, 0), COALESCE(i.sell_copper, 0),
                COALESCE(d.quest_drop_count, 0), COALESCE(d.quest_kill_samples, 0),
                COALESCE(d.is_quest_only, 0)
         FROM codex_npc_drops d
         LEFT JOIN codex_items i ON i.flavor = d.flavor AND i.item_id = d.item_id
         WHERE d.flavor = ?1 AND d.npc_id = ?2
         ORDER BY d.drop_count DESC, COALESCE(i.quality, 1) DESC, COALESCE(i.item_level, 0) DESC
         LIMIT 60",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, npc_id], |r| {
            let raw_icon: String = r.get(7)?;
            let drop_count: i64 = r.get(8)?;
            let item_class: i64 = r.get(9)?;
            let sell_copper: i64 = r.get(10)?;
            let quest_drop_count: i64 = r.get(11)?;
            let quest_kill_samples: i64 = r.get(12)?;
            let is_q_flag: i64 = r.get(13)?;
            let (is_quest_only, drop_pct, drop_pct_ci_low, drop_pct_ci_high, confidence_label) =
                compute_drop_stats(
                    item_class,
                    drop_count,
                    kill_samples,
                    quest_drop_count,
                    quest_kill_samples,
                    is_q_flag,
                );
            Ok(CodexNpcLootRow {
                item_id: r.get(0)?,
                item_name: r.get(1)?,
                quality: r.get(2)?,
                item_level: r.get(3)?,
                req_level: r.get(4)?,
                type_label: r.get(5)?,
                subtype_label: r.get(6)?,
                icon: normalize_wow_icon_slug(&raw_icon),
                market_copper: None,
                sell_copper,
                drop_count,
                kill_samples,
                drop_pct,
                drop_pct_ci_low,
                drop_pct_ci_high,
                confidence_label,
                is_quest_only,
                quest_drop_count,
                quest_kill_samples,
            })
        }) {
            loot = rows.flatten().collect();
        }
    }

    let mut vendor_items = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT v.item_id, COALESCE(i.name, 'Item #' || v.item_id), COALESCE(i.quality, 1),
                COALESCE(i.item_level, 0), COALESCE(i.req_level, 0), COALESCE(i.type_label, ''),
                COALESCE(i.icon, ''), v.price_copper
         FROM codex_vendor_items v
         LEFT JOIN codex_items i ON i.flavor = v.flavor AND i.item_id = v.item_id
         WHERE v.flavor = ?1 AND v.npc_id = ?2
         ORDER BY COALESCE(i.quality, 1) DESC, COALESCE(i.item_level, 0) DESC
         LIMIT 100",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, npc_id], |r| {
            let raw_icon: String = r.get(6)?;
            Ok(CodexVendorInventoryRow {
                item_id: r.get(0)?,
                item_name: r.get(1)?,
                quality: r.get(2)?,
                item_level: r.get(3)?,
                req_level: r.get(4)?,
                type_label: r.get(5)?,
                icon: normalize_wow_icon_slug(&raw_icon),
                market_copper: None,
                price_copper: r.get(7)?,
            })
        }) {
            vendor_items = rows.flatten().collect();
        }
    }

    let query_qids = |role: &str| -> Vec<i64> {
        conn.prepare(
            "SELECT quest_id FROM codex_quest_npcs
             WHERE flavor = ?1 AND npc_id = ?2 AND role = ?3
             LIMIT 50",
        )
        .ok()
        .and_then(|mut st| {
            st.query_map(params![flavor, npc_id, role], |r| r.get::<_, i64>(0))
                .ok()
                .map(|it| it.flatten().collect())
        })
        .unwrap_or_default()
    };

    let qs_ids = query_qids("start");
    let qe_ids = query_qids("end");
    let zone_name = row.8;
    let comments = query_entity_comments(conn, flavor, "npc", npc_id);

    Some(CodexNpcDetail {
        flavor: flavor.to_string(),
        id: npc_id,
        name: row.0,
        sub_name: row.1,
        creature_type: row.2,
        max_health: row.3,
        min_level: row.4,
        max_level: row.5,
        rank: row.6,
        classification: npc_rank_label(row.6).to_string(),
        zone_id: row.7,
        is_custom_forever: flavor == "forever"
            && (npc_id >= 190_000 || is_custom_forever_zone(&zone_name)),
        zone_name,
        x: row.9,
        y: row.10,
        spawns,
        faction: npc_faction_label(&row.11),
        kill_samples,
        avg_value_copper: None,
        crowdsourced: row.13 != 0,
        loot,
        vendor_items,
        starts_quests: qs_ids
            .into_iter()
            .filter_map(|id| load_quest_ref(conn, flavor, id))
            .collect(),
        ends_quests: qe_ids
            .into_iter()
            .filter_map(|id| load_quest_ref(conn, flavor, id))
            .collect(),
        comments,
    })
}

pub fn query_object_detail(
    conn: &Connection,
    flavor: &str,
    object_id: i64,
) -> Option<CodexObjectDetail> {
    let row = conn
        .query_row(
            "SELECT name, object_type, zone_id, zone_name, x, y, open_samples
             FROM codex_objects WHERE flavor = ?1 AND object_id = ?2",
            params![flavor, object_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, f64>(4)?,
                    r.get::<_, f64>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            },
        )
        .ok()?;

    let open_samples = row.6;
    let mut spawns = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT zone_name, x, y, seen_count FROM codex_object_spawns
         WHERE flavor = ?1 AND object_id = ?2
         ORDER BY seen_count DESC
         LIMIT 60",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, object_id], |r| {
            Ok(CodexSpawnPin {
                zone_name: r.get(0)?,
                x: r.get(1)?,
                y: r.get(2)?,
                seen_count: r.get(3)?,
            })
        }) {
            spawns = rows.flatten().collect();
        }
    }

    let mut loot = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT d.item_id, COALESCE(i.name, 'Item #' || d.item_id), COALESCE(i.quality, 1),
                COALESCE(i.item_level, 0), COALESCE(i.req_level, 0), COALESCE(i.type_label, ''),
                COALESCE(i.subtype_label, ''), COALESCE(i.icon, ''), d.drop_count,
                COALESCE(i.item_class, 0), COALESCE(i.sell_copper, 0),
                COALESCE(d.quest_drop_count, 0), COALESCE(d.quest_open_samples, 0),
                COALESCE(d.is_quest_only, 0)
         FROM codex_object_drops d
         LEFT JOIN codex_items i ON i.flavor = d.flavor AND i.item_id = d.item_id
         WHERE d.flavor = ?1 AND d.object_id = ?2
         ORDER BY d.drop_count DESC
         LIMIT 50",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, object_id], |r| {
            let raw_icon: String = r.get(7)?;
            let drop_count: i64 = r.get(8)?;
            let item_class: i64 = r.get(9)?;
            let sell_copper: i64 = r.get(10)?;
            let quest_drop_count: i64 = r.get(11)?;
            let quest_open_samples: i64 = r.get(12)?;
            let is_q_flag: i64 = r.get(13)?;
            let (is_quest_only, drop_pct, drop_pct_ci_low, drop_pct_ci_high, confidence_label) =
                compute_drop_stats(
                    item_class,
                    drop_count,
                    open_samples,
                    quest_drop_count,
                    quest_open_samples,
                    is_q_flag,
                );
            Ok(CodexNpcLootRow {
                item_id: r.get(0)?,
                item_name: r.get(1)?,
                quality: r.get(2)?,
                item_level: r.get(3)?,
                req_level: r.get(4)?,
                type_label: r.get(5)?,
                subtype_label: r.get(6)?,
                icon: normalize_wow_icon_slug(&raw_icon),
                market_copper: None,
                sell_copper,
                drop_count,
                kill_samples: open_samples,
                drop_pct,
                drop_pct_ci_low,
                drop_pct_ci_high,
                confidence_label,
                is_quest_only,
                quest_drop_count,
                quest_kill_samples: quest_open_samples,
            })
        }) {
            loot = rows.flatten().collect();
        }
    }

    let query_qids = |role: &str| -> Vec<i64> {
        conn.prepare(
            "SELECT quest_id FROM codex_quest_objects
             WHERE flavor = ?1 AND object_id = ?2 AND role = ?3
             LIMIT 30",
        )
        .ok()
        .and_then(|mut st| {
            st.query_map(params![flavor, object_id, role], |r| r.get::<_, i64>(0))
                .ok()
                .map(|it| it.flatten().collect())
        })
        .unwrap_or_default()
    };

    let qs_ids = query_qids("start");
    let qe_ids = query_qids("end");
    let zone_name = row.3;
    let comments = query_entity_comments(conn, flavor, "object", object_id);

    Some(CodexObjectDetail {
        flavor: flavor.to_string(),
        id: object_id,
        name: row.0,
        object_type: row.1,
        zone_id: row.2,
        is_custom_forever: flavor == "forever"
            && (object_id >= 400_000 || is_custom_forever_zone(&zone_name)),
        zone_name,
        x: row.4,
        y: row.5,
        open_samples,
        avg_value_copper: None,
        spawns,
        loot,
        starts_quests: qs_ids
            .into_iter()
            .filter_map(|id| load_quest_ref(conn, flavor, id))
            .collect(),
        ends_quests: qe_ids
            .into_iter()
            .filter_map(|id| load_quest_ref(conn, flavor, id))
            .collect(),
        comments,
    })
}

pub fn query_spell_detail(
    conn: &Connection,
    flavor: &str,
    spell_id: i64,
) -> Option<CodexSpellDetail> {
    let row = conn
        .query_row(
            "SELECT name, rank_text, school, icon, cast_time_text, range_text,
                    cost_text, cooldown_text, req_level, class_name, tooltip_json, sample_count
             FROM codex_spells WHERE flavor = ?1 AND spell_id = ?2",
            params![flavor, spell_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, i64>(11)?,
                ))
            },
        )
        .ok()?;

    let tooltip_lines: Vec<String> = serde_json::from_str(&row.10).unwrap_or_default();
    let comments = query_entity_comments(conn, flavor, "spell", spell_id);

    // Sibling ranks sharing the same spell name (case-insensitive)
    let mut ranks: Vec<CodexSpellRankRow> = Vec::new();
    let name_lower = row.0.to_ascii_lowercase();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT spell_id, rank_text, req_level, cost_text, cast_time_text, cooldown_text, range_text
         FROM codex_spells
         WHERE flavor = ?1 AND name_lower = ?2
         ORDER BY req_level ASC, spell_id ASC
         LIMIT 25",
    ) {
        if let Ok(iter) = stmt.query_map(params![flavor, name_lower], |r| {
            let sid: i64 = r.get(0)?;
            Ok(CodexSpellRankRow {
                id: sid,
                rank_text: r.get(1)?,
                req_level: r.get(2)?,
                cost_text: r.get(3)?,
                cast_time_text: r.get(4)?,
                cooldown_text: r.get(5)?,
                range_text: r.get(6)?,
                is_current: sid == spell_id,
            })
        }) {
            ranks = iter.flatten().collect();
        }
    }

    // Cross-link to profession recipe if this spell crafts an item
    let crafted_recipe = conn
        .query_row(
            "SELECT name, profession, output_item_id, output_count
             FROM codex_recipes WHERE flavor = ?1 AND spell_id = ?2",
            params![flavor, spell_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten()
        .map(|(rname, prof, out_id, out_cnt)| {
            load_recipe_summary(conn, None, flavor, spell_id, rname, prof, out_id, out_cnt)
        });

    Some(CodexSpellDetail {
        flavor: flavor.to_string(),
        id: spell_id,
        name: row.0,
        rank_text: row.1,
        school: row.2,
        icon: normalize_wow_icon_slug(&row.3),
        cast_time_text: row.4,
        range_text: row.5,
        cost_text: row.6,
        cooldown_text: row.7,
        req_level: row.8,
        class_name: row.9,
        tooltip_lines,
        sample_count: row.11,
        is_custom_forever: flavor == "forever" && spell_id >= 50_000,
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

pub fn ingest_factions(conn: &mut Connection, flavor: &str, names: &[String], now: i64) {
    for raw in names {
        let name = raw.trim();
        if name.is_empty() || name.len() > 80 {
            continue;
        }
        let slug = faction_slug(name);
        if slug.is_empty() {
            continue;
        }
        let _ = conn.execute(
            "INSERT INTO codex_factions (flavor, faction_slug, name, name_lower, sample_count, updated_at)
             VALUES (?1, ?2, ?3, ?4, 1, ?5)
             ON CONFLICT(flavor, faction_slug) DO UPDATE SET
               name = excluded.name,
               sample_count = codex_factions.sample_count + 1,
               updated_at = excluded.updated_at",
            params![flavor, slug, name, name.to_lowercase(), now],
        );
    }
}

pub async fn list_codex_factions(
    State(state): State<Arc<AppState>>,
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

    let rows: Vec<CodexFactionEntry> = {
        let codex = state.codex_db.lock().expect("codex_db mutex poisoned");
        codex
            .prepare(
                "SELECT faction_slug, name, sample_count, updated_at
                 FROM codex_factions
                 WHERE flavor = ?1
                   AND (?2 = '' OR name_lower LIKE ?3)
                 ORDER BY sample_count DESC, name_lower ASC
                 LIMIT ?4",
            )
            .and_then(|mut stmt| {
                let it = stmt.query_map(params![flavor, search, pattern, limit], |r| {
                    Ok(CodexFactionEntry {
                        slug: r.get(0)?,
                        name: r.get(1)?,
                        sample_count: r.get(2)?,
                        updated_at: r.get(3)?,
                    })
                })?;
                Ok(it.filter_map(Result::ok).collect())
            })
            .unwrap_or_default()
    };

    (
        StatusCode::OK,
        [(axum::http::header::CACHE_CONTROL, "public, max-age=120, stale-while-revalidate=300")],
        Json(serde_json::json!({
            "flavor": flavor,
            "factions": rows,
        })),
    )
        .into_response()
}

pub async fn get_codex_stats(
    State(state): State<Arc<AppState>>,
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

    let st = Arc::clone(&state);
    let fl = cache_key.clone();
    let resp = tokio::task::spawn_blocking(move || {
        let all_fl = fl == "all";
        let db = st.codex_db.lock().expect("codex_db mutex poisoned");
        let count_q = |sql: &str| -> i64 {
            crate::db::codex_repo::count_by_flavor(&db, sql, all_fl, &fl)
        };
        let item_count = count_q("SELECT COUNT(*) FROM codex_items WHERE (?1 = 1 OR flavor = ?2)");
        let quest_count =
            count_q("SELECT COUNT(*) FROM codex_quests WHERE (?1 = 1 OR flavor = ?2)");
        let npc_count = count_q("SELECT COUNT(*) FROM codex_npcs WHERE (?1 = 1 OR flavor = ?2)");
        let object_count =
            count_q("SELECT COUNT(*) FROM codex_objects WHERE (?1 = 1 OR flavor = ?2)");
        let spell_count =
            count_q("SELECT COUNT(*) FROM codex_spells WHERE (?1 = 1 OR flavor = ?2)");
        let comment_count =
            count_q("SELECT COUNT(*) FROM codex_comments WHERE (?1 = 1 OR flavor = ?2)");
        let crowdsourced_items = count_q(
            "SELECT COUNT(*) FROM codex_items WHERE (?1 = 1 OR flavor = ?2) AND crowdsourced = 1",
        );
        let crowdsourced_quests = count_q(
            "SELECT COUNT(*) FROM codex_quests WHERE (?1 = 1 OR flavor = ?2) AND crowdsourced = 1",
        );
        let crowdsourced_npcs = count_q(
            "SELECT COUNT(*) FROM codex_npcs WHERE (?1 = 1 OR flavor = ?2) AND crowdsourced = 1",
        );
        let npc_drops = count_q(
            "SELECT COALESCE(SUM(drop_count), 0) FROM codex_npc_drops WHERE (?1 = 1 OR flavor = ?2)",
        );
        let obj_drops = count_q(
            "SELECT COALESCE(SUM(drop_count), 0) FROM codex_object_drops WHERE (?1 = 1 OR flavor = ?2)",
        );
        let contribution_batches =
            count_q("SELECT COUNT(*) FROM codex_contributions WHERE (?1 = 1 OR flavor = ?2)");

        CodexStatsResponse {
            flavor: fl,
            item_count,
            quest_count,
            npc_count,
            object_count,
            spell_count,
            comment_count,
            crowdsourced_items,
            crowdsourced_quests,
            crowdsourced_npcs,
            drop_samples: npc_drops + obj_drops,
            contribution_batches,
            recent_contributors: Vec::new(),
        }
    })
    .await
    .unwrap_or(CodexStatsResponse {
        flavor: cache_key.clone(),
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
    });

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
/// (`codex_npcs` where `is_boss = 1` and `log_reports` zones). Zero hardcoded lists or denylists.
pub async fn list_codex_raid_instances(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let all_fl = (flavor == "all") as i64;

    let mut instances: Vec<CodexRaidInstance> = Vec::new();
    let mut known: std::collections::HashSet<String> = std::collections::HashSet::new();

    // 1. Infer from logged raid reports (highest signal for active raids)
    {
        let market_db = state.db.lock().expect("market db mutex poisoned");
        if let Ok(mut stmt) = market_db.prepare(
            "SELECT zone_name, COUNT(*) AS cnt
             FROM log_reports
             WHERE (?1 = 1 OR flavor = ?2) AND zone_name != ''
             GROUP BY zone_name
             ORDER BY cnt DESC, zone_name ASC",
        ) {
            if let Ok(rows) = stmt.query_map(params![all_fl, flavor], |r| r.get::<_, String>(0)) {
                for z in rows.flatten() {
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
        };
    }

    // 2. Infer from observed boss NPCs indexed in the Codex
    {
        let codex_db = state.codex_db.lock().expect("codex_db mutex poisoned");
        if let Ok(mut stmt) = codex_db.prepare(
            "SELECT zone_name, COUNT(*) AS cnt
             FROM codex_npcs
             WHERE (?1 = 1 OR flavor = ?2) AND zone_name != '' AND is_boss = 1
             GROUP BY zone_name
             ORDER BY cnt DESC, zone_name ASC",
        ) {
            if let Ok(rows) = stmt.query_map(params![all_fl, flavor], |r| r.get::<_, String>(0)) {
                for z in rows.flatten() {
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
        };
    }

    (
        StatusCode::OK,
        [(axum::http::header::CACHE_CONTROL, "public, max-age=300, stale-while-revalidate=600")],
        Json(serde_json::json!({ "instances": instances })),
    )
}

pub async fn list_codex_zones(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let all_fl = (flavor == "all") as i64;
    let db = state.codex_db.lock().expect("codex_db mutex poisoned");

    let mut zones: HashMap<String, CodexZoneSummary> = HashMap::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT zone_name, COUNT(*), MIN(CASE WHEN req_level > 0 THEN req_level ELSE NULL END), MAX(quest_level)
         FROM codex_quests
         WHERE (?1 = 1 OR flavor = ?2) AND zone_name != ''
         GROUP BY zone_name",
    ) {
        if let Ok(rows) = stmt.query_map(params![all_fl, flavor], |r| {
            let z: String = r.get(0)?;
            Ok(CodexZoneSummary {
                is_custom_forever: is_custom_forever_zone(&z),
                zone_name: z,
                quest_count: r.get(1)?,
                npc_count: 0,
                object_count: 0,
                min_level: r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                max_level: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
            })
        }) {
            for z in rows.flatten() {
                zones.insert(z.zone_name.clone(), z);
            }
        }
    }

    if let Ok(mut stmt) = db.prepare(
        "SELECT zone_name, COUNT(*), MIN(CASE WHEN min_level > 0 THEN min_level ELSE NULL END), MAX(max_level)
         FROM codex_npcs
         WHERE (?1 = 1 OR flavor = ?2) AND zone_name != ''
         GROUP BY zone_name",
    ) {
        if let Ok(rows) = stmt.query_map(params![all_fl, flavor], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                r.get::<_, Option<i64>>(3)?.unwrap_or(0),
            ))
        }) {
            for (zname, ncnt, minl, maxl) in rows.flatten() {
                let entry = zones.entry(zname.clone()).or_insert_with(|| CodexZoneSummary {
                    is_custom_forever: is_custom_forever_zone(&zname),
                    zone_name: zname,
                    quest_count: 0,
                    npc_count: 0,
                    object_count: 0,
                    min_level: minl,
                    max_level: maxl,
                });
                entry.npc_count = ncnt;
                if entry.min_level == 0 || (minl > 0 && minl < entry.min_level) {
                    entry.min_level = minl;
                }
                if maxl > entry.max_level {
                    entry.max_level = maxl;
                }
            }
        }
    }

    if let Ok(mut stmt) = db.prepare(
        "SELECT zone_name, COUNT(*) FROM codex_objects
         WHERE (?1 = 1 OR flavor = ?2) AND zone_name != ''
         GROUP BY zone_name",
    ) {
        if let Ok(rows) = stmt.query_map(params![all_fl, flavor], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        }) {
            for (zname, ocnt) in rows.flatten() {
                let entry = zones.entry(zname.clone()).or_insert_with(|| CodexZoneSummary {
                    is_custom_forever: is_custom_forever_zone(&zname),
                    zone_name: zname,
                    quest_count: 0,
                    npc_count: 0,
                    object_count: 0,
                    min_level: 0,
                    max_level: 0,
                });
                entry.object_count = ocnt;
            }
        }
    }

    let mut list: Vec<CodexZoneSummary> = zones.into_values().collect();
    list.sort_by(|a, b| {
        (b.quest_count + b.npc_count + b.object_count)
            .cmp(&(a.quest_count + a.npc_count + a.object_count))
    });
    list.truncate(80);
    (
        StatusCode::OK,
        [(axum::http::header::CACHE_CONTROL, "public, max-age=120, stale-while-revalidate=300")],
        Json(list),
    )
}

pub async fn search_codex(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CodexSearchQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let kind = q.kind.trim().to_ascii_lowercase();
    let limit = q.limit.unwrap_or(48).clamp(1, 100);
    let is_browse = q.q.trim().is_empty();
    let cache_key = format!(
        "{}|{}|{}|{}|{}|{}",
        flavor,
        kind,
        q.zone.trim().to_ascii_lowercase(),
        q.slot.map(|s| s.to_string()).unwrap_or_default(),
        limit,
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

    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let query_text = q.q.clone();
    let kind_owned = kind.clone();
    let zone = q.zone.clone();
    let slot = q.slot.clone();
    let results = tokio::task::spawn_blocking(move || {
        let mut results = st
            .codex_readers
            .with_conn_blocking(&st.codex_db, |db| {
                query_codex_search_with_slot(db, &fl, &query_text, &kind_owned, &zone, slot, limit)
            });
        let item_ids: Vec<i64> = results
            .iter()
            .filter(|h| h.kind == "item")
            .map(|h| h.id)
            .collect();
        if !item_ids.is_empty() {
            let price_map = st
                .db_readers
                .with_conn_blocking(&st.db, |market_db| {
                    lookup_latest_market_prices(market_db, &fl, &item_ids)
                });
            for h in results.iter_mut() {
                if h.kind == "item" {
                    h.market_copper = price_map.get(&h.id).copied();
                }
            }
        }
        results
    })
    .await
    .unwrap_or_default();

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
    State(state): State<Arc<AppState>>,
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
    let viewer_uid = {
        let auth_db = state.db.lock().expect("auth db mutex poisoned");
        packs_auth::authenticate_headers(&auth_db, &headers).map(|u| u.id)
    };
    let db = state.codex_db.lock().expect("codex_db mutex poisoned");
    let mut overview = query_zone_overview(&db, &flavor, zone_name);
    populate_viewer_votes(&db, &mut overview.comments, viewer_uid);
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

fn codex_detail_cache_header(has_viewer: bool) -> &'static str {
    if has_viewer {
        "private, no-cache"
    } else {
        "public, max-age=300, stale-while-revalidate=600"
    }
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
    if !has_auth {
        if let Some(cached) = codex_detail_cache().get(&cache_key) {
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
    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let hdrs = headers.clone();
    let (viewer_uid, existing) = tokio::task::spawn_blocking(move || {
        let viewer_uid = if has_auth {
            st.db_readers.with_conn_blocking(&st.db, |market_db| {
                packs_auth::authenticate_headers(market_db, &hdrs).map(|u| u.id)
            })
        } else {
            None
        };
        let detail = st.codex_readers.with_conn_blocking(&st.codex_db, |codex_db| {
            st.db_readers.with_conn_blocking(&st.db, |market_db| {
                let mut d = query_item_detail(codex_db, Some(market_db), &fl, item_id)?;
                if viewer_uid.is_some() {
                    populate_viewer_votes(codex_db, &mut d.comments, viewer_uid);
                }
                Some(d)
            })
        });
        (viewer_uid, detail)
    })
    .await
    .unwrap_or((None, None));

    if let Some(detail) = existing {
        // Never block hover/page requests on external hydration when we already have a row.
        // Refresh missing icons in the background so subsequent requests benefit.
        if detail.icon.is_empty() && !detail.crowdsourced && !(flavor == "forever" && item_id >= 50_000) {
            let st_bg = Arc::clone(&state);
            let fl_bg = flavor.clone();
            tokio::spawn(async move {
                let _ = hydrate_single_item_into_codex(&st_bg, &fl_bg, item_id).await;
                invalidate_codex_entity(&fl_bg, "item", item_id);
            });
        }
        let val = serde_json::to_value(detail).unwrap();
        if viewer_uid.is_none() {
            codex_detail_cache().insert(cache_key, val.clone());
        }
        return (
            StatusCode::OK,
            [(
                axum::http::header::CACHE_CONTROL,
                codex_detail_cache_header(viewer_uid.is_some()),
            )],
            Json(val),
        )
            .into_response();
    }

    // Only await on-demand hydration when the item is completely absent from codex_items.
    let _ = hydrate_single_item_into_codex(&state, &flavor, item_id).await;

    let st2 = Arc::clone(&state);
    let fl2 = flavor.clone();
    let hydrated = tokio::task::spawn_blocking(move || {
        st2.codex_readers.with_conn_blocking(&st2.codex_db, |codex_db| {
            st2.db_readers.with_conn_blocking(&st2.db, |market_db| {
                let mut d = query_item_detail(codex_db, Some(market_db), &fl2, item_id)?;
                if viewer_uid.is_some() {
                    populate_viewer_votes(codex_db, &mut d.comments, viewer_uid);
                }
                Some(d)
            })
        })
    })
    .await
    .unwrap_or(None);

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
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(quest_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let has_auth = headers.contains_key(axum::http::header::AUTHORIZATION)
        || headers.contains_key(axum::http::header::COOKIE);
    let cache_key = format!("quest|{flavor}|{quest_id}");
    if !has_auth {
        if let Some(cached) = codex_detail_cache().get(&cache_key) {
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
    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let hdrs = headers.clone();
    let (viewer_uid, detail_opt) = tokio::task::spawn_blocking(move || {
        let viewer_uid = if has_auth {
            st.db_readers.with_conn_blocking(&st.db, |auth_db| {
                packs_auth::authenticate_headers(auth_db, &hdrs).map(|u| u.id)
            })
        } else {
            None
        };
        let d_opt = st.codex_readers.with_conn_blocking(&st.codex_db, |db| {
            let mut d = query_quest_detail(db, &fl, quest_id)?;
            if viewer_uid.is_some() {
                populate_viewer_votes(db, &mut d.comments, viewer_uid);
            }
            Some(d)
        });
        (viewer_uid, d_opt)
    })
    .await
    .unwrap_or((None, None));
    match detail_opt {
        Some(detail) => {
            let val = serde_json::to_value(detail).unwrap();
            if viewer_uid.is_none() {
                codex_detail_cache().insert(cache_key, val.clone());
            }
            (
                StatusCode::OK,
                [(
                    axum::http::header::CACHE_CONTROL,
                    codex_detail_cache_header(viewer_uid.is_some()),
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
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(npc_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let has_auth = headers.contains_key(axum::http::header::AUTHORIZATION)
        || headers.contains_key(axum::http::header::COOKIE);
    let cache_key = format!("npc|{flavor}|{npc_id}");
    if !has_auth {
        if let Some(cached) = codex_detail_cache().get(&cache_key) {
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
    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let hdrs = headers.clone();
    let (viewer_uid, market_prices, detail_opt) = tokio::task::spawn_blocking(move || {
        let viewer = if has_auth {
            st.db_readers.with_conn_blocking(&st.db, |market_db| {
                packs_auth::authenticate_headers(market_db, &hdrs).map(|u| u.id)
            })
        } else {
            None
        };
        let (d_opt, ids) = st.codex_readers.with_conn_blocking(&st.codex_db, |codex_db| {
            let mut d_opt = query_npc_detail(codex_db, &fl, npc_id);
            let mut ids: Vec<i64> = Vec::new();
            if let Some(ref mut d) = d_opt {
                if viewer.is_some() {
                    populate_viewer_votes(codex_db, &mut d.comments, viewer);
                }
                ids.extend(d.loot.iter().map(|l| l.item_id));
                ids.extend(d.vendor_items.iter().map(|v| v.item_id));
            }
            (d_opt, ids)
        });
        let prices = if ids.is_empty() {
            HashMap::new()
        } else {
            st.db_readers.with_conn_blocking(&st.db, |market_db| {
                lookup_latest_market_prices(market_db, &fl, &ids)
            })
        };
        (viewer, prices, d_opt)
    })
    .await
    .unwrap_or((None, HashMap::new(), None));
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
            let val = serde_json::to_value(detail).unwrap();
            if viewer_uid.is_none() {
                codex_detail_cache().insert(cache_key, val.clone());
            }
            (
                StatusCode::OK,
                [(
                    axum::http::header::CACHE_CONTROL,
                    codex_detail_cache_header(viewer_uid.is_some()),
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
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(object_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let has_auth = headers.contains_key(axum::http::header::AUTHORIZATION)
        || headers.contains_key(axum::http::header::COOKIE);
    let cache_key = format!("object|{flavor}|{object_id}");
    if !has_auth {
        if let Some(cached) = codex_detail_cache().get(&cache_key) {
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
    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let hdrs = headers.clone();
    let (viewer_uid, prices, detail_opt) = tokio::task::spawn_blocking(move || {
        let viewer = if has_auth {
            st.db_readers.with_conn_blocking(&st.db, |market_db| {
                packs_auth::authenticate_headers(market_db, &hdrs).map(|u| u.id)
            })
        } else {
            None
        };
        let (d_opt, ids) = st.codex_readers.with_conn_blocking(&st.codex_db, |db| {
            let mut d_opt = query_object_detail(db, &fl, object_id);
            let mut ids: Vec<i64> = Vec::new();
            if let Some(ref mut d) = d_opt {
                if viewer.is_some() {
                    populate_viewer_votes(db, &mut d.comments, viewer);
                }
                ids.extend(d.loot.iter().map(|l| l.item_id));
            }
            (d_opt, ids)
        });
        let prices = if ids.is_empty() {
            HashMap::new()
        } else {
            st.db_readers.with_conn_blocking(&st.db, |market_db| {
                lookup_latest_market_prices(market_db, &fl, &ids)
            })
        };
        (viewer, prices, d_opt)
    })
    .await
    .unwrap_or((None, HashMap::new(), None));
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
            let val = serde_json::to_value(detail).unwrap();
            if viewer_uid.is_none() {
                codex_detail_cache().insert(cache_key, val.clone());
            }
            (
                StatusCode::OK,
                [(
                    axum::http::header::CACHE_CONTROL,
                    codex_detail_cache_header(viewer_uid.is_some()),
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
    if !has_auth {
        if let Some(cached) = codex_detail_cache().get(&cache_key) {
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
    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let hdrs = headers.clone();
    let (viewer_uid, existing) = tokio::task::spawn_blocking(move || {
        let viewer = if has_auth {
            st.db_readers.with_conn_blocking(&st.db, |auth_db| {
                packs_auth::authenticate_headers(auth_db, &hdrs).map(|u| u.id)
            })
        } else {
            None
        };
        let d_opt = st.codex_readers.with_conn_blocking(&st.codex_db, |db| {
            let mut d = query_spell_detail(db, &fl, spell_id)?;
            if viewer.is_some() {
                populate_viewer_votes(db, &mut d.comments, viewer);
            }
            Some(d)
        });
        (viewer, d_opt)
    })
    .await
    .unwrap_or((None, None));

    if let Some(detail) = existing {
        if detail.icon.is_empty() && !(flavor == "forever" && spell_id >= 50_000) {
            let st_bg = Arc::clone(&state);
            let fl_bg = flavor.clone();
            tokio::spawn(async move {
                let _ = hydrate_single_spell_into_codex(&st_bg, &fl_bg, spell_id).await;
                invalidate_codex_entity(&fl_bg, "spell", spell_id);
            });
        }
        let val = serde_json::to_value(detail).unwrap();
        if viewer_uid.is_none() {
            codex_detail_cache().insert(cache_key, val.clone());
        }
        return (
            StatusCode::OK,
            [(
                axum::http::header::CACHE_CONTROL,
                codex_detail_cache_header(viewer_uid.is_some()),
            )],
            Json(val),
        )
            .into_response();
    }

    let _ = hydrate_single_spell_into_codex(&state, &flavor, spell_id).await;

    let st2 = Arc::clone(&state);
    let fl2 = flavor.clone();
    let hydrated = tokio::task::spawn_blocking(move || {
        st2.codex_readers.with_conn_blocking(&st2.codex_db, |db| {
            let mut d = query_spell_detail(db, &fl2, spell_id)?;
            if viewer_uid.is_some() {
                populate_viewer_votes(db, &mut d.comments, viewer_uid);
            }
            Some(d)
        })
    })
    .await
    .unwrap_or(None);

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

pub async fn list_codex_comments(
    State(state): State<Arc<AppState>>,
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
    let viewer_uid = {
        let auth_db = state.db.lock().expect("auth db mutex poisoned");
        packs_auth::authenticate_headers(&auth_db, &headers).map(|u| u.id)
    };
    let flavor = sanitize_part(&q.flavor, 24);
    let db = state.codex_db.lock().expect("codex_db mutex poisoned");
    let comments = query_entity_comments_for_viewer(&db, &flavor, kind, q.id, viewer_uid);
    (StatusCode::OK, Json(serde_json::json!({ "comments": comments }))).into_response()
}

pub async fn post_codex_comment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<PostCodexCommentRequest>,
) -> impl IntoResponse {
    let user = {
        let auth_db = state.db.lock().expect("auth db mutex poisoned");
        packs_auth::authenticate_headers(&auth_db, &headers)
    };
    let Some(user) = user else {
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
    let db = state.codex_db.lock().expect("codex_db mutex poisoned");

    if let Some(pid) = req.parent_id {
        let parent_exists: bool = db
            .query_row(
                "SELECT COUNT(*) > 0 FROM codex_comments
                 WHERE id = ?1 AND flavor = ?2 AND entity_kind = ?3 AND entity_id = ?4",
                params![pid, flavor, kind, req.id],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !parent_exists {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Parent comment thread not found on this Codex entry." })),
            )
                .into_response();
        }
    }

    if let Err(e) = db.execute(
        "INSERT INTO codex_comments (
            flavor, entity_kind, entity_id, parent_id, author_user_id,
            author_battletag, body, patch_tag, updated_at, is_deleted, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, 0, ?9)",
        params![
            flavor,
            kind,
            req.id,
            req.parent_id,
            user.id,
            handle,
            body,
            patch_tag,
            now
        ],
    ) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed saving comment: {}", e) })),
        )
            .into_response();
    }
    let id = db.last_insert_rowid();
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
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(comment_id): AxumPath<i64>,
    Json(req): Json<EditCodexCommentRequest>,
) -> impl IntoResponse {
    let user = {
        let auth_db = state.db.lock().expect("auth db mutex poisoned");
        packs_auth::authenticate_headers(&auth_db, &headers)
    };
    let Some(user) = user else {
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
    let db = state.codex_db.lock().expect("codex_db mutex poisoned");
    let changed = db
        .execute(
            "UPDATE codex_comments
             SET body = ?1, updated_at = ?2
             WHERE id = ?3 AND author_user_id = ?4 AND COALESCE(is_deleted, 0) = 0",
            params![body, now, comment_id, user.id],
        )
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
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(comment_id): AxumPath<i64>,
    Json(req): Json<VoteCodexCommentRequest>,
) -> impl IntoResponse {
    let user = {
        let auth_db = state.db.lock().expect("auth db mutex poisoned");
        packs_auth::authenticate_headers(&auth_db, &headers)
    };
    let Some(user) = user else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to vote on Codex comments." })),
        )
            .into_response();
    };
    let desired = req.vote.clamp(-1, 1);
    let now = now_secs() as i64;
    let db = state.codex_db.lock().expect("codex_db mutex poisoned");

    let exists = crate::db::codex_repo::comment_exists_active(&db, comment_id);
    if !exists {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Comment not found." })),
        )
            .into_response();
    }

    let current_vote: i64 = db
        .query_row(
            "SELECT vote FROM codex_comment_votes WHERE comment_id = ?1 AND user_id = ?2",
            params![comment_id, user.id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let effective_vote = if desired == 0 || desired == current_vote {
        let _ = crate::db::codex_repo::delete_comment_vote(&db, comment_id, user.id);
        0
    } else {
        let _ = db.execute(
            "INSERT INTO codex_comment_votes (comment_id, user_id, vote, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(comment_id, user_id) DO UPDATE SET vote = excluded.vote, created_at = excluded.created_at",
            params![comment_id, user.id, desired, now],
        );
        desired
    };

    let score: i64 = db
        .query_row(
            "SELECT COALESCE(SUM(vote), 0) FROM codex_comment_votes WHERE comment_id = ?1",
            params![comment_id],
            |r| r.get(0),
        )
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
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(comment_id): AxumPath<i64>,
) -> impl IntoResponse {
    let user = {
        let auth_db = state.db.lock().expect("auth db mutex poisoned");
        packs_auth::authenticate_headers(&auth_db, &headers)
    };
    let Some(user) = user else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Authentication required" })),
        )
            .into_response();
    };

    let now = now_secs() as i64;
    let db = state.codex_db.lock().expect("codex_db mutex poisoned");
    let has_replies = crate::db::codex_repo::comment_has_replies(&db, comment_id);

    if has_replies {
        let changed = db
            .execute(
                "UPDATE codex_comments
                 SET is_deleted = 1, body = '[deleted]', author_battletag = '[deleted]', updated_at = ?3
                 WHERE id = ?1 AND author_user_id = ?2",
                params![comment_id, user.id, now],
            )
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

    let changed = db
        .execute(
            "DELETE FROM codex_comments WHERE id = ?1 AND author_user_id = ?2",
            params![comment_id, user.id],
        )
        .unwrap_or(0);
    if changed == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Comment not found or not owned by you" })),
        )
            .into_response();
    }
    let _ = crate::db::codex_repo::delete_comment_votes_for_comment(&db, comment_id);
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
    let authed = {
        let auth_db = state.db.lock().expect("auth db mutex poisoned");
        packs_auth::authenticate_headers(&auth_db, &headers)
    };
    let Some(authed) = authed else {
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

    {
        let codex_db = state.codex_db.lock().expect("codex_db mutex poisoned");
        if has_codex_contribution_hash(&codex_db, &flavor, &authed.battletag, &batch_sha) {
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
    }

    let archive_rel = archive_codex_batch_gz(&state.codex_batches_dir, &flavor, ts, &json_bytes)
        .unwrap_or_default();

    let mut codex_db = state.codex_db.lock().expect("codex_db mutex poisoned");
    match ingest_codex_payload_with_hash(
        &mut codex_db,
        &payload,
        &authed.battletag,
        &archive_rel,
        &batch_sha,
        ts as i64,
    ) {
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
    State(state): State<Arc<AppState>>,
    Query(q): Query<MissingMarketItemsQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let max_out = q.limit.unwrap_or(15_000).clamp(1, 25_000);

    let market_ids: Vec<i64> = {
        let db = state.db.lock().expect("market db mutex poisoned");
        db.prepare(
            "SELECT item_id
             FROM candles
             WHERE flavor = ?1 AND item_id > 0
             GROUP BY item_id
             ORDER BY MAX(last_seen_ts) DESC
             LIMIT 30000",
        )
        .ok()
        .and_then(|mut st| {
            st.query_map(params![flavor], |r| r.get::<_, i64>(0))
                .ok()
                .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default()
    };

    let verified_ids: std::collections::HashSet<i64> = {
        let codex = state.codex_db.lock().expect("codex_db mutex poisoned");
        codex
            .prepare(
                "SELECT item_id
                 FROM codex_items
                 WHERE flavor = ?1
                   AND crowdsourced = 1
                   AND name != ''
                   AND tooltip_json != ''
                   AND tooltip_json != '[]'",
            )
            .ok()
            .and_then(|mut st| {
                st.query_map(params![flavor], |r| r.get::<_, i64>(0))
                    .ok()
                    .map(|rows| rows.flatten().collect())
            })
            .unwrap_or_default()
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
    State(state): State<Arc<AppState>>,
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

    let out: HashMap<String, CodexItemBrief> = HashMap::new();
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

    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let out = tokio::task::spawn_blocking(move || {
        let mut map: HashMap<String, CodexItemBrief> = HashMap::new();
        st.codex_readers.with_conn_blocking(&st.codex_db, |codex| {
            if let Ok(mut stmt) = codex.prepare_cached(
                "SELECT item_id, name, quality, item_level, req_level, type_label, subtype_label, icon, crowdsourced
                 FROM codex_items
                 WHERE flavor = ?1 AND item_id = ?2",
            ) {
                for id in parsed_ids {
                    if let Ok(Some(brief)) = stmt
                        .query_row(params![fl, id], |r| {
                            let raw_icon: String = r.get(7)?;
                            Ok(CodexItemBrief {
                                id: r.get(0)?,
                                name: r.get(1)?,
                                quality: r.get(2)?,
                                item_level: r.get(3)?,
                                req_level: r.get(4)?,
                                type_label: r.get(5)?,
                                subtype_label: r.get(6)?,
                                icon: normalize_wow_icon_slug(&raw_icon),
                                crowdsourced: r.get::<_, i64>(8).unwrap_or(0) != 0,
                            })
                        })
                        .optional()
                    {
                        map.insert(id.to_string(), brief);
                    }
                }
            }
        });
        map
    })
    .await
    .unwrap_or_default();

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
    let clean: String = s
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(64)
        .collect();
    clean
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

/// Batch O(N) lookup of Codex item metadata for `/api/v1/market` enrichment.
/// Prefers exact `flavor` rows, falling back to any other flavor in `codex_items`
/// when an item ID shares classic/cross-flavor item identity.
pub fn lookup_codex_market_metas(
    codex_conn: &Connection,
    flavor: &str,
) -> HashMap<u32, CodexMarketItemMeta> {
    let mut out: HashMap<u32, CodexMarketItemMeta> = HashMap::new();
    if let Ok(mut stmt) = codex_conn.prepare(
        "SELECT flavor, item_id, name, quality, icon, item_level, req_level,
                type_label, subtype_label, equip_loc, sell_copper
         FROM codex_items
         WHERE item_id > 0
         ORDER BY CASE WHEN flavor = ?1 THEN 0 ELSE 1 END DESC",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor], |r| {
            let fl: String = r.get(0)?;
            let iid: i64 = r.get(1)?;
            let raw_icon: String = r.get(4)?;
            Ok((
                fl,
                iid,
                CodexMarketItemMeta {
                    name: r.get(2)?,
                    quality: r.get(3)?,
                    icon: normalize_wow_icon_slug(&raw_icon),
                    item_level: r.get(5)?,
                    req_level: r.get(6)?,
                    type_label: r.get(7)?,
                    subtype_label: r.get(8)?,
                    equip_loc: r.get(9)?,
                    sell_copper: r.get(10)?,
                },
            ))
        }) {
            for (fl, iid, meta) in rows.flatten() {
                if let Ok(id_u32) = u32::try_from(iid) {
                    // Prevent custom Forever IDs (>= 50_000) from leaking into non-forever flavors
                    if fl == "forever" && flavor != "forever" && id_u32 >= 50_000 {
                        continue;
                    }
                    out.insert(id_u32, meta);
                }
            }
        }
    }
    out
}

/// Batch lookup of latest AH buyout price in copper for a slice of item IDs.
pub fn lookup_latest_market_prices(
    market_conn: &Connection,
    flavor: &str,
    item_ids: &[i64],
) -> HashMap<i64, i64> {
    let mut out = HashMap::new();
    if item_ids.is_empty() {
        return out;
    }
    let all_fl = (flavor.is_empty() || flavor == "all") as i64;
    if let Ok(mut stmt) = market_conn.prepare_cached(
        "SELECT close_copper FROM candles
         WHERE (?1 = 1 OR flavor = ?2) AND item_id = ?3
         ORDER BY last_seen_ts DESC, day DESC
         LIMIT 1",
    ) {
        for &iid in item_ids.iter().take(150) {
            if iid <= 0 || out.contains_key(&iid) {
                continue;
            }
            if let Ok(c) = stmt.query_row(params![all_fl, flavor, iid], |r| r.get::<_, i64>(0)) {
                if c > 0 {
                    out.insert(iid, c);
                }
            }
        }
    }
    out
}

fn query_codex_item_market_summary(
    mconn: &Connection,
    flavor: &str,
    item_id: i64,
) -> Option<CodexMarketPriceSummary> {
    let primary: (String, String, String, i64, i64, i64, String, Option<i64>) = mconn
        .query_row(
            "SELECT region, ruleset, realm, close_copper, low_copper, high_copper, day, volume_qty
             FROM candles
             WHERE flavor = ?1 AND item_id = ?2
             ORDER BY last_seen_ts DESC, day DESC
             LIMIT 1",
            params![flavor, item_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                ))
            },
        )
        .ok()?;

    let mut candles: Vec<(String, u64, u64, u64)> = Vec::new();
    if let Ok(mut stmt) = mconn.prepare(
        "SELECT day, low_copper, high_copper, close_copper
         FROM candles
         WHERE flavor = ?1 AND region = ?2 AND ruleset = ?3 AND realm = ?4 AND item_id = ?5
         ORDER BY day DESC
         LIMIT 30",
    ) {
        if let Ok(rows) = stmt.query_map(
            params![flavor, &primary.0, &primary.1, &primary.2, item_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?.max(0) as u64,
                    r.get::<_, i64>(2)?.max(0) as u64,
                    r.get::<_, i64>(3)?.max(0) as u64,
                ))
            },
        ) {
            candles = rows.flatten().collect();
            candles.reverse();
        }
    }

    let (min_30d, max_30d) = if !candles.is_empty() {
        let lo = candles.iter().map(|c| c.1).min().unwrap_or(primary.4 as u64) as i64;
        let hi = candles.iter().map(|c| c.2).max().unwrap_or(primary.5 as u64) as i64;
        (lo, hi)
    } else {
        (primary.4, primary.5)
    };

    let mut realms: Vec<CodexRealmPriceRow> = Vec::new();
    if let Ok(mut stmt) = mconn.prepare(
        "SELECT c.realm, c.ruleset, c.close_copper, c.low_copper, c.high_copper, c.day, c.volume_qty
         FROM candles c
         INNER JOIN (
             SELECT region, ruleset, realm, MAX(day) AS max_day
             FROM candles
             WHERE flavor = ?1 AND item_id = ?2
             GROUP BY region, ruleset, realm
         ) latest
           ON c.region = latest.region
          AND c.ruleset = latest.ruleset
          AND c.realm = latest.realm
          AND c.day = latest.max_day
         WHERE c.flavor = ?1 AND c.item_id = ?2
         ORDER BY c.last_seen_ts DESC
         LIMIT 16",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, item_id], |r| {
            Ok(CodexRealmPriceRow {
                realm: r.get(0)?,
                ruleset: r.get(1)?,
                latest_copper: r.get(2)?,
                low_copper: r.get(3)?,
                high_copper: r.get(4)?,
                day: r.get(5)?,
                qty: r.get(6)?,
            })
        }) {
            realms = rows.flatten().collect();
        }
    }

    Some(CodexMarketPriceSummary {
        realm: primary.2,
        latest_copper: primary.3,
        low_copper: min_30d,
        high_copper: max_30d,
        day: primary.6,
        qty: primary.7,
        candles,
        realms,
    })
}

pub fn query_zone_overview(conn: &Connection, flavor: &str, raw_zone: &str) -> CodexZoneOverview {
    let zone_trim = raw_zone.trim();
    let all_fl = (flavor.is_empty() || flavor == "all") as i64;

    // Resolve canonical casing from DB if present
    let canonical_zone: String = conn
        .query_row(
            "SELECT zone_name FROM (
                SELECT zone_name FROM codex_npcs WHERE (?1 = 1 OR flavor = ?2) AND LOWER(zone_name) = LOWER(?3)
                UNION
                SELECT zone_name FROM codex_quests WHERE (?1 = 1 OR flavor = ?2) AND LOWER(zone_name) = LOWER(?3)
                UNION
                SELECT zone_name FROM codex_objects WHERE (?1 = 1 OR flavor = ?2) AND LOWER(zone_name) = LOWER(?3)
             ) LIMIT 1",
            params![all_fl, flavor, zone_trim],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| zone_trim.to_string());

    let mut quest_giver_npcs = std::collections::HashSet::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT DISTINCT npc_id FROM codex_quest_npcs WHERE (?1 = 1 OR flavor = ?2)",
    ) {
        if let Ok(rows) = stmt.query_map(params![all_fl, flavor], |r| r.get::<_, i64>(0)) {
            quest_giver_npcs.extend(rows.flatten());
        }
    }

    let mut vendor_npcs = std::collections::HashSet::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT DISTINCT npc_id FROM codex_vendor_items WHERE (?1 = 1 OR flavor = ?2)",
    ) {
        if let Ok(rows) = stmt.query_map(params![all_fl, flavor], |r| r.get::<_, i64>(0)) {
            vendor_npcs.extend(rows.flatten());
        }
    }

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
    let mut npc_meta_map: HashMap<i64, (String, String, i64, String, i64, i64)> = HashMap::new();

    if let Ok(mut stmt) = conn.prepare(
        "SELECT npc_id, name, sub_name, zone_name, min_level, max_level, rank, faction, x, y
         FROM codex_npcs
         WHERE (?1 = 1 OR flavor = ?2) AND LOWER(zone_name) = LOWER(?3)
         ORDER BY rank DESC, kill_samples DESC, max_level DESC
         LIMIT 120",
    ) {
        if let Ok(rows) = stmt.query_map(params![all_fl, flavor, &canonical_zone], |r| {
            let fac: String = r.get(7)?;
            Ok(CodexNpcRef {
                id: r.get(0)?,
                name: r.get(1)?,
                sub_name: r.get(2)?,
                zone_name: r.get(3)?,
                min_level: r.get(4)?,
                max_level: r.get(5)?,
                rank: r.get(6)?,
                faction: npc_faction_label(&fac),
                x: r.get(8)?,
                y: r.get(9)?,
            })
        }) {
            for n in rows.flatten() {
                update_bounds(n.min_level, n.max_level);
                npc_meta_map.insert(
                    n.id,
                    (
                        n.name.clone(),
                        n.sub_name.clone(),
                        n.rank,
                        n.faction.clone(),
                        n.min_level,
                        n.max_level,
                    ),
                );
                npcs.push(n);
            }
        }
    }

    // Gather multi-spawn NPC pins in this zone
    let mut pinned_npc_ids = std::collections::HashSet::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT s.npc_id, COALESCE(n.name, 'NPC #' || s.npc_id), COALESCE(n.sub_name, ''),
                COALESCE(n.rank, 0), COALESCE(n.faction, ''), COALESCE(n.min_level, 0),
                COALESCE(n.max_level, 0), s.x, s.y, s.seen_count
         FROM codex_npc_spawns s
         LEFT JOIN codex_npcs n ON n.flavor = s.flavor AND n.npc_id = s.npc_id
         WHERE (?1 = 1 OR s.flavor = ?2) AND LOWER(s.zone_name) = LOWER(?3) AND s.x > 0 AND s.y > 0
         ORDER BY COALESCE(n.rank, 0) DESC, s.seen_count DESC
         LIMIT 180",
    ) {
        if let Ok(rows) = stmt.query_map(params![all_fl, flavor, &canonical_zone], |r| {
            let nid: i64 = r.get(0)?;
            let rank: i64 = r.get(3)?;
            let fac: String = r.get(4)?;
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
            Ok(CodexZoneMapPin {
                kind: "npc".to_string(),
                id: nid,
                name: r.get(1)?,
                sub_name: r.get(2)?,
                category: cat.to_string(),
                rank,
                faction: npc_faction_label(&fac),
                min_level: r.get(5)?,
                max_level: r.get(6)?,
                x: r.get(7)?,
                y: r.get(8)?,
                seen_count: r.get(9)?,
            })
        }) {
            for p in rows.flatten() {
                pinned_npc_ids.insert(p.id);
                pins.push(p);
            }
        }
    }

    // Fallback to primary (x, y) on codex_npcs if no spawn-cell rows exist yet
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
    let _ = npc_meta_map;

    let mut objects: Vec<CodexObjectRef> = Vec::new();
    let mut pinned_obj_ids = std::collections::HashSet::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT object_id, name, object_type, zone_name, x, y
         FROM codex_objects
         WHERE (?1 = 1 OR flavor = ?2) AND LOWER(zone_name) = LOWER(?3)
         ORDER BY open_samples DESC
         LIMIT 80",
    ) {
        if let Ok(rows) = stmt.query_map(params![all_fl, flavor, &canonical_zone], |r| {
            Ok(CodexObjectRef {
                id: r.get(0)?,
                name: r.get(1)?,
                object_type: r.get(2)?,
                zone_name: r.get(3)?,
                x: r.get(4)?,
                y: r.get(5)?,
            })
        }) {
            objects = rows.flatten().collect();
        }
    }

    if let Ok(mut stmt) = conn.prepare(
        "SELECT s.object_id, COALESCE(o.name, 'Object #' || s.object_id), COALESCE(o.object_type, 'object'),
                s.x, s.y, s.seen_count
         FROM codex_object_spawns s
         LEFT JOIN codex_objects o ON o.flavor = s.flavor AND o.object_id = s.object_id
         WHERE (?1 = 1 OR s.flavor = ?2) AND LOWER(s.zone_name) = LOWER(?3) AND s.x > 0 AND s.y > 0
         ORDER BY s.seen_count DESC
         LIMIT 100",
    ) {
        if let Ok(rows) = stmt.query_map(params![all_fl, flavor, &canonical_zone], |r| {
            Ok(CodexZoneMapPin {
                kind: "object".to_string(),
                id: r.get(0)?,
                name: r.get(1)?,
                sub_name: r.get(2)?,
                category: "object".to_string(),
                rank: 0,
                faction: String::new(),
                min_level: 0,
                max_level: 0,
                x: r.get(3)?,
                y: r.get(4)?,
                seen_count: r.get(5)?,
            })
        }) {
            for p in rows.flatten() {
                pinned_obj_ids.insert(p.id);
                pins.push(p);
            }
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
    if let Ok(mut stmt) = conn.prepare(
        "SELECT quest_id, name, req_level, quest_level, zone_name, races, faction
         FROM codex_quests
         WHERE (?1 = 1 OR flavor = ?2) AND LOWER(zone_name) = LOWER(?3)
         ORDER BY quest_level ASC, req_level ASC
         LIMIT 120",
    ) {
        if let Ok(rows) = stmt.query_map(params![all_fl, flavor, &canonical_zone], |r| {
            let races: f64 = r.get(5)?;
            let fac: String = r.get(6)?;
            Ok(CodexQuestRef {
                id: r.get(0)?,
                name: r.get(1)?,
                req_level: r.get(2)?,
                quest_level: r.get(3)?,
                zone_name: r.get(4)?,
                faction: quest_faction_from_races_or_str(races, &fac),
            })
        }) {
            for q in rows.flatten() {
                update_bounds(q.req_level, q.quest_level);
                quests.push(q);
            }
        }
    }

    // Notable drops observed in this zone
    let mut notable_drops: Vec<CodexItemRef> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT DISTINCT i.item_id, i.name, i.quality, i.item_level, i.req_level,
                         i.type_label, i.subtype_label, i.icon
         FROM codex_npc_drops d
         INNER JOIN codex_npcs n ON n.flavor = d.flavor AND n.npc_id = d.npc_id
         INNER JOIN codex_items i ON i.flavor = d.flavor AND i.item_id = d.item_id
         WHERE (?1 = 1 OR d.flavor = ?2) AND LOWER(n.zone_name) = LOWER(?3)
         ORDER BY i.quality DESC, i.item_level DESC, d.drop_count DESC
         LIMIT 24",
    ) {
        if let Ok(rows) = stmt.query_map(params![all_fl, flavor, &canonical_zone], |r| {
            let raw_icon: String = r.get(7)?;
            Ok(CodexItemRef {
                id: r.get(0)?,
                name: r.get(1)?,
                quality: r.get(2)?,
                item_level: r.get(3)?,
                req_level: r.get(4)?,
                type_label: r.get(5)?,
                subtype_label: r.get(6)?,
                icon: normalize_wow_icon_slug(&raw_icon),
            })
        }) {
            notable_drops = rows.flatten().collect();
        }
    }

    let comments_flavor = if flavor.is_empty() || flavor == "all" {
        "forever"
    } else {
        flavor
    };
    let comments = query_entity_comments(
        conn,
        comments_flavor,
        "zone",
        hash_zone_entity_id(&canonical_zone),
    );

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
    // Strip whtt-sellprice div first because sell_copper is rendered in a dedicated row
    let mut working = html.to_string();
    if let Some(sp_idx) = working.find("<div class=\"whtt-sellprice\">") {
        if let Some(end_div) = working[sp_idx..].find("</div>") {
            working.replace_range(sp_idx..sp_idx + end_div + 6, "");
        }
    }

    // Preserve two-column <td>Left</td><th>Right</th> pairs with 3-space separator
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
        // Collapse excessive spaces inside left or right column while preserving `   ` column split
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
                && (cl.contains("sec cast") || cl == "instant" || cl == "instant cast" || cl == "channeled")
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

async fn get_or_refresh_bnet_data_token(http: &reqwest::Client) -> Option<String> {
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
    let ttl = val.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(3600);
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
    let req_level = v.get("required_level").and_then(|x| x.as_i64()).unwrap_or(0);
    let item_class = v.pointer("/item_class/id").and_then(|x| x.as_i64()).unwrap_or(0);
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
                            if let Some(fdid) = asset.get("file_data_id").and_then(|f| f.as_i64())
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
    // Primary authoritative source: Official Blizzard Battle.net Game Data API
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

fn upsert_hydrated_items_batch(
    conn: &mut Connection,
    flavor: &str,
    items: &[HydratedTooltipItem],
    now: i64,
) {
    if items.is_empty() {
        return;
    }
    let Ok(tx) = conn.transaction() else { return };
    for it in items {
        let lower = it.name.to_lowercase();
        let tt_json = serde_json::to_string(&it.tooltip_lines).unwrap_or_else(|_| "[]".into());
        let tt_lower = it.tooltip_lines.join(" \n ").to_lowercase();
        let _ = tx.execute(
            "INSERT INTO codex_items (
                flavor, item_id, name, name_lower, quality, item_level, req_level,
                item_class, item_subclass, type_label, subtype_label, equip_loc,
                icon, sell_copper, start_quest_id, tooltip_json, tooltip_lower,
                crowdsourced, sample_count, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 0, ?15, ?16, 0, 1, ?17)
             ON CONFLICT(flavor, item_id) DO UPDATE SET
                name = CASE WHEN codex_items.crowdsourced = 0 THEN excluded.name ELSE codex_items.name END,
                name_lower = CASE WHEN codex_items.crowdsourced = 0 THEN excluded.name_lower ELSE codex_items.name_lower END,
                quality = CASE WHEN codex_items.crowdsourced = 0 AND excluded.quality > 0 THEN excluded.quality ELSE codex_items.quality END,
                item_level = CASE WHEN codex_items.item_level = 0 THEN excluded.item_level ELSE codex_items.item_level END,
                req_level = CASE WHEN codex_items.req_level = 0 THEN excluded.req_level ELSE codex_items.req_level END,
                item_class = CASE WHEN codex_items.item_class = 0 THEN excluded.item_class ELSE codex_items.item_class END,
                item_subclass = CASE WHEN codex_items.item_subclass = 0 THEN excluded.item_subclass ELSE codex_items.item_subclass END,
                type_label = CASE WHEN codex_items.type_label = '' THEN excluded.type_label ELSE codex_items.type_label END,
                subtype_label = CASE WHEN codex_items.subtype_label = '' THEN excluded.subtype_label ELSE codex_items.subtype_label END,
                equip_loc = CASE WHEN codex_items.equip_loc = '' THEN excluded.equip_loc ELSE codex_items.equip_loc END,
                icon = CASE WHEN codex_items.icon = '' OR NOT (codex_items.icon GLOB '*[a-zA-Z_]*') THEN excluded.icon ELSE codex_items.icon END,
                sell_copper = CASE WHEN codex_items.sell_copper = 0 THEN excluded.sell_copper ELSE codex_items.sell_copper END,
                tooltip_json = CASE WHEN codex_items.tooltip_json = '[]' OR codex_items.tooltip_json = '' THEN excluded.tooltip_json ELSE codex_items.tooltip_json END,
                tooltip_lower = CASE WHEN codex_items.tooltip_lower = '' THEN excluded.tooltip_lower ELSE codex_items.tooltip_lower END,
                updated_at = excluded.updated_at",
            params![
                flavor,
                it.id,
                it.name,
                lower,
                it.quality,
                it.item_level,
                it.req_level,
                it.item_class,
                it.item_subclass,
                it.type_label,
                it.subtype_label,
                it.equip_loc,
                it.icon,
                it.sell_copper,
                tt_json,
                tt_lower,
                now
            ],
        );
    }
    let _ = tx.commit();
}

async fn hydrate_single_item_into_codex(
    state: &Arc<AppState>,
    flavor: &str,
    item_id: i64,
) -> Option<()> {
    let parsed = fetch_upstream_item_tooltip(&state.http, flavor, item_id).await?;
    let mut codex_db = state.codex_db.lock().expect("codex_db mutex poisoned");
    upsert_hydrated_items_batch(&mut codex_db, flavor, &[parsed], now_secs() as i64);
    Some(())
}

async fn hydrate_single_spell_into_codex(
    state: &Arc<AppState>,
    flavor: &str,
    spell_id: i64,
) -> Option<()> {
    let sp = fetch_upstream_spell_tooltip(&state.http, flavor, spell_id).await?;
    let codex_db = state.codex_db.lock().expect("codex_db mutex poisoned");
    let lower = sp.name.to_lowercase();
    let tt_json = serde_json::to_string(&sp.tooltip_lines).unwrap_or_else(|_| "[]".into());
    let tt_lower = sp.tooltip_lines.join(" \n ").to_lowercase();
    let _ = codex_db.execute(
        "INSERT INTO codex_spells (
            flavor, spell_id, name, name_lower, rank_text, school, icon,
            cast_time_text, range_text, cost_text, cooldown_text, req_level,
            class_name, tooltip_json, tooltip_lower, sample_count, updated_at
         ) VALUES (?1, ?2, ?3, ?4, '', '', ?5, ?6, ?7, ?8, ?9, ?10, '', ?11, ?12, 1, ?13)
         ON CONFLICT(flavor, spell_id) DO UPDATE SET
            icon = CASE WHEN codex_spells.icon = '' OR NOT (codex_spells.icon GLOB '*[a-zA-Z_]*') THEN excluded.icon ELSE codex_spells.icon END,
            cast_time_text = CASE WHEN codex_spells.cast_time_text = '' THEN excluded.cast_time_text ELSE codex_spells.cast_time_text END,
            range_text = CASE WHEN codex_spells.range_text = '' THEN excluded.range_text ELSE codex_spells.range_text END,
            cost_text = CASE WHEN codex_spells.cost_text = '' THEN excluded.cost_text ELSE codex_spells.cost_text END,
            cooldown_text = CASE WHEN codex_spells.cooldown_text = '' THEN excluded.cooldown_text ELSE codex_spells.cooldown_text END,
            tooltip_json = CASE WHEN codex_spells.tooltip_json = '[]' OR codex_spells.tooltip_json = '' THEN excluded.tooltip_json ELSE codex_spells.tooltip_json END,
            tooltip_lower = CASE WHEN codex_spells.tooltip_lower = '' THEN excluded.tooltip_lower ELSE codex_spells.tooltip_lower END",
        params![
            flavor,
            sp.id,
            sp.name,
            lower,
            sp.icon,
            sp.cast_time_text,
            sp.range_text,
            sp.cost_text,
            sp.cooldown_text,
            sp.req_level,
            tt_json,
            tt_lower,
            now_secs() as i64
        ],
    );
    Some(())
}

fn collect_unhydrated_market_and_codex_items(
    market_conn: &Connection,
    codex_conn: &Connection,
    failed_cache: &std::collections::HashSet<(String, i64)>,
    batch_limit: usize,
) -> Vec<(String, i64)> {
    // 1. Snapshot already-hydrated (flavor, item_id) pairs in codex_items
    let mut existing: std::collections::HashSet<(String, i64)> = std::collections::HashSet::new();
    if let Ok(mut stmt) = codex_conn.prepare(
        "SELECT flavor, item_id FROM codex_items WHERE icon != '' AND (icon GLOB '*[a-zA-Z_]*')",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
            existing.extend(rows.flatten());
        }
    }

    let mut missing: Vec<(String, i64)> = Vec::new();
    let mut queued: std::collections::HashSet<(String, i64)> = std::collections::HashSet::new();

    let mut try_push = |fl: String, iid: i64| -> bool {
        if iid <= 0 || (fl == "forever" && iid >= 50_000) {
            return missing.len() >= batch_limit;
        }
        let key = (fl, iid);
        if !existing.contains(&key) && !failed_cache.contains(&key) && queued.insert(key.clone()) {
            missing.push(key);
        }
        missing.len() >= batch_limit
    };

    // 2. Priority 1: Market `candles` items (ordered by highest recent scan activity)
    if let Ok(mut stmt) = market_conn.prepare(
        "SELECT flavor, item_id FROM candles
         GROUP BY flavor, item_id
         ORDER BY COUNT(*) DESC, MAX(last_seen_ts) DESC",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
            for (fl, iid) in rows.flatten() {
                if try_push(fl, iid) {
                    return missing;
                }
            }
        }
    }

    // 3. Priority 2: Referenced NPC drops, object drops, vendor items, and quest rewards
    for sql in [
        "SELECT DISTINCT flavor, item_id FROM codex_npc_drops",
        "SELECT DISTINCT flavor, item_id FROM codex_vendor_items",
        "SELECT DISTINCT flavor, item_id FROM codex_quest_items",
        "SELECT DISTINCT flavor, item_id FROM codex_object_drops",
        "SELECT flavor, item_id FROM codex_items WHERE icon = ''",
    ] {
        if let Ok(mut stmt) = codex_conn.prepare(sql) {
            if let Ok(rows) =
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            {
                for (fl, iid) in rows.flatten() {
                    if try_push(fl, iid) {
                        return missing;
                    }
                }
            }
        }
    }

    missing
}

/// Supervised background worker that bridges Market <-> Codex so every Auction House item
/// and drop reference gets hydrated with full name, quality, WoW icon slug, stats, and tooltip lines.
///
/// Runs all SQLite scans/writes inside `spawn_blocking` with a cached queue and gentle pacing
/// so it never starves HTTP request handlers or pegs small single-vCPU instances.
pub fn spawn_market_codex_bridge_worker(state: Arc<AppState>) {
    if std::env::var("LITEFORGE_CODEX_BRIDGE")
        .map(|v| v.trim() == "0" || v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
    {
        return;
    }
    tokio::spawn(async move {
        let mut failed_cache: std::collections::HashSet<(String, i64)> =
            std::collections::HashSet::new();
        let mut pending_queue: std::collections::VecDeque<(String, i64)> =
            std::collections::VecDeque::new();
        let mut last_scan_at = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_secs(600))
            .unwrap_or_else(std::time::Instant::now);

        tokio::time::sleep(std::time::Duration::from_secs(15)).await;

        loop {
            let wake_requested = BRIDGE_WAKE_FLAG.swap(false, Ordering::Relaxed);
            if pending_queue.is_empty()
                && (wake_requested || last_scan_at.elapsed() >= std::time::Duration::from_secs(600))
            {
                let st = Arc::clone(&state);
                let failed_snapshot = failed_cache.clone();
                let scanned = tokio::task::spawn_blocking(move || {
                    let market_db = st.db.lock().expect("market db mutex poisoned");
                    let codex_db = st.codex_db.lock().expect("codex_db mutex poisoned");
                    collect_unhydrated_market_and_codex_items(
                        &market_db,
                        &codex_db,
                        &failed_snapshot,
                        128,
                    )
                })
                .await
                .unwrap_or_default();
                last_scan_at = std::time::Instant::now();
                pending_queue.extend(scanned);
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
                let st = Arc::clone(&state);
                let now = now_secs() as i64;
                let _ = tokio::task::spawn_blocking(move || {
                    let mut codex_db = st.codex_db.lock().expect("codex_db mutex poisoned");
                    for (fl, items) in &by_flavor {
                        upsert_hydrated_items_batch(&mut codex_db, fl, items, now);
                    }
                })
                .await;
            }

            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persistent_codex_starts_clean_without_hardcoded_seed_and_indexes_all_entities() {
        let mut codex_conn = Connection::open_in_memory().unwrap();
        init_codex_tables(&mut codex_conn).unwrap();

        // Zero hardcoded rows on init — 100% dynamic persistent server storage
        let initial_items: i64 = codex_conn
            .query_row("SELECT COUNT(*) FROM codex_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(initial_items, 0);

        let mut npc_drops = HashMap::new();
        npc_drops.insert("999001".to_string(), 3);
        let mut chest_drops = HashMap::new();
        chest_drops.insert("999001".to_string(), 1);

        let batch = CodexIngestPayload {
            flavor: "forever".into(),
            realm: Some("Forever".into()),
            contributor: Some("Jarrod#1234".into()),
            batch_sha256: None,
            patch_tag: None,
            recipes: vec![],
            items: vec![CodexIngestItem {
                id: 999_001,
                name: "Blade of Eternal Ember".into(),
                quality: Some(4),
                ilvl: Some(68),
                rlvl: Some(60),
                item_class: Some(2),
                item_subclass: Some(7),
                type_label: Some("Weapon".into()),
                subtype_label: Some("One-Handed Sword".into()),
                equip_loc: Some("INVTYPE_WEAPON".into()),
                sell_copper: Some(85_400),
                tooltip_lines: vec![
                    "Binds when picked up".into(),
                    "Unique".into(),
                    "98 - 183 Damage   Speed 2.60".into(),
                    "+14 Stamina".into(),
                    "Equip: Improves your chance to hit with spells by 2%.".into(),
                ],
                ..Default::default()
            }],
            quests: vec![CodexIngestQuest {
                id: 93_269,
                name: "Top of the Post".into(),
                quest_level: Some(59),
                req_level: Some(57),
                zone: Some("Mount Hyjal".into()),
                objectives: Some("Slay Lord Emberwing atop Nordrassil.".into()),
                description: Some("Ascend the ridge and claim the ember.".into()),
                xp_reward: Some(8_450),
                money_copper: Some(21_000),
                start_npc_id: Some(999_500),
                end_npc_id: Some(999_500),
                reward_items: vec![999_001],
                ..Default::default()
            }],
            npcs: vec![CodexIngestNpc {
                id: 999_500,
                name: "Lord Emberwing".into(),
                sub_name: Some("Flamewarden".into()),
                creature_type: Some("Dragonkin".into()),
                max_health: Some(48_200),
                min_level: Some(62),
                max_level: Some(63),
                rank: Some(3),
                zone: Some("Mount Hyjal".into()),
                x: Some(68.4),
                y: Some(44.2),
                spawns: vec![
                    CodexIngestSpawn {
                        zone: "Mount Hyjal".into(),
                        x: 68.4,
                        y: 44.2,
                        count: 4,
                    },
                    CodexIngestSpawn {
                        zone: "Mount Hyjal".into(),
                        x: 71.0,
                        y: 46.8,
                        count: 2,
                    },
                ],
                kill_delta: 12,
                drop_deltas: npc_drops,
                vendor_prices: HashMap::new(),
                ..Default::default()
            }],
            objects: vec![CodexIngestObject {
                id: 450_100,
                name: "Scorched Hyjal Coffer".into(),
                zone: Some("Mount Hyjal".into()),
                x: Some(69.1),
                y: Some(45.0),
                open_delta: 4,
                drop_deltas: chest_drops,
                ..Default::default()
            }],
            spells: vec![CodexIngestSpell {
                id: 25_304,
                name: "Frostbolt".into(),
                rank_text: Some("Rank 11".into()),
                school: Some("Frost".into()),
                cast_time_text: Some("3 sec cast".into()),
                range_text: Some("30 yd range".into()),
                cost_text: Some("290 Mana".into()),
                req_level: Some(60),
                class_name: Some("Mage".into()),
                tooltip_lines: vec![
                    "Launches a bolt of frost at the enemy, causing 515 to 556 Frost damage and slowing movement speed by 40% for 9 sec.".into(),
                ],
                ..Default::default()
            }],
            zone_maps: vec![],
        };

        let res = ingest_codex_payload(
            &mut codex_conn,
            &batch,
            "Jarrod#1234",
            "2026-12-18/forever_1_1.json.gz",
            1_797_600_000,
        )
        .unwrap();
        assert_eq!(res.items_upserted, 1);
        assert_eq!(res.quests_upserted, 1);
        assert_eq!(res.npcs_upserted, 1);
        assert_eq!(res.objects_upserted, 1);
        assert_eq!(res.spells_upserted, 1);
        assert_eq!(res.drop_samples_added, 4);

        // Item detail resolves bidirectional quest reward, NPC drop %, and Object chest drop %
        let item = query_item_detail(&codex_conn, None, "forever", 999_001).unwrap();
        assert_eq!(item.quality, 4);
        assert_eq!(item.reward_from_quests.len(), 1);
        assert_eq!(item.reward_from_quests[0].id, 93_269);
        assert_eq!(item.dropped_by[0].drop_pct, Some(25.0)); // 3 / 12
        assert_eq!(item.contained_in[0].drop_pct, Some(25.0)); // 1 / 4
        assert_eq!(item.contained_in[0].object_type, "chest");

        // NPC detail resolves creature_type, max_health, multi-pin spawns, and quest links
        let npc = query_npc_detail(&codex_conn, "forever", 999_500).unwrap();
        assert_eq!(npc.creature_type, "Dragonkin");
        assert_eq!(npc.max_health, 48_200);
        assert_eq!(npc.spawns.len(), 2);
        assert_eq!(npc.starts_quests.len(), 1);
        assert_eq!(npc.ends_quests.len(), 1);

        // Tooltip-stat full-text search finds item even when query is a stat line, not the item name!
        let stat_hits = query_codex_search(
            &codex_conn,
            "forever",
            "chance to hit with spells",
            "item",
            "",
            10,
        );
        assert_eq!(stat_hits.len(), 1);
        assert_eq!(stat_hits[0].id, 999_001);
        assert!(stat_hits[0].matched_line.is_some());

        // Spell search + detail works
        let spell_hits = query_codex_search(&codex_conn, "forever", "Frostbolt", "spell", "", 10);
        assert_eq!(spell_hits.len(), 1);
        let spell = query_spell_detail(&codex_conn, "forever", 25_304).unwrap();
        assert_eq!(spell.rank_text, "Rank 11");
        assert_eq!(spell.class_name, "Mage");
    }

    #[test]
    fn migration_keeps_only_crowdsourced_rows_and_purges_legacy_seed_tables() {
        let mut legacy_market = Connection::open_in_memory().unwrap();
        legacy_market
            .execute_batch(
                "
                CREATE TABLE codex_items (
                    flavor TEXT, item_id INTEGER, name TEXT, name_lower TEXT, quality INTEGER,
                    item_level INTEGER, req_level INTEGER, item_class INTEGER, item_subclass INTEGER,
                    type_label TEXT, subtype_label TEXT, equip_loc TEXT, icon TEXT, sell_copper INTEGER,
                    start_quest_id INTEGER, tooltip_json TEXT, sample_count INTEGER, crowdsourced INTEGER,
                    updated_at INTEGER
                );
                INSERT INTO codex_items VALUES ('forever', 100, 'Hardcoded Seed Sword', 'hardcoded seed sword', 2, 20, 15, 2, 7, 'Weapon', 'Sword', '', '', 0, 0, '[]', 0, 0, 1000);
                INSERT INTO codex_items VALUES ('forever', 200, 'Real Player Sword', 'real player sword', 4, 65, 60, 2, 7, 'Weapon', 'Sword', '', '', 5000, 0, '[\"+20 Strength\"]', 3, 1, 2000);
                ",
            )
            .unwrap();

        let mut codex_conn = Connection::open_in_memory().unwrap();
        init_codex_tables(&mut codex_conn).unwrap();
        migrate_crowdsourced_from_legacy_market_db(&mut codex_conn, &mut legacy_market).unwrap();

        let count: i64 = codex_conn
            .query_row("SELECT COUNT(*) FROM codex_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "only crowdsourced=1 row should be migrated");
        assert!(query_item_detail(&codex_conn, None, "forever", 200).is_some());
        assert!(query_item_detail(&codex_conn, None, "forever", 100).is_none());
    }

    #[test]
    fn deduplicates_repeated_batches_by_sha256_without_double_counting_kills_or_drops() {
        let mut codex_conn = Connection::open_in_memory().unwrap();
        init_codex_tables(&mut codex_conn).unwrap();

        let batch_sha = "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2";
        let payload = CodexIngestPayload {
            flavor: "forever".to_string(),
            realm: Some("PvP-Horde".to_string()),
            contributor: Some("Kaizoku#11304".to_string()),
            batch_sha256: Some(batch_sha.to_string()),
            patch_tag: None,
            items: vec![CodexIngestItem {
                id: 19019,
                name: "Thunderfury, Blessed Blade of the Windseeker".to_string(),
                quality: Some(5),
                ..Default::default()
            }],
            quests: vec![],
            npcs: vec![CodexIngestNpc {
                id: 14435,
                name: "Prince Thunderaan".to_string(),
                kill_delta: 3,
                drop_deltas: HashMap::from([("19019".to_string(), 1)]),
                ..Default::default()
            }],
            objects: vec![],
            spells: vec![],
            recipes: vec![],
            zone_maps: vec![],
        };

        let first = ingest_codex_payload(&mut codex_conn, &payload, "Kaizoku#11304", "b1.gz", 1000)
            .unwrap();
        assert!(!first.duplicate);
        assert_eq!(first.items_upserted, 1);
        assert_eq!(first.npcs_upserted, 1);
        assert_eq!(first.drop_samples_added, 1);

        // Re-submitting the identical batch_sha256 is short-circuited without inflating kills or drops
        let second =
            ingest_codex_payload(&mut codex_conn, &payload, "Kaizoku#11304", "b2.gz", 1600)
                .unwrap();
        assert!(second.duplicate);
        assert_eq!(second.items_upserted, 0);
        assert_eq!(second.npcs_upserted, 0);
        assert_eq!(second.drop_samples_added, 0);

        let npc = query_npc_detail(&codex_conn, "forever", 14435).unwrap();
        assert_eq!(npc.kill_samples, 3);
        assert_eq!(npc.loot[0].drop_count, 1);
    }

    #[test]
    fn threaded_codex_comments_support_replies_votes_tombstones_and_strip_battletags() {
        let codex_conn = init_codex_db(Path::new(":memory:"), None).unwrap();

        // Insert a root comment with a raw legacy BattleTag#12345 and a child reply
        codex_conn
            .execute(
                "INSERT INTO codex_comments (flavor, entity_kind, entity_id, parent_id, author_user_id, author_battletag, body, patch_tag, created_at)
                 VALUES ('forever', 'item', 19019, NULL, 10, 'Kaizoku#11304', 'Drops from Prince Thunderaan at (42.5, 68.1).', '1.60', 1000)",
                [],
            )
            .unwrap();
        let root_id = codex_conn.last_insert_rowid();

        codex_conn
            .execute(
                "INSERT INTO codex_comments (flavor, entity_kind, entity_id, parent_id, author_user_id, author_battletag, body, patch_tag, created_at)
                 VALUES ('forever', 'item', 19019, ?1, 20, 'Thrall#9999', 'Confirmed on [quest=7786]!', '1.60', 1050)",
                params![root_id],
            )
            .unwrap();
        let reply_id = codex_conn.last_insert_rowid();

        codex_conn
            .execute(
                "INSERT INTO codex_comment_votes (comment_id, user_id, vote, created_at) VALUES (?1, 20, 1, 1100), (?1, 30, 1, 1105)",
                params![root_id],
            )
            .unwrap();

        let thread = query_entity_comments_for_viewer(&codex_conn, "forever", "item", 19019, Some(20));
        assert_eq!(thread.len(), 2);
        assert_eq!(thread[0].id, root_id);
        assert_eq!(thread[0].parent_id, None);
        assert_eq!(thread[0].author_name, "Kaizoku");
        assert_eq!(thread[0].author_battletag, "Kaizoku");
        assert!(!thread[0].author_name.contains('#'));
        assert_eq!(thread[0].score, 2);
        assert_eq!(thread[0].viewer_vote, 1);
        assert_eq!(thread[0].patch_tag, "1.60");

        assert_eq!(thread[1].id, reply_id);
        assert_eq!(thread[1].parent_id, Some(root_id));
        assert_eq!(thread[1].author_name, "Thrall");
        assert!(!thread[1].author_battletag.contains('#'));
        assert_eq!(thread[1].viewer_vote, 0);
    }

    #[test]
    fn parses_hydrated_wow_tooltips_and_builds_zone_minimap_overview() {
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

        let mut conn = Connection::open_in_memory().unwrap();
        init_codex_tables(&mut conn).unwrap();
        upsert_hydrated_items_batch(&mut conn, "forever", &[parsed], 1000);

        // Verify zone overview plots multi-category map pins
        conn.execute(
            "INSERT INTO codex_npcs (flavor, npc_id, name, name_lower, rank, zone_name, x, y, min_level, max_level, updated_at)
             VALUES ('forever', 10184, 'Onyxia', 'onyxia', 3, 'Dustwallow Marsh', 52.4, 76.1, 63, 63, 1000)",
            [],
        )
        .unwrap();
        let zov = query_zone_overview(&conn, "forever", "dustwallow marsh");
        assert_eq!(zov.zone_name, "Dustwallow Marsh");
        assert_eq!(zov.pins.len(), 1);
        assert_eq!(zov.pins[0].category, "boss");
        assert!((zov.pins[0].x - 52.4).abs() < 0.01);
    }

    #[test]
    fn wilson_ci_quest_only_drop_isolation_and_quest_chain_totals() {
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

        // 3. Multi-step quest chain builder with totals & cycle protection
        let mut conn = Connection::open_in_memory().unwrap();
        init_codex_tables(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO codex_quests (flavor, quest_id, name, name_lower, req_level, quest_level, xp_reward, money_copper, pre_quests_json, next_quest_id, updated_at)
             VALUES
               ('forever', 100, 'Part One', 'part one', 50, 52, 5000, 12000, '[]', 101, 1000),
               ('forever', 101, 'Part Two', 'part two', 50, 54, 7500, 18000, '[100]', 102, 1000),
               ('forever', 102, 'Part Three', 'part three', 50, 56, 10000, 25000, '[101]', 100, 1000);",
        )
        .unwrap();
        let (chain, total_xp, total_copper) = build_quest_chain(&conn, "forever", 101);
        assert_eq!(chain.len(), 3);
        assert_eq!(chain.iter().map(|s| s.id).collect::<Vec<_>>(), vec![100, 101, 102]);
        assert!(chain[1].is_current);
        assert_eq!(total_xp, 22500);
        assert_eq!(total_copper, 55000);
    }

    #[test]
    fn tracks_item_revisions_and_patch_tags_on_stat_or_tooltip_changes() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_codex_tables(&mut conn).unwrap();

        let v1 = CodexIngestPayload {
            flavor: "forever".into(),
            patch_tag: Some("1.60.0".into()),
            items: vec![CodexIngestItem {
                id: 55501,
                name: "Dawnblade".into(),
                quality: Some(3),
                ilvl: Some(58),
                rlvl: Some(55),
                tooltip_lines: vec!["+10 Strength".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        ingest_codex_payload(&mut conn, &v1, "Tester#1", "b1.gz", 1000).unwrap();

        // Identical observation must not add a duplicate revision
        ingest_codex_payload(&mut conn, &v1, "Tester#1", "b2.gz", 2000).unwrap();
        let d1 = query_item_detail(&conn, None, "forever", 55501).unwrap();
        assert_eq!(d1.revisions.len(), 1);
        assert_eq!(d1.revisions[0].version_num, 1);
        assert_eq!(d1.revisions[0].patch_tag, "1.60.0");

        // Stat / tooltip buff in patch 1.60.1 creates v2 with changed fields
        let v2 = CodexIngestPayload {
            flavor: "forever".into(),
            patch_tag: Some("1.60.1".into()),
            items: vec![CodexIngestItem {
                id: 55501,
                name: "Dawnblade".into(),
                quality: Some(4),
                ilvl: Some(62),
                rlvl: Some(55),
                tooltip_lines: vec!["+16 Strength".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        ingest_codex_payload(&mut conn, &v2, "Tester#1", "b3.gz", 3000).unwrap();
        let d2 = query_item_detail(&conn, None, "forever", 55501).unwrap();
        assert_eq!(d2.revisions.len(), 2);
        assert_eq!(d2.revisions[0].version_num, 2);
        assert_eq!(d2.revisions[0].patch_tag, "1.60.1");
        assert!(d2.revisions[0].changed_fields.contains(&"itemLevel".to_string()));
        assert!(d2.revisions[0].changed_fields.contains(&"tooltip".to_string()));
        assert!(d2.revisions[0].changed_fields.contains(&"quality".to_string()));
    }

    #[test]
    fn backfills_legacy_join_tables_into_codex_edges_and_queries_both_directions() {
        let dir = std::env::temp_dir().join(format!("liteforge_edges_{}", now_secs()));
        let _ = std::fs::remove_dir_all(&dir);
        let db_path = dir.join("codex.db");
        let _ = std::fs::create_dir_all(&dir);
        let conn = init_codex_db(&db_path, None).unwrap();

        conn.execute(
            "INSERT INTO codex_npcs (flavor, npc_id, name, name_lower, kill_samples, updated_at) VALUES ('forever', 101, 'Boss A', 'boss a', 10, 100)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO codex_npc_drops (flavor, npc_id, item_id, drop_count, updated_at) VALUES ('forever', 101, 13468, 3, 100)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO codex_vendor_items (flavor, npc_id, item_id, price_copper, updated_at) VALUES ('forever', 202, 13468, 5000, 100)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO codex_quest_items (flavor, quest_id, item_id, role) VALUES ('forever', 303, 13468, 'objective')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO codex_recipes (flavor, spell_id, name, profession, output_item_id, output_count, updated_at)
             VALUES ('forever', 17638, 'Flask of Supreme Power', 'Alchemy', 13512, 1, 100)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO codex_recipe_reagents (flavor, spell_id, item_id, count) VALUES ('forever', 17638, 13468, 1)",
            [],
        ).unwrap();

        let n = backfill_codex_edges(&conn).unwrap();
        assert_eq!(n, 5);

        // Idempotent second pass inserts 0 duplicates
        let n2 = backfill_codex_edges(&conn).unwrap();
        assert_eq!(n2, 0);

        // Reverse lookup on Black Lotus (13468): drops, sells, requires, reagent
        let incoming = query_edges_to(&conn, "forever", "item", 13468, None, 20);
        assert_eq!(incoming.len(), 4);
        let rels: Vec<&str> = incoming.iter().map(|e| e.rel.as_str()).collect();
        assert!(rels.contains(&"drops"));
        assert!(rels.contains(&"sells"));
        assert!(rels.contains(&"requires"));
        assert!(rels.contains(&"reagent"));

        // Outgoing lookup on Flask recipe (17638): creates 13512, reagent 13468
        let outgoing = query_edges_from(&conn, "forever", "spell", 17638, None, 20);
        assert_eq!(outgoing.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
