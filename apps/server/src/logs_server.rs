use axum::{
    body::Bytes,
    extract::{Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufReader, Read, Write};
use std::path::Path;
use std::sync::{Arc, OnceLock};
use tokio_postgres::Client;

use liteforge_combat_log::{
    parse_combat_log_reader, query_raw_log_events, split_parsed_report_by_session,
    FightDetailPayload, FightSummaryCard, ParsedCombatReport, RawEventsPage,
    ReportParticipantSummary,
};
use crate::{now_secs, packs_auth, sanitize_part, AppState};

// ============================================================================
// Public API Response & Query Types
// ============================================================================

fn default_public_vis() -> String {
    "public".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogReportListItem {
    pub code: String,
    pub title: String,
    pub zone_name: String,
    pub flavor: String,
    pub realm: String,
    pub author_name: String,
    pub author_user_id: Option<i64>,
    pub started_at: i64,
    pub duration_ms: u64,
    pub boss_kills: u32,
    pub wipes: u32,
    pub player_count: u32,
    #[serde(default)]
    pub has_raw_log: bool,
    #[serde(default)]
    pub raw_gz_bytes: u64,
    #[serde(default = "default_public_vis")]
    pub visibility: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_name: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiblingReportLink {
    pub code: String,
    pub title: String,
    pub zone_name: String,
    pub boss_kills: u32,
    pub wipes: u32,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogReportOverview {
    pub code: String,
    pub title: String,
    pub zone_name: String,
    pub flavor: String,
    pub realm: String,
    pub author_name: String,
    pub author_user_id: Option<i64>,
    pub started_at: i64,
    pub duration_ms: u64,
    pub boss_kills: u32,
    pub wipes: u32,
    #[serde(default)]
    pub has_raw_log: bool,
    #[serde(default)]
    pub raw_gz_bytes: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub raw_object_key: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub session_group: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sibling_reports: Vec<SiblingReportLink>,
    #[serde(default = "default_public_vis")]
    pub visibility: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_name: Option<String>,
    pub created_at: i64,
    pub participants: Vec<ReportParticipantSummary>,
    pub fights: Vec<FightSummaryCard>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ParsedLogUploadQuery {
    #[serde(default)]
    pub visibility: Option<String>,
    #[serde(default)]
    pub guild_id: Option<i64>,
    #[serde(default)]
    pub report_code: Option<String>,
    #[serde(default)]
    pub auto_merge: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReportVisibilityRequest {
    pub visibility: String,
    #[serde(default)]
    pub guild_id: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogUploadResponse {
    pub ok: bool,
    pub code: String,
    #[serde(default)]
    pub deduplicated: bool,
    #[serde(default)]
    pub merged: bool,
    #[serde(default)]
    pub new_fights_added: u32,
    #[serde(default)]
    pub duplicate_fights_skipped: u32,
    pub overview: LogReportOverview,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub created_reports: Vec<LogReportOverview>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawLogUploadQuery {
    #[serde(default = "default_forever")]
    pub flavor: String,
    #[serde(default)]
    pub realm: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub visibility: Option<String>,
    #[serde(default)]
    pub guild_id: Option<i64>,
    /// When set (e.g. during Live Logging), merge fights into this existing report owned by the caller.
    #[serde(default)]
    pub report_code: Option<String>,
    /// When true (default), auto-merge overlapping partial uploads from the same user within ±12h.
    #[serde(default)]
    pub auto_merge: Option<bool>,
}

fn default_forever() -> String {
    "forever".to_string()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportsListQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub zone: String,
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub mine: Option<bool>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub guild_id: Option<i64>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankingsQuery {
    #[serde(default = "default_forever")]
    pub flavor: String,
    #[serde(default)]
    pub encounter_id: Option<u32>,
    #[serde(default)]
    pub class_name: String,
    #[serde(default)]
    pub spec_name: String,
    #[serde(default = "default_dps_metric")]
    pub metric: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

fn default_dps_metric() -> String {
    "dps".to_string()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncounterCatalogRow {
    pub encounter_id: u32,
    pub boss_name: String,
    pub zone_name: String,
    pub sample_kills: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RankingLeaderboardRow {
    pub rank: usize,
    pub char_name: String,
    pub realm: String,
    pub class_name: String,
    pub spec_name: String,
    pub role: String,
    pub encounter_id: u32,
    pub boss_name: String,
    pub zone_name: String,
    pub dps: f64,
    pub hps: f64,
    pub parse_pct: f64,
    pub duration_ms: u64,
    pub report_code: String,
    pub fight_id: u32,
    pub recorded_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RankingsResponse {
    pub flavor: String,
    pub metric: String,
    pub encounters: Vec<EncounterCatalogRow>,
    pub active_encounter_id: Option<u32>,
    pub rankings: Vec<RankingLeaderboardRow>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterLogsQuery {
    #[serde(default = "default_forever")]
    pub flavor: String,
    #[serde(default)]
    pub realm: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawEventsQuery {
    #[serde(default)]
    pub fight_id: Option<u32>,
    #[serde(default)]
    pub event_type: String,
    #[serde(default)]
    pub actor: String,
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub offset: Option<usize>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterBossBest {
    pub encounter_id: u32,
    pub boss_name: String,
    pub zone_name: String,
    pub kills: usize,
    pub best_dps: f64,
    pub best_hps: f64,
    pub best_parse_pct: f64,
    pub fastest_ms: u64,
    pub class_name: String,
    pub spec_name: String,
    pub best_report_code: String,
    pub best_fight_id: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterLogsProfile {
    pub flavor: String,
    pub name: String,
    pub realm: String,
    pub class_name: String,
    pub spec_name: String,
    pub best_avg_parse: f64,
    pub median_parse: f64,
    pub total_kills: usize,
    pub bosses: Vec<CharacterBossBest>,
}

// ============================================================================
// Postgres Guild & Visibility Helpers
// ============================================================================

async fn is_guild_member_pg(client: &Client, guild_id: i64, user_id: i64) -> bool {
    client
        .query_opt(
            "SELECT 1 FROM guild_members WHERE guild_id = $1 AND user_id = $2 LIMIT 1",
            &[&guild_id, &user_id],
        )
        .await
        .ok()
        .flatten()
        .is_some()
}

async fn guild_name_by_id_pg(client: &Client, guild_id: i64) -> Option<String> {
    client
        .query_opt("SELECT name FROM guilds WHERE id = $1 LIMIT 1", &[&guild_id])
        .await
        .ok()?
        .map(|r| r.get(0))
}

async fn user_guild_ids_pg(client: &Client, user_id: i64) -> Vec<i64> {
    client
        .query(
            "SELECT guild_id FROM guild_members WHERE user_id = $1 ORDER BY joined_at ASC",
            &[&user_id],
        )
        .await
        .map(|rows| rows.into_iter().map(|r| r.get::<_, i64>(0)).collect())
        .unwrap_or_default()
}

async fn can_access_shared_item_pg(
    client: &Client,
    visibility: &str,
    owner_uid: Option<i64>,
    guild_id: Option<i64>,
    viewer_uid: Option<i64>,
) -> bool {
    match visibility {
        "public" | "" => true,
        "private" => viewer_uid.is_some() && viewer_uid == owner_uid,
        "guild" => {
            let Some(vuid) = viewer_uid else {
                return false;
            };
            if Some(vuid) == owner_uid {
                return true;
            }
            match guild_id {
                Some(gid) => is_guild_member_pg(client, gid, vuid).await,
                None => false,
            }
        }
        _ => false,
    }
}

// ============================================================================
// Streaming SHA-256 Reader & Cross-Player Pull Fingerprinting
// ============================================================================

struct HashingReader<R> {
    inner: R,
    hasher: Sha256,
}

impl<R: Read> HashingReader<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
        }
    }

    fn finalize_hex(self) -> String {
        let digest = self.hasher.finalize();
        let mut out = String::with_capacity(64);
        for b in digest {
            out.push_str(&format!("{:02x}", b));
        }
        out
    }
}

impl<R: Read> Read for HashingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.hasher.update(&buf[..n]);
        }
        Ok(n)
    }
}

pub fn fight_started_at_unix(report_started_at: i64, start_offset_ms: i64) -> i64 {
    if report_started_at <= 0 {
        return 0;
    }
    report_started_at + (start_offset_ms / 1000)
}

/// Computes a deterministic pull fingerprint for cross-player deduplication and
/// partial-log merging. Uses rounded start/duration buckets plus the sorted roster
/// so two raiders with slightly different local clocks / log ranges match cleanly.
pub fn compute_pull_fingerprint(
    flavor: &str,
    realm: &str,
    fight_started_at: i64,
    fight: &FightDetailPayload,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(flavor.trim().to_ascii_lowercase().as_bytes());
    hasher.update(b"|");
    hasher.update(realm.trim().to_ascii_lowercase().as_bytes());
    hasher.update(b"|");
    if fight.summary.encounter_id > 0 {
        hasher.update(fight.summary.encounter_id.to_string().as_bytes());
    } else {
        hasher.update(fight.summary.name.trim().to_ascii_lowercase().as_bytes());
    }
    hasher.update(b"|");
    hasher.update(if fight.summary.kill { b"1" } else { b"0" });
    hasher.update(b"|");
    // 30-second start bucket tolerates typical clock drift between raiders
    let start_bucket = fight_started_at / 30;
    hasher.update(start_bucket.to_string().as_bytes());
    hasher.update(b"|");
    // 3-second duration bucket tolerates combat-log range start/stop jitter
    let dur_bucket = fight.summary.duration_ms / 3000;
    hasher.update(dur_bucket.to_string().as_bytes());
    hasher.update(b"|");

    let mut roster: Vec<String> = fight
        .players
        .iter()
        .map(|p| p.name.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    roster.sort();
    roster.dedup();
    hasher.update(roster.join(",").as_bytes());

    let digest = hasher.finalize();
    let mut out = String::with_capacity(24);
    for b in &digest[..12] {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

/// Checks if an equivalent boss pull already exists in `log_fights` within ±30s start
/// and ±3s duration (preventing bucket-boundary misses when two players upload the same kill).
async fn resolve_canonical_pull_fingerprint(
    client: &Client,
    flavor: &str,
    realm: &str,
    fight_started_at: i64,
    fight: &FightDetailPayload,
) -> String {
    let raw_fp = compute_pull_fingerprint(flavor, realm, fight_started_at, fight);
    if !fight.summary.is_boss || fight.summary.encounter_id == 0 || fight_started_at <= 0 {
        return raw_fp;
    }

    // Fast exact match
    if let Ok(Some(row)) = client
        .query_opt(
            "SELECT f.pull_fingerprint FROM log_fights f
             JOIN log_reports r ON r.code = f.report_code
             WHERE f.pull_fingerprint = $1 AND r.flavor = $2
             LIMIT 1",
            &[&raw_fp, &flavor],
        )
        .await
    {
        let existing: String = row.get(0);
        if !existing.is_empty() {
            return existing;
        }
    }

    // Fuzzy window match (±30s start, ±3s duration, same encounter_id, kill, flavor, realm)
    let enc_id = fight.summary.encounter_id as i32;
    let is_kill = fight.summary.kill;
    let dur = fight.summary.duration_ms as i64;
    if let Ok(Some(row)) = client
        .query_opt(
            "SELECT f.pull_fingerprint FROM log_fights f
             JOIN log_reports r ON r.code = f.report_code
             WHERE r.flavor = $1
               AND LOWER(r.realm) = LOWER($2)
               AND f.encounter_id = $3
               AND f.kill = $4
               AND f.pull_fingerprint <> ''
               AND f.started_at > 0
               AND ABS(f.started_at - $5) <= 30
               AND ABS(f.duration_ms - $6) <= 3000
             ORDER BY ABS(f.started_at - $5) ASC, ABS(f.duration_ms - $6) ASC
             LIMIT 1",
            &[&flavor, &realm, &enc_id, &is_kill, &fight_started_at, &dur],
        )
        .await
    {
        let existing: String = row.get(0);
        if !existing.is_empty() {
            return existing;
        }
    }

    raw_fp
}

async fn find_exact_sha256_report(
    client: &Client,
    raw_sha256: &str,
    flavor: &str,
    visibility: &str,
    guild_id: Option<i64>,
    author_user_id: Option<i64>,
) -> Option<String> {
    if raw_sha256.trim().is_empty() {
        return None;
    }
    match visibility {
        "private" => {
            let uid = author_user_id?;
            client
                .query_opt(
                    "SELECT code FROM log_reports
                     WHERE raw_sha256 = $1 AND flavor = $2 AND visibility = 'private' AND author_user_id = $3
                     ORDER BY created_at ASC LIMIT 1",
                    &[&raw_sha256, &flavor, &uid],
                )
                .await
                .ok()?
                .map(|r| r.get(0))
        }
        "guild" => {
            let gid = guild_id?;
            client
                .query_opt(
                    "SELECT code FROM log_reports
                     WHERE raw_sha256 = $1 AND flavor = $2 AND visibility = 'guild' AND guild_id = $3
                     ORDER BY created_at ASC LIMIT 1",
                    &[&raw_sha256, &flavor, &gid],
                )
                .await
                .ok()?
                .map(|r| r.get(0))
        }
        _ => client
            .query_opt(
                "SELECT code FROM log_reports
                 WHERE raw_sha256 = $1 AND flavor = $2 AND visibility = 'public'
                 ORDER BY created_at ASC LIMIT 1",
                &[&raw_sha256, &flavor],
            )
            .await
            .ok()?
            .map(|r| r.get(0)),
    }
}

async fn find_auto_merge_target_report(
    client: &Client,
    flavor: &str,
    realm: &str,
    visibility: &str,
    guild_id: Option<i64>,
    author_user_id: Option<i64>,
    pull_fps: &[String],
    report_started_at: i64,
) -> Option<String> {
    let uid = author_user_id?;
    if pull_fps.is_empty() || report_started_at <= 0 {
        return None;
    }
    let non_empty_fps: Vec<String> = pull_fps
        .iter()
        .filter(|fp| !fp.is_empty())
        .cloned()
        .collect();
    if non_empty_fps.is_empty() {
        return None;
    }
    let window_start = report_started_at - 12 * 3600;
    let window_end = report_started_at + 12 * 3600;
    client
        .query_opt(
            "SELECT DISTINCT r.code FROM log_reports r
             JOIN log_fights f ON f.report_code = r.code
             WHERE r.author_user_id = $1
               AND r.flavor = $2
               AND LOWER(r.realm) = LOWER($3)
               AND r.visibility = $4
               AND r.guild_id IS NOT DISTINCT FROM $5
               AND r.started_at BETWEEN $6 AND $7
               AND f.pull_fingerprint = ANY($8)
             LIMIT 1",
            &[
                &uid,
                &flavor,
                &realm,
                &visibility,
                &guild_id,
                &window_start,
                &window_end,
                &non_empty_fps,
            ],
        )
        .await
        .ok()?
        .map(|r| r.get(0))
}

async fn load_report_overview_from_db(
    client: &Client,
    report_code: &str,
) -> Option<LogReportOverview> {
    let gz = crate::db::logs_repo::get_report_overview_gz(client, report_code).await?;
    let mut ov: LogReportOverview = gunzip_json(&gz).ok()?;
    ov.author_name.clear();
    Some(ov)
}

#[allow(clippy::too_many_arguments)]
async fn upsert_log_ranking_tx(
    tx: &tokio_postgres::Transaction<'_>,
    flavor: &str,
    realm: &str,
    zone_name: &str,
    encounter_id: i32,
    boss_name: &str,
    char_name: &str,
    class_name: &str,
    spec_name: &str,
    role: &str,
    dps: f64,
    hps: f64,
    duration_ms: i64,
    deaths: i32,
    report_code: &str,
    fight_id: i32,
    recorded_at: i64,
    pull_fingerprint: &str,
) -> Result<(), String> {
    let char_lower = char_name.to_lowercase();
    if !pull_fingerprint.is_empty() {
        let updated = tx
            .execute(
                "UPDATE log_rankings
                 SET dps = GREATEST(dps, $1),
                     hps = GREATEST(hps, $2)
                 WHERE pull_fingerprint = $3 AND char_lower = $4",
                &[&dps, &hps, &pull_fingerprint, &char_lower],
            )
            .await
            .map_err(|e| format!("Failed updating player ranking: {}", crate::pg::fmt_pg_err(&e)))?;
        if updated > 0 {
            return Ok(());
        }
    }
    tx.execute(
        "INSERT INTO log_rankings (
            flavor, realm, zone_name, encounter_id, boss_name,
            char_name, char_lower, class_name, spec_name, role,
            dps, hps, duration_ms, deaths, report_code, fight_id, recorded_at, pull_fingerprint
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
         ON CONFLICT (report_code, fight_id, char_lower) DO UPDATE SET
            dps = GREATEST(log_rankings.dps, EXCLUDED.dps),
            hps = GREATEST(log_rankings.hps, EXCLUDED.hps),
            pull_fingerprint = CASE
                WHEN EXCLUDED.pull_fingerprint <> '' THEN EXCLUDED.pull_fingerprint
                ELSE log_rankings.pull_fingerprint
            END",
        &[
            &flavor,
            &realm,
            &zone_name,
            &encounter_id,
            &boss_name,
            &char_name,
            &char_lower,
            &class_name,
            &spec_name,
            &role,
            &dps,
            &hps,
            &duration_ms,
            &deaths,
            &report_code,
            &fight_id,
            &recorded_at,
            &pull_fingerprint,
        ],
    )
    .await
    .map_err(|e| format!("Failed inserting player ranking: {}", crate::pg::fmt_pg_err(&e)))?;
    Ok(())
}

#[derive(Debug)]
pub struct StoreReportOutcome {
    pub overview: LogReportOverview,
    pub deduplicated: bool,
    pub merged: bool,
    pub new_fights_added: u32,
    pub duplicate_fights_skipped: u32,
}

// ============================================================================
// Compression & Disk Blob Helpers
// ============================================================================

fn gzip_json<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    let raw = serde_json::to_vec(value).map_err(|e| format!("JSON serialize error: {}", e))?;
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&raw)
        .map_err(|e| format!("Gzip write error: {}", e))?;
    enc.finish().map_err(|e| format!("Gzip finish error: {}", e))
}

fn gunzip_json<T: for<'de> Deserialize<'de>>(gz: &[u8]) -> Result<T, String> {
    const MAX_PARSED_REPORT_JSON_BYTES: usize = 64 * 1024 * 1024;
    let dec = GzDecoder::new(gz);
    let mut limited = dec.take((MAX_PARSED_REPORT_JSON_BYTES as u64) + 1);
    let mut out = Vec::new();
    limited
        .read_to_end(&mut out)
        .map_err(|e| format!("Gunzip error: {}", e))?;
    if out.len() > MAX_PARSED_REPORT_JSON_BYTES {
        return Err("Decompressed combat report exceeds 64 MiB limit".to_string());
    }
    serde_json::from_slice(&out).map_err(|e| format!("JSON parse error: {}", e))
}

fn generate_report_code() -> String {
    format!("LF{}", packs_auth::random_hex(6).to_uppercase())
}

#[allow(dead_code, clippy::too_many_arguments)]
pub async fn store_parsed_report(
    client: &mut Client,
    logs_dir: &Path,
    preallocated_code: Option<String>,
    raw_gz_bytes: u64,
    report: ParsedCombatReport,
    author_user_id: Option<i64>,
    author_name: &str,
    visibility_opt: Option<&str>,
    guild_id_opt: Option<i64>,
    now: i64,
) -> Result<LogReportOverview, String> {
    store_or_merge_report(
        client,
        logs_dir,
        preallocated_code,
        raw_gz_bytes,
        "",
        "",
        "",
        report,
        author_user_id,
        author_name,
        visibility_opt,
        guild_id_opt,
        None,
        false,
        now,
    )
    .await
    .map(|o| o.overview)
}

#[allow(clippy::too_many_arguments)]
pub async fn store_or_merge_report(
    client: &mut Client,
    logs_dir: &Path,
    preallocated_code: Option<String>,
    raw_gz_bytes: u64,
    raw_sha256: &str,
    raw_object_key: &str,
    session_group: &str,
    mut report: ParsedCombatReport,
    author_user_id: Option<i64>,
    author_name: &str,
    visibility_opt: Option<&str>,
    guild_id_opt: Option<i64>,
    target_report_code: Option<&str>,
    auto_merge: bool,
    now: i64,
) -> Result<StoreReportOutcome, String> {
    let visibility = packs_auth::normalize_visibility(visibility_opt);
    let (effective_guild_id, effective_guild_name) = match visibility {
        "private" => {
            if author_user_id.is_none() {
                return Err("Sign in with Battle.net to upload Private combat logs.".to_string());
            }
            (None, None)
        }
        "guild" => {
            let uid = author_user_id
                .ok_or_else(|| "Sign in with Battle.net to upload Guild combat logs.".to_string())?;
            let gid = guild_id_opt
                .ok_or_else(|| "Select a guild when uploading with Guild visibility.".to_string())?;
            if !is_guild_member_pg(client, gid, uid).await {
                return Err("You are not a member of the selected guild.".to_string());
            }
            let gname = guild_name_by_id_pg(client, gid).await;
            (Some(gid), gname)
        }
        _ => (None, None),
    };
    let has_raw_log = raw_gz_bytes > 0;
    let flavor = sanitize_part(&report.flavor, 24);
    let clean_realm = if report.realm.trim().is_empty() {
        "Forever".to_string()
    } else {
        report.realm.trim().chars().take(40).collect()
    };
    let clean_zone = if report.zone_name.trim().is_empty() {
        "Raid / Dungeon".to_string()
    } else {
        report.zone_name.trim().chars().take(60).collect()
    };
    let clean_title = if report.title.trim().is_empty() {
        format!("{} Combat Log", clean_zone)
    } else {
        report.title.trim().chars().take(90).collect()
    };
    let clean_author = if author_name.trim().is_empty() {
        "anonymous".to_string()
    } else {
        author_name.trim().chars().take(40).collect()
    };
    let started_at = if report.started_at_unix > 0 {
        report.started_at_unix
    } else {
        now
    };

    // Hydrate COMBATANT_INFO gear from Codex & auto-profile raiders into Armory before persisting
    hydrate_report_gear_from_codex(client, &flavor, &mut report.fights, &mut report.participants)
        .await;
    sync_armory_profiles_from_fights(client, &flavor, &clean_realm, &report.fights, started_at)
        .await;

    // Layer 2: compute canonical pull fingerprints for every fight (tolerates clock drift ±30s & duration ±3s)
    let mut fight_meta: Vec<(i64, String)> = Vec::with_capacity(report.fights.len());
    for f in &report.fights {
        let f_start = fight_started_at_unix(started_at, f.summary.start_offset_ms);
        let fp = resolve_canonical_pull_fingerprint(client, &flavor, &clean_realm, f_start, f).await;
        fight_meta.push((f_start, fp));
    }
    let all_fps: Vec<String> = fight_meta.iter().map(|(_, fp)| fp.clone()).collect();

    // Determine merge target:
    //  a) Explicit `target_report_code` (Live Logging session) — caller must own it.
    //  b) Exact `raw_sha256` match (Layer 1) — immediately return existing report.
    //  c) Auto-merge partial upload (Layer 3) — same user, flavor, realm, scope within ±12h sharing ≥1 pull fingerprint.
    let explicit_target = target_report_code
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let merge_code: Option<String> = if let Some(req_code) = explicit_target {
        let uid = author_user_id
            .ok_or_else(|| "Sign in with Battle.net to append to a live log report.".to_string())?;
        let row = crate::db::logs_repo::find_report_owner(client, req_code).await;
        let Some((real_code, owner_opt)) = row else {
            return Err(format!("Target live-log report '{}' not found.", req_code));
        };
        if owner_opt != Some(uid) {
            return Err("You can only append live-log uploads to reports you own.".to_string());
        }
        Some(real_code)
    } else {
        if let Some(existing_code) = find_exact_sha256_report(
            client,
            raw_sha256,
            &flavor,
            visibility,
            effective_guild_id,
            author_user_id,
        )
        .await
        {
            if let Some(ov) = load_report_overview_from_db(client, &existing_code).await {
                return Ok(StoreReportOutcome {
                    overview: ov,
                    deduplicated: true,
                    merged: false,
                    new_fights_added: 0,
                    duplicate_fights_skipped: report.fights.len() as u32,
                });
            }
        }
        if auto_merge {
            find_auto_merge_target_report(
                client,
                &flavor,
                &clean_realm,
                visibility,
                effective_guild_id,
                author_user_id,
                &all_fps,
                started_at,
            )
            .await
        } else {
            None
        }
    };

    // ========================================================================
    // Merge / Live-Logging Append Path (Layer 3)
    // ========================================================================
    if let Some(target_code) = merge_code {
        let row = client
            .query_one(
                "SELECT visibility, raw_gz_bytes, overview_gz FROM log_reports WHERE code = $1",
                &[&target_code],
            )
            .await
            .map_err(|e| format!("Failed reading existing report for merge: {}", crate::pg::fmt_pg_err(&e)))?;
        let existing_vis: String = row.get(0);
        let existing_raw_bytes: i64 = row.get(1);
        let existing_gz: Vec<u8> = row.get(2);

        let mut overview: LogReportOverview = gunzip_json(&existing_gz)?;
        let report_folder = logs_dir.join(&target_code);
        fs::create_dir_all(&report_folder)
            .map_err(|e| format!("Failed ensuring report storage dir: {}", e))?;

        // Replace raw.log.gz when the live/extended upload carries a larger raw log
        if has_raw_log && (raw_gz_bytes as i64) >= existing_raw_bytes {
            if let Some(ref pre) = preallocated_code {
                let src_raw = logs_dir.join(pre).join("raw.log.gz");
                let dst_raw = report_folder.join("raw.log.gz");
                if src_raw.is_file() && src_raw != dst_raw {
                    let _ = fs::rename(&src_raw, &dst_raw)
                        .or_else(|_| fs::copy(&src_raw, &dst_raw).map(|_| ()));
                }
            }
        }

        // Load existing fights keyed by pull_fingerprint for O(1) overlap detection
        let mut existing_by_fp: std::collections::HashMap<String, (u32, u32, f64)> =
            std::collections::HashMap::new();
        let mut max_fight_id: u32 = 0;
        let fight_rows = client
            .query(
                "SELECT fight_id, pull_fingerprint, raid_size, raid_dps
                 FROM log_fights WHERE report_code = $1",
                &[&target_code],
            )
            .await
            .map_err(|e| format!("Failed querying existing fights: {}", crate::pg::fmt_pg_err(&e)))?;
        for r in fight_rows {
            let fid = r.get::<_, i32>(0).max(0) as u32;
            let fp: String = r.get(1);
            let raid_size = r.get::<_, i32>(2).max(0) as u32;
            let raid_dps: f64 = r.get(3);
            if fid > max_fight_id {
                max_fight_id = fid;
            }
            if !fp.is_empty() {
                existing_by_fp.insert(fp, (fid, raid_size, raid_dps));
            }
        }

        let mut new_fights_added: u32 = 0;
        let mut duplicate_fights_skipped: u32 = 0;
        let mut fights_to_persist: Vec<(u32, String, i64, FightDetailPayload, bool)> = Vec::new();

        for (fight, (f_start, fp)) in report.fights.into_iter().zip(fight_meta.into_iter()) {
            if let Some(&(existing_fid, existing_raid_size, existing_raid_dps)) =
                existing_by_fp.get(&fp)
            {
                // Replace only if the new upload captured strictly better coverage
                let better_coverage = fight.summary.raid_size > existing_raid_size
                    || (fight.summary.raid_size == existing_raid_size
                        && fight.summary.raid_dps > existing_raid_dps + 5.0);
                if better_coverage {
                    let mut updated = fight;
                    updated.summary.fight_id = existing_fid;
                    fights_to_persist.push((existing_fid, fp, f_start, updated, true));
                } else {
                    duplicate_fights_skipped += 1;
                }
            } else {
                max_fight_id += 1;
                let assigned_id = max_fight_id;
                let mut added = fight;
                added.summary.fight_id = assigned_id;
                existing_by_fp.insert(
                    fp.clone(),
                    (assigned_id, added.summary.raid_size, added.summary.raid_dps),
                );
                fights_to_persist.push((assigned_id, fp, f_start, added, false));
                new_fights_added += 1;
            }
        }

        if !fights_to_persist.is_empty() {
            {
                let tx = client
                    .transaction()
                    .await
                    .map_err(|e| format!("Postgres merge transaction error: {}", crate::pg::fmt_pg_err(&e)))?;
                for (fid, fp, f_start, fight, _is_replace) in &fights_to_persist {
                    let fid_i32 = *fid as i32;
                    let enc_i32 = fight.summary.encounter_id as i32;
                    let dur_i64 = fight.summary.duration_ms as i64;
                    let raid_size_i32 = fight.summary.raid_size as i32;
                    let deaths_i32 = fight.summary.deaths_count as i32;
                    tx.execute(
                        "INSERT INTO log_fights (
                            report_code, fight_id, encounter_id, boss_name, is_boss, kill,
                            duration_ms, raid_size, raid_dps, raid_hps, deaths, pull_fingerprint, started_at
                         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
                         ON CONFLICT (report_code, fight_id) DO UPDATE SET
                            raid_size = EXCLUDED.raid_size,
                            raid_dps = EXCLUDED.raid_dps,
                            raid_hps = EXCLUDED.raid_hps,
                            deaths = EXCLUDED.deaths,
                            duration_ms = EXCLUDED.duration_ms,
                            pull_fingerprint = EXCLUDED.pull_fingerprint,
                            started_at = EXCLUDED.started_at",
                        &[
                            &target_code,
                            &fid_i32,
                            &enc_i32,
                            &fight.summary.name,
                            &fight.summary.is_boss,
                            &fight.summary.kill,
                            &dur_i64,
                            &raid_size_i32,
                            &fight.summary.raid_dps,
                            &fight.summary.raid_hps,
                            &deaths_i32,
                            fp,
                            f_start,
                        ],
                    )
                    .await
                    .map_err(|e| format!("Failed merging fight summary: {}", crate::pg::fmt_pg_err(&e)))?;

                    if existing_vis == "public"
                        && fight.summary.is_boss
                        && fight.summary.kill
                        && fight.summary.encounter_id > 0
                    {
                        for p in &fight.players {
                            if p.name.trim().is_empty() || (p.dps <= 0.0 && p.hps <= 0.0) {
                                continue;
                            }
                            let fight_zone = if !fight.summary.zone_name.is_empty() {
                                fight.summary.zone_name.as_str()
                            } else {
                                clean_zone.as_str()
                            };
                            upsert_log_ranking_tx(
                                &tx,
                                &flavor,
                                &clean_realm,
                                fight_zone,
                                enc_i32,
                                &fight.summary.name,
                                &p.name,
                                &p.class_name,
                                &p.spec_name,
                                &p.role,
                                p.dps,
                                p.hps,
                                dur_i64,
                                p.deaths as i32,
                                &target_code,
                                fid_i32,
                                *f_start,
                                fp,
                            )
                            .await?;
                        }
                    }
                }
                tx.commit()
                    .await
                    .map_err(|e| format!("Postgres merge commit error: {}", crate::pg::fmt_pg_err(&e)))?;
            }

            // Write updated/new fight blobs & rebuild overview summary
            for (fid, _, _, mut fight, is_replace) in fights_to_persist {
                if fight.summary.is_boss && fight.summary.encounter_id > 0 {
                    enrich_fight_parse_percentiles(client, &flavor, &mut fight).await;
                }
                let gz = gzip_json(&fight)?;
                fs::write(report_folder.join(format!("fight_{}.json.gz", fid)), gz)
                    .map_err(|e| format!("Failed writing merged fight blob: {}", e))?;

                if is_replace {
                    if let Some(pos) = overview.fights.iter().position(|c| c.fight_id == fid) {
                        overview.fights[pos] = fight.summary;
                    } else {
                        overview.fights.push(fight.summary);
                    }
                } else {
                    overview.fights.push(fight.summary);
                }
            }

            // Merge participants by lowercase name
            let mut seen_parts: HashSet<String> = overview
                .participants
                .iter()
                .map(|p| p.name.to_lowercase())
                .collect();
            for p in report.participants {
                if seen_parts.insert(p.name.to_lowercase()) {
                    overview.participants.push(p);
                }
            }

            overview.boss_kills = overview
                .fights
                .iter()
                .filter(|f| f.is_boss && f.kill)
                .count() as u32;
            overview.wipes = overview
                .fights
                .iter()
                .filter(|f| f.is_boss && !f.kill)
                .count() as u32;
            overview.duration_ms = overview.duration_ms.max(report.duration_ms);
            if started_at > 0 && (overview.started_at == 0 || started_at < overview.started_at) {
                overview.started_at = started_at;
            }
            if has_raw_log {
                overview.has_raw_log = true;
                if (raw_gz_bytes as i64) >= existing_raw_bytes {
                    overview.raw_gz_bytes = raw_gz_bytes;
                }
            }

            let new_overview_gz = gzip_json(&overview)?;
            let stored_raw_bytes = existing_raw_bytes.max(raw_gz_bytes as i64);
            let ov_dur = overview.duration_ms as i64;
            let ov_kills = overview.boss_kills as i32;
            let ov_wipes = overview.wipes as i32;
            let ov_players = overview.participants.len() as i32;
            let _ = client
                .execute(
                    "UPDATE log_reports SET
                        duration_ms = $1,
                        boss_kills = $2,
                        wipes = $3,
                        player_count = $4,
                        has_raw_log = CASE WHEN $5 THEN TRUE ELSE has_raw_log END,
                        raw_gz_bytes = $6,
                        raw_sha256 = CASE WHEN $7 <> '' THEN $7 ELSE raw_sha256 END,
                        raw_object_key = CASE WHEN $8 <> '' THEN $8 ELSE raw_object_key END,
                        overview_gz = $9
                     WHERE code = $10",
                    &[
                        &ov_dur,
                        &ov_kills,
                        &ov_wipes,
                        &ov_players,
                        &has_raw_log,
                        &stored_raw_bytes,
                        &raw_sha256,
                        &raw_object_key,
                        &new_overview_gz,
                        &target_code,
                    ],
                )
                .await;
        }

        // Remove temp preallocated folder if we merged into a different report code
        if let Some(pre) = preallocated_code {
            if pre != target_code {
                let _ = fs::remove_dir_all(logs_dir.join(pre));
            }
        }

        overview.author_name.clear();
        return Ok(StoreReportOutcome {
            overview,
            deduplicated: new_fights_added == 0,
            merged: true,
            new_fights_added,
            duplicate_fights_skipped,
        });
    }

    // ========================================================================
    // Fresh Report Creation Path (with cross-player pull-fingerprint ranking dedupe)
    // ========================================================================
    let code = preallocated_code.unwrap_or_else(generate_report_code);
    let report_folder = logs_dir.join(&code);
    fs::create_dir_all(&report_folder)
        .map_err(|e| format!("Failed creating report storage dir: {}", e))?;

    let summary_cards: Vec<FightSummaryCard> =
        report.fights.iter().map(|f| f.summary.clone()).collect();
    let new_fights_added = summary_cards.len() as u32;
    let overview = LogReportOverview {
        code: code.clone(),
        title: clean_title.clone(),
        zone_name: clean_zone.clone(),
        flavor: flavor.clone(),
        realm: clean_realm.clone(),
        author_name: String::new(),
        author_user_id,
        started_at,
        duration_ms: report.duration_ms,
        boss_kills: report.boss_kills,
        wipes: report.wipes,
        has_raw_log,
        raw_gz_bytes,
        raw_object_key: raw_object_key.to_string(),
        session_group: session_group.to_string(),
        sibling_reports: Vec::new(),
        visibility: visibility.to_string(),
        guild_id: effective_guild_id,
        guild_name: effective_guild_name,
        created_at: now,
        participants: report.participants,
        fights: summary_cards,
    };
    let overview_gz = gzip_json(&overview)?;

    let mut duplicate_fights_skipped: u32 = 0;

    // Insert parent log_reports row first inside the transaction so Postgres FK
    // constraints on log_fights & log_rankings are satisfied atomically.
    {
        let tx = client
            .transaction()
            .await
            .map_err(|e| format!("Postgres transaction error: {}", crate::pg::fmt_pg_err(&e)))?;

        let report_dur_i64 = report.duration_ms as i64;
        let report_kills_i32 = report.boss_kills as i32;
        let report_wipes_i32 = report.wipes as i32;
        let player_count_i32 = overview.participants.len() as i32;
        let raw_gz_i64 = raw_gz_bytes as i64;
        tx.execute(
            "INSERT INTO log_reports (
                code, title, zone_name, flavor, realm, author_user_id, author_name,
                started_at, duration_ms, boss_kills, wipes, player_count,
                has_raw_log, raw_gz_bytes, visibility, guild_id, raw_sha256,
                raw_object_key, session_group, overview_gz, created_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21)",
            &[
                &code,
                &clean_title,
                &clean_zone,
                &flavor,
                &clean_realm,
                &author_user_id,
                &clean_author,
                &started_at,
                &report_dur_i64,
                &report_kills_i32,
                &report_wipes_i32,
                &player_count_i32,
                &has_raw_log,
                &raw_gz_i64,
                &visibility,
                &effective_guild_id,
                &raw_sha256,
                &raw_object_key,
                &session_group,
                &overview_gz,
                &now,
            ],
        )
        .await
        .map_err(|e| format!("Failed storing report header: {}", crate::pg::fmt_pg_err(&e)))?;

        for (fight, (f_start, fp)) in report.fights.iter().zip(fight_meta.iter()) {
            let fid_i32 = fight.summary.fight_id as i32;
            let enc_i32 = fight.summary.encounter_id as i32;
            let dur_i64 = fight.summary.duration_ms as i64;
            let raid_size_i32 = fight.summary.raid_size as i32;
            let deaths_i32 = fight.summary.deaths_count as i32;
            tx.execute(
                "INSERT INTO log_fights (
                    report_code, fight_id, encounter_id, boss_name, is_boss, kill,
                    duration_ms, raid_size, raid_dps, raid_hps, deaths, pull_fingerprint, started_at
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
                &[
                    &code,
                    &fid_i32,
                    &enc_i32,
                    &fight.summary.name,
                    &fight.summary.is_boss,
                    &fight.summary.kill,
                    &dur_i64,
                    &raid_size_i32,
                    &fight.summary.raid_dps,
                    &fight.summary.raid_hps,
                    &deaths_i32,
                    fp,
                    f_start,
                ],
            )
            .await
            .map_err(|e| format!("Failed inserting fight summary: {}", crate::pg::fmt_pg_err(&e)))?;

            if visibility == "public"
                && fight.summary.is_boss
                && fight.summary.kill
                && fight.summary.encounter_id > 0
            {
                if !fp.is_empty() {
                    let pull_already_ranked = tx
                        .query_opt(
                            "SELECT 1 FROM log_rankings WHERE pull_fingerprint = $1 LIMIT 1",
                            &[fp],
                        )
                        .await
                        .ok()
                        .flatten()
                        .is_some();
                    if pull_already_ranked {
                        duplicate_fights_skipped += 1;
                    }
                }

                for p in &fight.players {
                    if p.name.trim().is_empty() || (p.dps <= 0.0 && p.hps <= 0.0) {
                        continue;
                    }
                    // Layer 2: deduplicate identical kills uploaded by 2+ players in the same raid,
                    // keeping GREATEST(dps)/GREATEST(hps) so combat log range dropoff doesn't undercount anyone.
                    let fight_zone = if !fight.summary.zone_name.is_empty() {
                        fight.summary.zone_name.as_str()
                    } else {
                        clean_zone.as_str()
                    };
                    upsert_log_ranking_tx(
                        &tx,
                        &flavor,
                        &clean_realm,
                        fight_zone,
                        enc_i32,
                        &fight.summary.name,
                        &p.name,
                        &p.class_name,
                        &p.spec_name,
                        &p.role,
                        p.dps,
                        p.hps,
                        dur_i64,
                        p.deaths as i32,
                        &code,
                        fid_i32,
                        *f_start,
                        fp,
                    )
                    .await?;
                }
            }
        }
        tx.commit()
            .await
            .map_err(|e| format!("Postgres commit error: {}", crate::pg::fmt_pg_err(&e)))?;
    }

    // Compute parse percentiles & write compressed fight_<id>.json.gz files
    for fight in &mut report.fights {
        if fight.summary.is_boss && fight.summary.encounter_id > 0 {
            enrich_fight_parse_percentiles(client, &flavor, fight).await;
        }
        let gz = gzip_json(fight)?;
        let fight_path = report_folder.join(format!("fight_{}.json.gz", fight.summary.fight_id));
        fs::write(&fight_path, gz)
            .map_err(|e| format!("Failed writing compressed fight blob: {}", e))?;
    }

    Ok(StoreReportOutcome {
        overview,
        deduplicated: false,
        merged: false,
        new_fights_added,
        duplicate_fights_skipped,
    })
}

fn clean_codex_icon_slug(raw: &str) -> String {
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

/// Batch-hydrates all equipped `COMBATANT_INFO` item IDs across a report from `codex_entries`
/// so combat log fight payloads carry real item names, icons, qualities, and fallback iLvls.
async fn hydrate_report_gear_from_codex(
    client: &Client,
    flavor: &str,
    fights: &mut [FightDetailPayload],
    participants: &mut [ReportParticipantSummary],
) {
    let mut item_ids: Vec<i64> = Vec::new();
    for f in fights.iter() {
        for p in &f.players {
            for g in &p.gear {
                if g.item_id > 0 {
                    item_ids.push(g.item_id as i64);
                }
            }
        }
    }
    item_ids.sort_unstable();
    item_ids.dedup();

    let mut codex_map: HashMap<i64, (String, String, u8, u32)> = HashMap::new();
    if !item_ids.is_empty() {
        if let Ok(rows) = client
            .query(
                "SELECT entry_id, name, icon,
                        COALESCE(NULLIF(data->>'quality', '')::bigint, 0),
                        COALESCE(NULLIF(data->>'item_level', '')::bigint, 0)
                 FROM codex_entries
                 WHERE flavor = $1 AND entry_type = 'item' AND entry_id = ANY($2)",
                &[&flavor, &item_ids],
            )
            .await
        {
            for r in rows {
                let eid: i64 = r.get(0);
                let name: String = r.get(1);
                let icon: String = clean_codex_icon_slug(r.get::<_, &str>(2));
                let qual: i64 = r.get(3);
                let ilvl: i64 = r.get(4);
                codex_map.insert(eid, (name, icon, qual.clamp(0, 7) as u8, ilvl.max(0) as u32));
            }
        }
    }

    let mut best_ilvl_by_name: HashMap<String, u32> = HashMap::new();
    let mut best_faction_by_name: HashMap<String, String> = HashMap::new();
    let mut best_realm_by_name: HashMap<String, String> = HashMap::new();

    for f in fights.iter_mut() {
        for p in &mut f.players {
            for g in &mut p.gear {
                if let Some((name, icon, qual, ilvl)) = codex_map.get(&(g.item_id as i64)) {
                    if g.name.is_empty() && !name.is_empty() {
                        g.name = name.clone();
                    }
                    if g.icon.is_empty() && !icon.is_empty() {
                        g.icon = icon.clone();
                    }
                    if g.quality == 0 && *qual > 0 {
                        g.quality = *qual;
                    }
                    if g.item_level == 0 && *ilvl > 0 {
                        g.item_level = *ilvl;
                    }
                }
            }
            if p.avg_item_level == 0 && !p.gear.is_empty() {
                let mut sum = 0u64;
                let mut cnt = 0u64;
                for g in &p.gear {
                    if g.slot != 4 && g.slot != 19 && g.item_level > 0 {
                        sum += g.item_level as u64;
                        cnt += 1;
                    }
                }
                if cnt > 0 {
                    p.avg_item_level = ((sum + cnt / 2) / cnt) as u32;
                }
            }
            let key = p.name.to_lowercase();
            if p.avg_item_level > 0 {
                let e = best_ilvl_by_name.entry(key.clone()).or_insert(0);
                if p.avg_item_level > *e {
                    *e = p.avg_item_level;
                }
            }
            if !p.faction.is_empty() {
                best_faction_by_name
                    .entry(key.clone())
                    .or_insert_with(|| p.faction.clone());
            }
            if !p.realm.is_empty() {
                best_realm_by_name
                    .entry(key)
                    .or_insert_with(|| p.realm.clone());
            }
        }
    }

    for part in participants.iter_mut() {
        let key = part.name.to_lowercase();
        if part.avg_item_level == 0 {
            if let Some(&ilvl) = best_ilvl_by_name.get(&key) {
                part.avg_item_level = ilvl;
            }
        }
        if part.faction.is_empty() {
            if let Some(fac) = best_faction_by_name.get(&key) {
                part.faction = fac.clone();
            }
        }
        if part.realm.is_empty() {
            if let Some(rlm) = best_realm_by_name.get(&key) {
                part.realm = rlm.clone();
            }
        }
    }
}

/// Automatically creates / enriches public Armory profiles for every raider captured
/// via `COMBATANT_INFO` in a combat log (non-destructive; never overwrites user-owned profiles).
async fn sync_armory_profiles_from_fights(
    client: &Client,
    flavor: &str,
    default_realm: &str,
    fights: &[FightDetailPayload],
    now: i64,
) {
    struct BestSnapshot<'a> {
        player: &'a liteforge_combat_log::FightPlayerStats,
        gear_count: usize,
    }
    let mut best_by_player: HashMap<String, BestSnapshot<'_>> = HashMap::new();
    for f in fights {
        for p in &f.players {
            let clean = p.name.trim();
            if clean.is_empty() || clean.eq_ignore_ascii_case("unknown") {
                continue;
            }
            if p.gear.is_empty() && p.class_name.eq_ignore_ascii_case("unknown") {
                continue;
            }
            let key = clean.to_lowercase();
            let gc = p.gear.len();
            let replace = match best_by_player.get(&key) {
                None => true,
                Some(prev) => {
                    gc > prev.gear_count
                        || (gc == prev.gear_count && p.avg_item_level > prev.player.avg_item_level)
                }
            };
            if replace {
                best_by_player.insert(key, BestSnapshot { player: p, gear_count: gc });
            }
        }
    }

    for snap in best_by_player.values().take(120) {
        let p = snap.player;
        let realm = if !p.realm.trim().is_empty() {
            p.realm.as_str()
        } else {
            default_realm
        };
        let equipment: Vec<crate::armory::ArmoryEquippedItem> = p
            .gear
            .iter()
            .filter(|g| (1..=19).contains(&g.slot) && g.item_id > 0)
            .map(|g| crate::armory::ArmoryEquippedItem {
                slot: g.slot as i64,
                item_id: g.item_id as i64,
                name: g.name.clone(),
                quality: g.quality as i64,
                item_level: g.item_level as i64,
                icon: g.icon.clone(),
                enchant_id: g.enchant_id as i64,
                ..Default::default()
            })
            .collect();
        let stats = if let Some(ref s) = p.stats {
            crate::armory::ArmoryStatsPayload {
                strength: s.strength as i64,
                agility: s.agility as i64,
                stamina: s.stamina as i64,
                intellect: s.intellect as i64,
                spirit: s.spirit as i64,
                armor: s.armor as i64,
                ..Default::default()
            }
        } else {
            crate::armory::ArmoryStatsPayload::default()
        };
        let class_name = if p.class_name.eq_ignore_ascii_case("unknown") {
            ""
        } else {
            p.class_name.as_str()
        };
        let spec_name = if p.spec_name.eq_ignore_ascii_case("unknown") {
            ""
        } else {
            p.spec_name.as_str()
        };

        let _ = crate::armory::upsert_armory_character_from_combat_log(
            client,
            flavor,
            "us",
            realm,
            &p.name,
            class_name,
            spec_name,
            &p.faction,
            p.avg_item_level as i64,
            equipment,
            stats,
            now,
        )
        .await;
    }
}

fn report_upgrade_lock(code: &str) -> Arc<tokio::sync::Mutex<()>> {
    static LOCKS: OnceLock<std::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        OnceLock::new();
    let map = LOCKS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(code.to_uppercase())
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

fn report_needs_parser_upgrade(ov: &LogReportOverview) -> bool {
    if !ov.has_raw_log || ov.fights.is_empty() {
        return false;
    }
    ov.fights.iter().all(|f| f.zone_name.is_empty())
        || ov.zone_name.eq_ignore_ascii_case("Orgrimmar")
        || ov.zone_name.eq_ignore_ascii_case("Stormwind City")
        || ov.zone_name.eq_ignore_ascii_case("Ironforge")
}

/// Transparently re-parses legacy reports that were stored before multi-instance zone detection,
/// two-word WoW Forever names, `COMBATANT_INFO` gear/stats, and per-spell cast breakdowns existed.
/// Serialized per report code so concurrent `/overview` and `/fight/:id` fetches share one pass.
async fn maybe_upgrade_legacy_report(
    state: &AppState,
    client: &mut Client,
    ov: &mut LogReportOverview,
) -> bool {
    if !report_needs_parser_upgrade(ov) {
        return false;
    }

    let code = ov.code.clone();
    let lock = report_upgrade_lock(&code);
    let _guard = lock.lock().await;

    // Re-check Postgres after acquiring the lock in case a sibling request already upgraded it
    if let Some(fresh) = load_report_overview_from_db(client, &code).await {
        if !report_needs_parser_upgrade(&fresh) {
            *ov = fresh;
            return true;
        }
    }

    let Some(raw_bytes) =
        fetch_raw_log_gz_bytes(&state.http, &state.logs_dir, &code, &ov.raw_object_key).await
    else {
        return false;
    };

    let flavor = ov.flavor.clone();
    let old_realm = ov.realm.clone();
    let old_zone = ov.zone_name.clone();
    let old_title = ov.title.clone();
    let raw_for_parse = raw_bytes.clone();

    let parsed_res =
        tokio::task::spawn_blocking(move || -> Result<(ParsedCombatReport, String), String> {
            let dec = GzDecoder::new(std::io::Cursor::new(raw_for_parse))
                .take(crate::security::MAX_DECOMPRESSED_RAW_LOG_BYTES);
            let mut hashing = HashingReader::new(dec);
            let parsed = {
                let reader = BufReader::with_capacity(64 * 1024, &mut hashing);
                parse_combat_log_reader(reader, &flavor, "", None)?
            };
            Ok((parsed, hashing.finalize_hex()))
        })
        .await;

    let (mut report, computed_sha256) = match parsed_res {
        Ok(Ok(r)) => r,
        _ => return false,
    };

    // Migrate legacy raw.log.gz to content-addressed Tigris pointer and free local Fly disk
    let mut upgraded_raw_key = ov.raw_object_key.clone();
    if upgraded_raw_key.is_empty() && !computed_sha256.is_empty() && crate::object_store::is_configured() {
        let key = crate::object_store::content_addressed_raw_log_key(&computed_sha256);
        if crate::object_store::put_object_with_timeout(
            &state.http,
            &key,
            "application/gzip",
            &raw_bytes,
            60,
        )
        .await
        .is_ok()
        {
            upgraded_raw_key = key;
            let _ = fs::remove_file(state.logs_dir.join(&code).join("raw.log.gz"));
        }
    }

    let clean_realm = if !report.realm.trim().is_empty() {
        report.realm.trim().chars().take(40).collect::<String>()
    } else if !old_realm.trim().is_empty() {
        old_realm
    } else {
        "Forever".to_string()
    };
    let clean_zone = if !report.zone_name.trim().is_empty() {
        report.zone_name.trim().chars().take(60).collect::<String>()
    } else {
        old_zone.clone()
    };
    let old_is_auto_title = old_title.trim().is_empty()
        || old_title.to_lowercase().contains("orgrimmar")
        || old_title.to_lowercase().contains("stormwind")
        || old_title.eq_ignore_ascii_case(&format!("{} Combat Log", old_zone))
        || old_title.starts_with(&format!("{} (", old_zone));
    let clean_title = if old_is_auto_title {
        format!("{} Combat Log", clean_zone)
    } else {
        old_title
    };

    let started_at = if report.started_at_unix > 0 {
        report.started_at_unix
    } else {
        ov.started_at
    };

    hydrate_report_gear_from_codex(client, &ov.flavor, &mut report.fights, &mut report.participants)
        .await;
    sync_armory_profiles_from_fights(client, &ov.flavor, &clean_realm, &report.fights, started_at)
        .await;

    let mut fight_meta: Vec<(i64, String)> = Vec::with_capacity(report.fights.len());
    for f in &report.fights {
        let f_start = fight_started_at_unix(started_at, f.summary.start_offset_ms);
        let fp = resolve_canonical_pull_fingerprint(client, &ov.flavor, &clean_realm, f_start, f)
            .await;
        fight_meta.push((f_start, fp));
    }

    let summary_cards: Vec<FightSummaryCard> =
        report.fights.iter().map(|f| f.summary.clone()).collect();

    let mut upgraded_ov = ov.clone();
    upgraded_ov.title = clean_title.clone();
    upgraded_ov.zone_name = clean_zone.clone();
    upgraded_ov.realm = clean_realm.clone();
    upgraded_ov.started_at = started_at;
    upgraded_ov.duration_ms = report.duration_ms;
    upgraded_ov.boss_kills = report.boss_kills;
    upgraded_ov.wipes = report.wipes;
    upgraded_ov.raw_object_key = upgraded_raw_key.clone();
    upgraded_ov.participants = report.participants;
    upgraded_ov.fights = summary_cards;

    let Ok(overview_gz) = gzip_json(&upgraded_ov) else {
        return false;
    };

    if let Ok(tx) = client.transaction().await {
        let dur_i64 = upgraded_ov.duration_ms as i64;
        let kills_i32 = upgraded_ov.boss_kills as i32;
        let wipes_i32 = upgraded_ov.wipes as i32;
        let pcount_i32 = upgraded_ov.participants.len() as i32;
        let _ = tx
            .execute(
                "UPDATE log_reports SET
                    title = $1, zone_name = $2, realm = $3, started_at = $4,
                    duration_ms = $5, boss_kills = $6, wipes = $7,
                    player_count = $8, raw_object_key = CASE WHEN $9 <> '' THEN $9 ELSE raw_object_key END,
                    overview_gz = $10
                 WHERE code = $11",
                &[
                    &clean_title,
                    &clean_zone,
                    &clean_realm,
                    &started_at,
                    &dur_i64,
                    &kills_i32,
                    &wipes_i32,
                    &pcount_i32,
                    &upgraded_raw_key,
                    &overview_gz,
                    &code,
                ],
            )
            .await;

        let _ = tx
            .execute("DELETE FROM log_fights WHERE report_code = $1", &[&code])
            .await;
        let _ = tx
            .execute("DELETE FROM log_rankings WHERE report_code = $1", &[&code])
            .await;

        for (fight, (f_start, fp)) in report.fights.iter().zip(fight_meta.iter()) {
            let fid_i32 = fight.summary.fight_id as i32;
            let enc_i32 = fight.summary.encounter_id as i32;
            let f_dur_i64 = fight.summary.duration_ms as i64;
            let raid_size_i32 = fight.summary.raid_size as i32;
            let deaths_i32 = fight.summary.deaths_count as i32;
            let _ = tx
                .execute(
                    "INSERT INTO log_fights (
                        report_code, fight_id, encounter_id, boss_name, is_boss, kill,
                        duration_ms, raid_size, raid_dps, raid_hps, deaths, pull_fingerprint, started_at
                     ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
                    &[
                        &code,
                        &fid_i32,
                        &enc_i32,
                        &fight.summary.name,
                        &fight.summary.is_boss,
                        &fight.summary.kill,
                        &f_dur_i64,
                        &raid_size_i32,
                        &fight.summary.raid_dps,
                        &fight.summary.raid_hps,
                        &deaths_i32,
                        fp,
                        f_start,
                    ],
                )
                .await;

            if upgraded_ov.visibility == "public"
                && fight.summary.is_boss
                && fight.summary.kill
                && fight.summary.encounter_id > 0
            {
                let fight_zone = if !fight.summary.zone_name.is_empty() {
                    fight.summary.zone_name.as_str()
                } else {
                    clean_zone.as_str()
                };
                for p in &fight.players {
                    if p.name.trim().is_empty() || (p.dps <= 0.0 && p.hps <= 0.0) {
                        continue;
                    }
                    let _ = upsert_log_ranking_tx(
                        &tx,
                        &upgraded_ov.flavor,
                        &clean_realm,
                        fight_zone,
                        enc_i32,
                        &fight.summary.name,
                        &p.name,
                        &p.class_name,
                        &p.spec_name,
                        &p.role,
                        p.dps,
                        p.hps,
                        f_dur_i64,
                        p.deaths as i32,
                        &code,
                        fid_i32,
                        *f_start,
                        fp,
                    )
                    .await;
                }
            }
        }
        let _ = tx.commit().await;
    }

    let report_folder = state.logs_dir.join(&code);
    let _ = fs::create_dir_all(&report_folder);
    for fight in &mut report.fights {
        if fight.summary.is_boss && fight.summary.encounter_id > 0 {
            enrich_fight_parse_percentiles(client, &upgraded_ov.flavor, fight).await;
        }
        if let Ok(gz) = gzip_json(fight) {
            let _ = fs::write(
                report_folder.join(format!("fight_{}.json.gz", fight.summary.fight_id)),
                gz,
            );
        }
    }

    spawn_mirror_report_blobs_to_tigris(state.http.clone(), state.logs_dir.clone(), code);
    *ov = upgraded_ov;
    true
}

pub async fn compute_player_parse_percentile(
    client: &Client,
    flavor: &str,
    encounter_id: u32,
    class_name: &str,
    role: &str,
    dps: f64,
    hps: f64,
) -> Option<f64> {
    if encounter_id == 0 {
        return None;
    }
    let use_hps = role == "healer" && hps > dps;
    let val = if use_hps { hps } else { dps };
    if val <= 0.0 {
        return Some(0.0);
    }
    let (total, below) = crate::db::logs_repo::ranking_percentile_counts(
        client,
        flavor,
        encounter_id as i64,
        class_name,
        use_hps,
        val - 0.01,
    )
    .await;
    if total <= 1 {
        return Some(100.0);
    }
    let pct = ((below as f64 / (total - 1) as f64) * 100.0)
        .round()
        .clamp(1.0, 100.0);
    Some(pct)
}

async fn enrich_fight_parse_percentiles(
    client: &Client,
    flavor: &str,
    fight: &mut FightDetailPayload,
) {
    let enc_id = fight.summary.encounter_id;
    if enc_id == 0 {
        return;
    }
    for p in &mut fight.players {
        p.parse_pct = compute_player_parse_percentile(
            client,
            flavor,
            enc_id,
            &p.class_name,
            &p.role,
            p.dps,
            p.hps,
        )
        .await;
    }
}

// ============================================================================
// Axum HTTP Handlers
// ============================================================================

/// Uploads compressed fight blobs in `logs_dir/{report_code}` to Tigris and removes
/// local copies once every PUT succeeds so Fly's local disk stays lean.
fn spawn_mirror_report_blobs_to_tigris(
    http: reqwest::Client,
    logs_dir: std::path::PathBuf,
    report_code: String,
) {
    if !crate::object_store::is_configured() {
        return;
    }
    tokio::spawn(async move {
        let dir = logs_dir.join(&report_code);
        let Ok(entries) = fs::read_dir(&dir) else {
            return;
        };
        let mut all_ok = true;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Ok(bytes) = tokio::fs::read(&path).await {
                let s3_key = format!("logs/{report_code}/{fname}");
                if crate::object_store::put_object_with_timeout(
                    &http,
                    &s3_key,
                    "application/gzip",
                    &bytes,
                    30,
                )
                .await
                .is_ok()
                {
                    let _ = tokio::fs::remove_file(&path).await;
                } else {
                    all_ok = false;
                }
            }
        }
        if all_ok {
            let _ = tokio::fs::remove_dir(&dir).await;
        }
    });
}

/// Persists a compressed raw combat log ONCE to content-addressed Tigris storage
/// (`logs/raw/{sha2}/{sha256}.log.gz`) and deletes the temporary local file immediately.
/// Falls back to local `logs_dir/logs/raw/...` only when Tigris env vars aren't configured.
async fn persist_raw_log_to_tigris_or_local(
    http: &reqwest::Client,
    logs_dir: &Path,
    temp_gz_path: &Path,
    raw_sha256: &str,
) -> Result<String, String> {
    let key = crate::object_store::content_addressed_raw_log_key(raw_sha256);
    if crate::object_store::is_configured() {
        let bytes = tokio::fs::read(temp_gz_path)
            .await
            .map_err(|e| format!("Failed reading compressed raw log for Tigris upload: {}", e))?;
        crate::object_store::put_object_with_timeout(http, &key, "application/gzip", &bytes, 60)
            .await?;
        let _ = tokio::fs::remove_file(temp_gz_path).await;
        Ok(key)
    } else {
        let dest = logs_dir.join(&key);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating local raw log dir: {}", e))?;
        }
        if !dest.is_file() {
            fs::rename(temp_gz_path, &dest)
                .or_else(|_| fs::copy(temp_gz_path, &dest).map(|_| ()))
                .map_err(|e| format!("Failed storing local raw log: {}", e))?;
        }
        let _ = fs::remove_file(temp_gz_path);
        Ok(key)
    }
}

/// Fetches compressed raw combat log bytes using the stored Tigris pointer (`raw_object_key`),
/// with automatic fallback to legacy `logs/{code}/raw.log.gz` (never writing permanently to Fly disk).
async fn fetch_raw_log_gz_bytes(
    http: &reqwest::Client,
    logs_dir: &Path,
    report_code: &str,
    raw_object_key: &str,
) -> Option<Vec<u8>> {
    let clean_key = raw_object_key.trim();
    if !clean_key.is_empty() {
        let local_ptr = logs_dir.join(clean_key);
        if local_ptr.is_file() {
            if let Ok(b) = tokio::fs::read(&local_ptr).await {
                return Some(b);
            }
        }
        if let Some(remote) =
            crate::object_store::get_object_with_timeout(http, clean_key, 45).await
        {
            return Some(remote);
        }
    }
    // Legacy pre-V013 fallback
    let legacy_local = logs_dir.join(report_code).join("raw.log.gz");
    if legacy_local.is_file() {
        if let Ok(b) = tokio::fs::read(&legacy_local).await {
            return Some(b);
        }
    }
    let legacy_s3 = format!("logs/{report_code}/raw.log.gz");
    crate::object_store::get_object_with_timeout(http, &legacy_s3, 45).await
}

/// Fetches a compressed `fight_{id}.json.gz` blob from local cache or Tigris.
async fn fetch_fight_blob_gz_bytes(
    http: &reqwest::Client,
    logs_dir: &Path,
    report_code: &str,
    fight_id: u32,
) -> Option<Vec<u8>> {
    let fname = format!("fight_{}.json.gz", fight_id);
    let local_path = logs_dir.join(report_code).join(&fname);
    if local_path.is_file() {
        if let Ok(b) = tokio::fs::read(&local_path).await {
            return Some(b);
        }
    }
    let s3_key = format!("logs/{report_code}/{fname}");
    crate::object_store::get_object_with_timeout(http, &s3_key, 20).await
}

pub async fn upload_parsed_log(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ParsedLogUploadQuery>,
    body: Bytes,
) -> impl IntoResponse {
    let Some(auth_user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": "Sign in with Battle.net to upload combat logs."
            })),
        )
            .into_response();
    };

    let is_gzip = headers
        .get("content-encoding")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.eq_ignore_ascii_case("gzip"))
        .unwrap_or(false)
        || (body.len() >= 2 && body[0] == 0x1f && body[1] == 0x8b);

    let parsed: ParsedCombatReport = if is_gzip {
        match gunzip_json(&body) {
            Ok(p) => p,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": e })),
                )
                    .into_response();
            }
        }
    } else {
        match serde_json::from_slice(&body) {
            Ok(p) => p,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": format!("Invalid JSON: {}", e) })),
                )
                    .into_response();
            }
        }
    };

    let mut client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    match store_or_merge_report(
        &mut client,
        &state.logs_dir,
        None,
        0,
        "",
        "",
        "",
        parsed,
        Some(auth_user.id),
        &auth_user.battletag,
        q.visibility.as_deref(),
        q.guild_id,
        q.report_code.as_deref(),
        q.auto_merge.unwrap_or(true),
        now_secs() as i64,
    )
    .await
    {
        Ok(outcome) => {
            spawn_mirror_report_blobs_to_tigris(
                state.http.clone(),
                state.logs_dir.clone(),
                outcome.overview.code.clone(),
            );
            (
                StatusCode::OK,
                Json(
                    serde_json::to_value(LogUploadResponse {
                        ok: true,
                        code: outcome.overview.code.clone(),
                        deduplicated: outcome.deduplicated,
                        merged: outcome.merged,
                        new_fights_added: outcome.new_fights_added,
                        duplicate_fights_skipped: outcome.duplicate_fights_skipped,
                        created_reports: vec![outcome.overview.clone()],
                        overview: outcome.overview,
                    })
                    .unwrap(),
                ),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

pub async fn upload_raw_combat_log(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<RawLogUploadQuery>,
    body: Bytes,
) -> impl IntoResponse {
    let Some(auth_user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": "Sign in with Battle.net to upload combat logs."
            })),
        )
            .into_response();
    };

    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Uploaded combat log file is empty." })),
        )
            .into_response();
    }

    let is_gzip = headers
        .get("content-encoding")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.eq_ignore_ascii_case("gzip"))
        .unwrap_or(false)
        || (body.len() >= 2 && body[0] == 0x1f && body[1] == 0x8b);

    let tmp_dir = state.logs_dir.join("_tmp");
    if let Err(e) = fs::create_dir_all(&tmp_dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed creating temp upload folder: {}", e) })),
        )
            .into_response();
    }
    let temp_id = generate_report_code();
    let temp_gz_path = tmp_dir.join(format!("{}.log.gz", temp_id));

    // Stream compressed raw log into a temporary file first and drop the HTTP body immediately
    // so peak RAM stays well under Fly.io's 256-512 MB limit.
    let temp_for_write = temp_gz_path.clone();
    let write_res = tokio::task::spawn_blocking(move || -> Result<u64, String> {
        if is_gzip {
            fs::write(&temp_for_write, &body)
                .map_err(|e| format!("Failed writing temp raw.log.gz: {}", e))?;
        } else {
            let file = fs::File::create(&temp_for_write)
                .map_err(|e| format!("Failed creating temp raw.log.gz: {}", e))?;
            let mut enc = GzEncoder::new(file, Compression::default());
            enc.write_all(&body)
                .map_err(|e| format!("Failed compressing raw combat log: {}", e))?;
            enc.finish()
                .map_err(|e| format!("Failed finalizing temp raw.log.gz: {}", e))?;
        }
        drop(body);
        let len = fs::metadata(&temp_for_write)
            .map(|m| m.len())
            .unwrap_or(0);
        Ok(len)
    })
    .await;

    let raw_gz_bytes = match write_res {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => {
            let _ = fs::remove_file(&temp_gz_path);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response();
        }
        Err(e) => {
            let _ = fs::remove_file(&temp_gz_path);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("Upload write task failed: {}", e) })),
            )
                .into_response();
        }
    };

    let temp_for_parse = temp_gz_path.clone();
    let q_flavor = q.flavor.clone();
    let q_realm = q.realm.clone();
    let q_title = q.title.clone();
    let parse_res =
        tokio::task::spawn_blocking(move || -> Result<(ParsedCombatReport, String), String> {
            let file = fs::File::open(&temp_for_parse)
                .map_err(|e| format!("Failed opening temp raw.log.gz: {}", e))?;
            let dec = GzDecoder::new(file).take(crate::security::MAX_DECOMPRESSED_RAW_LOG_BYTES);
            let mut hashing = HashingReader::new(dec);
            let parsed = {
                let reader = BufReader::with_capacity(64 * 1024, &mut hashing);
                parse_combat_log_reader(reader, &q_flavor, &q_realm, q_title.as_deref())?
            };
            Ok((parsed, hashing.finalize_hex()))
        })
        .await;

    let (parsed, raw_sha256) = match parse_res {
        Ok(Ok(p)) => p,
        Ok(Err(e)) => {
            let _ = fs::remove_file(&temp_gz_path);
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response();
        }
        Err(e) => {
            let _ = fs::remove_file(&temp_gz_path);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("Parse task failed: {}", e) })),
            )
                .into_response();
        }
    };

    // Store raw compressed log ONCE in content-addressed Tigris (`logs/raw/{sha2}/{sha256}.log.gz`)
    // and delete the temp file immediately — Postgres keeps ONLY the lightweight pointer.
    let raw_object_key = match persist_raw_log_to_tigris_or_local(
        &state.http,
        &state.logs_dir,
        &temp_gz_path,
        &raw_sha256,
    )
    .await
    {
        Ok(k) => k,
        Err(e) => {
            let _ = fs::remove_file(&temp_gz_path);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response();
        }
    };

    // Smart multi-instance / multi-session splitting: when a single WoWCombatLog.txt spans
    // multiple raids/dungeons (e.g. Onyxia's Lair + Hyjal Summit) or >2h gaps, create crisp
    // independent reports linked by `session_group` sharing the single Tigris `raw_object_key`!
    let is_live_append = q
        .report_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some();
    let sessions = if is_live_append {
        vec![parsed]
    } else {
        split_parsed_report_by_session(parsed)
    };
    let session_group = if sessions.len() > 1 {
        generate_report_code()
    } else {
        String::new()
    };

    let mut client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let now_ts = now_secs() as i64;
    let total_sessions = sessions.len();
    let mut outcomes: Vec<StoreReportOutcome> = Vec::with_capacity(total_sessions);

    for (idx, session_report) in sessions.into_iter().enumerate() {
        let session_sha = if total_sessions == 1 {
            raw_sha256.clone()
        } else {
            format!("{}:s{}", raw_sha256, idx)
        };
        match store_or_merge_report(
            &mut client,
            &state.logs_dir,
            None,
            raw_gz_bytes,
            &session_sha,
            &raw_object_key,
            &session_group,
            session_report,
            Some(auth_user.id),
            &auth_user.battletag,
            q.visibility.as_deref(),
            q.guild_id,
            q.report_code.as_deref(),
            q.auto_merge.unwrap_or(true),
            now_ts,
        )
        .await
        {
            Ok(outcome) => {
                if !outcome.deduplicated || outcome.merged {
                    spawn_mirror_report_blobs_to_tigris(
                        state.http.clone(),
                        state.logs_dir.clone(),
                        outcome.overview.code.clone(),
                    );
                }
                outcomes.push(outcome);
            }
            Err(e) => {
                if outcomes.is_empty() {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(serde_json::json!({ "error": e })),
                    )
                        .into_response();
                }
            }
        }
    }

    if outcomes.is_empty() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Failed storing parsed combat log sessions." })),
        )
            .into_response();
    }

    // Populate sibling links across all split reports
    let all_siblings: Vec<SiblingReportLink> = outcomes
        .iter()
        .map(|o| SiblingReportLink {
            code: o.overview.code.clone(),
            title: o.overview.title.clone(),
            zone_name: o.overview.zone_name.clone(),
            boss_kills: o.overview.boss_kills,
            wipes: o.overview.wipes,
            duration_ms: o.overview.duration_ms,
        })
        .collect();
    if all_siblings.len() > 1 {
        for o in &mut outcomes {
            o.overview.sibling_reports = all_siblings
                .iter()
                .filter(|s| s.code != o.overview.code)
                .cloned()
                .collect();
        }
    }

    // Choose the primary report to focus (most boss kills, tie-breaking on the latest session)
    let primary_idx = outcomes
        .iter()
        .enumerate()
        .max_by_key(|(idx, o)| (o.overview.boss_kills, o.overview.fights.len(), *idx))
        .map(|(idx, _)| idx)
        .unwrap_or(0);

    let created_reports: Vec<LogReportOverview> =
        outcomes.iter().map(|o| o.overview.clone()).collect();
    let total_new_fights: u32 = outcomes.iter().map(|o| o.new_fights_added).sum();
    let total_dup_fights: u32 = outcomes.iter().map(|o| o.duplicate_fights_skipped).sum();
    let all_dedup = outcomes.iter().all(|o| o.deduplicated);
    let any_merged = outcomes.iter().any(|o| o.merged);
    let primary = outcomes.swap_remove(primary_idx);

    (
        StatusCode::OK,
        Json(
            serde_json::to_value(LogUploadResponse {
                ok: true,
                code: primary.overview.code.clone(),
                deduplicated: all_dedup,
                merged: any_merged,
                new_fights_added: total_new_fights,
                duplicate_fights_skipped: total_dup_fights,
                overview: primary.overview,
                created_reports,
            })
            .unwrap(),
        ),
    )
        .into_response()
}

