use axum::{
    body::Bytes,
    extract::{Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{BufReader, Read, Write};
use std::path::Path;
use std::sync::Arc;

use liteforge_combat_log::{
    parse_combat_log_reader, query_raw_log_events, FightDetailPayload, FightSummaryCard,
    ParsedCombatReport, RawEventsPage, ReportParticipantSummary,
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
// Schema Initialization
// ============================================================================

pub fn init_logs_tables(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS log_reports (
            code           TEXT PRIMARY KEY,
            title          TEXT NOT NULL,
            zone_name      TEXT NOT NULL,
            flavor         TEXT NOT NULL,
            realm          TEXT NOT NULL,
            author_user_id INTEGER,
            author_name    TEXT NOT NULL DEFAULT 'anonymous',
            started_at     INTEGER NOT NULL,
            duration_ms    INTEGER NOT NULL,
            boss_kills     INTEGER NOT NULL DEFAULT 0,
            wipes          INTEGER NOT NULL DEFAULT 0,
            player_count   INTEGER NOT NULL DEFAULT 0,
            has_raw_log    INTEGER NOT NULL DEFAULT 0,
            raw_gz_bytes   INTEGER NOT NULL DEFAULT 0,
            overview_gz    BLOB NOT NULL,
            created_at     INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_log_reports_recent
            ON log_reports (flavor, created_at DESC);

        CREATE TABLE IF NOT EXISTS log_fights (
            report_code  TEXT NOT NULL,
            fight_id     INTEGER NOT NULL,
            encounter_id INTEGER NOT NULL,
            boss_name    TEXT NOT NULL,
            is_boss      INTEGER NOT NULL DEFAULT 0,
            kill         INTEGER NOT NULL DEFAULT 0,
            duration_ms  INTEGER NOT NULL,
            raid_size    INTEGER NOT NULL,
            raid_dps     REAL NOT NULL,
            raid_hps     REAL NOT NULL,
            deaths       INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (report_code, fight_id)
        );

        CREATE TABLE IF NOT EXISTS log_rankings (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            flavor       TEXT NOT NULL,
            realm        TEXT NOT NULL,
            zone_name    TEXT NOT NULL,
            encounter_id INTEGER NOT NULL,
            boss_name    TEXT NOT NULL,
            char_name    TEXT NOT NULL,
            char_lower   TEXT NOT NULL,
            class_name   TEXT NOT NULL,
            spec_name    TEXT NOT NULL,
            role         TEXT NOT NULL,
            dps          REAL NOT NULL,
            hps          REAL NOT NULL,
            duration_ms  INTEGER NOT NULL,
            deaths       INTEGER NOT NULL DEFAULT 0,
            report_code  TEXT NOT NULL,
            fight_id     INTEGER NOT NULL,
            recorded_at  INTEGER NOT NULL,
            UNIQUE(report_code, fight_id, char_lower)
        );
        CREATE INDEX IF NOT EXISTS idx_log_rankings_dps
            ON log_rankings (flavor, encounter_id, class_name, dps DESC);
        CREATE INDEX IF NOT EXISTS idx_log_rankings_hps
            ON log_rankings (flavor, encounter_id, class_name, hps DESC);
        CREATE INDEX IF NOT EXISTS idx_log_rankings_char
            ON log_rankings (flavor, char_lower);
        ",
    )?;
    let _ = conn.execute(
        "ALTER TABLE log_reports ADD COLUMN has_raw_log INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE log_reports ADD COLUMN raw_gz_bytes INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE log_reports ADD COLUMN visibility TEXT NOT NULL DEFAULT 'public'",
        [],
    );
    let _ = conn.execute("ALTER TABLE log_reports ADD COLUMN guild_id INTEGER", []);
    let _ = conn.execute(
        "ALTER TABLE log_reports ADD COLUMN raw_sha256 TEXT NOT NULL DEFAULT ''",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE log_fights ADD COLUMN pull_fingerprint TEXT NOT NULL DEFAULT ''",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE log_fights ADD COLUMN started_at INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE log_rankings ADD COLUMN pull_fingerprint TEXT NOT NULL DEFAULT ''",
        [],
    );
    let _ = conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_log_reports_sha256
         ON log_reports (raw_sha256) WHERE raw_sha256 != ''",
        [],
    );
    let _ = conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_log_fights_fp
         ON log_fights (pull_fingerprint) WHERE pull_fingerprint != ''",
        [],
    );
    let _ = conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_log_fights_match
         ON log_fights (encounter_id, kill, started_at, duration_ms)",
        [],
    );
    let _ = conn.execute(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_log_rankings_fp_char
         ON log_rankings (pull_fingerprint, char_lower) WHERE pull_fingerprint != ''",
        [],
    );
    Ok(())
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
fn resolve_canonical_pull_fingerprint(
    conn: &Connection,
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
    if let Ok(Some(existing)) = conn
        .query_row(
            "SELECT f.pull_fingerprint FROM log_fights f
             JOIN log_reports r ON r.code = f.report_code
             WHERE f.pull_fingerprint = ?1 AND r.flavor = ?2
             LIMIT 1",
            params![raw_fp, flavor],
            |r| r.get::<_, String>(0),
        )
        .optional()
    {
        if !existing.is_empty() {
            return existing;
        }
    }

    // Fuzzy window match (±30s start, ±3s duration, same encounter_id, kill, flavor, realm)
    let dur = fight.summary.duration_ms as i64;
    if let Ok(Some(existing)) = conn
        .query_row(
            "SELECT f.pull_fingerprint FROM log_fights f
             JOIN log_reports r ON r.code = f.report_code
             WHERE r.flavor = ?1
               AND LOWER(r.realm) = LOWER(?2)
               AND f.encounter_id = ?3
               AND f.kill = ?4
               AND f.pull_fingerprint != ''
               AND f.started_at > 0
               AND ABS(f.started_at - ?5) <= 30
               AND ABS(f.duration_ms - ?6) <= 3000
             ORDER BY ABS(f.started_at - ?5) ASC, ABS(f.duration_ms - ?6) ASC
             LIMIT 1",
            params![
                flavor,
                realm,
                fight.summary.encounter_id as i64,
                if fight.summary.kill { 1 } else { 0 },
                fight_started_at,
                dur,
            ],
            |r| r.get::<_, String>(0),
        )
        .optional()
    {
        if !existing.is_empty() {
            return existing;
        }
    }

    raw_fp
}

fn find_exact_sha256_report(
    conn: &Connection,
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
            conn.query_row(
                "SELECT code FROM log_reports
                 WHERE raw_sha256 = ?1 AND flavor = ?2 AND visibility = 'private' AND author_user_id = ?3
                 ORDER BY created_at ASC LIMIT 1",
                params![raw_sha256, flavor, uid],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None)
        }
        "guild" => {
            let gid = guild_id?;
            conn.query_row(
                "SELECT code FROM log_reports
                 WHERE raw_sha256 = ?1 AND flavor = ?2 AND visibility = 'guild' AND guild_id = ?3
                 ORDER BY created_at ASC LIMIT 1",
                params![raw_sha256, flavor, gid],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None)
        }
        _ => conn
            .query_row(
                "SELECT code FROM log_reports
                 WHERE raw_sha256 = ?1 AND flavor = ?2 AND visibility = 'public'
                 ORDER BY created_at ASC LIMIT 1",
                params![raw_sha256, flavor],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None),
    }
}

