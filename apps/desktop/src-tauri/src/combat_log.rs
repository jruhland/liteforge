use crate::community::{effective_server_url, flavor_to_wire};
use crate::models::WowClient;
use crate::store::Store;
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use liteforge_combat_log as parser;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalCombatLogFile {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub modified_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalArchivedLogFile {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub modified_unix: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientLoggingStatus {
    pub logs_dir: String,
    pub archive_dir: String,
    pub advanced_logging_enabled: bool,
    pub files: Vec<LocalCombatLogFile>,
    pub archives: Vec<LocalArchivedLogFile>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPreviewOverview {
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
    pub has_raw_log: bool,
    pub raw_gz_bytes: u64,
    pub created_at: i64,
    pub participants: Vec<parser::ReportParticipantSummary>,
    pub fights: Vec<parser::FightSummaryCard>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalCombatLogPreview {
    pub source_path: String,
    pub overview: LocalPreviewOverview,
    pub fights: Vec<parser::FightDetailPayload>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn resolve_client_root(client: &WowClient) -> PathBuf {
    let p = Path::new(&client.path);
    if p.file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("addons"))
        .unwrap_or(false)
    {
        if let Some(root) = p.parent().and_then(|x| x.parent()) {
            return root.to_path_buf();
        }
    }
    if p.file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("interface"))
        .unwrap_or(false)
    {
        if let Some(root) = p.parent() {
            return root.to_path_buf();
        }
    }
    p.to_path_buf()
}

fn extract_report_code_from_filename(fname: &str) -> Option<String> {
    let stem = fname
        .strip_suffix(".txt.gz")
        .or_else(|| fname.strip_suffix(".log.gz"))
        .or_else(|| fname.strip_suffix(".gz"))?;
    let last_dash = stem.rfind('-')?;
    let tail = &stem[last_dash + 1..];
    if tail.len() >= 8
        && tail.starts_with("LF")
        && tail.chars().all(|c| c.is_ascii_alphanumeric())
    {
        Some(tail.to_string())
    } else {
        None
    }
}

fn clean_log_stem(path: &Path) -> String {
    let fname = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "WoWCombatLog".to_string());
    let stripped = fname
        .strip_suffix(".txt.gz")
        .or_else(|| fname.strip_suffix(".log.gz"))
        .or_else(|| fname.strip_suffix(".txt"))
        .or_else(|| fname.strip_suffix(".gz"))
        .unwrap_or(&fname);
    let safe: String = stripped
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    if safe.is_empty() {
        "WoWCombatLog".to_string()
    } else {
        safe
    }
}

fn is_inside_dir(candidate: &Path, dir: &Path) -> bool {
    let Ok(canon_dir) = fs::canonicalize(dir) else {
        return false;
    };
    let Ok(canon_cand) = fs::canonicalize(candidate) else {
        return false;
    };
    canon_cand.starts_with(&canon_dir)
}

pub fn inspect_client_combat_logs(client: &WowClient) -> ClientLoggingStatus {
    let root = resolve_client_root(client);
    let logs_dir = root.join("Logs");
    let archive_dir = logs_dir.join("LiteForgeArchive");
    let config_wtf = root.join("WTF").join("Config.wtf");

    let advanced_logging_enabled = fs::read_to_string(&config_wtf)
        .map(|txt| {
            txt.lines().any(|ln| {
                let low = ln.trim().to_ascii_lowercase();
                low.starts_with("set advancedcombatlogging") && low.contains("\"1\"")
            })
        })
        .unwrap_or(false);

    let mut files: Vec<LocalCombatLogFile> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();

    if let Ok(entries) = fs::read_dir(&logs_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy().to_string();
            let low = fname.to_ascii_lowercase();
            if !low.starts_with("wowcombatlog")
                || (!low.ends_with(".txt") && !low.ends_with(".txt.gz"))
            {
                continue;
            }
            let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !seen.insert(canon) {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if meta.len() == 0 {
                    continue;
                }
                let modified_unix = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                files.push(LocalCombatLogFile {
                    path: path.to_string_lossy().to_string(),
                    file_name: fname,
                    size_bytes: meta.len(),
                    modified_unix,
                });
            }
        }
    }

    files.sort_by(|a, b| b.modified_unix.cmp(&a.modified_unix));
    files.truncate(20);

    let mut archives: Vec<LocalArchivedLogFile> = Vec::new();
    if let Ok(entries) = fs::read_dir(&archive_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy().to_string();
            let low = fname.to_ascii_lowercase();
            if !low.ends_with(".gz") {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if meta.len() == 0 {
                    continue;
                }
                let modified_unix = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let report_code = extract_report_code_from_filename(&fname);
                archives.push(LocalArchivedLogFile {
                    path: path.to_string_lossy().to_string(),
                    file_name: fname,
                    size_bytes: meta.len(),
                    modified_unix,
                    report_code,
                });
            }
        }
    }
    archives.sort_by(|a, b| b.modified_unix.cmp(&a.modified_unix));
    archives.truncate(40);

    ClientLoggingStatus {
        logs_dir: logs_dir.to_string_lossy().to_string(),
        archive_dir: archive_dir.to_string_lossy().to_string(),
        advanced_logging_enabled,
        files,
        archives,
    }
}

