use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{sanitize_part, AppState};

// ============================================================================
// LiteForge Self-Hosted Addon Mirror, Blob Storage & Hybrid Search Index
// - SQLite FTS5 (BM25 + prefix matching)
// - 128-dim L2-normalized char-trigram + token-hash vector similarity
// - SHA-256 deduplicated gzip blob storage (`{data_dir}/addon_blobs/xx/sha.bin.gz`)
// - Read-through server-side proxy from trusted upstream (CurseForge API)
// - Drop-in CurseForge-compatible API surface (`/api/v1/cf/*`)
// ============================================================================

const EMBED_DIM: usize = 128;
const MAX_MIRRORED_BLOB_BYTES: usize = 100 * 1024 * 1024; // 100 MiB safety ceiling
const WOW_CF_GAME_ID: u32 = 1;

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn cf_api_base() -> String {
    std::env::var("CURSEFORGE_API_BASE")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://api.curseforge.com".to_string())
}

fn is_allowed_upstream_url(url: &str, api_base: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") {
        return true;
    }
    // Only allow plain HTTP when explicitly pointed at a local test server
    let base_lower = api_base.to_ascii_lowercase();
    (base_lower.starts_with("http://127.0.0.1") || base_lower.starts_with("http://localhost"))
        && (lower.starts_with("http://127.0.0.1") || lower.starts_with("http://localhost"))
}

fn map_cf_game_version_type_to_flavor(type_id: u64) -> Option<&'static str> {
    match type_id {
        517 => Some("retail"),
        67408 => Some("classic_era"),
        73246 => Some("mop_classic"),
        73713 => Some("tbc_classic"),
        79434 => Some("cataclysm"),
        77522 => Some("classic_era"), // Classic Anniversary / Season
        _ => None,
    }
}