fn find_auto_merge_target_report(
    conn: &Connection,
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
    let window_start = report_started_at - 12 * 3600;
    let window_end = report_started_at + 12 * 3600;
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT r.code FROM log_reports r
             JOIN log_fights f ON f.report_code = r.code
             WHERE r.author_user_id = ?1
               AND r.flavor = ?2
               AND LOWER(r.realm) = LOWER(?3)
               AND r.visibility = ?4
               AND ((?5 IS NULL AND r.guild_id IS NULL) OR r.guild_id = ?5)
               AND r.started_at BETWEEN ?6 AND ?7
               AND f.pull_fingerprint = ?8
             LIMIT 1",
        )
        .ok()?;
    for fp in pull_fps {
        if fp.is_empty() {
            continue;
        }
        if let Ok(Some(code)) = stmt
            .query_row(
                params![
                    uid,
                    flavor,
                    realm,
                    visibility,
                    guild_id,
                    window_start,
                    window_end,
                    fp
                ],
                |r| r.get::<_, String>(0),
            )
            .optional()
        {
            return Some(code);
        }
    }
    None
}

fn load_report_overview_from_db(
    conn: &Connection,
    report_code: &str,
) -> Option<LogReportOverview> {
    let gz: Vec<u8> = conn
        .query_row(
            "SELECT overview_gz FROM log_reports WHERE UPPER(code) = UPPER(?1)",
            params![report_code],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None)?;
    let mut ov: LogReportOverview = gunzip_json(&gz).ok()?;
    ov.author_name.clear();
    Some(ov)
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

pub fn store_parsed_report(
    conn: &mut Connection,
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
        conn,
        logs_dir,
        preallocated_code,
        raw_gz_bytes,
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
    .map(|o| o.overview)
}

#[allow(clippy::too_many_arguments)]
pub fn store_or_merge_report(
    conn: &mut Connection,
    logs_dir: &Path,
    preallocated_code: Option<String>,
    raw_gz_bytes: u64,
    raw_sha256: &str,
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
            if !packs_auth::is_guild_member(conn, gid, uid) {
                return Err("You are not a member of the selected guild.".to_string());
            }
            let gname = packs_auth::guild_name_by_id(conn, gid);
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

    // Layer 2: compute canonical pull fingerprints for every fight (tolerates clock drift ±30s & duration ±3s)
    let fight_meta: Vec<(i64, String)> = report
        .fights
        .iter()
        .map(|f| {
            let f_start = fight_started_at_unix(started_at, f.summary.start_offset_ms);
            let fp = resolve_canonical_pull_fingerprint(conn, &flavor, &clean_realm, f_start, f);
            (f_start, fp)
        })
        .collect();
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
        let row: Option<(String, Option<i64>)> = conn
            .query_row(
                "SELECT code, author_user_id FROM log_reports WHERE UPPER(code) = UPPER(?1)",
                params![req_code],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .unwrap_or(None);
        let Some((real_code, owner_opt)) = row else {
            return Err(format!("Target live-log report '{}' not found.", req_code));
        };
        if owner_opt != Some(uid) {
            return Err("You can only append live-log uploads to reports you own.".to_string());
        }
        Some(real_code)
    } else {
        if let Some(existing_code) = find_exact_sha256_report(
            conn,
            raw_sha256,
            &flavor,
            visibility,
            effective_guild_id,
            author_user_id,
        ) {
            if let Some(ov) = load_report_overview_from_db(conn, &existing_code) {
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
                conn,
                &flavor,
                &clean_realm,
                visibility,
                effective_guild_id,
                author_user_id,
                &all_fps,
                started_at,
            )
        } else {
            None
        }
    };

    // ========================================================================
    // Merge / Live-Logging Append Path (Layer 3)
    // ========================================================================
    if let Some(target_code) = merge_code {
        let (existing_vis, existing_raw_bytes, existing_gz): (String, i64, Vec<u8>) = conn
            .query_row(
                "SELECT visibility, raw_gz_bytes, overview_gz FROM log_reports WHERE code = ?1",
                params![target_code],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|e| format!("Failed reading existing report for merge: {}", e))?;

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
                    let _ = fs::rename(&src_raw, &dst_raw).or_else(|_| fs::copy(&src_raw, &dst_raw).map(|_| ()));
                }
            }
        }

        // Load existing fights keyed by pull_fingerprint for O(1) overlap detection
        let mut existing_by_fp: std::collections::HashMap<String, (u32, u32, f64)> =
            std::collections::HashMap::new();
        let mut max_fight_id: u32 = 0;
        {
            let mut stmt = conn
                .prepare(
                    "SELECT fight_id, pull_fingerprint, raid_size, raid_dps
                     FROM log_fights WHERE report_code = ?1",
                )
                .map_err(|e| format!("Failed querying existing fights: {}", e))?;
            if let Ok(rows) = stmt.query_map(params![target_code], |r| {
                Ok((
                    r.get::<_, i64>(0)? as u32,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)? as u32,
                    r.get::<_, f64>(3)?,
                ))
            }) {
                for row in rows.flatten() {
                    if row.0 > max_fight_id {
                        max_fight_id = row.0;
                    }
                    if !row.1.is_empty() {
                        existing_by_fp.insert(row.1, (row.0, row.2, row.3));
                    }
                }
            };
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
            let tx = conn
                .transaction()
                .map_err(|e| format!("SQLite merge transaction error: {}", e))?;
            for (fid, fp, f_start, fight, is_replace) in &fights_to_persist {
                tx.execute(
                    "INSERT INTO log_fights (
                        report_code, fight_id, encounter_id, boss_name, is_boss, kill,
                        duration_ms, raid_size, raid_dps, raid_hps, deaths, pull_fingerprint, started_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                     ON CONFLICT(report_code, fight_id) DO UPDATE SET
                        raid_size = excluded.raid_size,
                        raid_dps = excluded.raid_dps,
                        raid_hps = excluded.raid_hps,
                        deaths = excluded.deaths,
                        duration_ms = excluded.duration_ms,
                        pull_fingerprint = excluded.pull_fingerprint,
                        started_at = excluded.started_at",
                    params![
                        target_code,
                        *fid as i64,
                        fight.summary.encounter_id as i64,
                        fight.summary.name,
                        if fight.summary.is_boss { 1 } else { 0 },
                        if fight.summary.kill { 1 } else { 0 },
                        fight.summary.duration_ms as i64,
                        fight.summary.raid_size as i64,
                        fight.summary.raid_dps,
                        fight.summary.raid_hps,
                        fight.summary.deaths_count as i64,
                        fp,
                        f_start,
                    ],
                )
                .map_err(|e| format!("Failed merging fight summary: {}", e))?;

                if existing_vis == "public"
                    && fight.summary.is_boss
                    && fight.summary.kill
                    && fight.summary.encounter_id > 0
                {
                    for p in &fight.players {
                        if p.name.trim().is_empty() || (p.dps <= 0.0 && p.hps <= 0.0) {
                            continue;
                        }
                        let _ = tx.execute(
                            "INSERT INTO log_rankings (
                                flavor, realm, zone_name, encounter_id, boss_name,
                                char_name, char_lower, class_name, spec_name, role,
                                dps, hps, duration_ms, deaths, report_code, fight_id, recorded_at, pull_fingerprint
                             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
                             ON CONFLICT(pull_fingerprint, char_lower) WHERE pull_fingerprint != '' DO UPDATE SET
                                dps = MAX(log_rankings.dps, excluded.dps),
                                hps = MAX(log_rankings.hps, excluded.hps)",
                            params![
                                flavor,
                                clean_realm,
                                clean_zone,
                                fight.summary.encounter_id as i64,
                                fight.summary.name,
                                p.name,
                                p.name.to_lowercase(),
                                p.class_name,
                                p.spec_name,
                                p.role,
                                p.dps,
                                p.hps,
                                fight.summary.duration_ms as i64,
                                p.deaths as i64,
                                target_code,
                                *fid as i64,
                                f_start,
                                fp,
                            ],
                        );
                    }
                }
                let _ = is_replace;
            }
            tx.commit()
                .map_err(|e| format!("SQLite merge commit error: {}", e))?;

            // Write updated/new fight blobs & rebuild overview summary
            for (fid, _, _, mut fight, is_replace) in fights_to_persist {
                if fight.summary.is_boss && fight.summary.encounter_id > 0 {
                    enrich_fight_parse_percentiles(conn, &flavor, &mut fight);
                }
                let gz = gzip_json(&fight)?;
                fs::write(
                    report_folder.join(format!("fight_{}.json.gz", fid)),
                    gz,
                )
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
            let _ = conn.execute(
                "UPDATE log_reports SET
                    duration_ms = ?1,
                    boss_kills = ?2,
                    wipes = ?3,
                    player_count = ?4,
                    has_raw_log = CASE WHEN ?5 = 1 THEN 1 ELSE has_raw_log END,
                    raw_gz_bytes = ?6,
                    raw_sha256 = CASE WHEN ?7 != '' THEN ?7 ELSE raw_sha256 END,
                    overview_gz = ?8
                 WHERE code = ?9",
                params![
                    overview.duration_ms as i64,
                    overview.boss_kills as i64,
                    overview.wipes as i64,
                    overview.participants.len() as i64,
                    if has_raw_log { 1 } else { 0 },
                    stored_raw_bytes,
                    raw_sha256,
                    new_overview_gz,
                    target_code,
                ],
            );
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

    let mut duplicate_fights_skipped: u32 = 0;

    // Index boss kills into log_rankings first so initial fight blobs also get immediate parse percentiles!
    {
        let tx = conn
            .transaction()
            .map_err(|e| format!("SQLite transaction error: {}", e))?;
        for (fight, (f_start, fp)) in report.fights.iter().zip(fight_meta.iter()) {
            tx.execute(
                "INSERT INTO log_fights (
                    report_code, fight_id, encounter_id, boss_name, is_boss, kill,
                    duration_ms, raid_size, raid_dps, raid_hps, deaths, pull_fingerprint, started_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    code,
                    fight.summary.fight_id as i64,
                    fight.summary.encounter_id as i64,
                    fight.summary.name,
                    if fight.summary.is_boss { 1 } else { 0 },
                    if fight.summary.kill { 1 } else { 0 },
                    fight.summary.duration_ms as i64,
                    fight.summary.raid_size as i64,
                    fight.summary.raid_dps,
                    fight.summary.raid_hps,
                    fight.summary.deaths_count as i64,
                    fp,
                    f_start,
                ],
            )
            .map_err(|e| format!("Failed inserting fight summary: {}", e))?;

            if visibility == "public"
                && fight.summary.is_boss
                && fight.summary.kill
                && fight.summary.encounter_id > 0
            {
                let mut pull_already_ranked = false;
                if !fp.is_empty() {
                    pull_already_ranked = tx
                        .query_row(
                            "SELECT 1 FROM log_rankings WHERE pull_fingerprint = ?1 LIMIT 1",
                            params![fp],
                            |_| Ok(true),
                        )
                        .optional()
                        .unwrap_or(None)
                        .unwrap_or(false);
                    if pull_already_ranked {
                        duplicate_fights_skipped += 1;
                    }
                }
                let _ = pull_already_ranked;

                for p in &fight.players {
                    if p.name.trim().is_empty() || (p.dps <= 0.0 && p.hps <= 0.0) {
                        continue;
                    }
                    // Layer 2: UNIQUE partial index on (pull_fingerprint, char_lower) deduplicates
                    // identical kills uploaded by 2+ players in the same raid, keeping MAX(dps)/MAX(hps)
                    // so combat log range dropoff doesn't undercount anyone!
                    tx.execute(
                        "INSERT INTO log_rankings (
                            flavor, realm, zone_name, encounter_id, boss_name,
                            char_name, char_lower, class_name, spec_name, role,
                            dps, hps, duration_ms, deaths, report_code, fight_id, recorded_at, pull_fingerprint
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
                         ON CONFLICT(pull_fingerprint, char_lower) WHERE pull_fingerprint != '' DO UPDATE SET
                            dps = MAX(log_rankings.dps, excluded.dps),
                            hps = MAX(log_rankings.hps, excluded.hps)",
                        params![
                            flavor,
                            clean_realm,
                            clean_zone,
                            fight.summary.encounter_id as i64,
                            fight.summary.name,
                            p.name,
                            p.name.to_lowercase(),
                            p.class_name,
                            p.spec_name,
                            p.role,
                            p.dps,
                            p.hps,
                            fight.summary.duration_ms as i64,
                            p.deaths as i64,
                            code,
                            fight.summary.fight_id as i64,
                            f_start,
                            fp,
                        ],
                    )
                    .map_err(|e| format!("Failed inserting player ranking: {}", e))?;
                }
            }
        }
        tx.commit()
            .map_err(|e| format!("SQLite commit error: {}", e))?;
    }

    // Compute parse percentiles & write compressed fight_<id>.json.gz files
    let mut summary_cards: Vec<FightSummaryCard> = Vec::with_capacity(report.fights.len());
    for fight in &mut report.fights {
        if fight.summary.is_boss && fight.summary.encounter_id > 0 {
            enrich_fight_parse_percentiles(conn, &flavor, fight);
        }
        summary_cards.push(fight.summary.clone());
        let gz = gzip_json(fight)?;
        let fight_path = report_folder.join(format!("fight_{}.json.gz", fight.summary.fight_id));
        fs::write(&fight_path, gz)
            .map_err(|e| format!("Failed writing compressed fight blob: {}", e))?;
    }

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
        visibility: visibility.to_string(),
        guild_id: effective_guild_id,
        guild_name: effective_guild_name,
        created_at: now,
        participants: report.participants,
        fights: summary_cards,
    };

    let overview_gz = gzip_json(&overview)?;
    conn.execute(
        "INSERT INTO log_reports (
            code, title, zone_name, flavor, realm, author_user_id, author_name,
            started_at, duration_ms, boss_kills, wipes, player_count,
            has_raw_log, raw_gz_bytes, visibility, guild_id, raw_sha256, overview_gz, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
        params![
            code,
            clean_title,
            clean_zone,
            flavor,
            clean_realm,
            author_user_id,
            clean_author,
            started_at,
            report.duration_ms as i64,
            report.boss_kills as i64,
            report.wipes as i64,
            overview.participants.len() as i64,
            if has_raw_log { 1 } else { 0 },
            raw_gz_bytes as i64,
            visibility,
            effective_guild_id,
            raw_sha256,
            overview_gz,
            now,
        ],
    )
    .map_err(|e| format!("Failed storing report header: {}", e))?;

    Ok(StoreReportOutcome {
        overview,
        deduplicated: false,
        merged: false,
        new_fights_added,
        duplicate_fights_skipped,
    })
}

