use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio_postgres::Client;

use crate::{pg, sanitize_part, AppState};

// ============================================================================
// LiteForge Self-Hosted Addon Mirror, Blob Storage & Hybrid Search Index
// - Postgres TSVECTOR GIN full-text search (`addon_index.search_tsv`)
// - 128-dim L2-normalized char-trigram + token-hash vector similarity
// - SHA-256 deduplicated gzip blob storage (`{data_dir}/addon_blobs/xx/sha.bin.gz`)
// - Read-through server-side proxy from trusted upstream (CurseForge API)
// - Drop-in CurseForge-compatible API surface (`/api/v1/cf/*`)
// ============================================================================

use liteforge_addon_client::{
    encode_query_component as urlencoding_simple, is_allowed_upstream_url,
    parse_cf_mod_to_normalized as parse_cf_mod_to_mirror_input,
    resolve_cf_upstream_base as cf_api_base, CfCompatAuthor, CfCompatCategory, CfCompatFileIndex,
    CfCompatLinks, CfCompatLogo, CfCompatMod, CfCompatPagination,
    NormalizedAddonMeta as MirrorAddonInput, WOW_CF_GAME_ID,
};

const EMBED_DIM: usize = 128;
const MAX_MIRRORED_BLOB_BYTES: usize = 100 * 1024 * 1024; // 100 MiB safety ceiling

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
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

async fn upsert_cf_mod_list(client: &Client, items: &[serde_json::Value]) -> usize {
    let now = now_unix_secs();
    let mut updated = 0usize;
    for item in items {
        if let Some(input) = parse_cf_mod_to_mirror_input(item) {
            if matches!(upsert_mirrored_addon(client, &input, now).await, Ok(true)) {
                updated += 1;
            }
        }
    }
    updated
}

async fn query_local_cf_mod(client: &Client, mod_id: i64) -> Option<CfCompatMod> {
    let row = client
        .query_opt(
            "SELECT mod_id, provider, slug, name, author, summary, categories::TEXT,
                    download_count, thumbnail_url, website_url, latest_version,
                    latest_file_id, last_updated
             FROM addon_index WHERE mod_id = $1",
            &[&mod_id],
        )
        .await
        .ok()
        .flatten()?;
    Some(to_cf_compat_mod(
        row.get(0),
        row.get(1),
        row.get(2),
        row.get(3),
        row.get(4),
        row.get(5),
        row.get(6),
        row.get(7),
        row.get(8),
        row.get(9),
        row.get(10),
        row.get(11),
        row.get(12),
        1.0,
    ))
}