pub fn enable_advanced_combat_logging(client: &WowClient) -> Result<bool, String> {
    let root = resolve_client_root(client);
    let wtf_dir = root.join("WTF");
    fs::create_dir_all(&wtf_dir).map_err(|e| format!("Failed creating WTF folder: {}", e))?;
    let config_wtf = wtf_dir.join("Config.wtf");

    let existing = fs::read_to_string(&config_wtf).unwrap_or_default();
    let mut found = false;
    let mut out_lines: Vec<String> = Vec::new();
    for line in existing.lines() {
        if line
            .trim()
            .to_ascii_lowercase()
            .starts_with("set advancedcombatlogging")
        {
            out_lines.push("SET advancedCombatLogging \"1\"".to_string());
            found = true;
        } else {
            out_lines.push(line.to_string());
        }
    }
    if !found {
        out_lines.push("SET advancedCombatLogging \"1\"".to_string());
    }
    let updated = out_lines.join("\n") + "\n";
    fs::write(&config_wtf, updated)
        .map_err(|e| format!("Failed updating {}: {}", config_wtf.display(), e))?;
    Ok(true)
}

pub fn archive_local_combat_log(
    client: &WowClient,
    log_path: &str,
    rotate_original: bool,
) -> Result<LocalArchivedLogFile, String> {
    let src_path = PathBuf::from(log_path);
    if !src_path.is_file() {
        return Err(format!("Combat log file not found: {}", log_path));
    }
    let src_meta =
        fs::metadata(&src_path).map_err(|e| format!("Failed reading log file metadata: {}", e))?;
    if src_meta.len() == 0 {
        return Err("Combat log file is empty (0 bytes).".to_string());
    }

    let root = resolve_client_root(client);
    let logs_dir = root.join("Logs");
    let archive_dir = logs_dir.join("LiteForgeArchive");
    fs::create_dir_all(&archive_dir)
        .map_err(|e| format!("Failed creating LiteForgeArchive directory: {}", e))?;

    if is_inside_dir(&src_path, &archive_dir) {
        let fname = src_path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        return Ok(LocalArchivedLogFile {
            path: src_path.to_string_lossy().to_string(),
            report_code: extract_report_code_from_filename(&fname),
            file_name: fname,
            size_bytes: src_meta.len(),
            modified_unix: now_unix_secs(),
        });
    }

    let ts = now_unix_secs();
    let stem = clean_log_stem(&src_path);
    let dest_fname = format!("{}-{}.txt.gz", stem, ts);
    let dest_path = archive_dir.join(&dest_fname);

    let is_already_gz = src_path
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".gz");
    if is_already_gz {
        fs::copy(&src_path, &dest_path)
            .map_err(|e| format!("Failed copying compressed log into archive: {}", e))?;
    } else {
        let src_file =
            File::open(&src_path).map_err(|e| format!("Failed opening combat log: {}", e))?;
        let mut reader = BufReader::with_capacity(128 * 1024, src_file);
        let dest_file =
            File::create(&dest_path).map_err(|e| format!("Failed creating archive file: {}", e))?;
        let mut enc = GzEncoder::new(dest_file, Compression::default());
        io::copy(&mut reader, &mut enc)
            .map_err(|e| format!("Failed compressing combat log: {}", e))?;
        enc.finish()
            .map_err(|e| format!("Failed finalizing compressed archive: {}", e))?;
    }

    let dest_meta = fs::metadata(&dest_path)
        .map_err(|e| format!("Failed inspecting created archive: {}", e))?;

    if rotate_original && is_inside_dir(&src_path, &logs_dir) {
        let _ = fs::remove_file(&src_path);
    }

    Ok(LocalArchivedLogFile {
        path: dest_path.to_string_lossy().to_string(),
        report_code: extract_report_code_from_filename(&dest_fname),
        file_name: dest_fname,
        size_bytes: dest_meta.len(),
        modified_unix: ts,
    })
}