pub fn compute_player_parse_percentile(
    conn: &Connection,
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
    let (total_sql, below_sql) = if use_hps {
        (
            "SELECT COUNT(*) FROM log_rankings WHERE flavor = ?1 AND encounter_id = ?2 AND class_name = ?3 AND role = 'healer'",
            "SELECT COUNT(*) FROM log_rankings WHERE flavor = ?1 AND encounter_id = ?2 AND class_name = ?3 AND role = 'healer' AND hps < ?4",
        )
    } else {
        (
            "SELECT COUNT(*) FROM log_rankings WHERE flavor = ?1 AND encounter_id = ?2 AND class_name = ?3 AND role != 'healer'",
            "SELECT COUNT(*) FROM log_rankings WHERE flavor = ?1 AND encounter_id = ?2 AND class_name = ?3 AND role != 'healer' AND dps < ?4",
        )
    };
    let total: i64 = conn
        .query_row(
            total_sql,
            params![flavor, encounter_id as i64, class_name],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if total <= 1 {
        return Some(100.0);
    }
    let below: i64 = conn
        .query_row(
            below_sql,
            params![flavor, encounter_id as i64, class_name, val - 0.01],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let pct = ((below as f64 / (total - 1) as f64) * 100.0)
        .round()
        .clamp(1.0, 100.0);
    Some(pct)
}

fn enrich_fight_parse_percentiles(conn: &Connection, flavor: &str, fight: &mut FightDetailPayload) {
    let enc_id = fight.summary.encounter_id;
    if enc_id == 0 {
        return;
    }
    for p in &mut fight.players {
        p.parse_pct = compute_player_parse_percentile(
            conn,
            flavor,
            enc_id,
            &p.class_name,
            &p.role,
            p.dps,
            p.hps,
        );
    }
}

// ============================================================================
// Axum HTTP Handlers
// ============================================================================

pub async fn upload_parsed_log(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ParsedLogUploadQuery>,
    body: Bytes,
) -> impl IntoResponse {
    let auth_user = {
        let db = state.db.lock().expect("db mutex poisoned");
        packs_auth::authenticate_headers(&db, &headers)
    };
    let Some(auth_user) = auth_user else {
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

    let mut db = state.db.lock().expect("db mutex poisoned");
    match store_or_merge_report(
        &mut db,
        &state.logs_dir,
        None,
        0,
        "",
        parsed,
        Some(auth_user.id),
        &auth_user.battletag,
        q.visibility.as_deref(),
        q.guild_id,
        q.report_code.as_deref(),
        q.auto_merge.unwrap_or(true),
        now_secs() as i64,
    ) {
        Ok(outcome) => (
            StatusCode::OK,
            Json(serde_json::to_value(LogUploadResponse {
                ok: true,
                code: outcome.overview.code.clone(),
                deduplicated: outcome.deduplicated,
                merged: outcome.merged,
                new_fights_added: outcome.new_fights_added,
                duplicate_fights_skipped: outcome.duplicate_fights_skipped,
                overview: outcome.overview,
            })
            .unwrap()),
        )
            .into_response(),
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
    let auth_user = {
        let db = state.db.lock().expect("db mutex poisoned");
        packs_auth::authenticate_headers(&db, &headers)
    };
    let Some(auth_user) = auth_user else {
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

    let code = generate_report_code();
    let report_folder = state.logs_dir.join(&code);
    if let Err(e) = fs::create_dir_all(&report_folder) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed creating cloud log folder: {}", e) })),
        )
            .into_response();
    }
    let raw_gz_path = report_folder.join("raw.log.gz");

    // Persist compressed raw.log.gz to disk first and drop the HTTP body buffer immediately
    // so streaming parsing keeps peak RAM well under Fly.io's 256 MB limit.
    let raw_gz_for_write = raw_gz_path.clone();
    let write_res = tokio::task::spawn_blocking(move || -> Result<u64, String> {
        if is_gzip {
            fs::write(&raw_gz_for_write, &body)
                .map_err(|e| format!("Failed writing raw.log.gz: {}", e))?;
        } else {
            let file = fs::File::create(&raw_gz_for_write)
                .map_err(|e| format!("Failed creating raw.log.gz: {}", e))?;
            let mut enc = GzEncoder::new(file, Compression::default());
            enc.write_all(&body)
                .map_err(|e| format!("Failed compressing raw combat log: {}", e))?;
            enc.finish()
                .map_err(|e| format!("Failed finalizing raw.log.gz: {}", e))?;
        }
        drop(body);
        let len = fs::metadata(&raw_gz_for_write)
            .map(|m| m.len())
            .unwrap_or(0);
        Ok(len)
    })
    .await;

    let raw_gz_bytes = match write_res {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => {
            let _ = fs::remove_dir_all(&report_folder);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response();
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&report_folder);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("Upload write task failed: {}", e) })),
            )
                .into_response();
        }
    };

    let raw_gz_for_parse = raw_gz_path.clone();
    let q_flavor = q.flavor.clone();
    let q_realm = q.realm.clone();
    let q_title = q.title.clone();
    let parse_res = tokio::task::spawn_blocking(move || -> Result<(ParsedCombatReport, String), String> {
        let file = fs::File::open(&raw_gz_for_parse)
            .map_err(|e| format!("Failed opening stored raw.log.gz: {}", e))?;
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
            let _ = fs::remove_dir_all(&report_folder);
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response();
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&report_folder);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("Parse task failed: {}", e) })),
            )
                .into_response();
        }
    };

    let mut db = state.db.lock().expect("db mutex poisoned");
    match store_or_merge_report(
        &mut db,
        &state.logs_dir,
        Some(code),
        raw_gz_bytes,
        &raw_sha256,
        parsed,
        Some(auth_user.id),
        &auth_user.battletag,
        q.visibility.as_deref(),
        q.guild_id,
        q.report_code.as_deref(),
        q.auto_merge.unwrap_or(true),
        now_secs() as i64,
    ) {
        Ok(outcome) => {
            if outcome.deduplicated && !outcome.merged {
                let _ = fs::remove_dir_all(&report_folder);
            }
            (
                StatusCode::OK,
                Json(serde_json::to_value(LogUploadResponse {
                    ok: true,
                    code: outcome.overview.code.clone(),
                    deduplicated: outcome.deduplicated,
                    merged: outcome.merged,
                    new_fights_added: outcome.new_fights_added,
                    duplicate_fights_skipped: outcome.duplicate_fights_skipped,
                    overview: outcome.overview,
                })
                .unwrap()),
            )
                .into_response()
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&report_folder);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response()
        }
    }
}