/// Strip dangerous tags, inline event handlers, and javascript: URIs from upstream HTML descriptions.
pub fn sanitize_project_html(raw: &str) -> String {
    let mut s = raw.to_string();
    for tag in ["script", "iframe", "object", "embed", "style", "form"] {
        loop {
            let low = s.to_ascii_lowercase();
            let open = format!("<{tag}");
            let close = format!("</{tag}>");
            let Some(start) = low.find(&open) else {
                break;
            };
            if let Some(end_rel) = low[start..].find(&close) {
                s.replace_range(start..start + end_rel + close.len(), "");
            } else if let Some(gt_rel) = low[start..].find('>') {
                s.replace_range(start..start + gt_rel + 1, "");
            } else {
                s.truncate(start);
                break;
            }
        }
    }
    s.replace("javascript:", "")
        .replace("JAVASCRIPT:", "")
        .replace("onerror=", "data-blocked-onerror=")
        .replace("onload=", "data-blocked-onload=")
        .replace("onclick=", "data-blocked-onclick=")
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

/// Extracted search intent from a natural-language addon query (e.g. "improve my bags").
#[derive(Debug, Clone, Default)]
pub struct AddonSearchIntent {
    /// Short core keyword suitable for upstream keyword APIs (e.g. "bags").
    pub upstream_keyword: String,
    /// Expanded query string combining core tokens + domain synonyms for FTS/vector scoring.
    pub expanded_query: String,
    /// Inferred category slug when a user asks in plain English (e.g. "bags", "bars", "boss").
    pub inferred_category: Option<&'static str>,
}

const STOP_WORDS: &[&str] = &[
    "a", "an", "and", "addon", "addons", "app", "best", "better", "can", "clean",
    "do", "find", "fix", "for", "get", "good", "help", "how", "i", "im", "improve",
    "in", "is", "it", "like", "looking", "make", "me", "mod", "mods", "my", "need",
    "of", "on", "or", "organize", "recommend", "replace", "search", "show", "some",
    "something", "that", "the", "to", "track", "want", "what", "whatnot", "with",
    "wow", "you", "your",
];

const INTENT_RULES: &[(&[&str], &str, &str)] = &[
    (&["bag", "bags", "inventory", "backpack", "bank", "slot", "slots", "junk", "vendor", "sell", "clutter"], "bags", "bag bags inventory bank sort"),
    (&["bar", "bars", "actionbar", "hotkey", "hotkeys", "keybind", "keybinds", "cooldown", "cooldowns", "button", "buttons"], "bars", "action bar keybind cooldown"),
    (&["boss", "bosses", "bossmod", "timer", "timers", "pull", "mechanics", "raid", "alert", "alerts", "warning", "warnings"], "boss", "boss raid timer encounter dbm bigwigs"),
    (&["quest", "quests", "level", "leveling", "xp", "route", "turnin", "arrow"], "quests", "quest leveling guide helper"),
    (&["frame", "frames", "unitframe", "nameplate", "nameplates", "castbar", "healthbar", "threat", "target"], "frames", "unit frame nameplate castbar threat"),
    (&["auction", "ah", "gold", "economy", "price", "prices", "market", "gather", "herb", "herbs", "mining", "mine", "fishing", "map", "minimap", "node", "nodes"], "map", "auction economy map gather"),
    (&["damage", "dps", "hps", "meter", "meters", "parse", "buff", "buffs", "debuff", "debuffs", "weakaura", "weakauras", "combat"], "combat", "combat damage meter buff debuff"),
    (&["ui", "interface", "skin", "layout", "error", "errors", "lua", "bug", "bugs"], "ui", "ui interface skin error lua"),
];

/// Parses conversational addon queries into a compact upstream keyword, expanded vector query,
/// and inferred category slug.
pub fn extract_addon_intent(raw_query: &str) -> AddonSearchIntent {
    let lower = raw_query.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return AddonSearchIntent::default();
    }
    let raw_tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 2)
        .collect();
    let core_tokens: Vec<&str> = raw_tokens
        .iter()
        .copied()
        .filter(|t| !STOP_WORDS.contains(t))
        .collect();

    let mut inferred_category: Option<&'static str> = None;
    let mut expanded_parts: Vec<String> = core_tokens.iter().map(|t| (*t).to_string()).collect();

    for (triggers, cat, synonyms) in INTENT_RULES {
        if raw_tokens.iter().any(|tok| triggers.contains(tok)) {
            if inferred_category.is_none() {
                inferred_category = Some(*cat);
            }
            for syn in synonyms.split_whitespace() {
                if !expanded_parts.iter().any(|p| p == syn) {
                    expanded_parts.push(syn.to_string());
                }
            }
        }
    }

    let upstream_keyword = if !core_tokens.is_empty() {
        core_tokens.join(" ")
    } else {
        lower.clone()
    };
    let expanded_query = if !expanded_parts.is_empty() {
        expanded_parts.join(" ")
    } else {
        lower
    };

    AddonSearchIntent {
        upstream_keyword,
        expanded_query,
        inferred_category,
    }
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

