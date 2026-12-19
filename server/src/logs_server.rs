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
    pub created_at: i64,
    pub participants: Vec<ReportParticipantSummary>,
    pub fights: Vec<FightSummaryCard>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogUploadResponse {
    pub ok: bool,
    pub code: String,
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
    Ok(())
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
    mut report: ParsedCombatReport,
    author_user_id: Option<i64>,
    author_name: &str,
    now: i64,
) -> Result<LogReportOverview, String> {
    let code = preallocated_code.unwrap_or_else(generate_report_code);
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

    let report_folder = logs_dir.join(&code);
    fs::create_dir_all(&report_folder)
        .map_err(|e| format!("Failed creating report storage dir: {}", e))?;

    let started_at = if report.started_at_unix > 0 {
        report.started_at_unix
    } else {
        now
    };

    // Index boss kills into log_rankings first so initial fight blobs also get immediate parse percentiles!
    {
        let tx = conn
            .transaction()
            .map_err(|e| format!("SQLite transaction error: {}", e))?;
        for fight in &report.fights {
            tx.execute(
                "INSERT INTO log_fights (
                    report_code, fight_id, encounter_id, boss_name, is_boss, kill,
                    duration_ms, raid_size, raid_dps, raid_hps, deaths
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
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
                ],
            )
            .map_err(|e| format!("Failed inserting fight summary: {}", e))?;

            if fight.summary.is_boss && fight.summary.kill && fight.summary.encounter_id > 0 {
                for p in &fight.players {
                    if p.name.trim().is_empty() || (p.dps <= 0.0 && p.hps <= 0.0) {
                        continue;
                    }
                    tx.execute(
                        "INSERT INTO log_rankings (
                            flavor, realm, zone_name, encounter_id, boss_name,
                            char_name, char_lower, class_name, spec_name, role,
                            dps, hps, duration_ms, deaths, report_code, fight_id, recorded_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                         ON CONFLICT(report_code, fight_id, char_lower) DO UPDATE SET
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
                            started_at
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

    let overview = LogReportOverview {
        code: code.clone(),
        title: clean_title.clone(),
        zone_name: clean_zone.clone(),
        flavor: flavor.clone(),
        realm: clean_realm.clone(),
        author_name: clean_author.clone(),
        author_user_id,
        started_at,
        duration_ms: report.duration_ms,
        boss_kills: report.boss_kills,
        wipes: report.wipes,
        has_raw_log,
        raw_gz_bytes,
        created_at: now,
        participants: report.participants,
        fights: summary_cards,
    };

    let overview_gz = gzip_json(&overview)?;
    conn.execute(
        "INSERT INTO log_reports (
            code, title, zone_name, flavor, realm, author_user_id, author_name,
            started_at, duration_ms, boss_kills, wipes, player_count,
            has_raw_log, raw_gz_bytes, overview_gz, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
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
            overview_gz,
            now,
        ],
    )
    .map_err(|e| format!("Failed storing report header: {}", e))?;

    Ok(overview)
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
    match store_parsed_report(
        &mut db,
        &state.logs_dir,
        None,
        0,
        parsed,
        Some(auth_user.id),
        &auth_user.battletag,
        now_secs() as i64,
    ) {
        Ok(overview) => (
            StatusCode::OK,
            Json(serde_json::to_value(LogUploadResponse {
                ok: true,
                code: overview.code.clone(),
                overview,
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
    let parse_res = tokio::task::spawn_blocking(move || {
        let file = fs::File::open(&raw_gz_for_parse)
            .map_err(|e| format!("Failed opening stored raw.log.gz: {}", e))?;
        let dec = GzDecoder::new(file).take(crate::security::MAX_DECOMPRESSED_RAW_LOG_BYTES);
        let reader = BufReader::with_capacity(64 * 1024, dec);
        parse_combat_log_reader(reader, &q_flavor, &q_realm, q_title.as_deref())
    })
    .await;

    let parsed = match parse_res {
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
    match store_parsed_report(
        &mut db,
        &state.logs_dir,
        Some(code),
        raw_gz_bytes,
        parsed,
        Some(auth_user.id),
        &auth_user.battletag,
        now_secs() as i64,
    ) {
        Ok(overview) => (
            StatusCode::OK,
            Json(serde_json::to_value(LogUploadResponse {
                ok: true,
                code: overview.code.clone(),
                overview,
            })
            .unwrap()),
        )
            .into_response(),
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
    let mine_uid = if q.mine == Some(true) {
        auth_user.map(|u| u.id).or(Some(-999))
    } else {
        None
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

    let mut out: Vec<LogReportListItem> = Vec::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT code, title, zone_name, flavor, realm, author_name, author_user_id,
                started_at, duration_ms, boss_kills, wipes, player_count,
                has_raw_log, raw_gz_bytes, created_at
         FROM log_reports
         WHERE (?1 = '' OR flavor = ?1)
           AND (?2 = '' OR LOWER(zone_name) = ?2)
           AND (?3 = 0 OR LOWER(title) LIKE ?4 OR LOWER(zone_name) LIKE ?4 OR LOWER(author_name) LIKE ?4 OR LOWER(code) LIKE ?4)
           AND (?5 IS NULL OR author_user_id = ?5)
         ORDER BY created_at DESC
         LIMIT ?6",
    ) {
        if let Ok(rows) = stmt.query_map(
            params![
                flavor,
                zone,
                if has_search { 1 } else { 0 },
                search,
                mine_uid,
                lim
            ],
            |r| {
                Ok(LogReportListItem {
                    code: r.get(0)?,
                    title: r.get(1)?,
                    zone_name: r.get(2)?,
                    flavor: r.get(3)?,
                    realm: r.get(4)?,
                    author_name: r.get(5)?,
                    author_user_id: r.get(6)?,
                    started_at: r.get(7)?,
                    duration_ms: r.get::<_, i64>(8)?.max(0) as u64,
                    boss_kills: r.get::<_, i64>(9)?.max(0) as u32,
                    wipes: r.get::<_, i64>(10)?.max(0) as u32,
                    player_count: r.get::<_, i64>(11)?.max(0) as u32,
                    has_raw_log: r.get::<_, i64>(12).unwrap_or(0) > 0,
                    raw_gz_bytes: r.get::<_, i64>(13).unwrap_or(0).max(0) as u64,
                    created_at: r.get(14)?,
                })
            },
        ) {
            out = rows.flatten().collect();
        }
    }

    Json(out)
}

pub async fn get_log_report_overview(
    State(state): State<Arc<AppState>>,
    AxumPath(code): AxumPath<String>,
) -> impl IntoResponse {
    let clean_code: String = code
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(20)
        .collect();
    let db = state.db.lock().expect("db mutex poisoned");
    let gz_opt: Option<Vec<u8>> = db
        .query_row(
            "SELECT overview_gz FROM log_reports WHERE UPPER(code) = UPPER(?1)",
            params![clean_code],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None);

    let Some(gz) = gz_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Report {} not found", clean_code) })),
        )
            .into_response();
    };

    match gunzip_json::<LogReportOverview>(&gz) {
        Ok(mut ov) => {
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
        let row = db
            .query_row(
                "SELECT code, flavor FROM log_reports WHERE UPPER(code) = UPPER(?1)",
                params![clean_code],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()
            .unwrap_or(None);
        let Some(pair) = row else {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "Report not found" })),
            )
                .into_response();
        };
        pair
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
    AxumPath(code): AxumPath<String>,
    Query(q): Query<RawEventsQuery>,
) -> impl IntoResponse {
    let clean_code: String = code
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(20)
        .collect();

    let row_opt: Option<(String, Vec<u8>)> = {
        let db = state.db.lock().expect("db mutex poisoned");
        db.query_row(
            "SELECT code, overview_gz FROM log_reports WHERE UPPER(code) = UPPER(?1)",
            params![clean_code],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .unwrap_or(None)
    };

    let Some((real_code, overview_gz)) = row_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Report not found" })),
        )
            .into_response();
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
    AxumPath(code): AxumPath<String>,
) -> impl IntoResponse {
    let clean_code: String = code
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(20)
        .collect();

    let real_code_opt: Option<String> = {
        let db = state.db.lock().expect("db mutex poisoned");
        db.query_row(
            "SELECT code FROM log_reports WHERE UPPER(code) = UPPER(?1)",
            params![clean_code],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None)
    };

    let Some(real_code) = real_code_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Report not found" })),
        )
            .into_response();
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

        let ov1 = store_parsed_report(&mut conn, &tmp_dir, None, 0, p1, Some(1), "Jarrod#1234", 1_797_600_000).unwrap();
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
        let ov2 = store_parsed_report(&mut conn, &tmp_dir, Some(code2), raw2_len, p2, Some(1), "Jarrod#1234", 1_797_603_600).unwrap();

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

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
