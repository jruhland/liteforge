use axum::{
    body::Bytes,
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use crate::{now_secs, packs_auth, sanitize_part, security, AppState};

pub const MAX_CLOUD_BACKUPS_PER_FLAVOR: usize = 15;
pub const MAX_CLOUD_BACKUPS_PER_USER: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudWtfBackupSummary {
    pub id: String,
    pub flavor: String,
    pub flavor_dir: String,
    pub client_name: String,
    pub label: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub machine_name: String,
    pub machine_os: String,
    pub machine_arch: String,
    pub machine_id: String,
    pub app_version: String,
    pub original_ts: i64,
    pub uploaded_at: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deduplicated: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListCloudBackupsQuery {
    #[serde(default)]
    pub flavor: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadCloudBackupQuery {
    pub flavor: String,
    #[serde(default)]
    pub flavor_dir: String,
    #[serde(default)]
    pub client_name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub original_ts: Option<i64>,
    #[serde(default)]
    pub machine_name: String,
    #[serde(default)]
    pub machine_os: String,
    #[serde(default)]
    pub machine_arch: String,
    #[serde(default)]
    pub machine_id: String,
    #[serde(default)]
    pub app_version: String,
}

pub fn init_wtf_backups_tables(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS cloud_wtf_backups (
            id               TEXT PRIMARY KEY,
            owner_user_id    INTEGER NOT NULL,
            flavor           TEXT NOT NULL,
            flavor_dir       TEXT NOT NULL DEFAULT '',
            client_name      TEXT NOT NULL DEFAULT '',
            label            TEXT NOT NULL DEFAULT 'snapshot',
            sha256           TEXT NOT NULL,
            size_bytes       INTEGER NOT NULL,
            file_rel_path    TEXT NOT NULL,
            machine_name     TEXT NOT NULL DEFAULT '',
            machine_os       TEXT NOT NULL DEFAULT '',
            machine_arch     TEXT NOT NULL DEFAULT '',
            machine_id       TEXT NOT NULL DEFAULT '',
            app_version      TEXT NOT NULL DEFAULT '',
            original_ts      INTEGER NOT NULL,
            uploaded_at      INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_cloud_wtf_owner
            ON cloud_wtf_backups (owner_user_id, flavor, original_ts DESC, uploaded_at DESC);
        CREATE INDEX IF NOT EXISTS idx_cloud_wtf_dedupe
            ON cloud_wtf_backups (owner_user_id, flavor, sha256);
        ",
    )?;
    Ok(())
}

fn generate_backup_id() -> String {
    const ALPHABET: &[u8] = b"23456789abcdefghijkmnopqrstuvwxyz";
    let mut raw = [0u8; 14];
    getrandom::getrandom(&mut raw).expect("OS CSPRNG unavailable");
    let mut out = String::with_capacity(18);
    out.push_str("wtf_");
    for b in raw {
        out.push(ALPHABET[(b as usize) % ALPHABET.len()] as char);
    }
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn clean_display_field(raw: &str, max_chars: usize, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(max_chars)
        .collect();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

pub fn is_valid_zip_archive(bytes: &[u8]) -> bool {
    if bytes.len() < 22 || bytes.len() > security::CLOUD_WTF_BACKUP_BODY_LIMIT {
        return false;
    }
    // Standard ZIP local file header (`PK\x03\x04`) or empty ZIP end-of-central-directory (`PK\x05\x06`)
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06")
}

fn row_to_summary(r: &rusqlite::Row<'_>) -> rusqlite::Result<CloudWtfBackupSummary> {
    Ok(CloudWtfBackupSummary {
        id: r.get(0)?,
        flavor: r.get(1)?,
        flavor_dir: r.get(2)?,
        client_name: r.get(3)?,
        label: r.get(4)?,
        sha256: r.get(5)?,
        size_bytes: r.get::<_, i64>(6)?.max(0) as u64,
        machine_name: r.get(7)?,
        machine_os: r.get(8)?,
        machine_arch: r.get(9)?,
        machine_id: r.get(10)?,
        app_version: r.get(11)?,
        original_ts: r.get(12)?,
        uploaded_at: r.get(13)?,
        deduplicated: false,
    })
}

pub fn store_user_wtf_backup(
    db: &Connection,
    storage_root: &Path,
    owner_user_id: i64,
    q: &UploadCloudBackupQuery,
    zip_bytes: &[u8],
    now: i64,
) -> Result<CloudWtfBackupSummary, String> {
    if !is_valid_zip_archive(zip_bytes) {
        return Err("Invalid or oversized WTF .zip backup archive.".to_string());
    }

    let flavor = sanitize_part(&q.flavor, 32);
    if flavor.is_empty() {
        return Err("Game flavor is required.".to_string());
    }
    let flavor_dir = clean_display_field(&q.flavor_dir, 36, &format!("_{}_", flavor));
    let client_name = clean_display_field(&q.client_name, 48, &flavor);
    let label = clean_display_field(&q.label, 64, "snapshot");
    let machine_name = clean_display_field(&q.machine_name, 64, "Desktop");
    let machine_os = clean_display_field(&q.machine_os, 32, "");
    let machine_arch = clean_display_field(&q.machine_arch, 24, "");
    let machine_id = clean_display_field(&q.machine_id, 32, "");
    let app_version = clean_display_field(&q.app_version, 24, "");
    let original_ts = q
        .original_ts
        .filter(|&ts| ts > 946_684_800 && ts <= now + 86_400)
        .unwrap_or(now);

    let sha256 = sha256_hex(zip_bytes);
    let size_bytes = zip_bytes.len() as i64;

    // 1. Check SHA-256 deduplication for `(owner_user_id, flavor, sha256)`
    let existing: Option<(String, String)> = db
        .query_row(
            "SELECT id, file_rel_path FROM cloud_wtf_backups
             WHERE owner_user_id = ?1 AND flavor = ?2 AND sha256 = ?3
             LIMIT 1",
            params![owner_user_id, flavor, sha256],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| format!("DB query error: {}", e))?;

    if let Some((existing_id, rel_path)) = existing {
        let disk_path = storage_root.join(&rel_path);
        if !disk_path.is_file() {
            if let Some(parent) = disk_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating backup directory: {}", e))?;
            }
            fs::write(&disk_path, zip_bytes)
                .map_err(|e| format!("Failed writing backup archive: {}", e))?;
        }

        db.execute(
            "UPDATE cloud_wtf_backups
             SET label = ?1,
                 flavor_dir = ?2,
                 client_name = ?3,
                 machine_name = CASE WHEN ?4 != '' THEN ?4 ELSE machine_name END,
                 machine_os = CASE WHEN ?5 != '' THEN ?5 ELSE machine_os END,
                 machine_arch = CASE WHEN ?6 != '' THEN ?6 ELSE machine_arch END,
                 machine_id = CASE WHEN ?7 != '' THEN ?7 ELSE machine_id END,
                 app_version = CASE WHEN ?8 != '' THEN ?8 ELSE app_version END,
                 uploaded_at = ?9
             WHERE id = ?10 AND owner_user_id = ?11",
            params![
                label,
                flavor_dir,
                client_name,
                machine_name,
                machine_os,
                machine_arch,
                machine_id,
                app_version,
                now,
                existing_id,
                owner_user_id
            ],
        )
        .map_err(|e| format!("Failed updating deduplicated backup: {}", e))?;

        let mut summary = db
            .query_row(
                "SELECT id, flavor, flavor_dir, client_name, label, sha256, size_bytes,
                        machine_name, machine_os, machine_arch, machine_id, app_version,
                        original_ts, uploaded_at
                 FROM cloud_wtf_backups WHERE id = ?1",
                params![existing_id],
                row_to_summary,
            )
            .map_err(|e| format!("Failed reading updated backup: {}", e))?;
        summary.deduplicated = true;
        return Ok(summary);
    }

    // 2. Write new `.zip` archive to `{storage_root}/{owner_user_id}/{backup_id}.zip`
    let mut backup_id = generate_backup_id();
    for _ in 0..5 {
        let taken: bool = db
            .query_row(
                "SELECT 1 FROM cloud_wtf_backups WHERE id = ?1",
                params![backup_id],
                |_| Ok(true),
            )
            .optional()
            .unwrap_or(None)
            .unwrap_or(false);
        if !taken {
            break;
        }
        backup_id = generate_backup_id();
    }

    let user_dir_rel = format!("u{}", owner_user_id);
    let file_rel_path = format!("{}/{}.zip", user_dir_rel, backup_id);
    let user_dir = storage_root.join(&user_dir_rel);
    fs::create_dir_all(&user_dir)
        .map_err(|e| format!("Failed creating user cloud backup dir: {}", e))?;
    let full_path = storage_root.join(&file_rel_path);
    fs::write(&full_path, zip_bytes)
        .map_err(|e| format!("Failed saving WTF backup archive: {}", e))?;

    if let Err(e) = db.execute(
        "INSERT INTO cloud_wtf_backups (
            id, owner_user_id, flavor, flavor_dir, client_name, label,
            sha256, size_bytes, file_rel_path, machine_name, machine_os,
            machine_arch, machine_id, app_version, original_ts, uploaded_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10, ?11,
            ?12, ?13, ?14, ?15, ?16
         )",
        params![
            backup_id,
            owner_user_id,
            flavor,
            flavor_dir,
            client_name,
            label,
            sha256,
            size_bytes,
            file_rel_path,
            machine_name,
            machine_os,
            machine_arch,
            machine_id,
            app_version,
            original_ts,
            now
        ],
    ) {
        let _ = fs::remove_file(&full_path);
        return Err(format!("Failed indexing cloud backup: {}", e));
    }

    // 3. Enforce per-flavor and per-user retention caps so old auto-backups don't leak disk space
    prune_user_cloud_backups(db, storage_root, owner_user_id, &flavor);

    Ok(CloudWtfBackupSummary {
        id: backup_id,
        flavor,
        flavor_dir,
        client_name,
        label,
        sha256,
        size_bytes: size_bytes as u64,
        machine_name,
        machine_os,
        machine_arch,
        machine_id,
        app_version,
        original_ts,
        uploaded_at: now,
        deduplicated: false,
    })
}

fn prune_user_cloud_backups(
    db: &Connection,
    storage_root: &Path,
    owner_user_id: i64,
    flavor: &str,
) {
    // Per-flavor cap
    if let Ok(mut st) = db.prepare(
        "SELECT id, file_rel_path FROM cloud_wtf_backups
         WHERE owner_user_id = ?1 AND flavor = ?2
         ORDER BY original_ts DESC, uploaded_at DESC",
    ) {
        if let Ok(rows) = st.query_map(params![owner_user_id, flavor], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) {
            let all: Vec<(String, String)> = rows.flatten().collect();
            for (old_id, rel) in all.into_iter().skip(MAX_CLOUD_BACKUPS_PER_FLAVOR) {
                let _ = fs::remove_file(storage_root.join(rel));
                let _ = db.execute("DELETE FROM cloud_wtf_backups WHERE id = ?1", params![old_id]);
            }
        }
    }

    // Total per-user cap across all flavors
    if let Ok(mut st) = db.prepare(
        "SELECT id, file_rel_path FROM cloud_wtf_backups
         WHERE owner_user_id = ?1
         ORDER BY original_ts DESC, uploaded_at DESC",
    ) {
        if let Ok(rows) = st.query_map(params![owner_user_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) {
            let all: Vec<(String, String)> = rows.flatten().collect();
            for (old_id, rel) in all.into_iter().skip(MAX_CLOUD_BACKUPS_PER_USER) {
                let _ = fs::remove_file(storage_root.join(rel));
                let _ = db.execute("DELETE FROM cloud_wtf_backups WHERE id = ?1", params![old_id]);
            }
        }
    }
}

pub fn query_user_cloud_backups(
    db: &Connection,
    owner_user_id: i64,
    flavor_filter: &str,
) -> Vec<CloudWtfBackupSummary> {
    let fl = sanitize_part(flavor_filter, 32);
    let all_flavors = fl.is_empty() || fl == "all";
    db.prepare(
        "SELECT id, flavor, flavor_dir, client_name, label, sha256, size_bytes,
                machine_name, machine_os, machine_arch, machine_id, app_version,
                original_ts, uploaded_at
         FROM cloud_wtf_backups
         WHERE owner_user_id = ?1 AND (?2 = 1 OR flavor = ?3)
         ORDER BY original_ts DESC, uploaded_at DESC
         LIMIT 60",
    )
    .ok()
    .and_then(|mut st| {
        st.query_map(params![owner_user_id, all_flavors as i64, fl], row_to_summary)
            .ok()
            .map(|rows| rows.flatten().collect())
    })
    .unwrap_or_default()
}

pub fn delete_user_cloud_backup(
    db: &Connection,
    storage_root: &Path,
    owner_user_id: i64,
    backup_id: &str,
) -> Result<bool, String> {
    let clean_id = backup_id.trim();
    if clean_id.is_empty() || clean_id.len() > 40 {
        return Ok(false);
    }
    let row: Option<String> = db
        .query_row(
            "SELECT file_rel_path FROM cloud_wtf_backups
             WHERE id = ?1 AND owner_user_id = ?2",
            params![clean_id, owner_user_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("DB lookup error: {}", e))?;

    let Some(rel_path) = row else {
        return Ok(false);
    };
    let _ = fs::remove_file(storage_root.join(rel_path));
    let deleted = db
        .execute(
            "DELETE FROM cloud_wtf_backups WHERE id = ?1 AND owner_user_id = ?2",
            params![clean_id, owner_user_id],
        )
        .map_err(|e| format!("DB delete error: {}", e))?;
    Ok(deleted > 0)
}

// ============================================================================
// Axum HTTP Handlers
// ============================================================================

pub async fn list_cloud_wtf_backups(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ListCloudBackupsQuery>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(authed) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to view your Cloud WTF Backups." })),
        )
            .into_response();
    };

    let backups = query_user_cloud_backups(&db, authed.id, &q.flavor);
    let total_bytes: u64 = backups.iter().map(|b| b.size_bytes).sum();

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "backups": backups,
            "totalBytes": total_bytes,
            "maxBackupsPerFlavor": MAX_CLOUD_BACKUPS_PER_FLAVOR,
            "maxBytesPerBackup": security::CLOUD_WTF_BACKUP_BODY_LIMIT,
        })),
    )
        .into_response()
}