fn row_to_log_report_list_item(r: &tokio_postgres::Row) -> LogReportListItem {
    LogReportListItem {
        code: r.get(0),
        title: r.get(1),
        zone_name: r.get(2),
        flavor: r.get(3),
        realm: r.get(4),
        // Never expose uploader BattleTags in public or shared report listings.
        author_name: String::new(),
        author_user_id: r.get(6),
        started_at: r.get(7),
        duration_ms: r.get::<_, i64>(8).max(0) as u64,
        boss_kills: r.get::<_, i32>(9).max(0) as u32,
        wipes: r.get::<_, i32>(10).max(0) as u32,
        player_count: r.get::<_, i32>(11).max(0) as u32,
        has_raw_log: r.get(12),
        raw_gz_bytes: r.get::<_, i64>(13).max(0) as u64,
        created_at: r.get(14),
        visibility: r.get(15),
        guild_id: r.get(16),
        guild_name: r.get(17),
    }
}

pub async fn list_log_reports(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ReportsListQuery>,
) -> impl IntoResponse {
    let auth_user = crate::pg_auth::authenticate_headers_pg(&headers).await;
    let viewer_uid = auth_user.as_ref().map(|u| u.id);

    let scope = if q.mine == Some(true) {
        "mine"
    } else {
        q.scope.as_deref().map(str::trim).unwrap_or("public")
    };

    let flavor = if q.flavor.trim().is_empty() || q.flavor == "all" {
        String::new()
    } else {
        sanitize_part(&q.flavor, 24)
    };
    let zone = q.zone.trim().to_lowercase();
    let search = format!("%{}%", q.q.trim().to_lowercase());
    let has_search = !q.q.trim().is_empty();
    let lim = q.limit.unwrap_or(35).clamp(1, 100) as i64;

    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let rows = match scope {
        "mine" => {
            let Some(uid) = viewer_uid else {
                return Json(Vec::<LogReportListItem>::new()).into_response();
            };
            client
                .query(
                    "SELECT r.code, r.title, r.zone_name, r.flavor, r.realm, r.author_name, r.author_user_id,
                            r.started_at, r.duration_ms, r.boss_kills, r.wipes, r.player_count,
                            r.has_raw_log, r.raw_gz_bytes, r.created_at,
                            COALESCE(r.visibility, 'public'), r.guild_id, g.name
                     FROM log_reports r
                     LEFT JOIN guilds g ON g.id = r.guild_id
                     WHERE ($1 = '' OR r.flavor = $1)
                       AND ($2 = '' OR LOWER(r.zone_name) = $2)
                       AND (NOT $3 OR LOWER(r.title) LIKE $4 OR LOWER(r.zone_name) LIKE $4 OR LOWER(r.code) LIKE $4)
                       AND (
                           r.author_user_id = $5
                           OR (
                               COALESCE(r.visibility, 'public') <> 'private'
                               AND EXISTS (
                                   SELECT 1
                                   FROM log_rankings lr
                                   JOIN armory_characters ac
                                     ON ac.owner_user_id = $5
                                    AND ac.name_lower = lr.char_lower
                                    AND (ac.flavor = lr.flavor OR ac.flavor = r.flavor)
                                   WHERE lr.report_code = r.code
                               )
                           )
                       )
                     ORDER BY r.created_at DESC
                     LIMIT $6",
                    &[&flavor, &zone, &has_search, &search, &uid, &lim],
                )
                .await
                .unwrap_or_default()
        }
        "guild" => {
            let Some(uid) = viewer_uid else {
                return Json(Vec::<LogReportListItem>::new()).into_response();
            };
            let gids = user_guild_ids_pg(&client, uid).await;
            if gids.is_empty() {
                return Json(Vec::<LogReportListItem>::new()).into_response();
            }
            let target_gids: Vec<i64> = if let Some(req_gid) = q.guild_id {
                if !gids.contains(&req_gid) {
                    return Json(Vec::<LogReportListItem>::new()).into_response();
                }
                vec![req_gid]
            } else {
                gids
            };
            client
                .query(
                    "SELECT r.code, r.title, r.zone_name, r.flavor, r.realm, r.author_name, r.author_user_id,
                            r.started_at, r.duration_ms, r.boss_kills, r.wipes, r.player_count,
                            r.has_raw_log, r.raw_gz_bytes, r.created_at,
                            COALESCE(r.visibility, 'public'), r.guild_id, g.name
                     FROM log_reports r
                     LEFT JOIN guilds g ON g.id = r.guild_id
                     WHERE ($1 = '' OR r.flavor = $1)
                       AND ($2 = '' OR LOWER(r.zone_name) = $2)
                       AND (NOT $3 OR LOWER(r.title) LIKE $4 OR LOWER(r.zone_name) LIKE $4 OR LOWER(r.code) LIKE $4)
                       AND r.visibility = 'guild'
                       AND r.guild_id = ANY($5)
                     ORDER BY r.created_at DESC
                     LIMIT $6",
                    &[&flavor, &zone, &has_search, &search, &target_gids, &lim],
                )
                .await
                .unwrap_or_default()
        }
        _ => client
            .query(
                "SELECT r.code, r.title, r.zone_name, r.flavor, r.realm, r.author_name, r.author_user_id,
                        r.started_at, r.duration_ms, r.boss_kills, r.wipes, r.player_count,
                        r.has_raw_log, r.raw_gz_bytes, r.created_at,
                        COALESCE(r.visibility, 'public'), r.guild_id, g.name
                 FROM log_reports r
                 LEFT JOIN guilds g ON g.id = r.guild_id
                 WHERE ($1 = '' OR r.flavor = $1)
                   AND ($2 = '' OR LOWER(r.zone_name) = $2)
                   AND (NOT $3 OR LOWER(r.title) LIKE $4 OR LOWER(r.zone_name) LIKE $4 OR LOWER(r.code) LIKE $4)
                   AND COALESCE(r.visibility, 'public') = 'public'
                 ORDER BY r.created_at DESC
                 LIMIT $5",
                &[&flavor, &zone, &has_search, &search, &lim],
            )
            .await
            .unwrap_or_default(),
    };

    let out: Vec<LogReportListItem> = rows.iter().map(row_to_log_report_list_item).collect();
    Json(out).into_response()
}