pub fn delete_local_combat_log_file(client: &WowClient, file_path: &str) -> Result<bool, String> {
    let target = PathBuf::from(file_path);
    if !target.is_file() {
        return Err("Combat log file no longer exists on disk.".to_string());
    }
    let root = resolve_client_root(client);
    let logs_dir = root.join("Logs");
    if !is_inside_dir(&target, &logs_dir) {
        return Err(
            "Refusing to delete a file outside the WoW client's Logs directory.".to_string(),
        );
    }
    let low = target.to_string_lossy().to_ascii_lowercase();
    if !low.ends_with(".txt") && !low.ends_with(".gz") {
        return Err("Only .txt and .txt.gz combat log files can be deleted.".to_string());
    }
    fs::remove_file(&target).map_err(|e| format!("Failed deleting log file: {}", e))?;
    Ok(true)
}

/// Instant offline/local preview using the shared `liteforge-combat-log` crate without uploading to the server.
pub async fn preview_local_combat_log(
    client: &WowClient,
    log_path: &str,
    title: Option<&str>,
) -> Result<LocalCombatLogPreview, String> {
    let path = PathBuf::from(log_path);
    if !path.is_file() {
        return Err(format!("Combat log file not found: {}", log_path));
    }
    let file_size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let flavor = flavor_to_wire(client.flavor).to_string();
    let title_owned = title.map(String::from);
    let path_for_parse = path.clone();

    let parsed = tokio::task::spawn_blocking(move || -> Result<parser::ParsedCombatReport, String> {
        let file = File::open(&path_for_parse)
            .map_err(|e| format!("Failed opening combat log: {}", e))?;
        let is_gz = path_for_parse
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(".gz");
        if is_gz {
            let dec = GzDecoder::new(file);
            let reader = BufReader::with_capacity(128 * 1024, dec);
            parser::parse_combat_log_reader(reader, &flavor, "", title_owned.as_deref())
        } else {
            let reader = BufReader::with_capacity(128 * 1024, file);
            parser::parse_combat_log_reader(reader, &flavor, "", title_owned.as_deref())
        }
    })
    .await
    .map_err(|e| format!("Local combat log preview task failed: {}", e))??;

    let now = now_unix_secs() as i64;
    let fight_summaries: Vec<parser::FightSummaryCard> =
        parsed.fights.iter().map(|f| f.summary.clone()).collect();
    let overview = LocalPreviewOverview {
        code: "LOCAL".to_string(),
        title: parsed.title,
        zone_name: parsed.zone_name,
        flavor: parsed.flavor,
        realm: parsed.realm,
        author_name: "Local Preview".to_string(),
        author_user_id: None,
        started_at: if parsed.started_at_unix > 0 {
            parsed.started_at_unix
        } else {
            now
        },
        duration_ms: parsed.duration_ms,
        boss_kills: parsed.boss_kills,
        wipes: parsed.wipes,
        has_raw_log: true,
        raw_gz_bytes: file_size,
        created_at: now,
        participants: parsed.participants,
        fights: fight_summaries,
    };

    Ok(LocalCombatLogPreview {
        source_path: log_path.to_string(),
        overview,
        fights: parsed.fights,
    })
}