/// Upsert mirrored addon metadata ONLY when its deterministic `content_hash` changed.
/// Returns `Ok(true)` if written/updated, or `Ok(false)` if unchanged (no embedding recompute).
pub async fn upsert_mirrored_addon(
    client: &Client,
    input: &MirrorAddonInput,
    now: i64,
) -> Result<bool, String> {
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

    let existing_hash = crate::db::addon_mirror_repo::get_content_hash(client, input.mod_id).await;
    if existing_hash.as_deref() == Some(content_hash.as_str()) {
        return Ok(false);
    }

    let embed_text = format!(
        "{} {} {} {} {}",
        input.name, input.author, input.summary, cats_text, input.slug
    );
    let embedding = compute_text_embedding(&embed_text);
    let embedding_json = serde_json::to_string(&embedding).unwrap_or_else(|_| "[]".into());
    let dl_count = input.download_count.max(0);

    client
        .execute(
            "INSERT INTO addon_index (
                mod_id, provider, external_id, slug, name, author, summary,
                categories, flavors, download_count, thumbnail_url,
                website_url, latest_version, latest_file_id, last_updated,
                embedding, content_hash, mirrored_at
             ) VALUES (
                $1, $2, $3, $4, $5, $6, $7,
                $8::text::jsonb, $9::text::jsonb, $10, $11,
                $12, $13, $14, $15,
                $16::text::jsonb, $17, $18
             )
             ON CONFLICT (mod_id) DO UPDATE SET
                provider = EXCLUDED.provider,
                external_id = CASE WHEN EXCLUDED.external_id <> '' THEN EXCLUDED.external_id ELSE addon_index.external_id END,
                slug = CASE WHEN EXCLUDED.slug <> '' THEN EXCLUDED.slug ELSE addon_index.slug END,
                name = EXCLUDED.name,
                author = CASE WHEN EXCLUDED.author <> '' THEN EXCLUDED.author ELSE addon_index.author END,
                summary = CASE WHEN EXCLUDED.summary <> '' THEN EXCLUDED.summary ELSE addon_index.summary END,
                categories = EXCLUDED.categories,
                flavors = EXCLUDED.flavors,
                download_count = GREATEST(addon_index.download_count, EXCLUDED.download_count),
                thumbnail_url = COALESCE(EXCLUDED.thumbnail_url, addon_index.thumbnail_url),
                website_url = COALESCE(EXCLUDED.website_url, addon_index.website_url),
                latest_version = COALESCE(EXCLUDED.latest_version, addon_index.latest_version),
                latest_file_id = COALESCE(EXCLUDED.latest_file_id, addon_index.latest_file_id),
                last_updated = COALESCE(EXCLUDED.last_updated, addon_index.last_updated),
                embedding = EXCLUDED.embedding,
                content_hash = EXCLUDED.content_hash,
                mirrored_at = EXCLUDED.mirrored_at",
            &[
                &input.mod_id,
                &input.provider,
                &input.external_id,
                &input.slug,
                &input.name,
                &input.author,
                &input.summary,
                &cats_json,
                &flavors_json,
                &dl_count,
                &input.thumbnail_url,
                &input.website_url,
                &input.latest_version,
                &input.latest_file_id,
                &input.last_updated,
                &embedding_json,
                &content_hash,
                &now,
            ],
        )
        .await
        .map_err(|e| pg::fmt_pg_err(&e))?;

    Ok(true)
}

// ============================================================================
// CurseForge-Compatible Response Types (re-exported from `liteforge-addon-client`)
// ============================================================================

#[allow(clippy::too_many_arguments)]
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

/// Hybrid Postgres TSVECTOR GIN + Vector Cosine + Metadata search over `addon_index`.
pub async fn hybrid_search_addons(
    query: &str,
    category: &str,
    flavor: &str,
    index: usize,
    page_size: usize,
) -> (Vec<CfCompatMod>, usize) {
    let Some(client) = pg::get_client().await else {
        return (vec![], 0);
    };
    hybrid_search_addons_with_client(&client, query, category, flavor, index, page_size).await
}