pub async fn upload_cloud_wtf_backup(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<UploadCloudBackupQuery>,
    body: Bytes,
) -> impl IntoResponse {
    let authed = {
        let db = state.db.lock().expect("db mutex poisoned");
        packs_auth::authenticate_headers(&db, &headers)
    };
    let Some(authed) = authed else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to upload WTF backups to LiteForge Cloud." })),
        )
            .into_response();
    };

    let now = now_secs() as i64;
    let db = state.db.lock().expect("db mutex poisoned");
    match store_user_wtf_backup(&db, &state.wtf_backups_dir, authed.id, &q, &body, now) {
        Ok(summary) => (StatusCode::OK, Json(summary)).into_response(),
        Err(msg) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": msg })),
        )
            .into_response(),
    }
}

pub async fn download_cloud_wtf_backup(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(backup_id): AxumPath<String>,
) -> Response {
    let clean_id = backup_id.trim();
    let row_opt = {
        let db = state.db.lock().expect("db mutex poisoned");
        let Some(authed) = packs_auth::authenticate_headers(&db, &headers) else {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "Sign in with Battle.net to download your Cloud WTF Backups." })),
            )
                .into_response();
        };
        db.query_row(
            "SELECT flavor_dir, label, original_ts, sha256, file_rel_path
             FROM cloud_wtf_backups
             WHERE id = ?1 AND owner_user_id = ?2",
            params![clean_id, authed.id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()
        .unwrap_or(None)
    };

    let Some((flavor_dir, label, original_ts, sha256, rel_path)) = row_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Cloud WTF backup not found." })),
        )
            .into_response();
    };

    let disk_path = state.wtf_backups_dir.join(&rel_path);
    let Ok(bytes) = fs::read(&disk_path) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Cloud WTF backup archive missing on server storage." })),
        )
            .into_response();
    };

    let safe_flavor: String = flavor_dir
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let safe_label: String = label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let filename = format!("{}__{}__{}.zip", safe_flavor, original_ts, safe_label);

    let mut resp = (StatusCode::OK, bytes).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    if let Ok(cd) = HeaderValue::from_str(&format!("attachment; filename=\"{}\"", filename)) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, cd);
    }
    if let Ok(hv) = HeaderValue::from_str(&sha256) {
        resp.headers_mut().insert("x-backup-sha256", hv);
    }
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    resp
}