/// Streams raw CLEU events directly from a local `.txt` or `.txt.gz` file for Local Preview mode.
pub async fn query_local_combat_log_events(
    log_path: &str,
    start_line: Option<u64>,
    end_line: Option<u64>,
    event_type: String,
    actor: String,
    q: String,
    offset: usize,
    limit: usize,
) -> Result<parser::RawEventsPage, String> {
    let path = PathBuf::from(log_path);
    if !path.is_file() {
        return Err(format!("Local combat log file not found: {}", log_path));
    }
    tokio::task::spawn_blocking(move || -> Result<parser::RawEventsPage, String> {
        let file = File::open(&path).map_err(|e| format!("Failed opening local log: {}", e))?;
        let is_gz = path.to_string_lossy().to_ascii_lowercase().ends_with(".gz");
        if is_gz {
            let dec = GzDecoder::new(file);
            let reader = BufReader::with_capacity(64 * 1024, dec);
            Ok(parser::query_raw_log_events(
                reader,
                start_line,
                end_line,
                &event_type,
                &actor,
                &q,
                offset,
                limit,
            ))
        } else {
            let reader = BufReader::with_capacity(64 * 1024, file);
            Ok(parser::query_raw_log_events(
                reader,
                start_line,
                end_line,
                &event_type,
                &actor,
                &q,
                offset,
                limit,
            ))
        }
    })
    .await
    .map_err(|e| format!("Local raw events query failed: {}", e))?
}