struct ReportAccessRecord {
    code: String,
    flavor: String,
    visibility: String,
    guild_id: Option<i64>,
    guild_name: Option<String>,
    overview_gz: Vec<u8>,
    raw_object_key: String,
    session_group: String,
}

async fn check_report_access(
    client: &Client,
    clean_code: &str,
    viewer_uid: Option<i64>,
) -> Result<ReportAccessRecord, (StatusCode, &'static str)> {
    let row = client
        .query_opt(
            "SELECT r.code, r.flavor, r.author_user_id, COALESCE(r.visibility, 'public'),
                    r.guild_id, g.name, r.overview_gz,
                    COALESCE(r.raw_object_key, ''), COALESCE(r.session_group, '')
             FROM log_reports r
             LEFT JOIN guilds g ON g.id = r.guild_id
             WHERE UPPER(r.code) = UPPER($1)",
            &[&clean_code],
        )
        .await
        .ok()
        .flatten();

    let Some(r) = row else {
        return Err((StatusCode::NOT_FOUND, "Report not found"));
    };
    let real_code: String = r.get(0);
    let flavor: String = r.get(1);
    let author_uid: Option<i64> = r.get(2);
    let vis: String = r.get(3);
    let gid: Option<i64> = r.get(4);
    let gname: Option<String> = r.get(5);
    let ov_gz: Vec<u8> = r.get(6);
    let raw_object_key: String = r.get(7);
    let session_group: String = r.get(8);

    if !can_access_shared_item_pg(client, &vis, author_uid, gid, viewer_uid).await {
        return Err((
            StatusCode::FORBIDDEN,
            "This combat log report is private or restricted to guild members.",
        ));
    }

    Ok(ReportAccessRecord {
        code: real_code,
        flavor,
        visibility: vis,
        guild_id: gid,
        guild_name: gname,
        overview_gz: ov_gz,
        raw_object_key,
        session_group,
    })
}