pub async fn list_log_reports(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ReportsListQuery>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let auth_user = packs_auth::authenticate_headers(&db, &headers);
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

    let mut where_parts: Vec<String> = Vec::new();
    let mut bind_vals: Vec<rusqlite::types::Value> = Vec::new();

    if !flavor.is_empty() {
        where_parts.push("r.flavor = ?".to_string());
        bind_vals.push(rusqlite::types::Value::Text(flavor));
    }
    if !zone.is_empty() {
        where_parts.push("LOWER(r.zone_name) = ?".to_string());
        bind_vals.push(rusqlite::types::Value::Text(zone));
    }
    if has_search {
        where_parts.push(
            "(LOWER(r.title) LIKE ? OR LOWER(r.zone_name) LIKE ? OR LOWER(r.code) LIKE ?)"
                .to_string(),
        );
        for _ in 0..3 {
            bind_vals.push(rusqlite::types::Value::Text(search.clone()));
        }
    }

    match scope {
        "mine" => {
            let Some(uid) = viewer_uid else {
                return Json(Vec::<LogReportListItem>::new());
            };
            where_parts.push("r.author_user_id = ?".to_string());
            bind_vals.push(rusqlite::types::Value::Integer(uid));
        }
        "guild" => {
            let Some(uid) = viewer_uid else {
                return Json(Vec::<LogReportListItem>::new());
            };
            let gids = packs_auth::user_guild_ids(&db, uid);
            if gids.is_empty() {
                return Json(Vec::<LogReportListItem>::new());
            }
            if let Some(req_gid) = q.guild_id {
                if !gids.contains(&req_gid) {
                    return Json(Vec::<LogReportListItem>::new());
                }
                where_parts.push("r.visibility = 'guild' AND r.guild_id = ?".to_string());
                bind_vals.push(rusqlite::types::Value::Integer(req_gid));
            } else {
                let placeholders = vec!["?"; gids.len()].join(",");
                where_parts.push(format!(
                    "r.visibility = 'guild' AND r.guild_id IN ({})",
                    placeholders
                ));
                for gid in gids {
                    bind_vals.push(rusqlite::types::Value::Integer(gid));
                }
            }
        }
        _ => {
            where_parts.push("COALESCE(r.visibility, 'public') = 'public'".to_string());
        }
    }

    let where_sql = if where_parts.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", where_parts.join(" AND "))
    };
    bind_vals.push(rusqlite::types::Value::Integer(lim));

    let sql = format!(
        "SELECT r.code, r.title, r.zone_name, r.flavor, r.realm, r.author_name, r.author_user_id,
                r.started_at, r.duration_ms, r.boss_kills, r.wipes, r.player_count,
                r.has_raw_log, r.raw_gz_bytes, r.created_at,
                COALESCE(r.visibility, 'public'), r.guild_id, g.name
         FROM log_reports r
         LEFT JOIN guilds g ON g.id = r.guild_id
         {}
         ORDER BY r.created_at DESC
         LIMIT ?",
        where_sql
    );

    let mut out: Vec<LogReportListItem> = Vec::new();
    if let Ok(mut stmt) = db.prepare(&sql) {
        if let Ok(rows) = stmt.query_map(rusqlite::params_from_iter(bind_vals.iter()), |r| {
            Ok(LogReportListItem {
                code: r.get(0)?,
                title: r.get(1)?,
                zone_name: r.get(2)?,
                flavor: r.get(3)?,
                realm: r.get(4)?,
                // Never expose uploader BattleTags in public or shared report listings.
                author_name: String::new(),
                author_user_id: r.get(6)?,
                started_at: r.get(7)?,
                duration_ms: r.get::<_, i64>(8)?.max(0) as u64,
                boss_kills: r.get::<_, i64>(9)?.max(0) as u32,
                wipes: r.get::<_, i64>(10)?.max(0) as u32,
                player_count: r.get::<_, i64>(11)?.max(0) as u32,
                has_raw_log: r.get::<_, i64>(12).unwrap_or(0) > 0,
                raw_gz_bytes: r.get::<_, i64>(13).unwrap_or(0).max(0) as u64,
                created_at: r.get(14)?,
                visibility: r.get(15)?,
                guild_id: r.get(16)?,
                guild_name: r.get(17)?,
            })
        }) {
            out = rows.flatten().collect();
        }
    }

    Json(out)
}