pub async fn parse_and_upload_combat_log(
    http: &Client,
    store: &Store,
    client: &WowClient,
    log_path: &str,
    title: Option<&str>,
    visibility: Option<&str>,
    guild_id: Option<i64>,
    archive_after_upload: bool,
    report_code: Option<&str>,
    auto_merge: Option<bool>,
) -> Result<Value, String> {
    let auth_session = store
        .load_config()
        .auth_session
        .filter(|s| !s.token.trim().is_empty())
        .ok_or_else(|| {
            "Sign in with Battle.net first to upload combat logs. You can still preview or archive logs locally on disk."
                .to_string()
        })?;

    let path = PathBuf::from(log_path);
    if !path.is_file() {
        return Err(format!("Combat log file not found: {}", log_path));
    }

    let flavor = flavor_to_wire(client.flavor).to_string();
    let path_for_gz = path.clone();

    // Stream-compress raw WoWCombatLog*.txt into gzipped bytes (or read directly if already .gz)
    // so the Cloud Server receives and archives the full raw combat log (`raw.log.gz`) for Web viewing & Raw Events!
    let gz_bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let is_gz = path_for_gz
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(".gz");
        if is_gz {
            let bytes =
                fs::read(&path_for_gz).map_err(|e| format!("Failed reading .gz log: {}", e))?;
            if bytes.is_empty() {
                return Err("Selected .gz combat log archive is empty.".to_string());
            }
            Ok(bytes)
        } else {
            let file =
                File::open(&path_for_gz).map_err(|e| format!("Failed opening combat log: {}", e))?;
            let meta_len = file.metadata().map(|m| m.len()).unwrap_or(0);
            if meta_len == 0 {
                return Err("Selected WoWCombatLog.txt file is empty.".to_string());
            }
            let mut reader = BufReader::with_capacity(128 * 1024, file);
            let mut encoder = GzEncoder::new(
                Vec::with_capacity(((meta_len / 10) as usize).clamp(4096, 16 * 1024 * 1024)),
                Compression::default(),
            );
            io::copy(&mut reader, &mut encoder)
                .map_err(|e| format!("Failed compressing raw combat log: {}", e))?;
            encoder
                .finish()
                .map_err(|e| format!("Failed finalizing raw combat log compression: {}", e))
        }
    })
    .await
    .map_err(|e| format!("Raw combat log compression task failed: {}", e))??;

    let mut query_parts = vec![format!("flavor={}", url_encode_component(&flavor))];
    if let Some(t) = title.map(str::trim).filter(|s| !s.is_empty()) {
        query_parts.push(format!("title={}", url_encode_component(t)));
    }
    if let Some(vis) = visibility.map(str::trim).filter(|s| !s.is_empty()) {
        query_parts.push(format!("visibility={}", url_encode_component(vis)));
    }
    if let Some(gid) = guild_id {
        query_parts.push(format!("guildId={}", gid));
    }
    if let Some(rc) = report_code.map(str::trim).filter(|s| !s.is_empty()) {
        query_parts.push(format!("reportCode={}", url_encode_component(rc)));
    }
    if let Some(am) = auto_merge {
        query_parts.push(format!("autoMerge={}", if am { "true" } else { "false" }));
    }
    let url = format!(
        "{}/api/v1/logs/upload-raw?{}",
        effective_server_url(store),
        query_parts.join("&")
    );

    let gz_for_archive = if archive_after_upload {
        Some(gz_bytes.clone())
    } else {
        None
    };

    let req = http
        .post(&url)
        .header("Content-Type", "application/gzip")
        .header("Content-Encoding", "gzip")
        .bearer_auth(auth_session.token.trim())
        .body(gz_bytes);

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Failed uploading raw log to LiteForge Cloud: {}", e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        if let Ok(v) = resp.json::<Value>().await {
            if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
        }
        return Err(format!(
            "LiteForge Logs server returned HTTP {}",
            status.as_u16()
        ));
    }

    let mut out_val = resp
        .json::<Value>()
        .await
        .map_err(|e| format!("Invalid upload response JSON: {}", e))?;

    if let Some(archived_gz) = gz_for_archive {
        let root = resolve_client_root(client);
        let logs_dir = root.join("Logs");
        let archive_dir = logs_dir.join("LiteForgeArchive");
        if !is_inside_dir(&path, &archive_dir) {
            if fs::create_dir_all(&archive_dir).is_ok() {
                let code = out_val
                    .get("code")
                    .and_then(|v| v.as_str())
                    .unwrap_or("CLOUD");
                let stem = clean_log_stem(&path);
                let ts = now_unix_secs();
                let archive_fname = format!("{}-{}-{}.txt.gz", stem, ts, code);
                let archive_path = archive_dir.join(&archive_fname);
                let mut f_res = File::create(&archive_path);
                if let Ok(ref mut f) = f_res {
                    if f.write_all(&archived_gz).is_ok() {
                        let rotated = is_inside_dir(&path, &logs_dir)
                            && !path.to_string_lossy().to_ascii_lowercase().ends_with(".gz")
                            && fs::remove_file(&path).is_ok();
                        if let Some(obj) = out_val.as_object_mut() {
                            obj.insert(
                                "archivedLocalPath".to_string(),
                                Value::String(archive_path.to_string_lossy().to_string()),
                            );
                            obj.insert("rotatedActiveLog".to_string(), Value::Bool(rotated));
                        }
                    }
                }
            }
        }
    }

    Ok(out_val)
}