async fn load_sibling_reports(
    client: &Client,
    session_group: &str,
    exclude_code: &str,
    viewer_uid: Option<i64>,
) -> Vec<SiblingReportLink> {
    if session_group.trim().is_empty() {
        return Vec::new();
    }
    let rows = client
        .query(
            "SELECT code, title, zone_name, boss_kills, wipes, duration_ms,
                    COALESCE(visibility, 'public'), author_user_id, guild_id
             FROM log_reports
             WHERE session_group = $1 AND code <> $2
             ORDER BY started_at ASC",
            &[&session_group, &exclude_code],
        )
        .await
        .unwrap_or_default();
    let mut out = Vec::new();
    for r in rows {
        let vis: String = r.get(6);
        let author_uid: Option<i64> = r.get(7);
        let gid: Option<i64> = r.get(8);
        if can_access_shared_item_pg(client, &vis, author_uid, gid, viewer_uid).await {
            out.push(SiblingReportLink {
                code: r.get(0),
                title: r.get(1),
                zone_name: r.get(2),
                boss_kills: r.get::<_, i32>(3).max(0) as u32,
                wipes: r.get::<_, i32>(4).max(0) as u32,
                duration_ms: r.get::<_, i64>(5).max(0) as u64,
            });
        }
    }
    out
}