fn check_report_access(
    conn: &Connection,
    clean_code: &str,
    viewer_uid: Option<i64>,
) -> Result<(String, String, String, Option<i64>, Option<String>, Vec<u8>), (StatusCode, &'static str)> {
    let row: Option<(String, String, Option<i64>, String, Option<i64>, Option<String>, Vec<u8>)> = conn
        .query_row(
            "SELECT r.code, r.flavor, r.author_user_id, COALESCE(r.visibility, 'public'), r.guild_id, g.name, r.overview_gz
             FROM log_reports r
             LEFT JOIN guilds g ON g.id = r.guild_id
             WHERE UPPER(r.code) = UPPER(?1)",
            params![clean_code],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional()
        .unwrap_or(None);

    let Some((real_code, flavor, author_uid, vis, gid, gname, ov_gz)) = row else {
        return Err((StatusCode::NOT_FOUND, "Report not found"));
    };

    if !packs_auth::can_access_shared_item(conn, &vis, author_uid, gid, viewer_uid) {
        return Err((
            StatusCode::FORBIDDEN,
            "This combat log report is private or restricted to guild members.",
        ));
    }

    Ok((real_code, flavor, vis, gid, gname, ov_gz))
}

pub async fn update_log_report_visibility(
    State(state): State<Arc<AppState>>,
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
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        )
            .into_response();
    };

    let row: Option<(String, Option<i64>, Vec<u8>)> = db
        .query_row(
            "SELECT code, author_user_id, overview_gz FROM log_reports WHERE UPPER(code) = UPPER(?1)",
            params![clean_code],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .unwrap_or(None);
    let Some((real_code, owner_uid, ov_gz)) = row else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Report not found." })),
        )
            .into_response();
    };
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
        if !packs_auth::is_guild_member(&db, gid, user.id) {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": "You are not a member of that guild." })),
            )
                .into_response();
        }
        (Some(gid), packs_auth::guild_name_by_id(&db, gid))
    } else {
        (None, None)
    };

    // Remove from public leaderboards when switched to non-public
    if next_vis != "public" {
        let _ = db.execute(
            "DELETE FROM log_rankings WHERE report_code = ?1",
            params![real_code],
        );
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

    let _ = db.execute(
        "UPDATE log_reports SET visibility = ?1, guild_id = ?2, overview_gz = ?3 WHERE code = ?4",
        params![next_vis, next_gid, updated_gz, real_code],
    );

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
    let db = state.db.lock().expect("db mutex poisoned");
    let viewer_uid = packs_auth::authenticate_headers(&db, &headers).map(|u| u.id);
    let (_real_code, _flavor, vis, gid, gname, gz) =
        match check_report_access(&db, &clean_code, viewer_uid) {
            Ok(t) => t,
            Err((st, msg)) => {
                return (st, Json(serde_json::json!({ "error": msg }))).into_response();
            }
        };

    match gunzip_json::<LogReportOverview>(&gz) {
        Ok(mut ov) => {
            // Never expose uploader BattleTags on report overview payloads.
            ov.author_name = String::new();
            ov.visibility = vis;
            ov.guild_id = gid;
            ov.guild_name = gname;
            if !ov.has_raw_log {
                let raw_path = state.logs_dir.join(&ov.code).join("raw.log.gz");
                if let Ok(meta) = fs::metadata(&raw_path) {
                    if meta.is_file() && meta.len() > 0 {
                        ov.has_raw_log = true;
                        ov.raw_gz_bytes = meta.len();
                    }
                }
            }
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

    let (real_code, flavor): (String, String) = {
        let db = state.db.lock().expect("db mutex poisoned");
        let viewer_uid = packs_auth::authenticate_headers(&db, &headers).map(|u| u.id);
        match check_report_access(&db, &clean_code, viewer_uid) {
            Ok((rc, fl, _, _, _, _)) => (rc, fl),
            Err((st, msg)) => {
                return (st, Json(serde_json::json!({ "error": msg }))).into_response();
            }
        }
    };

    let fight_path = state
        .logs_dir
        .join(&real_code)
        .join(format!("fight_{}.json.gz", fight_id));
    let Ok(gz) = fs::read(&fight_path) else {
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

    {
        let db = state.db.lock().expect("db mutex poisoned");
        if detail.summary.is_boss && detail.summary.encounter_id > 0 {
            enrich_fight_parse_percentiles(&db, &flavor, &mut detail);
        }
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
    State(state): State<Arc<AppState>>,
    Query(q): Query<SpeedrunsQuery>,
) -> impl IntoResponse {
    let flavor = if q.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        sanitize_part(&q.flavor, 24)
    };
    let lim = q.limit.unwrap_or(25).clamp(1, 50) as i64;
    let db = state.db.lock().expect("db mutex poisoned");

    let mut fastest_runs: Vec<SpeedrunReportRow> = db
        .prepare(
            "SELECT code, title, zone_name, realm, duration_ms, boss_kills, wipes, player_count, started_at
             FROM log_reports
             WHERE flavor = ?1 AND visibility = 'public' AND boss_kills > 0 AND duration_ms > 0
             ORDER BY duration_ms ASC
             LIMIT ?2",
        )
        .ok()
        .and_then(|mut st| {
            st.query_map(params![flavor, lim], |r| {
                Ok(SpeedrunReportRow {
                    rank: 0,
                    code: r.get(0)?,
                    title: r.get(1)?,
                    zone_name: r.get(2)?,
                    realm: r.get(3)?,
                    duration_ms: r.get(4)?,
                    boss_kills: r.get(5)?,
                    wipes: r.get(6)?,
                    player_count: r.get(7)?,
                    started_at: r.get(8)?,
                })
            })
            .ok()
            .map(|it| it.flatten().collect())
        })
        .unwrap_or_default();
    for (idx, row) in fastest_runs.iter_mut().enumerate() {
        row.rank = idx + 1;
    }

    let mut fastest_boss_kills: Vec<FastestBossKillRow> = db
        .prepare(
            "SELECT f.boss_name, r.zone_name, r.realm, r.code, f.fight_id, f.duration_ms,
                    f.raid_size, f.raid_dps, f.deaths, r.started_at
             FROM log_fights f
             JOIN log_reports r ON r.code = f.report_code
             WHERE r.flavor = ?1 AND r.visibility = 'public' AND f.is_boss = 1 AND f.kill = 1 AND f.duration_ms > 0
             ORDER BY f.duration_ms ASC
             LIMIT ?2",
        )
        .ok()
        .and_then(|mut st| {
            st.query_map(params![flavor, lim], |r| {
                Ok(FastestBossKillRow {
                    rank: 0,
                    boss_name: r.get(0)?,
                    zone_name: r.get(1)?,
                    realm: r.get(2)?,
                    report_code: r.get(3)?,
                    fight_id: r.get(4)?,
                    duration_ms: r.get(5)?,
                    raid_size: r.get(6)?,
                    raid_dps: r.get(7)?,
                    deaths: r.get(8)?,
                    started_at: r.get(9)?,
                })
            })
            .ok()
            .map(|it| it.flatten().collect())
        })
        .unwrap_or_default();
    for (idx, row) in fastest_boss_kills.iter_mut().enumerate() {
        row.rank = idx + 1;
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "flavor": flavor,
            "fastestRuns": fastest_runs,
            "fastestBossKills": fastest_boss_kills,
        })),
    )
        .into_response()
}