pub async fn fetch_logs_json(
    http: &Client,
    store: &Store,
    rel_path_and_query: &str,
) -> Result<Value, String> {
    let url = format!("{}{}", effective_server_url(store), rel_path_and_query);
    let cfg = store.load_config();
    let mut req = http.get(&url);
    if let Some(sess) = cfg.auth_session {
        if !sess.token.trim().is_empty() {
            req = req.bearer_auth(sess.token.trim());
        }
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Failed reaching LiteForge Logs server: {}", e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        if let Ok(v) = resp.json::<Value>().await {
            if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
        }
        return Err(format!("LiteForge Logs returned HTTP {}", status.as_u16()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid LiteForge Logs JSON: {}", e))
}

pub async fn authed_server_request(
    http: &Client,
    store: &Store,
    method: &str,
    rel_path_and_query: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let url = format!("{}{}", effective_server_url(store), rel_path_and_query);
    let cfg = store.load_config();
    let mut req = match method.trim().to_ascii_uppercase().as_str() {
        "POST" => http.post(&url),
        "DELETE" => http.delete(&url),
        "PUT" => http.put(&url),
        _ => http.get(&url),
    };
    if let Some(sess) = cfg.auth_session {
        if !sess.token.trim().is_empty() {
            req = req.bearer_auth(sess.token.trim());
        }
    }
    if let Some(b) = body {
        req = req.json(&b);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Failed reaching LiteForge server: {}", e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        if let Ok(v) = resp.json::<Value>().await {
            if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
        }
        return Err(format!("LiteForge server returned HTTP {}", status.as_u16()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid LiteForge server JSON: {}", e))
}

pub async fn delete_logs_report(
    http: &Client,
    store: &Store,
    code: &str,
) -> Result<Value, String> {
    let url = format!(
        "{}/api/v1/logs/reports/{}",
        effective_server_url(store),
        code.trim()
    );
    let cfg = store.load_config();
    let Some(sess) = cfg.auth_session else {
        return Err("Sign in with Battle.net first to delete your uploaded reports.".to_string());
    };
    let resp = http
        .delete(&url)
        .bearer_auth(sess.token.trim())
        .send()
        .await
        .map_err(|e| format!("Failed deleting report: {}", e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        if let Ok(v) = resp.json::<Value>().await {
            if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
        }
        return Err(format!("Delete failed (HTTP {})", status.as_u16()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid delete response: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::WowFlavor;

    #[test]
    fn archives_rotates_and_safely_deletes_local_combat_logs() {
        let tmp_root = std::env::temp_dir().join(format!(
            "lf_client_logs_test_{}",
            now_unix_secs() ^ (std::process::id() as u64)
        ));
        let addons_dir = tmp_root.join("Interface").join("AddOns");
        let logs_dir = tmp_root.join("Logs");
        fs::create_dir_all(&addons_dir).unwrap();
        fs::create_dir_all(&logs_dir).unwrap();

        let client = WowClient {
            id: "forever-test".to_string(),
            name: "WoW Forever".to_string(),
            flavor: WowFlavor::Forever,
            flavor_dir: "_forever_".to_string(),
            path: tmp_root.to_string_lossy().to_string(),
            addons_path: addons_dir.to_string_lossy().to_string(),
            manual: true,
        };

        let sample_log = r#"12/18 20:00:00.200  ZONE_CHANGE,616,"Hyjal Summit",0
12/18 20:00:01.000  ENCOUNTER_START,91001,"Rage Winterchill",9,20
12/18 20:00:02.100  SPELL_DAMAGE,Player-1-0001,"Thrall-Forever",0x511,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,17364,"Stormstrike",0x1,18500,0,1,0,0,0,1,0,0
12/18 20:00:31.000  ENCOUNTER_END,91001,"Rage Winterchill",9,20,1
"#;
        let active_log = logs_dir.join("WoWCombatLog.txt");
        fs::write(&active_log, sample_log).unwrap();

        let st_before = inspect_client_combat_logs(&client);
        assert_eq!(st_before.files.len(), 1);
        assert_eq!(st_before.archives.len(), 0);

        // Archive & rotate active WoWCombatLog.txt
        let archived =
            archive_local_combat_log(&client, &active_log.to_string_lossy(), true).unwrap();
        assert!(archived.file_name.ends_with(".txt.gz"));
        assert!(!active_log.exists(), "active WoWCombatLog.txt rotated out");

        let st_after = inspect_client_combat_logs(&client);
        assert_eq!(st_after.files.len(), 0);
        assert_eq!(st_after.archives.len(), 1);

        // Verify archived .txt.gz streams cleanly through shared combat_log_parser
        let gz_file = File::open(&archived.path).unwrap();
        let parsed = parser::parse_combat_log_reader(
            BufReader::new(GzDecoder::new(gz_file)),
            "forever",
            "",
            None,
        )
        .unwrap();
        assert_eq!(parsed.boss_kills, 1);

        // Refuses deleting files outside Logs/
        let outside_file = tmp_root.join("outside.txt");
        fs::write(&outside_file, "nope").unwrap();
        assert!(delete_local_combat_log_file(&client, &outside_file.to_string_lossy()).is_err());

        // Allows deleting inside Logs/LiteForgeArchive
        assert!(delete_local_combat_log_file(&client, &archived.path).unwrap());
        assert_eq!(inspect_client_combat_logs(&client).archives.len(), 0);

        let _ = fs::remove_dir_all(&tmp_root);
    }
}