pub async fn update_log_report_visibility(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(code): AxumPath<String>,
    Json(req): Json<UpdateReportVisibilityRequest>,
) -> impl IntoResponse {
    let clean_code: String = code
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(20)
        .collect();
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        )
            .into_response();
    };

    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let row = client
        .query_opt(
            "SELECT code, author_user_id, overview_gz FROM log_reports WHERE UPPER(code) = UPPER($1)",
            &[&clean_code],
        )
        .await
        .ok()
        .flatten();
    let Some(r) = row else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Report not found." })),
        )
            .into_response();
    };
    let real_code: String = r.get(0);
    let owner_uid: Option<i64> = r.get(1);
    let ov_gz: Vec<u8> = r.get(2);

    if owner_uid != Some(user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Only the report owner can change its visibility." })),
        )
            .into_response();
    }

    let next_vis = packs_auth::normalize_visibility(Some(&req.visibility));
    let (next_gid, next_gname) = if next_vis == "guild" {
        let Some(gid) = req.guild_id else {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Select a guild for Guild visibility." })),
            )
                .into_response();
        };
        if !is_guild_member_pg(&client, gid, user.id).await {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": "You are not a member of that guild." })),
            )
                .into_response();
        }
        (Some(gid), guild_name_by_id_pg(&client, gid).await)
    } else {
        (None, None)
    };

    // Remove from public leaderboards when switched to non-public
    if next_vis != "public" {
        let _ = client
            .execute(
                "DELETE FROM log_rankings WHERE report_code = $1",
                &[&real_code],
            )
            .await;
    }

    let mut updated_gz = ov_gz;
    if let Ok(mut ov) = gunzip_json::<LogReportOverview>(&updated_gz) {
        ov.visibility = next_vis.to_string();
        ov.guild_id = next_gid;
        ov.guild_name = next_gname.clone();
        if let Ok(gz) = gzip_json(&ov) {
            updated_gz = gz;
        }
    }

    let _ = client
        .execute(
            "UPDATE log_reports SET visibility = $1, guild_id = $2, overview_gz = $3 WHERE code = $4",
            &[&next_vis, &next_gid, &updated_gz, &real_code],
        )
        .await;

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "code": real_code,
            "visibility": next_vis,
            "guildId": next_gid,
            "guildName": next_gname,
        })),
    )
        .into_response()
}