pub async fn get_log_rankings(
    State(state): State<Arc<AppState>>,
    Query(q): Query<RankingsQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let metric = if q.metric.eq_ignore_ascii_case("hps") {
        "hps"
    } else {
        "dps"
    };
    let lim = q.limit.unwrap_or(50).clamp(1, 100) as i64;
    let db = state.db.lock().expect("db mutex poisoned");

    let mut encounters: Vec<EncounterCatalogRow> = Vec::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT encounter_id, boss_name, zone_name, COUNT(DISTINCT report_code || ':' || fight_id)
         FROM log_rankings
         WHERE flavor = ?1
         GROUP BY encounter_id
         ORDER BY COUNT(*) DESC, boss_name ASC
         LIMIT 40",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor], |r| {
            Ok(EncounterCatalogRow {
                encounter_id: r.get::<_, i64>(0)? as u32,
                boss_name: r.get(1)?,
                zone_name: r.get(2)?,
                sample_kills: r.get(3)?,
            })
        }) {
            encounters = rows.flatten().collect();
        }
    }

    let active_enc = q
        .encounter_id
        .filter(|id| *id > 0)
        .or_else(|| encounters.first().map(|e| e.encounter_id));

    let mut rankings: Vec<RankingLeaderboardRow> = Vec::new();
    if let Some(enc_id) = active_enc {
        let cls_filter = q.class_name.trim();
        let spec_filter = q.spec_name.trim();
        let sql = if metric == "hps" {
            "SELECT char_name, realm, class_name, spec_name, role, encounter_id, boss_name, zone_name,
                    dps, MAX(hps) as best_val, duration_ms, report_code, fight_id, recorded_at
             FROM log_rankings
             WHERE flavor = ?1 AND encounter_id = ?2
               AND (?3 = '' OR LOWER(class_name) = LOWER(?3))
               AND (?4 = '' OR LOWER(spec_name) = LOWER(?4))
             GROUP BY char_lower, LOWER(realm)
             HAVING best_val > 0
             ORDER BY best_val DESC
             LIMIT ?5"
        } else {
            "SELECT char_name, realm, class_name, spec_name, role, encounter_id, boss_name, zone_name,
                    MAX(dps) as best_val, hps, duration_ms, report_code, fight_id, recorded_at
             FROM log_rankings
             WHERE flavor = ?1 AND encounter_id = ?2
               AND (?3 = '' OR LOWER(class_name) = LOWER(?3))
               AND (?4 = '' OR LOWER(spec_name) = LOWER(?4))
             GROUP BY char_lower, LOWER(realm)
             HAVING best_val > 0
             ORDER BY best_val DESC
             LIMIT ?5"
        };

        if let Ok(mut stmt) = db.prepare(sql) {
            if let Ok(rows) = stmt.query_map(
                params![flavor, enc_id as i64, cls_filter, spec_filter, lim],
                |r| {
                    let dps_val: f64 = r.get(8)?;
                    let hps_val: f64 = r.get(9)?;
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)? as u32,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        dps_val,
                        hps_val,
                        r.get::<_, i64>(10)?.max(0) as u64,
                        r.get::<_, String>(11)?,
                        r.get::<_, i64>(12)? as u32,
                        r.get::<_, i64>(13)?,
                    ))
                },
            ) {
                for (idx, item) in rows.flatten().enumerate() {
                    let pct = compute_player_parse_percentile(
                        &db,
                        &flavor,
                        item.5,
                        &item.2,
                        if metric == "hps" { "healer" } else { &item.4 },
                        item.8,
                        item.9,
                    )
                    .unwrap_or(100.0);
                    rankings.push(RankingLeaderboardRow {
                        rank: idx + 1,
                        char_name: item.0,
                        realm: item.1,
                        class_name: item.2,
                        spec_name: item.3,
                        role: item.4,
                        encounter_id: item.5,
                        boss_name: item.6,
                        zone_name: item.7,
                        dps: item.8,
                        hps: item.9,
                        parse_pct: pct,
                        duration_ms: item.10,
                        report_code: item.11,
                        fight_id: item.12,
                        recorded_at: item.13,
                    });
                }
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
}