pub async fn delete_cloud_wtf_backup_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(backup_id): AxumPath<String>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(authed) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        )
            .into_response();
    };

    match delete_user_cloud_backup(&db, &state.wtf_backups_dir, authed.id, &backup_id) {
        Ok(true) => (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Cloud WTF backup not found." })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_valid_zip(tag: &[u8]) -> Vec<u8> {
        // Minimal valid ZIP magic header + payload >= 22 bytes
        let mut buf = b"PK\x03\x04\x14\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
        buf.extend_from_slice(tag);
        buf
    }

    #[test]
    fn cloud_wtf_backups_tag_computer_info_deduplicate_by_sha256_isolate_users_and_prune() {
        let conn = Connection::open_in_memory().unwrap();
        init_wtf_backups_tables(&conn).unwrap();

        let storage_dir = std::env::temp_dir().join(format!(
            "lf_cloud_wtf_test_{}_{}",
            now_secs(),
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&storage_dir);
        fs::create_dir_all(&storage_dir).unwrap();

        // 1. Rejects non-ZIP garbage payloads
        let bad_q = UploadCloudBackupQuery {
            flavor: "forever".into(),
            flavor_dir: "_forever_".into(),
            client_name: "WoW Forever".into(),
            label: "pre-patch".into(),
            original_ts: Some(1_797_700_000),
            machine_name: "Jarrod's MacBook Pro".into(),
            machine_os: "macOS".into(),
            machine_arch: "aarch64".into(),
            machine_id: "mac_a1b2c3".into(),
            app_version: "0.44.0".into(),
        };
        assert!(store_user_wtf_backup(&conn, &storage_dir, 101, &bad_q, b"not a zip", 1_797_700_100).is_err());

        // 2. Stores valid ZIP tied to User 101 with full original computer metadata
        let zip_a = minimal_valid_zip(b"SavedVariables_A");
        let saved = store_user_wtf_backup(
            &conn,
            &storage_dir,
            101,
            &bad_q,
            &zip_a,
            1_797_700_100,
        )
        .unwrap();
        assert!(!saved.deduplicated);
        assert_eq!(saved.machine_name, "Jarrod's MacBook Pro");
        assert_eq!(saved.machine_os, "macOS");
        assert_eq!(saved.machine_arch, "aarch64");
        assert_eq!(saved.machine_id, "mac_a1b2c3");
        assert_eq!(saved.original_ts, 1_797_700_000);

        // 3. Re-uploading identical bytes deduplicates via SHA-256 without creating a second row
        let dedup = store_user_wtf_backup(
            &conn,
            &storage_dir,
            101,
            &bad_q,
            &zip_a,
            1_797_700_200,
        )
        .unwrap();
        assert!(dedup.deduplicated);
        assert_eq!(dedup.id, saved.id);
        assert_eq!(query_user_cloud_backups(&conn, 101, "forever").len(), 1);

        // 4. User 202 cannot see or delete User 101's backups
        assert!(query_user_cloud_backups(&conn, 202, "").is_empty());
        assert!(!delete_user_cloud_backup(&conn, &storage_dir, 202, &saved.id).unwrap());

        // 5. Uploading > MAX_CLOUD_BACKUPS_PER_FLAVOR prunes the oldest backups & files automatically
        for idx in 0..18 {
            let z = minimal_valid_zip(format!("payload_{}", idx).as_bytes());
            let q = UploadCloudBackupQuery {
                flavor: "forever".into(),
                flavor_dir: "_forever_".into(),
                client_name: "WoW Forever".into(),
                label: format!("snap-{}", idx),
                original_ts: Some(1_797_701_000 + idx as i64),
                machine_name: "Gaming-PC".into(),
                machine_os: "Windows".into(),
                machine_arch: "x86_64".into(),
                machine_id: "win_998877".into(),
                app_version: "0.44.0".into(),
            };
            store_user_wtf_backup(&conn, &storage_dir, 101, &q, &z, 1_797_702_000 + idx as i64)
                .unwrap();
        }
        let list_101 = query_user_cloud_backups(&conn, 101, "forever");
        assert_eq!(list_101.len(), MAX_CLOUD_BACKUPS_PER_FLAVOR);
        assert_eq!(list_101[0].label, "snap-17");
        assert_eq!(list_101[0].machine_name, "Gaming-PC");

        // 6. Owner can delete their backup cleanly
        assert!(delete_user_cloud_backup(&conn, &storage_dir, 101, &list_101[0].id).unwrap());
        assert_eq!(
            query_user_cloud_backups(&conn, 101, "forever").len(),
            MAX_CLOUD_BACKUPS_PER_FLAVOR - 1
        );

        let _ = fs::remove_dir_all(&storage_dir);
    }
}