/// Convert a raw CurseForge v1 mod JSON object into a normalized `MirrorAddonInput`.
pub fn parse_cf_mod_to_mirror_input(val: &serde_json::Value) -> Option<MirrorAddonInput> {
    let mod_id = val.get("id")?.as_i64()?;
    let name = val.get("name")?.as_str()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let slug = val
        .get("slug")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let summary = val
        .get("summary")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let download_count = val
        .get("downloadCount")
        .and_then(|v| v.as_i64())
        .or_else(|| val.get("downloadCount").and_then(|v| v.as_f64()).map(|f| f as i64))
        .unwrap_or(0);

    let author = val
        .get("authors")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|a| a.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("")
        .to_string();

    let categories: Vec<String> = val
        .get("categories")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|c| c.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let mut flavor_set: HashSet<String> = HashSet::new();
    let mut latest_file_id: Option<i64> = None;
    let mut latest_version: Option<String> = None;

    if let Some(files) = val.get("latestFilesIndexes").and_then(|v| v.as_array()) {
        for f in files {
            if latest_file_id.is_none() {
                latest_file_id = f.get("fileId").and_then(|v| v.as_i64());
                latest_version = f
                    .get("filename")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
            }
            if let Some(tid) = f.get("gameVersionTypeId").and_then(|v| v.as_u64()) {
                if let Some(fl) = map_cf_game_version_type_to_flavor(tid) {
                    flavor_set.insert(fl.to_string());
                }
            }
        }
    }
    if latest_file_id.is_none() {
        if let Some(files) = val.get("latestFiles").and_then(|v| v.as_array()) {
            if let Some(f) = files.first() {
                latest_file_id = f.get("id").and_then(|v| v.as_i64());
                latest_version = f
                    .get("displayName")
                    .or_else(|| f.get("fileName"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
            }
        }
    }

    let mut flavors: Vec<String> = flavor_set.into_iter().collect();
    flavors.sort();

    let thumbnail_url = val
        .get("logo")
        .and_then(|l| l.get("thumbnailUrl"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string());
    let website_url = val
        .get("links")
        .and_then(|l| l.get("websiteUrl"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string());
    let last_updated = val
        .get("dateModified")
        .and_then(|d| d.as_str())
        .map(|s| s.to_string());

    Some(MirrorAddonInput {
        mod_id,
        provider: "curseforge".to_string(),
        external_id: mod_id.to_string(),
        slug,
        name,
        author,
        summary,
        categories,
        flavors,
        download_count,
        thumbnail_url,
        website_url,
        latest_version,
        latest_file_id,
        last_updated,
    })
}

async fn cf_proxy_fetch_json(
    http: &reqwest::Client,
    api_key: &str,
    url: &str,
) -> Result<serde_json::Value, String> {
    let resp = http
        .get(url)
        .header("x-api-key", api_key)
        .header(header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|e| format!("cf upstream GET failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("cf upstream HTTP {}", resp.status()));
    }
    resp.json::<serde_json::Value>()
        .await
        .map_err(|e| format!("cf upstream JSON parse failed: {}", e))
}

async fn cf_proxy_post_json(
    http: &reqwest::Client,
    api_key: &str,
    url: &str,
    body: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let resp = http
        .post(url)
        .header("x-api-key", api_key)
        .header(header::ACCEPT, "application/json")
        .json(body)
        .send()
        .await
        .map_err(|e| format!("cf upstream POST failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("cf upstream HTTP {}", resp.status()));
    }
    resp.json::<serde_json::Value>()
        .await
        .map_err(|e| format!("cf upstream JSON parse failed: {}", e))
}

fn upsert_cf_mod_list(state: &AppState, items: &[serde_json::Value]) -> usize {
    let now = now_unix_secs();
    let db = state.db.lock().expect("db mutex poisoned");
    let _ = init_addon_mirror_tables(&db);
    let mut updated = 0usize;
    for item in items {
        if let Some(input) = parse_cf_mod_to_mirror_input(item) {
            if matches!(upsert_mirrored_addon(&db, &input, now), Ok(true)) {
                updated += 1;
            }
        }
    }
    updated
}

fn query_local_cf_mod(conn: &Connection, mod_id: i64) -> Option<CfCompatMod> {
    conn.query_row(
        "SELECT mod_id, provider, slug, name, author, summary, categories_json,
                download_count, thumbnail_url, website_url, latest_version,
                latest_file_id, last_updated
         FROM addon_index WHERE mod_id = ?1",
        params![mod_id],
        |r| {
            Ok(to_cf_compat_mod(
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
                r.get(10)?,
                r.get(11)?,
                r.get(12)?,
                1.0,
            ))
        },
    )
    .optional()
    .ok()
    .flatten()
}

pub fn init_addon_mirror_tables(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS addon_index (
            mod_id           INTEGER PRIMARY KEY,
            provider         TEXT NOT NULL DEFAULT 'curseforge',
            external_id      TEXT NOT NULL DEFAULT '',
            slug             TEXT NOT NULL DEFAULT '',
            name             TEXT NOT NULL,
            author           TEXT NOT NULL DEFAULT '',
            summary          TEXT NOT NULL DEFAULT '',
            categories_json  TEXT NOT NULL DEFAULT '[]',
            flavors_json     TEXT NOT NULL DEFAULT '[]',
            download_count   INTEGER NOT NULL DEFAULT 0,
            thumbnail_url    TEXT,
            website_url      TEXT,
            latest_version   TEXT,
            latest_file_id   INTEGER,
            last_updated     TEXT,
            embedding_json   TEXT NOT NULL DEFAULT '[]',
            content_hash     TEXT NOT NULL DEFAULT '',
            mirrored_at      INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_addon_index_downloads
            ON addon_index (download_count DESC);

        CREATE VIRTUAL TABLE IF NOT EXISTS addon_index_fts USING fts5(
            name,
            author,
            summary,
            categories,
            slug,
            content='addon_index',
            content_rowid='mod_id',
            tokenize='porter unicode61'
        );

        CREATE TABLE IF NOT EXISTS addon_files (
            file_id            INTEGER PRIMARY KEY,
            mod_id             INTEGER NOT NULL,
            display_name       TEXT NOT NULL,
            file_name          TEXT NOT NULL,
            game_versions_json TEXT NOT NULL DEFAULT '[]',
            release_type       INTEGER NOT NULL DEFAULT 1,
            file_date          TEXT NOT NULL DEFAULT '',
            sha256             TEXT NOT NULL,
            byte_size          INTEGER NOT NULL DEFAULT 0,
            raw_size           INTEGER NOT NULL DEFAULT 0,
            blob_rel_path      TEXT NOT NULL DEFAULT '',
            fingerprints_json  TEXT NOT NULL DEFAULT '[]',
            mirrored_at        INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_addon_files_mod
            ON addon_files (mod_id, file_id DESC);
        CREATE INDEX IF NOT EXISTS idx_addon_files_sha
            ON addon_files (sha256);",
    )?;
    // Safe migration for existing DBs created before content_hash existed
    let _ = conn.execute(
        "ALTER TABLE addon_index ADD COLUMN content_hash TEXT NOT NULL DEFAULT ''",
        [],
    );
    Ok(())
}

fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 2166136261;
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

/// Fast deterministic 128-dim L2-normalized dense vector using word tokens + char trigrams.
/// Provides typo tolerance and partial-stem cosine similarity with zero external ML deps.
pub fn compute_text_embedding(text: &str) -> Vec<f32> {
    let mut vec = vec![0.0f32; EMBED_DIM];
    let lower = text.to_ascii_lowercase();
    for tok in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
        if tok.len() < 2 {
            continue;
        }
        // Whole token contributes strongest weight
        let th = fnv1a_32(tok.as_bytes());
        vec[(th as usize) % EMBED_DIM] += 2.0;

        // Character trigrams provide typo & stem resilience ("auctin" <-> "auction")
        let bytes = tok.as_bytes();
        if bytes.len() >= 3 {
            for win in bytes.windows(3) {
                let gh = fnv1a_32(win);
                let sign = if (gh & 1) == 0 { 1.0 } else { -1.0 };
                vec[((gh >> 1) as usize) % EMBED_DIM] += sign * 0.7;
            }
        }
    }
    let norm: f32 = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in &mut vec {
            *x /= norm;
        }
    }
    vec
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

/// Write a compacted gzip blob deduplicated by SHA-256 under `{data_dir}/addon_blobs/xx/{sha}.bin.gz`.
/// Returns `(sha256_hex, relative_blob_path, compressed_size, raw_size)`.
pub fn store_compacted_addon_blob(
    data_dir: &Path,
    raw_bytes: &[u8],
) -> Result<(String, String, usize, usize), String> {
    let sha = sha256_hex(raw_bytes);
    let rel = format!("addon_blobs/{}/{}.bin.gz", &sha[0..2], sha);
    let full = data_dir.join(&rel);
    if full.is_file() {
        let comp_len = fs::metadata(&full).map(|m| m.len() as usize).unwrap_or(0);
        return Ok((sha, rel, comp_len, raw_bytes.len()));
    }
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("blob mkdir failed: {}", e))?;
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(raw_bytes)
        .map_err(|e| format!("blob gzip write failed: {}", e))?;
    let gz = encoder
        .finish()
        .map_err(|e| format!("blob gzip finish failed: {}", e))?;
    let comp_len = gz.len();
    fs::write(&full, &gz).map_err(|e| format!("blob write failed: {}", e))?;
    Ok((sha, rel, comp_len, raw_bytes.len()))
}

pub fn read_compacted_addon_blob(data_dir: &Path, rel_path: &str) -> Result<Vec<u8>, String> {
    let full = data_dir.join(rel_path);
    let gz = fs::read(&full).map_err(|e| format!("blob read failed: {}", e))?;
    let mut decoder = GzDecoder::new(&gz[..]);
    let mut raw = Vec::new();
    decoder
        .read_to_end(&mut raw)
        .map_err(|e| format!("blob gunzip failed: {}", e))?;
    Ok(raw)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorAddonInput {
    pub mod_id: i64,
    #[serde(default = "default_cf_provider")]
    pub provider: String,
    #[serde(default)]
    pub external_id: String,
    #[serde(default)]
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub flavors: Vec<String>,
    #[serde(default)]
    pub download_count: i64,
    pub thumbnail_url: Option<String>,
    pub website_url: Option<String>,
    pub latest_version: Option<String>,
    pub latest_file_id: Option<i64>,
    pub last_updated: Option<String>,
}

fn default_cf_provider() -> String {
    "curseforge".to_string()
}

/// Upsert mirrored addon metadata ONLY when its deterministic content_hash changed.
/// Returns `Ok(true)` if written/updated, or `Ok(false)` if unchanged (no embedding recompute, no FTS5 churn).
pub fn upsert_mirrored_addon(conn: &Connection, input: &MirrorAddonInput, now: i64) -> rusqlite::Result<bool> {
    let cats_json = serde_json::to_string(&input.categories).unwrap_or_else(|_| "[]".into());
    let cats_text = input.categories.join(" ");
    let flavors_json = serde_json::to_string(&input.flavors).unwrap_or_else(|_| "[]".into());
    let hash_input = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{:?}|{:?}",
        input.mod_id,
        input.slug,
        input.name,
        input.author,
        input.summary,
        cats_json,
        flavors_json,
        input.download_count,
        input.latest_version,
        input.latest_file_id
    );
    let content_hash = sha256_hex(hash_input.as_bytes());

    let existing_hash: Option<String> = conn
        .query_row(
            "SELECT content_hash FROM addon_index WHERE mod_id = ?1",
            params![input.mod_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    if existing_hash.as_deref() == Some(content_hash.as_str()) {
        return Ok(false);
    }

    let embed_text = format!(
        "{} {} {} {} {}",
        input.name, input.author, input.summary, cats_text, input.slug
    );
    let embedding = compute_text_embedding(&embed_text);
    let embedding_json = serde_json::to_string(&embedding).unwrap_or_else(|_| "[]".into());

    conn.execute(
        "INSERT INTO addon_index (
            mod_id, provider, external_id, slug, name, author, summary,
            categories_json, flavors_json, download_count, thumbnail_url,
            website_url, latest_version, latest_file_id, last_updated,
            embedding_json, content_hash, mirrored_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
         ON CONFLICT(mod_id) DO UPDATE SET
            provider = excluded.provider,
            external_id = CASE WHEN excluded.external_id != '' THEN excluded.external_id ELSE addon_index.external_id END,
            slug = CASE WHEN excluded.slug != '' THEN excluded.slug ELSE addon_index.slug END,
            name = excluded.name,
            author = CASE WHEN excluded.author != '' THEN excluded.author ELSE addon_index.author END,
            summary = CASE WHEN excluded.summary != '' THEN excluded.summary ELSE addon_index.summary END,
            categories_json = excluded.categories_json,
            flavors_json = excluded.flavors_json,
            download_count = MAX(addon_index.download_count, excluded.download_count),
            thumbnail_url = COALESCE(excluded.thumbnail_url, addon_index.thumbnail_url),
            website_url = COALESCE(excluded.website_url, addon_index.website_url),
            latest_version = COALESCE(excluded.latest_version, addon_index.latest_version),
            latest_file_id = COALESCE(excluded.latest_file_id, addon_index.latest_file_id),
            last_updated = COALESCE(excluded.last_updated, addon_index.last_updated),
            embedding_json = excluded.embedding_json,
            content_hash = excluded.content_hash,
            mirrored_at = excluded.mirrored_at",
        params![
            input.mod_id,
            input.provider,
            input.external_id,
            input.slug,
            input.name,
            input.author,
            input.summary,
            cats_json,
            flavors_json,
            input.download_count.max(0),
            input.thumbnail_url,
            input.website_url,
            input.latest_version,
            input.latest_file_id,
            input.last_updated,
            embedding_json,
            content_hash,
            now,
        ],
    )?;

    // Keep FTS5 content index synchronized
    let _ = conn.execute(
        "DELETE FROM addon_index_fts WHERE rowid = ?1",
        params![input.mod_id],
    );
    conn.execute(
        "INSERT INTO addon_index_fts (rowid, name, author, summary, categories, slug)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            input.mod_id,
            input.name,
            input.author,
            input.summary,
            cats_text,
            input.slug
        ],
    )?;
    Ok(true)
}

// ============================================================================
// CurseForge-Compatible Response Types (`/api/v1/cf/*`)
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatCategory {
    pub id: u32,
    pub name: String,
    pub slug: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatAuthor {
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatLogo {
    pub thumbnail_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatLinks {
    pub website_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatFileIndex {
    pub game_version: String,
    pub file_id: i64,
    pub filename: String,
    pub release_type: i64,
    pub game_version_type_id: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatMod {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub summary: String,
    pub download_count: i64,
    pub authors: Vec<CfCompatAuthor>,
    pub categories: Vec<CfCompatCategory>,
    pub logo: Option<CfCompatLogo>,
    pub links: Option<CfCompatLinks>,
    pub date_modified: Option<String>,
    pub latest_files_indexes: Vec<CfCompatFileIndex>,
    #[serde(default)]
    pub search_score: f32,
    pub provider: String,
    pub mirrored: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatPagination {
    pub index: usize,
    pub page_size: usize,
    pub result_count: usize,
    pub total_count: usize,
}

fn to_cf_compat_mod(
    mod_id: i64,
    provider: String,
    slug: String,
    name: String,
    author: String,
    summary: String,
    cats_json: String,
    download_count: i64,
    thumbnail_url: Option<String>,
    website_url: Option<String>,
    latest_version: Option<String>,
    latest_file_id: Option<i64>,
    last_updated: Option<String>,
    search_score: f32,
) -> CfCompatMod {
    let cats: Vec<String> = serde_json::from_str(&cats_json).unwrap_or_default();
    let categories = cats
        .into_iter()
        .map(|c| CfCompatCategory {
            id: fnv1a_32(c.as_bytes()) % 100_000,
            slug: c.to_ascii_lowercase().replace(' ', "-"),
            name: c,
        })
        .collect();
    let latest_files_indexes = match (latest_file_id, latest_version) {
        (Some(fid), Some(ver)) => vec![CfCompatFileIndex {
            game_version: String::new(),
            file_id: fid,
            filename: ver,
            release_type: 1,
            game_version_type_id: None,
        }],
        _ => Vec::new(),
    };
    CfCompatMod {
        id: mod_id,
        name,
        slug,
        summary,
        download_count,
        authors: if author.is_empty() {
            vec![]
        } else {
            vec![CfCompatAuthor { name: author }]
        },
        categories,
        logo: thumbnail_url.map(|t| CfCompatLogo { thumbnail_url: t }),
        links: website_url.map(|w| CfCompatLinks { website_url: w }),
        date_modified: last_updated,
        latest_files_indexes,
        search_score,
        provider,
        mirrored: true,
    }
}

/// Hybrid FTS5 + Vector Cosine + Metadata search over `addon_index`.
pub fn hybrid_search_addons(
    conn: &Connection,
    query: &str,
    category: &str,
    flavor: &str,
    index: usize,
    page_size: usize,
) -> (Vec<CfCompatMod>, usize) {
    let q_trim = query.trim();
    let cat_lower = category.trim().to_ascii_lowercase();
    let fl_lower = flavor.trim().to_ascii_lowercase();

    // 1. Collect FTS5 BM25 matches if a search query is present
    let mut fts_scores: std::collections::HashMap<i64, f32> = std::collections::HashMap::new();
    if !q_trim.is_empty() {
        let fts_query = q_trim
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(|t| format!("{}*", t))
            .collect::<Vec<_>>()
            .join(" OR ");
        if !fts_query.is_empty() {
            if let Ok(mut st) = conn.prepare(
                "SELECT rowid, bm25(addon_index_fts) FROM addon_index_fts WHERE addon_index_fts MATCH ?1 LIMIT 200",
            ) {
                if let Ok(rows) = st.query_map(params![fts_query], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?))
                }) {
                    for (mid, bm25) in rows.flatten() {
                        // SQLite bm25() returns negative scores where lower is better
                        let norm = 1.0 / (1.0 + (-bm25).max(0.0) as f32);
                        fts_scores.insert(mid, (1.0 - norm).max(0.15));
                    }
                }
            }
        }
    }

    let q_vec = if !q_trim.is_empty() {
        Some(compute_text_embedding(q_trim))
    } else {
        None
    };

    // 2. Pull candidate metadata rows and score with FTS5 + Vector Cosine + Popularity
    let mut scored: Vec<(f32, CfCompatMod)> = Vec::new();
    let mut stmt = match conn.prepare(
        "SELECT mod_id, provider, slug, name, author, summary, categories_json,
                flavors_json, download_count, thumbnail_url, website_url,
                latest_version, latest_file_id, last_updated, embedding_json
         FROM addon_index
         ORDER BY download_count DESC
         LIMIT 500",
    ) {
        Ok(s) => s,
        Err(_) => return (vec![], 0),
    };

    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, i64>(8)?,
                r.get::<_, Option<String>>(9)?,
                r.get::<_, Option<String>>(10)?,
                r.get::<_, Option<String>>(11)?,
                r.get::<_, Option<i64>>(12)?,
                r.get::<_, Option<String>>(13)?,
                r.get::<_, String>(14)?,
            ))
        })
        .ok();

    if let Some(iter) = rows {
        for row in iter.flatten() {
            let (
                mod_id,
                provider,
                slug,
                name,
                author,
                summary,
                cats_json,
                flavors_json,
                dl,
                thumb,
                web,
                latest_ver,
                latest_fid,
                last_upd,
                embed_json,
            ) = row;

            // Pure metadata filters
            if !cat_lower.is_empty() && !cats_json.to_ascii_lowercase().contains(&cat_lower) {
                continue;
            }
            if !fl_lower.is_empty()
                && fl_lower != "all"
                && !flavors_json.trim().is_empty()
                && flavors_json != "[]"
                && !flavors_json.to_ascii_lowercase().contains(&fl_lower)
            {
                continue;
            }

            let pop_boost = ((1.0 + dl.max(0) as f32).log10()) * 0.08;
            let score = if let Some(ref qv) = q_vec {
                let fts = fts_scores.get(&mod_id).copied().unwrap_or(0.0);
                let doc_vec: Vec<f32> = serde_json::from_str(&embed_json).unwrap_or_default();
                let vec_sim = cosine_similarity(qv, &doc_vec).max(0.0);
                if fts == 0.0 && vec_sim < 0.08 {
                    continue;
                }
                0.55 * fts + 0.45 * vec_sim + pop_boost
            } else {
                pop_boost
            };

            scored.push((
                score,
                to_cf_compat_mod(
                    mod_id, provider, slug, name, author, summary, cats_json, dl, thumb, web,
                    latest_ver, latest_fid, last_upd, score,
                ),
            ));
        }
    }

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let total = scored.len();
    let page: Vec<CfCompatMod> = scored
        .into_iter()
        .skip(index)
        .take(page_size.clamp(1, 50))
        .map(|(_, m)| m)
        .collect();
    (page, total)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfSearchQuery {
    #[serde(default)]
    pub search_filter: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub index: Option<usize>,
    #[serde(default)]
    pub page_size: Option<usize>,
}

pub async fn cf_compat_search(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CfSearchQuery>,
) -> impl IntoResponse {
    let idx = q.index.unwrap_or(0);
    let ps = q.page_size.unwrap_or(20).clamp(1, 50);
    let (mut data, mut total) = {
        let db = state.db.lock().expect("db mutex poisoned");
        let _ = init_addon_mirror_tables(&db);
        hybrid_search_addons(&db, &q.search_filter, &q.category, &q.flavor, idx, ps)
    };

    // Read-through proxy: if local index is sparse and upstream CF key is configured,
    // fetch from CurseForge server-side, index (with content_hash dedup), and re-rank.
    if data.len() < ps {
        if let Some(api_key) = crate::addon_catalog::resolve_cf_api_key(&state.http).await {
            let mut url = format!(
                "{}/v1/mods/search?gameId={}&index={}&pageSize={}&sortField=2&sortOrder=desc",
                cf_api_base(),
                WOW_CF_GAME_ID,
                idx,
                ps
            );
            let sf = q.search_filter.trim();
            if !sf.is_empty() {
                url.push_str("&searchFilter=");
                url.push_str(&urlencoding_simple(sf));
            }
            if let Ok(json) = cf_proxy_fetch_json(&state.http, &api_key, &url).await {
                if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
                    let _ = upsert_cf_mod_list(&state, arr);
                    let db = state.db.lock().expect("db mutex poisoned");
                    let _ = init_addon_mirror_tables(&db);
                    let refreshed =
                        hybrid_search_addons(&db, &q.search_filter, &q.category, &q.flavor, idx, ps);
                    data = refreshed.0;
                    total = refreshed.1;
                }
            }
        }
    }

    let result_count = data.len();
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "data": data,
            "pagination": CfCompatPagination {
                index: idx,
                page_size: ps,
                result_count,
                total_count: total,
            }
        })),
    )
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub async fn cf_compat_get_mod(
    State(state): State<Arc<AppState>>,
    AxumPath(mod_id): AxumPath<i64>,
) -> Response {
    let row = {
        let db = state.db.lock().expect("db mutex poisoned");
        let _ = init_addon_mirror_tables(&db);
        query_local_cf_mod(&db, mod_id)
    };
    if let Some(m) = row {
        return (StatusCode::OK, Json(serde_json::json!({ "data": m }))).into_response();
    }

    // Read-through proxy on cache miss
    if let Some(api_key) = crate::addon_catalog::resolve_cf_api_key(&state.http).await {
        let url = format!("{}/v1/mods/{}", cf_api_base(), mod_id);
        if let Ok(json) = cf_proxy_fetch_json(&state.http, &api_key, &url).await {
            if let Some(data_val) = json.get("data") {
                if let Some(input) = parse_cf_mod_to_mirror_input(data_val) {
                    let now = now_unix_secs();
                    let db = state.db.lock().expect("db mutex poisoned");
                    let _ = init_addon_mirror_tables(&db);
                    let _ = upsert_mirrored_addon(&db, &input, now);
                    if let Some(m) = query_local_cf_mod(&db, mod_id) {
                        return (StatusCode::OK, Json(serde_json::json!({ "data": m })))
                            .into_response();
                    }
                }
            }
        }
    }

    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": "Addon not mirrored yet." })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfBatchModsRequest {
    #[serde(default)]
    pub mod_ids: Vec<i64>,
}

pub async fn cf_compat_get_mods_batch(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CfBatchModsRequest>,
) -> impl IntoResponse {
    let requested: Vec<i64> = req.mod_ids.into_iter().take(100).collect();
    let (mut out, missing) = {
        let db = state.db.lock().expect("db mutex poisoned");
        let _ = init_addon_mirror_tables(&db);
        let mut found = Vec::new();
        let mut miss = Vec::new();
        for mid in &requested {
            match query_local_cf_mod(&db, *mid) {
                Some(m) => found.push(m),
                None => miss.push(*mid),
            }
        }
        (found, miss)
    };

    if !missing.is_empty() {
        if let Some(api_key) = crate::addon_catalog::resolve_cf_api_key(&state.http).await {
            let url = format!("{}/v1/mods", cf_api_base());
            let body = serde_json::json!({ "modIds": missing });
            if let Ok(json) = cf_proxy_post_json(&state.http, &api_key, &url, &body).await {
                if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
                    let _ = upsert_cf_mod_list(&state, arr);
                    let db = state.db.lock().expect("db mutex poisoned");
                    let _ = init_addon_mirror_tables(&db);
                    for mid in missing {
                        if let Some(m) = query_local_cf_mod(&db, mid) {
                            out.push(m);
                        }
                    }
                }
            }
        }
    }

    (StatusCode::OK, Json(serde_json::json!({ "data": out })))
}

#[derive(Debug, Deserialize)]
pub struct CfFingerprintsRequest {
    #[serde(default)]
    pub fingerprints: Vec<u32>,
}

pub async fn cf_compat_match_fingerprints(
    State(state): State<Arc<AppState>>,
    AxumPath(game_id): AxumPath<u32>,
    Json(req): Json<CfFingerprintsRequest>,
) -> impl IntoResponse {
    let target: HashSet<u32> = req.fingerprints.into_iter().take(200).collect();
    if target.is_empty() {
        return (
            StatusCode::OK,
            Json(serde_json::json!({ "data": { "exactMatches": [] } })),
        );
    }
    let (mut exact, matched_fps) = {
        let db = state.db.lock().expect("db mutex poisoned");
        let _ = init_addon_mirror_tables(&db);
        let mut exact = Vec::new();
        let mut matched_fps = HashSet::new();
        if let Ok(mut st) = db.prepare(
            "SELECT file_id, mod_id, display_name, file_name, fingerprints_json
             FROM addon_files
             ORDER BY file_id DESC
             LIMIT 2000",
        ) {
            if let Ok(rows) = st.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            }) {
                for (fid, mid, dname, fname, fp_json) in rows.flatten() {
                    let fps: Vec<u32> = serde_json::from_str(&fp_json).unwrap_or_default();
                    let matched: Vec<_> = fps
                        .into_iter()
                        .filter(|fp| target.contains(fp))
                        .map(|fp| {
                            matched_fps.insert(fp);
                            serde_json::json!({ "fingerprint": fp })
                        })
                        .collect();
                    if !matched.is_empty() {
                        exact.push(serde_json::json!({
                            "id": mid,
                            "file": {
                                "id": fid,
                                "displayName": dname,
                                "fileName": fname,
                                "modules": matched,
                            }
                        }));
                    }
                }
            }
        }
        (exact, matched_fps)
    };

    // Read-through proxy for unmatched fingerprints
    let unmatched: Vec<u32> = target
        .iter()
        .copied()
        .filter(|fp| !matched_fps.contains(fp))
        .collect();
    if !unmatched.is_empty() {
        if let Some(api_key) = crate::addon_catalog::resolve_cf_api_key(&state.http).await {
            let url = format!("{}/v1/fingerprints/{}", cf_api_base(), game_id);
            let body = serde_json::json!({ "fingerprints": unmatched });
            if let Ok(json) = cf_proxy_post_json(&state.http, &api_key, &url, &body).await {
                if let Some(matches) = json
                    .get("data")
                    .and_then(|d| d.get("exactMatches"))
                    .and_then(|v| v.as_array())
                {
                    let now = now_unix_secs();
                    let db = state.db.lock().expect("db mutex poisoned");
                    let _ = init_addon_mirror_tables(&db);
                    for m in matches {
                        if let (Some(mid), Some(file)) =
                            (m.get("id").and_then(|v| v.as_i64()), m.get("file"))
                        {
                            if let Some(fid) = file.get("id").and_then(|v| v.as_i64()) {
                                let dname = file
                                    .get("displayName")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let fname = file
                                    .get("fileName")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let fdate = file
                                    .get("fileDate")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let fps: Vec<u32> = file
                                    .get("modules")
                                    .and_then(|v| v.as_array())
                                    .map(|arr| {
                                        arr.iter()
                                            .filter_map(|modu| {
                                                modu.get("fingerprint").and_then(|v| v.as_u64()).map(|x| x as u32)
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                let fp_json = serde_json::to_string(&fps).unwrap_or_else(|_| "[]".into());
                                let _ = db.execute(
                                    "INSERT OR IGNORE INTO addon_files (
                                        file_id, mod_id, display_name, file_name,
                                        file_date, sha256, fingerprints_json, mirrored_at
                                     ) VALUES (?1, ?2, ?3, ?4, ?5, '', ?6, ?7)",
                                    params![fid, mid, dname, fname, fdate, fp_json, now],
                                );
                            }
                        }
                        exact.push(m.clone());
                    }
                }
            }
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({ "data": { "exactMatches": exact } })),
    )
}

pub async fn cf_compat_download_blob(
    State(state): State<Arc<AppState>>,
    AxumPath((mod_id, file_id)): AxumPath<(i64, i64)>,
) -> Response {
    let row = {
        let db = state.db.lock().expect("db mutex poisoned");
        let _ = init_addon_mirror_tables(&db);
        db.query_row(
            "SELECT sha256, file_name, blob_rel_path FROM addon_files WHERE mod_id = ?1 AND file_id = ?2",
            params![mod_id, file_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
        )
        .optional()
        .ok()
        .flatten()
    };
    let data_dir = state
        .backups_dir
        .parent()
        .unwrap_or(&state.backups_dir)
        .to_path_buf();

    if let Some((sha, fname, rel)) = row {
        if !rel.is_empty() {
            if let Ok(raw) = read_compacted_addon_blob(&data_dir, &rel) {
                return (
                    StatusCode::OK,
                    [
                        (header::CONTENT_TYPE, "application/zip".to_string()),
                        (
                            header::CONTENT_DISPOSITION,
                            format!("attachment; filename=\"{}\"", sanitize_part(&fname, 120)),
                        ),
                        (header::ETAG, format!("\"{}\"", sha)),
                        (header::CACHE_CONTROL, "public, max-age=86400".to_string()),
                    ],
                    raw,
                )
                    .into_response();
            }
        }
    }

    // Read-through proxy: fetch directly from trusted upstream (CurseForge) and cache compacted blob
    let Some(api_key) = crate::addon_catalog::resolve_cf_api_key(&state.http).await else {
        return (StatusCode::NOT_FOUND, "Mirrored addon blob not found.").into_response();
    };
    let api_base = cf_api_base();
    let dl_meta_url = format!("{}/v1/mods/{}/files/{}/download-url", api_base, mod_id, file_id);
    let Ok(dl_json) = cf_proxy_fetch_json(&state.http, &api_key, &dl_meta_url).await else {
        return (StatusCode::BAD_GATEWAY, "Failed resolving upstream download URL.").into_response();
    };
    let Some(dl_url) = dl_json.get("data").and_then(|v| v.as_str()) else {
        return (StatusCode::NOT_FOUND, "Upstream did not return a download URL.").into_response();
    };
    if !is_allowed_upstream_url(dl_url, &api_base) {
        return (StatusCode::BAD_GATEWAY, "Upstream download URL rejected (HTTPS required).").into_response();
    }

    let Ok(resp) = state.http.get(dl_url).send().await else {
        return (StatusCode::BAD_GATEWAY, "Failed fetching upstream addon archive.").into_response();
    };
    if !resp.status().is_success() {
        return (StatusCode::BAD_GATEWAY, "Upstream returned non-success status.").into_response();
    }
    if let Some(cl) = resp.content_length() {
        if cl as usize > MAX_MIRRORED_BLOB_BYTES {
            return (StatusCode::PAYLOAD_TOO_LARGE, "Upstream addon archive exceeds size limit.").into_response();
        }
    }
    let Ok(bytes) = resp.bytes().await else {
        return (StatusCode::BAD_GATEWAY, "Failed reading upstream addon bytes.").into_response();
    };
    if bytes.len() > MAX_MIRRORED_BLOB_BYTES {
        return (StatusCode::PAYLOAD_TOO_LARGE, "Upstream addon archive exceeds size limit.").into_response();
    }

    let fname = dl_url
        .rsplit('/')
        .next()
        .and_then(|s| s.split('?').next())
        .filter(|s| !s.is_empty())
        .unwrap_or("addon.zip")
        .to_string();

    let Ok((sha, rel, comp_len, raw_len)) = store_compacted_addon_blob(&data_dir, &bytes) else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Failed storing mirrored blob.").into_response();
    };

    let now = now_unix_secs();
    {
        let db = state.db.lock().expect("db mutex poisoned");
        let _ = init_addon_mirror_tables(&db);
        let _ = db.execute(
            "INSERT INTO addon_files (
                file_id, mod_id, display_name, file_name, sha256,
                byte_size, raw_size, blob_rel_path, mirrored_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(file_id) DO UPDATE SET
                sha256 = excluded.sha256,
                byte_size = excluded.byte_size,
                raw_size = excluded.raw_size,
                blob_rel_path = excluded.blob_rel_path,
                mirrored_at = excluded.mirrored_at",
            params![
                file_id,
                mod_id,
                fname,
                fname,
                sha,
                comp_len as i64,
                raw_len as i64,
                rel,
                now
            ],
        );
    }

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", sanitize_part(&fname, 120)),
            ),
            (header::ETAG, format!("\"{}\"", sha)),
            (header::CACHE_CONTROL, "public, max-age=86400".to_string()),
        ],
        bytes.to_vec(),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hybrid_fts5_and_vector_search_with_category_and_flavor_filters() {
        let conn = Connection::open_in_memory().unwrap();
        init_addon_mirror_tables(&conn).unwrap();

        let first = upsert_mirrored_addon(
            &conn,
            &MirrorAddonInput {
                mod_id: 1001,
                provider: "curseforge".into(),
                external_id: "1001".into(),
                slug: "auctionator".into(),
                name: "Auctionator".into(),
                author: "Plusmouse".into(),
                summary: "Lightweight auction house scanner, price history, and shopping lists.".into(),
                categories: vec!["Auction & Economy".into()],
                flavors: vec!["forever".into(), "classic_era".into()],
                download_count: 500_000,
                thumbnail_url: None,
                website_url: None,
                latest_version: Some("10.2.4".into()),
                latest_file_id: Some(77001),
                last_updated: Some("2026-12-01".into()),
            },
            1000,
        )
        .unwrap();
        assert!(first);

        // Identical metadata MUST short-circuit (zero embedding recompute / FTS5 churn)
        let dup = upsert_mirrored_addon(
            &conn,
            &MirrorAddonInput {
                mod_id: 1001,
                provider: "curseforge".into(),
                external_id: "1001".into(),
                slug: "auctionator".into(),
                name: "Auctionator".into(),
                author: "Plusmouse".into(),
                summary: "Lightweight auction house scanner, price history, and shopping lists.".into(),
                categories: vec!["Auction & Economy".into()],
                flavors: vec!["forever".into(), "classic_era".into()],
                download_count: 500_000,
                thumbnail_url: None,
                website_url: None,
                latest_version: Some("10.2.4".into()),
                latest_file_id: Some(77001),
                last_updated: Some("2026-12-01".into()),
            },
            2000,
        )
        .unwrap();
        assert!(!dup);

        upsert_mirrored_addon(
            &conn,
            &MirrorAddonInput {
                mod_id: 1002,
                provider: "curseforge".into(),
                external_id: "1002".into(),
                slug: "details".into(),
                name: "Details! Damage Meter".into(),
                author: "Tercioo".into(),
                summary: "Real-time raid damage and healing combat meter.".into(),
                categories: vec!["Combat".into()],
                flavors: vec!["retail".into()],
                download_count: 900_000,
                thumbnail_url: None,
                website_url: None,
                latest_version: Some("11.1.0".into()),
                latest_file_id: Some(77002),
                last_updated: Some("2026-12-01".into()),
            },
            1000,
        )
        .unwrap();

        // Exact + prefix FTS5 match
        let (hits, total) = hybrid_search_addons(&conn, "auct", "", "forever", 0, 10);
        assert_eq!(total, 1);
        assert_eq!(hits[0].id, 1001);

        // Typo tolerance via vector char-trigram cosine similarity ("auctin")
        let (typo_hits, _) = hybrid_search_addons(&conn, "auctin", "", "", 0, 10);
        assert!(!typo_hits.is_empty());
        assert_eq!(typo_hits[0].id, 1001);

        // Pure metadata category + flavor filtering
        let (cat_hits, _) = hybrid_search_addons(&conn, "", "Combat", "retail", 0, 10);
        assert_eq!(cat_hits.len(), 1);
        assert_eq!(cat_hits[0].id, 1002);
    }

    #[test]
    fn parses_curseforge_mod_json_and_deduplicates_on_reupsert() {
        let raw = serde_json::json!({
            "id": 9942,
            "name": "Questie",
            "slug": "questie",
            "summary": "Standalone Classic QuestHelper",
            "downloadCount": 42000000,
            "authors": [{ "name": "AeroScripts" }],
            "categories": [{ "name": "Quests & Leveling" }],
            "logo": { "thumbnailUrl": "https://media.forgecdn.net/questie.png" },
            "links": { "websiteUrl": "https://www.curseforge.com/wow/addons/questie" },
            "dateModified": "2026-12-10T12:00:00Z",
            "latestFilesIndexes": [
                { "fileId": 88101, "filename": "Questie-v10.5.0.zip", "gameVersionTypeId": 67408 },
                { "fileId": 88102, "filename": "Questie-v10.5.0-tbc.zip", "gameVersionTypeId": 73713 }
            ]
        });
        let parsed = parse_cf_mod_to_mirror_input(&raw).unwrap();
        assert_eq!(parsed.mod_id, 9942);
        assert_eq!(parsed.author, "AeroScripts");
        assert_eq!(parsed.latest_file_id, Some(88101));
        assert_eq!(parsed.flavors, vec!["classic_era", "tbc_classic"]);

        let conn = Connection::open_in_memory().unwrap();
        init_addon_mirror_tables(&conn).unwrap();
        assert!(upsert_mirrored_addon(&conn, &parsed, 100).unwrap());
        assert!(!upsert_mirrored_addon(&conn, &parsed, 200).unwrap());
    }

    #[test]
    fn upstream_url_guard_enforces_https_in_production() {
        assert!(is_allowed_upstream_url(
            "https://edge.forgecdn.net/files/123/addon.zip",
            "https://api.curseforge.com"
        ));
        assert!(!is_allowed_upstream_url(
            "http://edge.forgecdn.net/files/123/addon.zip",
            "https://api.curseforge.com"
        ));
        assert!(is_allowed_upstream_url(
            "http://127.0.0.1:9999/addon.zip",
            "http://127.0.0.1:9999"
        ));
    }

    #[test]
    fn compacted_blob_storage_deduplicates_by_sha256_and_roundtrips() {
        let dir = std::env::temp_dir().join(format!("lf_blob_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let payload = b"PK\x03\x04fake-addon-zip-content-repeated-repeated-repeated-repeated".repeat(20);

        let (sha1, rel1, comp1, raw1) = store_compacted_addon_blob(&dir, &payload).unwrap();
        let (sha2, rel2, _, _) = store_compacted_addon_blob(&dir, &payload).unwrap();
        assert_eq!(sha1, sha2);
        assert_eq!(rel1, rel2);
        assert!(comp1 < raw1);

        let decoded = read_compacted_addon_blob(&dir, &rel1).unwrap();
        assert_eq!(decoded, payload);
        let _ = fs::remove_dir_all(&dir);
    }
}