pub async fn get_character_logs_profile(
    State(state): State<Arc<AppState>>,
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

    let db = state.db.lock().expect("db mutex poisoned");
    let mut raw_rows = Vec::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT char_name, realm, class_name, spec_name, role, encounter_id, boss_name, zone_name,
                dps, hps, duration_ms, report_code, fight_id
         FROM log_rankings
         WHERE flavor = ?1 AND char_lower = ?2 AND (?3 = '' OR LOWER(realm) = ?3)
         ORDER BY recorded_at DESC",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, char_lower, realm_lower], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)? as u32,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, f64>(8)?,
                r.get::<_, f64>(9)?,
                r.get::<_, i64>(10)?.max(0) as u64,
                r.get::<_, String>(11)?,
                r.get::<_, i64>(12)? as u32,
            ))
        }) {
            raw_rows = rows.flatten().collect();
        }
    }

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
            &db, &flavor, row.5, &row.2, &row.4, row.8, row.9,
        )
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
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to delete your uploaded reports." })),
        )
            .into_response();
    };

    let owner_opt: Option<(String, Option<i64>)> = db
        .query_row(
            "SELECT code, author_user_id FROM log_reports WHERE UPPER(code) = UPPER(?1)",
            params![clean_code],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .unwrap_or(None);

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

    let _ = db.execute("DELETE FROM log_rankings WHERE report_code = ?1", params![real_code]);
    let _ = db.execute("DELETE FROM log_fights WHERE report_code = ?1", params![real_code]);
    let _ = db.execute("DELETE FROM log_reports WHERE code = ?1", params![real_code]);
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

    let (real_code, overview_gz) = {
        let db = state.db.lock().expect("db mutex poisoned");
        let viewer_uid = packs_auth::authenticate_headers(&db, &headers).map(|u| u.id);
        match check_report_access(&db, &clean_code, viewer_uid) {
            Ok((rc, _, _, _, _, gz)) => (rc, gz),
            Err((st, msg)) => {
                return (st, Json(serde_json::json!({ "error": msg }))).into_response();
            }
        }
    };

    let mut start_line: Option<u64> = None;
    let mut end_line: Option<u64> = None;
    if let Some(fid) = q.fight_id.filter(|id| *id > 0) {
        if let Ok(ov) = gunzip_json::<LogReportOverview>(&overview_gz) {
            if let Some(f) = ov.fights.iter().find(|x| x.fight_id == fid) {
                if f.raw_start_line > 0 && f.raw_end_line >= f.raw_start_line {
                    start_line = Some(f.raw_start_line);
                    end_line = Some(f.raw_end_line);
                }
            }
        }
    }

    let raw_gz_path = state.logs_dir.join(&real_code).join("raw.log.gz");
    let offset = q.offset.unwrap_or(0);
    let limit = q.limit.unwrap_or(150).clamp(1, 400);
    if !raw_gz_path.is_file() {
        let empty = RawEventsPage {
            has_raw_log: false,
            total_matched: 0,
            offset,
            limit,
            events: Vec::new(),
        };
        return (StatusCode::OK, Json(serde_json::to_value(empty).unwrap())).into_response();
    }

    let ev_type = q.event_type.clone();
    let actor = q.actor.clone();
    let text_q = q.q.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<RawEventsPage, String> {
        let file = fs::File::open(&raw_gz_path)
            .map_err(|e| format!("Failed opening archived raw.log.gz: {}", e))?;
        let dec = GzDecoder::new(file);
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

    let real_code = {
        let db = state.db.lock().expect("db mutex poisoned");
        let viewer_uid = packs_auth::authenticate_headers(&db, &headers).map(|u| u.id);
        match check_report_access(&db, &clean_code, viewer_uid) {
            Ok((rc, _, _, _, _, _)) => rc,
            Err((st, msg)) => {
                return (st, Json(serde_json::json!({ "error": msg }))).into_response();
            }
        }
    };

    let raw_gz_path = state.logs_dir.join(&real_code).join("raw.log.gz");
    if !raw_gz_path.is_file() {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Raw log archive is not stored for this report." })),
        )
            .into_response();
    }

    let read_res = tokio::task::spawn_blocking(move || fs::read(&raw_gz_path)).await;
    let Ok(Ok(gz_bytes)) = read_res else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Failed reading raw.log.gz archive." })),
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
    fn stores_compressed_fight_blobs_and_indexes_rankings_and_parse_percentiles() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_logs_tables(&conn).unwrap();

        let tmp_dir = std::env::temp_dir().join(format!("lf_logs_test_{}", packs_auth::random_hex(4)));
        fs::create_dir_all(&tmp_dir).unwrap();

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

        let p1 = parse_combat_log_reader(Cursor::new(log1.as_bytes()), "forever", "Forever", None).unwrap();
        let p2 = parse_combat_log_reader(Cursor::new(log2.as_bytes()), "forever", "Forever", None).unwrap();

        let ov1 = store_parsed_report(&mut conn, &tmp_dir, None, 0, p1, Some(1), "Jarrod#1234", None, None, 1_797_600_000).unwrap();
        let code2 = generate_report_code();
        let raw2_dir = tmp_dir.join(&code2);
        fs::create_dir_all(&raw2_dir).unwrap();
        let raw2_gz_path = raw2_dir.join("raw.log.gz");
        {
            let mut enc = GzEncoder::new(fs::File::create(&raw2_gz_path).unwrap(), Compression::default());
            enc.write_all(log2.as_bytes()).unwrap();
            enc.finish().unwrap();
        }
        let raw2_len = fs::metadata(&raw2_gz_path).unwrap().len();
        let ov2 = store_parsed_report(&mut conn, &tmp_dir, Some(code2), raw2_len, p2, Some(1), "Jarrod#1234", None, None, 1_797_603_600).unwrap();

        assert!(tmp_dir.join(&ov1.code).join("fight_1.json.gz").is_file());
        assert!(!ov1.has_raw_log);
        assert!(tmp_dir.join(&ov2.code).join("fight_1.json.gz").is_file());
        assert!(tmp_dir.join(&ov2.code).join("raw.log.gz").is_file());
        assert!(ov2.has_raw_log);
        assert!(ov2.raw_gz_bytes > 0);

        // Verify streaming raw events explorer on stored raw.log.gz bounded to fight #1 lines
        let f2 = &ov2.fights[0];
        assert!(f2.raw_start_line >= 2 && f2.raw_end_line >= f2.raw_start_line);
        let reader = BufReader::new(GzDecoder::new(fs::File::open(&raw2_gz_path).unwrap()));
        let page = query_raw_log_events(
            reader,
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

        // Drekthar (1000 DPS) beats Thrall (500 DPS) -> Drekthar = 100%, Thrall = 1% (clamped min 1%)
        let drek_pct = compute_player_parse_percentile(&conn, "forever", 91001, "Shaman", "dps", 1000.0, 0.0);
        let thrall_pct = compute_player_parse_percentile(&conn, "forever", 91001, "Shaman", "dps", 500.0, 0.0);
        assert_eq!(drek_pct, Some(100.0));
        assert_eq!(thrall_pct, Some(1.0));

        // Verify Private report access control & exclusion from public rankings
        packs_auth::init_auth_and_packs_tables(&conn).unwrap();
        let p_priv = parse_combat_log_reader(Cursor::new(log2.as_bytes()), "forever", "Forever", Some("Private Guild Trial")).unwrap();
        let ov_priv = store_parsed_report(
            &mut conn,
            &tmp_dir,
            None,
            0,
            p_priv,
            Some(1),
            "Jarrod#1234",
            Some("private"),
            None,
            1_797_604_000,
        )
        .unwrap();
        assert_eq!(ov_priv.visibility, "private");
        assert!(check_report_access(&conn, &ov_priv.code, Some(1)).is_ok());
        assert_eq!(
            check_report_access(&conn, &ov_priv.code, Some(2)).unwrap_err().0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            check_report_access(&conn, &ov_priv.code, None).unwrap_err().0,
            StatusCode::FORBIDDEN
        );

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn deduplicates_sha256_cross_player_pulls_and_merges_live_logging_partials() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_logs_tables(&conn).unwrap();
        packs_auth::init_auth_and_packs_tables(&conn).unwrap();

        let tmp_dir = std::env::temp_dir().join(format!("lf_logs_dedup_{}", packs_auth::random_hex(4)));
        fs::create_dir_all(&tmp_dir).unwrap();

        let boss1_a = r#"12/18 20:00:00.000  ZONE_CHANGE,616,"Hyjal Summit",0
12/18 20:00:01.000  ENCOUNTER_START,91001,"Rage Winterchill",9,20
12/18 20:00:02.000  SPELL_DAMAGE,Player-1-0001,"Thrall-Forever",0x511,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,17364,"Stormstrike",0x1,18000,0,1,0,0,0,1,0,0
12/18 20:00:31.000  ENCOUNTER_END,91001,"Rage Winterchill",9,20,1
"#;
        // Player B recorded the same kill 4 seconds off on local clock with slightly higher DPS (better log range)
        let boss1_b = r#"12/18 20:00:04.000  ZONE_CHANGE,616,"Hyjal Summit",0
12/18 20:00:05.000  ENCOUNTER_START,91001,"Rage Winterchill",9,20
12/18 20:00:06.000  SPELL_DAMAGE,Player-1-0001,"Thrall-Forever",0x511,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,17364,"Stormstrike",0x1,21000,0,1,0,0,0,1,0,0
12/18 20:00:35.000  ENCOUNTER_END,91001,"Rage Winterchill",9,20,1
"#;
        // Player A continues live logging: file now contains boss 1 + boss 2
        let boss1_and_2 = r#"12/18 20:00:00.000  ZONE_CHANGE,616,"Hyjal Summit",0
12/18 20:00:01.000  ENCOUNTER_START,91001,"Rage Winterchill",9,20
12/18 20:00:02.000  SPELL_DAMAGE,Player-1-0001,"Thrall-Forever",0x511,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,17364,"Stormstrike",0x1,18000,0,1,0,0,0,1,0,0
12/18 20:00:31.000  ENCOUNTER_END,91001,"Rage Winterchill",9,20,1
12/18 20:10:01.000  ENCOUNTER_START,91002,"Anetheron",9,20
12/18 20:10:02.000  SPELL_DAMAGE,Player-1-0001,"Thrall-Forever",0x511,Creature-0-1-616-1-17808-0001,"Anetheron",0x10a48,17364,"Stormstrike",0x1,24000,0,1,0,0,0,1,0,0
12/18 20:10:31.000  ENCOUNTER_END,91002,"Anetheron",9,20,1
"#;

        let p1 = parse_combat_log_reader(Cursor::new(boss1_a.as_bytes()), "forever", "Forever", None).unwrap();
        let o1 = store_or_merge_report(
            &mut conn, &tmp_dir, None, 0, "sha_boss1_a", p1,
            Some(10), "PlayerA#1111", Some("public"), None, None, true, 1_797_600_000,
        ).unwrap();
        assert!(!o1.deduplicated && !o1.merged);
        assert_eq!(o1.new_fights_added, 1);

        // Layer 1: Exact SHA-256 re-upload returns existing report code immediately
        let p1_dup = parse_combat_log_reader(Cursor::new(boss1_a.as_bytes()), "forever", "Forever", None).unwrap();
        let o1_dup = store_or_merge_report(
            &mut conn, &tmp_dir, None, 0, "sha_boss1_a", p1_dup,
            Some(10), "PlayerA#1111", Some("public"), None, None, true, 1_797_600_050,
        ).unwrap();
        assert!(o1_dup.deduplicated && !o1_dup.merged);
        assert_eq!(o1_dup.overview.code, o1.overview.code);

        // Layer 2: Different player uploads same kill (different clock offset & slightly higher DPS)
        let p_b = parse_combat_log_reader(Cursor::new(boss1_b.as_bytes()), "forever", "Forever", None).unwrap();
        let o_b = store_or_merge_report(
            &mut conn, &tmp_dir, None, 0, "sha_boss1_b", p_b,
            Some(20), "PlayerB#2222", Some("public"), None, None, true, 1_797_600_100,
        ).unwrap();
        assert_ne!(o_b.overview.code, o1.overview.code, "different uploader keeps own report link");
        let (rank_count, max_dps): (i64, f64) = conn
            .query_row(
                "SELECT COUNT(*), MAX(dps) FROM log_rankings WHERE encounter_id = 91001 AND char_lower = 'thrall'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(rank_count, 1, "same pull by 2 raiders must only create 1 ranking row");
        assert!(max_dps >= 690.0, "ranking keeps MAX(dps) from better-coverage upload");

        // Layer 3: Live logging / partial upload merges into Player A's existing report
        let p12 = parse_combat_log_reader(Cursor::new(boss1_and_2.as_bytes()), "forever", "Forever", None).unwrap();
        // Another user cannot append to Player A's report explicitly
        assert!(store_or_merge_report(
            &mut conn, &tmp_dir, None, 0, "sha_boss1_2", p12.clone(),
            Some(20), "PlayerB#2222", Some("public"), None, Some(&o1.overview.code), false, 1_797_600_700,
        ).is_err());

        // Player A appends / auto-merges into existing report -> boss 1 skipped, boss 2 added
        let o_live = store_or_merge_report(
            &mut conn, &tmp_dir, None, 0, "sha_boss1_2", p12,
            Some(10), "PlayerA#1111", Some("public"), None, Some(&o1.overview.code), true, 1_797_600_700,
        ).unwrap();
        assert!(o_live.merged);
        assert_eq!(o_live.overview.code, o1.overview.code);
        assert_eq!(o_live.new_fights_added, 1);
        assert_eq!(o_live.duplicate_fights_skipped, 1);
        assert_eq!(o_live.overview.boss_kills, 2);
        assert_eq!(o_live.overview.fights.len(), 2);

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
