use axum::{
    body::Bytes,
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tokio_postgres::Client;

use crate::{now_secs, pg, pg_auth, sanitize_part, security, AppState};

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

pub(crate) fn row_to_summary(r: &tokio_postgres::Row) -> CloudWtfBackupSummary {
    CloudWtfBackupSummary {
        id: r.get(0),
        flavor: r.get(1),
        flavor_dir: r.get(2),
        client_name: r.get(3),
        label: r.get(4),
        sha256: r.get(5),
        size_bytes: r.get::<_, i64>(6).max(0) as u64,
        machine_name: r.get(7),
        machine_os: r.get(8),
        machine_arch: r.get(9),
        machine_id: r.get(10),
        app_version: r.get(11),
        original_ts: r.get(12),
        uploaded_at: r.get(13),
        deduplicated: false,
    }
}

pub async fn store_user_wtf_backup(
    client: &Client,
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
    let existing =
        crate::db::wtf_backups_repo::find_by_sha256(client, owner_user_id, &flavor, &sha256)
            .await
            .map_err(|e| format!("DB query error: {}", pg::fmt_pg_err(&e)))?;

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

        client
            .execute(
                "UPDATE cloud_wtf_backups
                 SET label = $1,
                     flavor_dir = $2,
                     client_name = $3,
                     machine_name = COALESCE(NULLIF($4, ''), machine_name),
                     machine_os = COALESCE(NULLIF($5, ''), machine_os),
                     machine_arch = COALESCE(NULLIF($6, ''), machine_arch),
                     machine_id = COALESCE(NULLIF($7, ''), machine_id),
                     app_version = COALESCE(NULLIF($8, ''), app_version),
                     uploaded_at = $9
                 WHERE id = $10 AND owner_user_id = $11",
                &[
                    &label,
                    &flavor_dir,
                    &client_name,
                    &machine_name,
                    &machine_os,
                    &machine_arch,
                    &machine_id,
                    &app_version,
                    &now,
                    &existing_id,
                    &owner_user_id,
                ],
            )
            .await
            .map_err(|e| format!("Failed updating deduplicated backup: {}", pg::fmt_pg_err(&e)))?;

        let mut summary = crate::db::wtf_backups_repo::find_by_id(client, &existing_id)
            .await
            .map_err(|e| format!("Failed reading updated backup: {}", pg::fmt_pg_err(&e)))?;
        summary.deduplicated = true;
        return Ok(summary);
    }

    // 2. Write new `.zip` archive to `{storage_root}/{owner_user_id}/{backup_id}.zip`
    let mut backup_id = generate_backup_id();
    for _ in 0..5 {
        if !crate::db::wtf_backups_repo::id_exists(client, &backup_id).await {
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

    if let Err(e) = client
        .execute(
            "INSERT INTO cloud_wtf_backups (
                id, owner_user_id, flavor, flavor_dir, client_name, label,
                sha256, size_bytes, file_rel_path, machine_name, machine_os,
                machine_arch, machine_id, app_version, original_ts, uploaded_at
             ) VALUES (
                $1, $2, $3, $4, $5, $6,
                $7, $8, $9, $10, $11,
                $12, $13, $14, $15, $16
             )",
            &[
                &backup_id,
                &owner_user_id,
                &flavor,
                &flavor_dir,
                &client_name,
                &label,
                &sha256,
                &size_bytes,
                &file_rel_path,
                &machine_name,
                &machine_os,
                &machine_arch,
                &machine_id,
                &app_version,
                &original_ts,
                &now,
            ],
        )
        .await
    {
        let _ = fs::remove_file(&full_path);
        return Err(format!("Failed indexing cloud backup: {}", pg::fmt_pg_err(&e)));
    }

    // 3. Enforce per-flavor and per-user retention caps so old auto-backups don't leak disk space
    prune_user_cloud_backups(client, storage_root, owner_user_id, &flavor).await;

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

async fn prune_user_cloud_backups(
    client: &Client,
    storage_root: &Path,
    owner_user_id: i64,
    flavor: &str,
) {
    // Per-flavor cap
    for (old_id, rel) in
        crate::db::wtf_backups_repo::list_ids_for_retention(client, owner_user_id, Some(flavor))
            .await
            .into_iter()
            .skip(MAX_CLOUD_BACKUPS_PER_FLAVOR)
    {
        let _ = fs::remove_file(storage_root.join(rel));
        let _ = crate::db::wtf_backups_repo::delete_by_id(client, &old_id).await;
    }

    // Total per-user cap across all flavors
    for (old_id, rel) in
        crate::db::wtf_backups_repo::list_ids_for_retention(client, owner_user_id, None)
            .await
            .into_iter()
            .skip(MAX_CLOUD_BACKUPS_PER_USER)
    {
        let _ = fs::remove_file(storage_root.join(rel));
        let _ = crate::db::wtf_backups_repo::delete_by_id(client, &old_id).await;
    }
}

pub async fn query_user_cloud_backups(
    client: &Client,
    owner_user_id: i64,
    flavor_filter: &str,
) -> Vec<CloudWtfBackupSummary> {
    let fl = sanitize_part(flavor_filter, 32);
    let all_flavors = fl.is_empty() || fl == "all";
    crate::db::wtf_backups_repo::list_for_user(client, owner_user_id, all_flavors, &fl).await
}

pub async fn delete_user_cloud_backup(
    client: &Client,
    storage_root: &Path,
    owner_user_id: i64,
    backup_id: &str,
) -> Result<bool, String> {
    let clean_id = backup_id.trim();
    if clean_id.is_empty() || clean_id.len() > 40 {
        return Ok(false);
    }
    let row = crate::db::wtf_backups_repo::find_rel_path_for_user(client, clean_id, owner_user_id)
        .await
        .map_err(|e| format!("DB lookup error: {}", pg::fmt_pg_err(&e)))?;

    let Some(rel_path) = row else {
        return Ok(false);
    };
    let _ = fs::remove_file(storage_root.join(rel_path));
    let deleted = crate::db::wtf_backups_repo::delete_for_user(client, clean_id, owner_user_id)
        .await
        .map_err(|e| format!("DB delete error: {}", pg::fmt_pg_err(&e)))?;
    Ok(deleted > 0)
}

// ============================================================================
// Axum HTTP Handlers
// ============================================================================

pub async fn list_cloud_wtf_backups(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ListCloudBackupsQuery>,
) -> impl IntoResponse {
    let Some(authed) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to view your Cloud WTF Backups." })),
        )
            .into_response();
    };
    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let backups = query_user_cloud_backups(&client, authed.id, &q.flavor).await;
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
    let Some(authed) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to upload WTF backups to LiteForge Cloud." })),
        )
            .into_response();
    };
    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let now = now_secs() as i64;
    match store_user_wtf_backup(&client, &state.wtf_backups_dir, authed.id, &q, &body, now).await {
        Ok(summary) => {
            if !summary.deduplicated {
                let s3_key = format!("wtf_backups/u{}/{}.zip", authed.id, summary.id);
                if let Err(e) =
                    crate::object_store::put_object(&state.http, &s3_key, "application/zip", &body)
                        .await
                {
                    eprintln!("[wtf-backups] WARN: Tigris upload failed for {s3_key}: {e}");
                }
            }
            (StatusCode::OK, Json(summary)).into_response()
        }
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
    let Some(authed) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to download your Cloud WTF Backups." })),
        )
            .into_response();
    };

    let clean_id = backup_id.trim();
    let row_opt = {
        let client = match pg::require_client().await {
            Ok(c) => c,
            Err(err) => return err.into_response(),
        };
        crate::db::wtf_backups_repo::find_download_meta_for_user(&client, clean_id, authed.id)
            .await
            .ok()
            .flatten()
    };

    let Some((flavor_dir, label, original_ts, sha256, rel_path)) = row_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Cloud WTF backup not found." })),
        )
            .into_response();
    };

    let disk_path = state.wtf_backups_dir.join(&rel_path);
    let bytes = match fs::read(&disk_path) {
        Ok(b) => b,
        Err(_) => {
            let s3_key = format!("wtf_backups/{rel_path}");
            let Some(remote) = crate::object_store::get_object(&state.http, &s3_key).await else {
                return (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({ "error": "Cloud WTF backup archive missing on server storage." })),
                )
                    .into_response();
            };
            if let Some(parent) = disk_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&disk_path, &remote);
            remote
        }
    };

    let safe_flavor: String = flavor_dir
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe_label: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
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
    let Some(authed) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        )
            .into_response();
    };
    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    match delete_user_cloud_backup(&client, &state.wtf_backups_dir, authed.id, &backup_id).await {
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

    #[test]
    fn validates_zip_headers_and_sanitizes_display_fields() {
        assert!(!is_valid_zip_archive(b"not a zip"));
        let mut valid = b"PK\x03\x04\x14\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
        valid.extend_from_slice(b"SavedVariables_A");
        assert!(is_valid_zip_archive(&valid));
        assert_eq!(clean_display_field("  \x07My-PC  ", 32, "Desktop"), "My-PC");
        assert_eq!(clean_display_field("   ", 32, "Desktop"), "Desktop");
        assert_eq!(sha256_hex(&valid).len(), 64);
    }
}