pub async fn get_log_report_overview(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(code): AxumPath<String>,
) -> impl IntoResponse {
    let clean_code: String = code
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(20)
        .collect();
    let viewer_uid = crate::pg_auth::authenticate_headers_pg(&headers)
        .await
        .map(|u| u.id);
    let mut client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let access = match check_report_access(&client, &clean_code, viewer_uid).await {
        Ok(t) => t,
        Err((st, msg)) => {
            return (st, Json(serde_json::json!({ "error": msg }))).into_response();
        }
    };

    match gunzip_json::<LogReportOverview>(&access.overview_gz) {
        Ok(mut ov) => {
            // Never expose uploader BattleTags on report overview payloads.
            ov.author_name = String::new();
            ov.visibility = access.visibility;
            ov.guild_id = access.guild_id;
            ov.guild_name = access.guild_name;
            if !access.raw_object_key.is_empty() {
                ov.raw_object_key = access.raw_object_key;
                ov.has_raw_log = true;
            }
            ov.session_group = access.session_group.clone();
            if !ov.has_raw_log {
                let raw_path = state.logs_dir.join(&ov.code).join("raw.log.gz");
                if let Ok(meta) = fs::metadata(&raw_path) {
                    if meta.is_file() && meta.len() > 0 {
                        ov.has_raw_log = true;
                        ov.raw_gz_bytes = meta.len();
                    }
                }
            }
            let _ = maybe_upgrade_legacy_report(&state, &mut client, &mut ov).await;
            ov.sibling_reports =
                load_sibling_reports(&client, &ov.session_group, &ov.code, viewer_uid).await;
            ov.author_name = String::new();
            (StatusCode::OK, Json(serde_json::to_value(ov).unwrap())).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

pub async fn get_log_fight_detail(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((code, fight_id)): AxumPath<(String, u32)>,
) -> impl IntoResponse {
    let clean_code: String = code
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(20)
        .collect();

    let viewer_uid = crate::pg_auth::authenticate_headers_pg(&headers)
        .await
        .map(|u| u.id);
    let mut client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let access = match check_report_access(&client, &clean_code, viewer_uid).await {
        Ok(t) => t,
        Err((st, msg)) => {
            return (st, Json(serde_json::json!({ "error": msg }))).into_response();
        }
    };
    let real_code = access.code;
    let flavor = access.flavor;

    // Transparently upgrade legacy reports before reading fight_<id>.json.gz so direct deep-links
    // (e.g. /logs/report/CODE/3) immediately get gear, casts, full names, and instance zones.
    if let Ok(mut ov) = gunzip_json::<LogReportOverview>(&access.overview_gz) {
        ov.visibility = access.visibility;
        ov.guild_id = access.guild_id;
        ov.guild_name = access.guild_name;
        if !access.raw_object_key.is_empty() {
            ov.raw_object_key = access.raw_object_key;
            ov.has_raw_log = true;
        }
        if report_needs_parser_upgrade(&ov) {
            let _ = maybe_upgrade_legacy_report(&state, &mut client, &mut ov).await;
        }
    }

    let Some(gz) =
        fetch_fight_blob_gz_bytes(&state.http, &state.logs_dir, &real_code, fight_id).await
    else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Fight #{} not found", fight_id) })),
        )
            .into_response();
    };

    let mut detail: FightDetailPayload = match gunzip_json(&gz) {
        Ok(d) => d,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response();
        }
    };

    if detail.summary.is_boss && detail.summary.encounter_id > 0 {
        enrich_fight_parse_percentiles(&client, &flavor, &mut detail).await;
    }

    (StatusCode::OK, Json(serde_json::to_value(detail).unwrap())).into_response()
}

