//! Minimal S3-compatible object storage client (Tigris) using AWS SigV4.
//!
//! Zero heavy SDK dependencies: uses `reqwest` + `sha2` with inline RFC-2104 HMAC-SHA256
//! so release binaries and CI builds stay tiny and fast. Automatically activates when
//! Fly's `fly storage create` env vars are present:
//!   - `AWS_ENDPOINT_URL_S3` (e.g. `https://fly.storage.tigris.dev`)
//!   - `AWS_ACCESS_KEY_ID`
//!   - `AWS_SECRET_ACCESS_KEY`
//!   - `AWS_REGION` (default `auto`)
//!   - `BUCKET_NAME`

use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct ObjectStoreConfig {
    pub endpoint: String,
    pub access_key: String,
    pub secret_key: String,
    pub region: String,
    pub bucket: String,
}

impl ObjectStoreConfig {
    pub fn from_env() -> Option<Self> {
        let endpoint = std::env::var("AWS_ENDPOINT_URL_S3").ok()?.trim().trim_end_matches('/').to_string();
        let access_key = std::env::var("AWS_ACCESS_KEY_ID").ok()?.trim().to_string();
        let secret_key = std::env::var("AWS_SECRET_ACCESS_KEY").ok()?.trim().to_string();
        let bucket = std::env::var("BUCKET_NAME").ok()?.trim().to_string();
        if endpoint.is_empty() || access_key.is_empty() || secret_key.is_empty() || bucket.is_empty() {
            return None;
        }
        let region = std::env::var("AWS_REGION")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "auto".to_string());
        Some(Self {
            endpoint,
            access_key,
            secret_key,
            region,
            bucket,
        })
    }

    fn host(&self) -> String {
        self.endpoint
            .strip_prefix("https://")
            .or_else(|| self.endpoint.strip_prefix("http://"))
            .unwrap_or(&self.endpoint)
            .to_string()
    }

    fn object_url(&self, key: &str) -> (String, String) {
        let clean_key = key.trim_start_matches('/');
        let canonical_uri = format!("/{}/{}", self.bucket, encode_s3_path(clean_key));
        let url = format!("{}{}", self.endpoint, canonical_uri);
        (url, canonical_uri)
    }
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex_lower(&hasher.finalize())
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut k_pad = [0u8; BLOCK];
    if key.len() > BLOCK {
        let mut h = Sha256::new();
        h.update(key);
        let d = h.finalize();
        k_pad[..32].copy_from_slice(&d);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        ipad[i] ^= k_pad[i];
        opad[i] ^= k_pad[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let out = outer.finalize();
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&out);
    arr
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

fn encode_s3_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn amz_date_now() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let h = tod / 3600;
    let m = (tod % 3600) / 60;
    let s = tod % 60;
    // Howard Hinnant civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    let date_stamp = format!("{y:04}{mo:02}{d:02}");
    let amz_date = format!("{date_stamp}T{h:02}{m:02}{s:02}Z");
    (amz_date, date_stamp)
}

fn sign_s3_headers(
    cfg: &ObjectStoreConfig,
    method: &str,
    canonical_uri: &str,
    payload_hash: &str,
    amz_date: &str,
    date_stamp: &str,
) -> String {
    let host = cfg.host();
    let canonical_headers =
        format!("host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n");
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let scope = format!("{date_stamp}/{}/s3/aws4_request", cfg.region);
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );
    let k_date = hmac_sha256(format!("AWS4{}", cfg.secret_key).as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, cfg.region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex_lower(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));
    format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
        cfg.access_key
    )
}

/// Fetches an object from Tigris (returns `None` if unconfigured, missing, or transient error).
pub async fn get_object(http: &reqwest::Client, key: &str) -> Option<Vec<u8>> {
    let cfg = ObjectStoreConfig::from_env()?;
    let (url, canonical_uri) = cfg.object_url(key);
    let payload_hash = sha256_hex(&[]);
    let (amz_date, date_stamp) = amz_date_now();
    let auth = sign_s3_headers(&cfg, "GET", &canonical_uri, &payload_hash, &amz_date, &date_stamp);
    let resp = http
        .get(&url)
        .header("x-amz-date", &amz_date)
        .header("x-amz-content-sha256", &payload_hash)
        .header("Authorization", auth)
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.bytes().await.ok().map(|b| b.to_vec())
}

/// Uploads an object to Tigris (safe no-op if Tigris env vars aren't configured).
pub async fn put_object(
    http: &reqwest::Client,
    key: &str,
    content_type: &str,
    bytes: &[u8],
) -> Result<(), String> {
    let Some(cfg) = ObjectStoreConfig::from_env() else {
        return Ok(());
    };
    let (url, canonical_uri) = cfg.object_url(key);
    let payload_hash = sha256_hex(bytes);
    let (amz_date, date_stamp) = amz_date_now();
    let auth = sign_s3_headers(&cfg, "PUT", &canonical_uri, &payload_hash, &amz_date, &date_stamp);
    let resp = http
        .put(&url)
        .header("x-amz-date", &amz_date)
        .header("x-amz-content-sha256", &payload_hash)
        .header("Content-Type", content_type)
        .header("Authorization", auth)
        .body(bytes.to_vec())
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Tigris PUT failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Tigris PUT returned HTTP {}", resp.status()));
    }
    Ok(())
}