async fn hybrid_search_addons_with_client(
    client: &Client,
    query: &str,
    category: &str,
    flavor: &str,
    index: usize,
    page_size: usize,
) -> (Vec<CfCompatMod>, usize) {
    let q_trim = query.trim();
    let cat_lower = category.trim().to_ascii_lowercase();
    let fl_lower = flavor.trim().to_ascii_lowercase();

    // 1. Collect Postgres TSVECTOR GIN FTS matches if a search query is present
    let mut fts_scores: HashMap<i64, f32> = HashMap::new();
    if !q_trim.is_empty() {
        let ts_query = q_trim
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(|t| format!("{}:*", t))
            .collect::<Vec<_>>()
            .join(" | ");
        if !ts_query.is_empty() {
            if let Ok(rows) = client
                .query(
                    "SELECT mod_id, ts_rank(search_tsv, to_tsquery('english', $1))::DOUBLE PRECISION AS rnk
                     FROM addon_index
                     WHERE search_tsv @@ to_tsquery('english', $1)
                     ORDER BY rnk DESC
                     LIMIT 200",
                    &[&ts_query],
                )
                .await
            {
                for r in rows {
                    let mid: i64 = r.get(0);
                    let rnk: f64 = r.get(1);
                    let norm = (rnk.max(0.0) as f32 / (0.25 + rnk.max(0.0) as f32)).clamp(0.15, 1.0);
                    fts_scores.insert(mid, norm);
                }
            }
        }
    }

    let q_vec = if !q_trim.is_empty() {
        Some(compute_text_embedding(q_trim))
    } else {
        None
    };

    // 2. Pull candidate metadata rows and score with TSVECTOR + Vector Cosine + Popularity
    let mut candidate_rows = match client
        .query(
            "SELECT mod_id, provider, slug, name, author, summary, categories::TEXT,
                    flavors::TEXT, download_count, thumbnail_url, website_url,
                    latest_version, latest_file_id, last_updated, embedding::TEXT
             FROM addon_index
             ORDER BY download_count DESC
             LIMIT 500",
            &[],
        )
        .await
    {
        Ok(r) => r,
        Err(_) => return (vec![], 0),
    };

    // Include any FTS-matched rows not already in the top 500 by downloads
    if !fts_scores.is_empty() {
        let seen_ids: HashSet<i64> = candidate_rows.iter().map(|r| r.get::<_, i64>(0)).collect();
        let missing_fts: Vec<i64> = fts_scores
            .keys()
            .copied()
            .filter(|id| !seen_ids.contains(id))
            .collect();
        if !missing_fts.is_empty() {
            if let Ok(extra) = client
                .query(
                    "SELECT mod_id, provider, slug, name, author, summary, categories::TEXT,
                            flavors::TEXT, download_count, thumbnail_url, website_url,
                            latest_version, latest_file_id, last_updated, embedding::TEXT
                     FROM addon_index
                     WHERE mod_id = ANY($1)",
                    &[&missing_fts],
                )
                .await
            {
                candidate_rows.extend(extra);
            }
        }
    }

    let mut scored: Vec<(f32, CfCompatMod)> = Vec::new();
    for r in candidate_rows {
        let mod_id: i64 = r.get(0);
        let provider: String = r.get(1);
        let slug: String = r.get(2);
        let name: String = r.get(3);
        let author: String = r.get(4);
        let summary: String = r.get(5);
        let cats_json: String = r.get(6);
        let flavors_json: String = r.get(7);
        let dl: i64 = r.get(8);
        let thumb: Option<String> = r.get(9);
        let web: Option<String> = r.get(10);
        let latest_ver: Option<String> = r.get(11);
        let latest_fid: Option<i64> = r.get(12);
        let last_upd: Option<String> = r.get(13);
        let embed_json: String = r.get(14);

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
    let (mut data, mut total) =
        hybrid_search_addons(&q.search_filter, &q.category, &q.flavor, idx, ps).await;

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
                    if let Some(client) = pg::get_client().await {
                        let _ = upsert_cf_mod_list(&client, arr).await;
                        let refreshed = hybrid_search_addons_with_client(
                            &client,
                            &q.search_filter,
                            &q.category,
                            &q.flavor,
                            idx,
                            ps,
                        )
                        .await;
                        data = refreshed.0;
                        total = refreshed.1;
                    }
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

/// GET `/api/v1/cf/mods/{mod_id}/project` — Serves the mirrored addon project page from Postgres.
/// On cache miss (mod missing or description empty), pulls full metadata, HTML description & screenshots
/// from CurseForge via server-side read-through proxy, sanitizes HTML, persists in `addon_index`, and returns it.
pub async fn cf_compat_get_project_page(
    State(state): State<Arc<AppState>>,
    AxumPath(mod_id): AxumPath<i64>,
) -> Response {
    let (mut local_mod, mut desc_html, mut shots_json) = if let Some(client) = pg::get_client().await
    {
        let m = query_local_cf_mod(&client, mod_id).await;
        let extra: (String, String) = client
            .query_opt(
                "SELECT description_html, screenshots::TEXT FROM addon_index WHERE mod_id = $1",
                &[&mod_id],
            )
            .await
            .ok()
            .flatten()
            .map(|r| (r.get(0), r.get(1)))
            .unwrap_or_else(|| (String::new(), "[]".to_string()));
        (m, extra.0, extra.1)
    } else {
        (None, String::new(), "[]".to_string())
    };

    // Read-through proxy whenever mod metadata OR description HTML hasn't been mirrored yet
    if local_mod.is_none() || desc_html.trim().is_empty() {
        if let Some(api_key) = crate::addon_catalog::resolve_cf_api_key(&state.http).await {
            let api_base = cf_api_base();
            // 1. Fetch full mod metadata + screenshots
            let mod_url = format!("{}/v1/mods/{}", api_base, mod_id);
            if let Ok(json) = cf_proxy_fetch_json(&state.http, &api_key, &mod_url).await {
                if let Some(data_val) = json.get("data") {
                    if let Some(input) = parse_cf_mod_to_mirror_input(data_val) {
                        let shots: Vec<serde_json::Value> = data_val
                            .get("screenshots")
                            .and_then(|v| v.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .take(12)
                                    .map(|sc| {
                                        serde_json::json!({
                                            "title": sc.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                                            "url": sc.get("url").and_then(|v| v.as_str()).unwrap_or(""),
                                            "thumbnailUrl": sc.get("thumbnailUrl").and_then(|v| v.as_str()).unwrap_or(""),
                                        })
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        shots_json = serde_json::to_string(&shots).unwrap_or_else(|_| "[]".into());
                        let now = now_unix_secs();
                        if let Some(client) = pg::get_client().await {
                            let _ = upsert_mirrored_addon(&client, &input, now).await;
                            let _ = client
                                .execute(
                                    "UPDATE addon_index SET screenshots = $2::text::jsonb WHERE mod_id = $1",
                                    &[&mod_id, &shots_json],
                                )
                                .await;
                            local_mod = query_local_cf_mod(&client, mod_id).await;
                        }
                    }
                }
            }

            // 2. Fetch full project page HTML description
            let desc_url = format!("{}/v1/mods/{}/description", api_base, mod_id);
            if let Ok(desc_json) = cf_proxy_fetch_json(&state.http, &api_key, &desc_url).await {
                if let Some(raw_html) = desc_json.get("data").and_then(|v| v.as_str()) {
                    let clean_html = sanitize_project_html(raw_html);
                    desc_html = clean_html;
                    if let Some(client) = pg::get_client().await {
                        let _ = client
                            .execute(
                                "UPDATE addon_index SET description_html = $2 WHERE mod_id = $1",
                                &[&mod_id, &desc_html],
                            )
                            .await;
                    }
                }
            }
        }
    }

    let Some(m) = local_mod else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Addon project page not mirrored yet." })),
        )
            .into_response();
    };

    let files: Vec<serde_json::Value> = if let Some(client) = pg::get_client().await {
        client
            .query(
                "SELECT file_id, display_name, file_name, file_date, blob_rel_path
                 FROM addon_files
                 WHERE mod_id = $1
                 ORDER BY file_id DESC
                 LIMIT 10",
                &[&mod_id],
            )
            .await
            .map(|rows| {
                rows.into_iter()
                    .map(|r| {
                        let rel: String = r.get(4);
                        serde_json::json!({
                            "fileId": r.get::<_, i64>(0),
                            "displayName": r.get::<_, String>(1),
                            "fileName": r.get::<_, String>(2),
                            "fileDate": r.get::<_, String>(3),
                            "mirrored": !rel.is_empty(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let screenshots: serde_json::Value =
        serde_json::from_str(&shots_json).unwrap_or_else(|_| serde_json::json!([]));

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "mod": m,
            "descriptionHtml": desc_html,
            "screenshots": screenshots,
            "files": files,
        })),
    )
        .into_response()
}

pub async fn cf_compat_get_mod(
    State(state): State<Arc<AppState>>,
    AxumPath(mod_id): AxumPath<i64>,
) -> Response {
    let row = if let Some(client) = pg::get_client().await {
        query_local_cf_mod(&client, mod_id).await
    } else {
        None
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
                    if let Some(client) = pg::get_client().await {
                        let _ = upsert_mirrored_addon(&client, &input, now).await;
                        if let Some(m) = query_local_cf_mod(&client, mod_id).await {
                            return (StatusCode::OK, Json(serde_json::json!({ "data": m })))
                                .into_response();
                        }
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
    let (mut out, missing) = if let Some(client) = pg::get_client().await {
        let mut found = Vec::new();
        let mut miss = Vec::new();
        for mid in &requested {
            match query_local_cf_mod(&client, *mid).await {
                Some(m) => found.push(m),
                None => miss.push(*mid),
            }
        }
        (found, miss)
    } else {
        (Vec::new(), requested)
    };

    if !missing.is_empty() {
        if let Some(api_key) = crate::addon_catalog::resolve_cf_api_key(&state.http).await {
            let url = format!("{}/v1/mods", cf_api_base());
            let body = serde_json::json!({ "modIds": missing });
            if let Ok(json) = cf_proxy_post_json(&state.http, &api_key, &url, &body).await {
                if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
                    if let Some(client) = pg::get_client().await {
                        let _ = upsert_cf_mod_list(&client, arr).await;
                        for mid in missing {
                            if let Some(m) = query_local_cf_mod(&client, mid).await {
                                out.push(m);
                            }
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
    let (mut exact, matched_fps) = if let Some(client) = pg::get_client().await {
        let mut exact = Vec::new();
        let mut matched_fps = HashSet::new();
        if let Ok(rows) = client
            .query(
                "SELECT file_id, mod_id, display_name, file_name, fingerprints::TEXT
                 FROM addon_files
                 ORDER BY file_id DESC
                 LIMIT 2000",
                &[],
            )
            .await
        {
            for r in rows {
                let fid: i64 = r.get(0);
                let mid: i64 = r.get(1);
                let dname: String = r.get(2);
                let fname: String = r.get(3);
                let fp_json: String = r.get(4);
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
        (exact, matched_fps)
    } else {
        (Vec::new(), HashSet::new())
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
                    let client_opt = pg::get_client().await;
                    for m in matches {
                        if let Some(ref client) = client_opt {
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
                                                    modu.get("fingerprint")
                                                        .and_then(|v| v.as_u64())
                                                        .map(|x| x as u32)
                                                })
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    let fp_json =
                                        serde_json::to_string(&fps).unwrap_or_else(|_| "[]".into());
                                    let _ = client
                                        .execute(
                                            "INSERT INTO addon_files (
                                                file_id, mod_id, display_name, file_name,
                                                file_date, sha256, fingerprints, mirrored_at
                                             ) VALUES ($1, $2, $3, $4, $5, '', $6::text::jsonb, $7)
                                             ON CONFLICT (file_id) DO NOTHING",
                                            &[&fid, &mid, &dname, &fname, &fdate, &fp_json, &now],
                                        )
                                        .await;
                                }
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
    let row = if let Some(client) = pg::get_client().await {
        crate::db::addon_mirror_repo::find_file_blob(&client, mod_id, file_id).await
    } else {
        None
    };
    let data_dir = state
        .backups_dir
        .parent()
        .unwrap_or(&state.backups_dir)
        .to_path_buf();

    if let Some((sha, fname, rel)) = row {
        if !rel.is_empty() {
            let cached_raw = match read_compacted_addon_blob(&data_dir, &rel) {
                Ok(raw) => Some(raw),
                Err(_) => {
                    if let Some(gz_bytes) = crate::object_store::get_object(&state.http, &rel).await
                    {
                        let full = data_dir.join(&rel);
                        if let Some(parent) = full.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let _ = std::fs::write(&full, &gz_bytes);
                        let mut dec = GzDecoder::new(&gz_bytes[..]);
                        let mut raw = Vec::new();
                        if dec.read_to_end(&mut raw).is_ok() {
                            Some(raw)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
            };
            if let Some(raw) = cached_raw {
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
    let dl_meta_url = format!(
        "{}/v1/mods/{}/files/{}/download-url",
        api_base, mod_id, file_id
    );
    let Ok(dl_json) = cf_proxy_fetch_json(&state.http, &api_key, &dl_meta_url).await else {
        return (
            StatusCode::BAD_GATEWAY,
            "Failed resolving upstream download URL.",
        )
            .into_response();
    };
    let Some(dl_url) = dl_json.get("data").and_then(|v| v.as_str()) else {
        return (
            StatusCode::NOT_FOUND,
            "Upstream did not return a download URL.",
        )
            .into_response();
    };
    if !is_allowed_upstream_url(dl_url, &api_base) {
        return (
            StatusCode::BAD_GATEWAY,
            "Upstream download URL rejected (HTTPS required).",
        )
            .into_response();
    }

    let Ok(resp) = state
        .http
        .get(dl_url)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
    else {
        return (
            StatusCode::BAD_GATEWAY,
            "Failed fetching upstream addon archive.",
        )
            .into_response();
    };
    if !resp.status().is_success() {
        return (
            StatusCode::BAD_GATEWAY,
            "Upstream returned non-success status.",
        )
            .into_response();
    }
    if let Some(cl) = resp.content_length() {
        if cl as usize > MAX_MIRRORED_BLOB_BYTES {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                "Upstream addon archive exceeds size limit.",
            )
                .into_response();
        }
    }
    let Ok(bytes) = resp.bytes().await else {
        return (
            StatusCode::BAD_GATEWAY,
            "Failed reading upstream addon bytes.",
        )
            .into_response();
    };
    if bytes.len() > MAX_MIRRORED_BLOB_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            "Upstream addon archive exceeds size limit.",
        )
            .into_response();
    }

    let fname = dl_url
        .rsplit('/')
        .next()
        .and_then(|s| s.split('?').next())
        .filter(|s| !s.is_empty())
        .unwrap_or("addon.zip")
        .to_string();

    let Ok((sha, rel, comp_len, raw_len)) = store_compacted_addon_blob(&data_dir, &bytes) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed storing mirrored blob.",
        )
            .into_response();
    };
    if let Ok(gz_bytes) = std::fs::read(data_dir.join(&rel)) {
        crate::object_store::spawn_put_object(
            state.http.clone(),
            rel.clone(),
            "application/gzip",
            gz_bytes,
        );
    }

    let now = now_unix_secs();
    let comp_i64 = comp_len as i64;
    let raw_i64 = raw_len as i64;
    if let Some(client) = pg::get_client().await {
        let _ = client
            .execute(
                "INSERT INTO addon_files (
                    file_id, mod_id, display_name, file_name, sha256,
                    byte_size, raw_size, blob_rel_path, mirrored_at
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                 ON CONFLICT (file_id) DO UPDATE SET
                    sha256 = EXCLUDED.sha256,
                    byte_size = EXCLUDED.byte_size,
                    raw_size = EXCLUDED.raw_size,
                    blob_rel_path = EXCLUDED.blob_rel_path,
                    mirrored_at = EXCLUDED.mirrored_at",
                &[
                    &file_id,
                    &mod_id,
                    &fname,
                    &fname,
                    &sha,
                    &comp_i64,
                    &raw_i64,
                    &rel,
                    &now,
                ],
            )
            .await;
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
    fn parses_curseforge_mod_json() {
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
    }

    #[test]
    fn embeddings_and_intent_extraction_work_purely() {
        let v_auct = compute_text_embedding("Auctionator auction house scanner");
        let v_typo = compute_text_embedding("auctin");
        let v_dps = compute_text_embedding("Details damage meter combat");
        assert!(cosine_similarity(&v_auct, &v_typo) > cosine_similarity(&v_dps, &v_typo));

        let intent = extract_addon_intent("improve my bags");
        assert_eq!(intent.inferred_category, Some("bags"));
        assert!(intent.expanded_query.contains("inventory"));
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
        let payload =
            b"PK\x03\x04fake-addon-zip-content-repeated-repeated-repeated-repeated".repeat(20);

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