#[derive(Debug, Deserialize)]
pub struct SpeedrunsQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedrunReportRow {
    pub rank: usize,
    pub code: String,
    pub title: String,
    pub zone_name: String,
    pub realm: String,
    pub duration_ms: i64,
    pub boss_kills: i64,
    pub wipes: i64,
    pub player_count: i64,
    pub started_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FastestBossKillRow {
    pub rank: usize,
    pub boss_name: String,
    pub zone_name: String,
    pub realm: String,
    pub report_code: String,
    pub fight_id: i64,
    pub duration_ms: i64,
    pub raid_size: i64,
    pub raid_dps: f64,
    pub deaths: i64,
    pub started_at: i64,
}

pub async fn get_log_speedruns(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<SpeedrunsQuery>,
) -> impl IntoResponse {
    let flavor = if q.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        sanitize_part(&q.flavor, 24)
    };
    let lim = q.limit.unwrap_or(25).clamp(1, 50) as i64;
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let mut fastest_runs: Vec<SpeedrunReportRow> = client
        .query(
            "SELECT code, title, zone_name, realm, duration_ms, boss_kills, wipes, player_count, started_at
             FROM log_reports
             WHERE flavor = $1 AND visibility = 'public' AND boss_kills > 0 AND duration_ms > 0
             ORDER BY duration_ms ASC
             LIMIT $2",
            &[&flavor, &lim],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| SpeedrunReportRow {
                    rank: 0,
                    code: r.get(0),
                    title: r.get(1),
                    zone_name: r.get(2),
                    realm: r.get(3),
                    duration_ms: r.get(4),
                    boss_kills: r.get::<_, i32>(5) as i64,
                    wipes: r.get::<_, i32>(6) as i64,
                    player_count: r.get::<_, i32>(7) as i64,
                    started_at: r.get(8),
                })
                .collect()
        })
        .unwrap_or_default();
    for (idx, row) in fastest_runs.iter_mut().enumerate() {
        row.rank = idx + 1;
    }

    let mut fastest_boss_kills: Vec<FastestBossKillRow> = client
        .query(
            "SELECT f.boss_name, r.zone_name, r.realm, r.code, f.fight_id, f.duration_ms,
                    f.raid_size, f.raid_dps, f.deaths, r.started_at
             FROM log_fights f
             JOIN log_reports r ON r.code = f.report_code
             WHERE r.flavor = $1 AND r.visibility = 'public' AND f.is_boss = TRUE AND f.kill = TRUE AND f.duration_ms > 0
             ORDER BY f.duration_ms ASC
             LIMIT $2",
            &[&flavor, &lim],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| FastestBossKillRow {
                    rank: 0,
                    boss_name: r.get(0),
                    zone_name: r.get(1),
                    realm: r.get(2),
                    report_code: r.get(3),
                    fight_id: r.get::<_, i32>(4) as i64,
                    duration_ms: r.get(5),
                    raid_size: r.get::<_, i32>(6) as i64,
                    raid_dps: r.get(7),
                    deaths: r.get::<_, i32>(8) as i64,
                    started_at: r.get(9),
                })
                .collect()
        })
        .unwrap_or_default();
    for (idx, row) in fastest_boss_kills.iter_mut().enumerate() {
        row.rank = idx + 1;
    }

    (
        StatusCode::OK,
        [(
            axum::http::header::CACHE_CONTROL,
            "public, max-age=60, stale-while-revalidate=120",
        )],
        Json(serde_json::json!({
            "flavor": flavor,
            "fastestRuns": fastest_runs,
            "fastestBossKills": fastest_boss_kills,
        })),
    )
        .into_response()
}

pub async fn get_log_rankings(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<RankingsQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let metric = if q.metric.eq_ignore_ascii_case("hps") {
        "hps"
    } else {
        "dps"
    };
    let lim = q.limit.unwrap_or(50).clamp(1, 100) as i64;
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let encounters: Vec<EncounterCatalogRow> = client
        .query(
            "SELECT encounter_id, MAX(boss_name) AS boss_name, MAX(zone_name) AS zone_name,
                    COUNT(DISTINCT report_code || ':' || fight_id::TEXT)::BIGINT
             FROM log_rankings
             WHERE flavor = $1
             GROUP BY encounter_id
             ORDER BY COUNT(*) DESC, MAX(boss_name) ASC
             LIMIT 40",
            &[&flavor],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| EncounterCatalogRow {
                    encounter_id: r.get::<_, i32>(0).max(0) as u32,
                    boss_name: r.get(1),
                    zone_name: r.get(2),
                    sample_kills: r.get(3),
                })
                .collect()
        })
        .unwrap_or_default();

    let active_enc = q
        .encounter_id
        .filter(|id| *id > 0)
        .or_else(|| encounters.first().map(|e| e.encounter_id));

    let mut rankings: Vec<RankingLeaderboardRow> = Vec::new();
    if let Some(enc_id) = active_enc {
        let enc_i32 = enc_id as i32;
        let cls_filter = q.class_name.trim();
        let spec_filter = q.spec_name.trim();
        let sql = if metric == "hps" {
            "SELECT char_name, realm, class_name, spec_name, role, encounter_id, boss_name, zone_name,
                    dps, hps, duration_ms, report_code, fight_id, recorded_at
             FROM (
                 SELECT DISTINCT ON (char_lower, LOWER(realm))
                        char_name, realm, class_name, spec_name, role, encounter_id, boss_name, zone_name,
                        dps, hps, duration_ms, report_code, fight_id, recorded_at
                 FROM log_rankings
                 WHERE flavor = $1 AND encounter_id = $2
                   AND ($3 = '' OR LOWER(class_name) = LOWER($3))
                   AND ($4 = '' OR LOWER(spec_name) = LOWER($4))
                   AND hps > 0
                 ORDER BY char_lower, LOWER(realm), hps DESC, recorded_at DESC
             ) sub
             ORDER BY hps DESC
             LIMIT $5"
        } else {
            "SELECT char_name, realm, class_name, spec_name, role, encounter_id, boss_name, zone_name,
                    dps, hps, duration_ms, report_code, fight_id, recorded_at
             FROM (
                 SELECT DISTINCT ON (char_lower, LOWER(realm))
                        char_name, realm, class_name, spec_name, role, encounter_id, boss_name, zone_name,
                        dps, hps, duration_ms, report_code, fight_id, recorded_at
                 FROM log_rankings
                 WHERE flavor = $1 AND encounter_id = $2
                   AND ($3 = '' OR LOWER(class_name) = LOWER($3))
                   AND ($4 = '' OR LOWER(spec_name) = LOWER($4))
                   AND dps > 0
                 ORDER BY char_lower, LOWER(realm), dps DESC, recorded_at DESC
             ) sub
             ORDER BY dps DESC
             LIMIT $5"
        };

        if let Ok(rows) = client
            .query(sql, &[&flavor, &enc_i32, &cls_filter, &spec_filter, &lim])
            .await
        {
            for (idx, r) in rows.into_iter().enumerate() {
                let char_name: String = r.get(0);
                let realm: String = r.get(1);
                let class_name: String = r.get(2);
                let spec_name: String = r.get(3);
                let role: String = r.get(4);
                let encounter_id = r.get::<_, i32>(5).max(0) as u32;
                let boss_name: String = r.get(6);
                let zone_name: String = r.get(7);
                let dps_val: f64 = r.get(8);
                let hps_val: f64 = r.get(9);
                let duration_ms = r.get::<_, i64>(10).max(0) as u64;
                let report_code: String = r.get(11);
                let fight_id = r.get::<_, i32>(12).max(0) as u32;
                let recorded_at: i64 = r.get(13);

                let pct = compute_player_parse_percentile(
                    &client,
                    &flavor,
                    encounter_id,
                    &class_name,
                    if metric == "hps" { "healer" } else { &role },
                    dps_val,
                    hps_val,
                )
                .await
                .unwrap_or(100.0);
                rankings.push(RankingLeaderboardRow {
                    rank: idx + 1,
                    char_name,
                    realm,
                    class_name,
                    spec_name,
                    role,
                    encounter_id,
                    boss_name,
                    zone_name,
                    dps: dps_val,
                    hps: hps_val,
                    parse_pct: pct,
                    duration_ms,
                    report_code,
                    fight_id,
                    recorded_at,
                });
            }
        }
    }

    Json(RankingsResponse {
        flavor,
        metric: metric.to_string(),
        encounters,
        active_encounter_id: active_enc,
        rankings,
    })
    .into_response()
}