/// Spawns a non-blocking background mirror to Tigris so disk writes stay instant.
pub fn spawn_put_object(
    http: reqwest::Client,
    key: String,
    content_type: &'static str,
    bytes: Vec<u8>,
) {
    if ObjectStoreConfig::from_env().is_none() {
        return;
    }
    tokio::spawn(async move {
        if let Err(err) = put_object(&http, &key, content_type, &bytes).await {
            eprintln!("[tigris] WARN mirroring {key}: {err}");
        }
    });
}

fn guess_content_type(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("json") => "application/json",
        Some("gz") | Some("tgz") => "application/gzip",
        Some("zip") => "application/zip",
        Some("blp") => "application/octet-stream",
        _ => "application/octet-stream",
    }
}

fn collect_files_recursive(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_recursive(&p, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

/// Checks if an object already exists in Tigris via signed `HEAD`.
pub async fn head_object(http: &reqwest::Client, key: &str) -> bool {
    let Some(cfg) = ObjectStoreConfig::from_env() else {
        return false;
    };
    let (url, canonical_uri) = cfg.object_url(key);
    let payload_hash = sha256_hex(&[]);
    let (amz_date, date_stamp) = amz_date_now();
    let auth = sign_s3_headers(&cfg, "HEAD", &canonical_uri, &payload_hash, &amz_date, &date_stamp);
    http.head(&url)
        .header("x-amz-date", &amz_date)
        .header("x-amz-content-sha256", &payload_hash)
        .header("Authorization", auth)
        .timeout(std::time::Duration::from_secs(6))
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

/// One-time idempotent background sync of `/data/{media_cache,backups,codex_batches,logs,wtf_backups}`
/// into Tigris (`liteforge-storage`). Never deletes local disk files.
pub fn spawn_sync_data_dir_to_tigris(http: reqwest::Client, data_dir: std::path::PathBuf) {
    if ObjectStoreConfig::from_env().is_none() {
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        let subdirs = ["media_cache", "backups", "codex_batches", "logs", "wtf_backups"];
        let mut uploaded = 0usize;
        let mut skipped = 0usize;
        let mut failed = 0usize;
        for sub in subdirs {
            let root = data_dir.join(sub);
            if !root.is_dir() {
                continue;
            }
            let mut files = Vec::new();
            collect_files_recursive(&root, &mut files);
            for path in files {
                let Ok(rel) = path.strip_prefix(&data_dir) else {
                    continue;
                };
                let key = rel.to_string_lossy().replace('\\', "/");
                if key.ends_with(".tmp") {
                    continue;
                }
                if head_object(&http, &key).await {
                    skipped += 1;
                    continue;
                }
                let Ok(bytes) = tokio::fs::read(&path).await else {
                    failed += 1;
                    continue;
                };
                let ctype = guess_content_type(&path);
                match put_object(&http, &key, ctype, &bytes).await {
                    Ok(()) => uploaded += 1,
                    Err(e) => {
                        failed += 1;
                        eprintln!("[tigris-sync] WARN {key}: {e}");
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }
        eprintln!(
            "[tigris-sync] complete: uploaded={uploaded}, already_present={skipped}, failed={failed}"
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_sigv4_headers_deterministically() {
        let cfg = ObjectStoreConfig {
            endpoint: "https://fly.storage.tigris.dev".to_string(),
            access_key: "AKIAEXAMPLE".to_string(),
            secret_key: "SECRETEXAMPLE".to_string(),
            region: "auto".to_string(),
            bucket: "liteforge-storage".to_string(),
        };
        let empty_hash = sha256_hex(&[]);
        let s1 = sign_s3_headers(
            &cfg,
            "GET",
            "/liteforge-storage/icons/inv_sword_04.jpg",
            &empty_hash,
            "20261221T212500Z",
            "20261221",
        );
        let s2 = sign_s3_headers(
            &cfg,
            "GET",
            "/liteforge-storage/icons/inv_sword_04.jpg",
            &empty_hash,
            "20261221T212500Z",
            "20261221",
        );
        assert_eq!(s1, s2);
        assert!(s1.starts_with("AWS4-HMAC-SHA256 Credential=AKIAEXAMPLE/20261221/auto/s3/aws4_request"));
    }

    #[test]
    fn encodes_s3_keys_safely() {
        assert_eq!(encode_s3_path("icons/inv_sword_04.jpg"), "icons/inv_sword_04.jpg");
        assert_eq!(encode_s3_path("backups/my file (1).zip"), "backups/my%20file%20%281%29.zip");
    }
}