pub async fn get_character_logs_profile(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<CharacterLogsQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let char_lower = q.name.trim().to_lowercase();
    let realm_lower = q.realm.trim().to_lowercase();
    if char_lower.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Character name is required" })),
        )
            .into_response();
    }

    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let raw_rows: Vec<(
        String,
        String,
        String,
        String,
        String,
        u32,
        String,
        String,
        f64,
        f64,
        u64,
        String,
        u32,
    )> = client
        .query(
            "SELECT char_name, realm, class_name, spec_name, role, encounter_id, boss_name, zone_name,
                    dps, hps, duration_ms, report_code, fight_id
             FROM log_rankings
             WHERE flavor = $1 AND char_lower = $2 AND ($3 = '' OR LOWER(realm) = $3)
             ORDER BY recorded_at DESC",
            &[&flavor, &char_lower, &realm_lower],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| {
                    (
                        r.get::<_, String>(0),
                        r.get::<_, String>(1),
                        r.get::<_, String>(2),
                        r.get::<_, String>(3),
                        r.get::<_, String>(4),
                        r.get::<_, i32>(5).max(0) as u32,
                        r.get::<_, String>(6),
                        r.get::<_, String>(7),
                        r.get::<_, f64>(8),
                        r.get::<_, f64>(9),
                        r.get::<_, i64>(10).max(0) as u64,
                        r.get::<_, String>(11),
                        r.get::<_, i32>(12).max(0) as u32,
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    if raw_rows.is_empty() {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": format!("No indexed boss kills found for '{}' on {}.", q.name.trim(), flavor)
            })),
        )
            .into_response();
    }

    let display_name = raw_rows[0].0.clone();
    let display_realm = raw_rows[0].1.clone();
    let primary_class = raw_rows[0].2.clone();
    let primary_spec = raw_rows[0].3.clone();
    let total_kills = raw_rows.len();

    let mut by_boss: std::collections::HashMap<u32, CharacterBossBest> =
        std::collections::HashMap::new();
    let mut all_parses: Vec<f64> = Vec::new();

    for row in raw_rows {
        let pct = compute_player_parse_percentile(
            &client, &flavor, row.5, &row.2, &row.4, row.8, row.9,
        )
        .await
        .unwrap_or(100.0);
        all_parses.push(pct);

        let entry = by_boss.entry(row.5).or_insert_with(|| CharacterBossBest {
            encounter_id: row.5,
            boss_name: row.6.clone(),
            zone_name: row.7.clone(),
            kills: 0,
            best_dps: 0.0,
            best_hps: 0.0,
            best_parse_pct: 0.0,
            fastest_ms: row.10,
            class_name: row.2.clone(),
            spec_name: row.3.clone(),
            best_report_code: row.11.clone(),
            best_fight_id: row.12,
        });
        entry.kills += 1;
        if row.10 > 0 && row.10 < entry.fastest_ms {
            entry.fastest_ms = row.10;
        }
        let is_better = if row.4 == "healer" {
            row.9 > entry.best_hps
        } else {
            row.8 > entry.best_dps
        };
        if is_better || entry.kills == 1 {
            entry.best_dps = entry.best_dps.max(row.8);
            entry.best_hps = entry.best_hps.max(row.9);
            entry.best_parse_pct = entry.best_parse_pct.max(pct);
            entry.spec_name = row.3;
            entry.best_report_code = row.11;
            entry.best_fight_id = row.12;
        }
    }

    let mut bosses: Vec<CharacterBossBest> = by_boss.into_values().collect();
    bosses.sort_by(|a, b| {
        b.best_parse_pct
            .partial_cmp(&a.best_parse_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let best_avg_parse = if bosses.is_empty() {
        0.0
    } else {
        let sum: f64 = bosses.iter().map(|b| b.best_parse_pct).sum();
        ((sum / bosses.len() as f64) * 10.0).round() / 10.0
    };
    all_parses.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_parse = if all_parses.is_empty() {
        0.0
    } else {
        all_parses[all_parses.len() / 2]
    };

    (
        StatusCode::OK,
        Json(
            serde_json::to_value(CharacterLogsProfile {
                flavor,
                name: display_name,
                realm: display_realm,
                class_name: primary_class,
                spec_name: primary_spec,
                best_avg_parse,
                median_parse,
                total_kills,
                bosses,
            })
            .unwrap(),
        ),
    )
        .into_response()
}

pub async fn delete_log_report(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(code): AxumPath<String>,
) -> impl IntoResponse {
    let clean_code: String = code
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(20)
        .collect();
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to delete your uploaded reports." })),
        )
            .into_response();
    };

    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let owner_opt = crate::db::logs_repo::find_report_owner(&client, &clean_code).await;

    let Some((real_code, owner_id)) = owner_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Report not found" })),
        )
            .into_response();
    };

    if owner_id != Some(user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "You can only delete reports uploaded under your Battle.net account." })),
        )
            .into_response();
    };

    crate::db::logs_repo::delete_report_cascade(&client, &real_code).await;
    let _ = fs::remove_dir_all(state.logs_dir.join(&real_code));

    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub async fn get_log_raw_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(code): AxumPath<String>,
    Query(q): Query<RawEventsQuery>,
) -> impl IntoResponse {
    let clean_code: String = code
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(20)
        .collect();

    let viewer_uid = crate::pg_auth::authenticate_headers_pg(&headers)
        .await
        .map(|u| u.id);
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let access = match check_report_access(&client, &clean_code, viewer_uid).await {
        Ok(a) => a,
        Err((st, msg)) => {
            return (st, Json(serde_json::json!({ "error": msg }))).into_response();
        }
    };
    let real_code = access.code;
    let overview_gz = access.overview_gz;
    let raw_object_key = access.raw_object_key;

    let mut start_line: Option<u64> = None;
    let mut end_line: Option<u64> = None;
    if let Ok(ov) = gunzip_json::<LogReportOverview>(&overview_gz) {
        if let Some(fid) = q.fight_id.filter(|id| *id > 0) {
            if let Some(f) = ov.fights.iter().find(|x| x.fight_id == fid) {
                if f.raw_start_line > 0 && f.raw_end_line >= f.raw_start_line {
                    start_line = Some(f.raw_start_line);
                    end_line = Some(f.raw_end_line);
                }
            }
        } else if !ov.fights.is_empty() {
            // For split reports sharing a single raw Tigris object, scope "Entire Report"
            // cleanly to this report's own line range!
            let min_l = ov
                .fights
                .iter()
                .filter(|f| f.raw_start_line > 0)
                .map(|f| f.raw_start_line)
                .min();
            let max_l = ov
                .fights
                .iter()
                .filter(|f| f.raw_end_line > 0)
                .map(|f| f.raw_end_line)
                .max();
            if let (Some(a), Some(b)) = (min_l, max_l) {
                if b >= a {
                    start_line = Some(a);
                    end_line = Some(b);
                }
            }
        }
    }

    let offset = q.offset.unwrap_or(0);
    let limit = q.limit.unwrap_or(150).clamp(1, 400);
    let Some(raw_gz_bytes) =
        fetch_raw_log_gz_bytes(&state.http, &state.logs_dir, &real_code, &raw_object_key).await
    else {
        let empty = RawEventsPage {
            has_raw_log: false,
            total_matched: 0,
            offset,
            limit,
            events: Vec::new(),
        };
        return (StatusCode::OK, Json(serde_json::to_value(empty).unwrap())).into_response();
    };

    let ev_type = q.event_type.clone();
    let actor = q.actor.clone();
    let text_q = q.q.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<RawEventsPage, String> {
        let dec = GzDecoder::new(std::io::Cursor::new(raw_gz_bytes));
        let reader = BufReader::with_capacity(64 * 1024, dec);
        Ok(query_raw_log_events(
            reader,
            start_line,
            end_line,
            &ev_type,
            &actor,
            &text_q,
            offset,
            limit,
        ))
    })
    .await;

    match res {
        Ok(Ok(page)) => (StatusCode::OK, Json(serde_json::to_value(page).unwrap())).into_response(),
        Ok(Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Events query failed: {}", e) })),
        )
            .into_response(),
    }
}

pub async fn download_raw_combat_log(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(code): AxumPath<String>,
) -> impl IntoResponse {
    let clean_code: String = code
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(20)
        .collect();

    let viewer_uid = crate::pg_auth::authenticate_headers_pg(&headers)
        .await
        .map(|u| u.id);
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let access = match check_report_access(&client, &clean_code, viewer_uid).await {
        Ok(a) => a,
        Err((st, msg)) => {
            return (st, Json(serde_json::json!({ "error": msg }))).into_response();
        }
    };
    let real_code = access.code;
    let raw_object_key = access.raw_object_key;

    let Some(gz_bytes) =
        fetch_raw_log_gz_bytes(&state.http, &state.logs_dir, &real_code, &raw_object_key).await
    else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Raw log archive is not stored for this report." })),
        )
            .into_response();
    };

    let disp = format!(
        "attachment; filename=\"{}.WoWCombatLog.txt.gz\"",
        real_code
    );
    (
        StatusCode::OK,
        [
            (axum::http::header::CONTENT_TYPE, "application/gzip".to_string()),
            (axum::http::header::CONTENT_DISPOSITION, disp),
        ],
        Bytes::from(gz_bytes),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn parses_combat_logs_streams_raw_events_and_computes_pull_fingerprints() {
        let log1 = r#"12/18 21:00:00.000  ZONE_CHANGE,616,"Hyjal Summit",0
12/18 21:00:01.000  ENCOUNTER_START,91001,"Rage Winterchill",9,20
12/18 21:00:02.000  SPELL_DAMAGE,Player-1-0001,"Thrall-Forever",0x511,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,17364,"Stormstrike",0x1,15000,0,1,0,0,0,1,0,0
12/18 21:00:31.000  ENCOUNTER_END,91001,"Rage Winterchill",9,20,1
"#;
        let log2 = r#"12/18 22:00:00.000  ZONE_CHANGE,616,"Hyjal Summit",0
12/18 22:00:01.000  ENCOUNTER_START,91001,"Rage Winterchill",9,20
12/18 22:00:02.000  SPELL_DAMAGE,Player-1-0009,"Drekthar-Forever",0x511,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,17364,"Stormstrike",0x1,30000,0,1,0,0,0,1,0,0
12/18 22:00:31.000  ENCOUNTER_END,91001,"Rage Winterchill",9,20,1
"#;

        let mut hashing = HashingReader::new(Cursor::new(log1.as_bytes()));
        let p1 = parse_combat_log_reader(BufReader::new(&mut hashing), "forever", "Forever", None)
            .unwrap();
        let sha1 = hashing.finalize_hex();
        assert_eq!(sha1.len(), 64);
        assert_eq!(p1.boss_kills, 1);
        assert_eq!(p1.fights.len(), 1);

        let p2 = parse_combat_log_reader(Cursor::new(log2.as_bytes()), "forever", "Forever", None)
            .unwrap();
        let gz = gzip_json(&p2.fights[0]).unwrap();
        let roundtrip: FightDetailPayload = gunzip_json(&gz).unwrap();
        assert_eq!(roundtrip.summary.encounter_id, 91001);

        // Verify streaming raw events explorer bounded to fight #1 lines
        let f2 = &p2.fights[0].summary;
        assert!(f2.raw_start_line >= 2 && f2.raw_end_line >= f2.raw_start_line);
        let page = query_raw_log_events(
            BufReader::new(Cursor::new(log2.as_bytes())),
            Some(f2.raw_start_line),
            Some(f2.raw_end_line),
            "damage",
            "drekthar",
            "Stormstrike",
            0,
            50,
        );
        assert!(page.has_raw_log);
        assert_eq!(page.total_matched, 1);
        assert_eq!(page.events[0].source_name, "Drekthar");
        assert_eq!(page.events[0].spell_name, "Stormstrike");
        assert_eq!(page.events[0].amount, Some(30000));

        // Verify deterministic pull fingerprinting and 30s clock-drift bucketing
        let base_ts = 1_797_600_000i64;
        let s1 = fight_started_at_unix(base_ts, p1.fights[0].summary.start_offset_ms);
        let fp_a = compute_pull_fingerprint("forever", "Forever", s1, &p1.fights[0]);
        let fp_b = compute_pull_fingerprint("FOREVER", "forever", s1 + 4, &p1.fights[0]);
        let fp_other = compute_pull_fingerprint("forever", "Forever", s1, &p2.fights[0]);
        assert_eq!(fp_a.len(), 24);
        assert_eq!(fp_a, fp_b);
        assert_ne!(fp_a, fp_other);
    }
}
