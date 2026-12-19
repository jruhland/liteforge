use crate::guide::{GuideService, BUILTIN_LEVELING_PACK_ID};
use crate::models::{
    BnetPollPayload, CommunityPackDetailPayload, CommunityPackListPayload, CommunityPackSummary,
    CustomAddonPack, ExportedAddonEntry, ExportedAddonPack, LevelingPackSummary,
    LiteForgeAuthSession, LiteForgeAuthStatus, LiteForgeAuthUser, StartBnetOAuthPayload,
    WowClient, WowFlavor, DEFAULT_MARKET_SERVER_URL,
};
use crate::store::Store;
use reqwest::Client;
use serde::Deserialize;
use std::time::{SystemTime, UNIX_EPOCH};

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn effective_server_url(store: &Store) -> String {
    let cfg = store.load_config();
    cfg.market_server_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_MARKET_SERVER_URL)
        .trim_end_matches('/')
        .to_string()
}

pub fn flavor_to_wire(flavor: WowFlavor) -> &'static str {
    match flavor {
        WowFlavor::Retail => "retail",
        WowFlavor::Classic => "classic",
        WowFlavor::ClassicEra => "classic_era",
        WowFlavor::ClassicAnniversary => "classic_anniversary",
        WowFlavor::Forever => "forever",
        WowFlavor::RetailPtr => "retail_ptr",
        WowFlavor::RetailBeta => "retail_beta",
        WowFlavor::ClassicPtr => "classic_ptr",
        WowFlavor::Unknown => "unknown",
    }
}

pub fn wire_to_flavor(wire: &str) -> WowFlavor {
    match wire.trim().to_ascii_lowercase().as_str() {
        "retail" => WowFlavor::Retail,
        "classic" => WowFlavor::Classic,
        "classic_era" => WowFlavor::ClassicEra,
        "classic_anniversary" => WowFlavor::ClassicAnniversary,
        "forever" => WowFlavor::Forever,
        "retail_ptr" => WowFlavor::RetailPtr,
        "retail_beta" => WowFlavor::RetailBeta,
        "classic_ptr" => WowFlavor::ClassicPtr,
        _ => WowFlavor::Forever,
    }
}

async fn extract_server_error(resp: reqwest::Response, fallback_prefix: &str) -> String {
    let status = resp.status();
    if let Ok(val) = resp.json::<serde_json::Value>().await {
        if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
            return err.to_string();
        }
    }
    format!("{} (HTTP {})", fallback_prefix, status.as_u16())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteAuthConfig {
    bnet_configured: bool,
    callback_url: String,
}

pub async fn get_auth_status(http: &Client, store: &Store, verify: bool) -> LiteForgeAuthStatus {
    let server_url = effective_server_url(store);
    let mut cfg = store.load_config();
    let has_custom_bnet_creds = cfg
        .bnet_client_id
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty())
        && cfg
            .bnet_client_secret
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());

    let mut server_bnet_configured = false;
    let mut callback_url = format!("{}/api/v1/auth/bnet/callback", server_url);

    if let Ok(resp) = http
        .get(format!("{}/api/v1/auth/config", server_url))
        .timeout(std::time::Duration::from_secs(6))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(rc) = resp.json::<RemoteAuthConfig>().await {
                server_bnet_configured = rc.bnet_configured;
                callback_url = rc.callback_url;
            }
        }
    }

    if verify {
        if let Some(sess) = cfg.auth_session.clone() {
            if let Ok(resp) = http
                .get(format!("{}/api/v1/auth/me", server_url))
                .header("Authorization", format!("Bearer {}", sess.token))
                .timeout(std::time::Duration::from_secs(6))
                .send()
                .await
            {
                if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
                    cfg.auth_session = None;
                    let _ = store.save_config(&cfg);
                } else if resp.status().is_success() {
                    if let Ok(fresh_user) = resp.json::<LiteForgeAuthUser>().await {
                        cfg.auth_session = Some(LiteForgeAuthSession {
                            token: sess.token,
                            user: fresh_user,
                            logged_in_at: sess.logged_in_at,
                        });
                        let _ = store.save_config(&cfg);
                    }
                }
            }
        }
    }

    let user = cfg.auth_session.as_ref().map(|s| s.user.clone());
    LiteForgeAuthStatus {
        logged_in: user.is_some(),
        user,
        server_url,
        server_bnet_configured,
        callback_url,
        has_custom_bnet_creds,
    }
}

pub async fn start_bnet_oauth(
    http: &Client,
    store: &Store,
    region: Option<String>,
    client_id: Option<String>,
    client_secret: Option<String>,
) -> Result<StartBnetOAuthPayload, String> {
    let mut cfg = store.load_config();
    if let (Some(cid), Some(csec)) = (
        client_id.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        client_secret.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    ) {
        cfg.bnet_client_id = Some(cid.to_string());
        cfg.bnet_client_secret = Some(csec.to_string());
        let _ = store.save_config(&cfg);
    }

    let eff_cid = client_id
        .or_else(|| cfg.bnet_client_id.clone())
        .filter(|s| !s.trim().is_empty());
    let eff_csec = client_secret
        .or_else(|| cfg.bnet_client_secret.clone())
        .filter(|s| !s.trim().is_empty());

    let server_url = effective_server_url(store);
    let resp = http
        .post(format!("{}/api/v1/auth/bnet/start", server_url))
        .json(&serde_json::json!({
            "region": region.unwrap_or_else(|| cfg.market_region.clone()),
            "clientId": eff_cid,
            "clientSecret": eff_csec,
        }))
        .send()
        .await
        .map_err(|e| format!("Could not reach LiteForge server ({}): {}", server_url, e))?;

    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Failed starting Battle.net sign-in").await);
    }

    resp.json::<StartBnetOAuthPayload>()
        .await
        .map_err(|e| format!("Invalid OAuth start response from server: {}", e))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemotePollResp {
    status: String,
    token: Option<String>,
    user: Option<LiteForgeAuthUser>,
    error: Option<String>,
}

pub async fn poll_bnet_oauth(
    http: &Client,
    store: &Store,
    poll_token: &str,
) -> Result<BnetPollPayload, String> {
    let server_url = effective_server_url(store);
    let resp = http
        .get(format!("{}/api/v1/auth/bnet/poll", server_url))
        .query(&[("pollToken", poll_token.trim())])
        .send()
        .await
        .map_err(|e| format!("Failed checking Battle.net sign-in status: {}", e))?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND
        || resp.status() == reqwest::StatusCode::GONE
    {
        return Ok(BnetPollPayload {
            status: "expired".into(),
            auth: None,
            error: Some("Battle.net sign-in session expired.".into()),
        });
    }
    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Sign-in poll failed").await);
    }

    let remote: RemotePollResp = resp
        .json()
        .await
        .map_err(|e| format!("Invalid poll response: {}", e))?;

    if remote.status == "complete" {
        if let (Some(token), Some(user)) = (remote.token, remote.user) {
            let mut cfg = store.load_config();
            cfg.auth_session = Some(LiteForgeAuthSession {
                token,
                user,
                logged_in_at: now_unix(),
            });
            store.save_config(&cfg)?;
            let auth = get_auth_status(http, store, false).await;
            return Ok(BnetPollPayload {
                status: "complete".into(),
                auth: Some(auth),
                error: None,
            });
        }
    }

    Ok(BnetPollPayload {
        status: remote.status,
        auth: None,
        error: remote.error,
    })
}

pub async fn logout_account(http: &Client, store: &Store) -> Result<LiteForgeAuthStatus, String> {
    let server_url = effective_server_url(store);
    let mut cfg = store.load_config();
    if let Some(sess) = cfg.auth_session.take() {
        let _ = http
            .post(format!("{}/api/v1/auth/logout", server_url))
            .header("Authorization", format!("Bearer {}", sess.token))
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await;
        store.save_config(&cfg)?;
    }
    Ok(get_auth_status(http, store, false).await)
}

fn require_auth_session(store: &Store) -> Result<LiteForgeAuthSession, String> {
    store
        .load_config()
        .auth_session
        .ok_or_else(|| "Sign in with Battle.net first to upload or manage packs on the server.".to_string())
}

// ============================================================================
// Community Packs Discovery, Upload, Pull-Down & Deletion
// ============================================================================

pub async fn search_community_packs(
    http: &Client,
    store: &Store,
    kind: Option<String>,
    flavor: Option<String>,
    faction: Option<String>,
    query: String,
    sort: String,
    mine_only: bool,
) -> Result<CommunityPackListPayload, String> {
    let server_url = effective_server_url(store);
    let cfg = store.load_config();

    let mut params: Vec<(&str, String)> = Vec::new();
    if let Some(k) = kind.filter(|s| !s.trim().is_empty() && s != "all") {
        params.push(("kind", k));
    }
    if let Some(fl) = flavor.filter(|s| !s.trim().is_empty() && s != "all") {
        params.push(("flavor", fl));
    }
    if let Some(fac) = faction.filter(|s| !s.trim().is_empty() && s != "all") {
        params.push(("faction", fac));
    }
    if !query.trim().is_empty() {
        params.push(("q", query.trim().to_string()));
    }
    if !sort.trim().is_empty() {
        params.push(("sort", sort));
    }
    if mine_only {
        params.push(("mine", "true".to_string()));
    }
    params.push(("limit", "60".to_string()));

    let mut req = http
        .get(format!("{}/api/v1/packs", server_url))
        .query(&params);
    if let Some(sess) = &cfg.auth_session {
        req = req.header("Authorization", format!("Bearer {}", sess.token));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Could not reach LiteForge pack directory: {}", e))?;
    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Failed searching community packs").await);
    }

    resp.json::<CommunityPackListPayload>()
        .await
        .map_err(|e| format!("Invalid pack search response: {}", e))
}

pub async fn fetch_community_pack(
    http: &Client,
    store: &Store,
    pack_id: &str,
    preview: bool,
) -> Result<CommunityPackDetailPayload, String> {
    let server_url = effective_server_url(store);
    let cfg = store.load_config();
    let mut req = http.get(format!("{}/api/v1/packs/{}", server_url, pack_id.trim()));
    if preview {
        req = req.query(&[("preview", "true")]);
    }
    if let Some(sess) = &cfg.auth_session {
        req = req.header("Authorization", format!("Bearer {}", sess.token));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Failed downloading community pack: {}", e))?;
    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Failed downloading pack").await);
    }

    resp.json::<CommunityPackDetailPayload>()
        .await
        .map_err(|e| format!("Invalid community pack response: {}", e))
}

pub async fn publish_addon_pack(
    http: &Client,
    store: &Store,
    local_pack_id: Option<String>,
    server_pack_id: Option<String>,
    name: String,
    tagline: String,
    description: String,
    flavor: WowFlavor,
    version: String,
    tags: Vec<String>,
    addons: Vec<ExportedAddonEntry>,
) -> Result<CommunityPackSummary, String> {
    let sess = require_auth_session(store)?;
    if addons.is_empty() {
        return Err("Select at least 1 addon to publish.".to_string());
    }
    let server_url = effective_server_url(store);
    let wire_flavor = flavor_to_wire(flavor);

    let export_payload = ExportedAddonPack {
        version: 1,
        flavor,
        name: Some(name.clone()),
        tagline: Some(tagline.clone()),
        addons: addons.clone(),
    };

    let resp = http
        .post(format!("{}/api/v1/packs", server_url))
        .header("Authorization", format!("Bearer {}", sess.token))
        .json(&serde_json::json!({
            "id": server_pack_id,
            "kind": "addon",
            "name": name,
            "tagline": tagline,
            "description": description,
            "flavor": wire_flavor,
            "faction": "all",
            "version": version,
            "tags": tags,
            "payload": export_payload,
        }))
        .send()
        .await
        .map_err(|e| format!("Failed uploading addon pack: {}", e))?;

    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Server rejected addon pack upload").await);
    }

    let summary: CommunityPackSummary = resp
        .json()
        .await
        .map_err(|e| format!("Invalid upload response: {}", e))?;

    // Link or create local CustomAddonPack in AppConfig so future updates overwrite in place
    let mut cfg = store.load_config();
    if let Some(lid) = local_pack_id.as_deref() {
        if let Some(existing) = cfg.custom_packs.iter_mut().find(|p| p.id == lid) {
            existing.server_id = Some(summary.id.clone());
            existing.author = Some(summary.author_name.clone());
            existing.version = Some(summary.version.clone());
            existing.tags = summary.tags.clone();
            existing.downloads = Some(summary.downloads.max(0) as u64);
            existing.updated_at = Some(summary.updated_at.max(0) as u64);
            let _ = store.save_config(&cfg);
        }
    }

    Ok(summary)
}

pub async fn pull_community_addon_pack(
    http: &Client,
    store: &Store,
    server_pack_id: &str,
) -> Result<CustomAddonPack, String> {
    let detail = fetch_community_pack(http, store, server_pack_id, false).await?;
    if detail.pack.kind != "addon" {
        return Err("That community pack is not an Addon Pack.".to_string());
    }
    let parsed: ExportedAddonPack = serde_json::from_value(detail.payload)
        .map_err(|e| format!("Invalid addon pack payload: {}", e))?;
    if parsed.addons.is_empty() {
        return Err("Downloaded addon pack contains no addons.".to_string());
    }

    let mut cfg = store.load_config();
    let local_id = cfg
        .custom_packs
        .iter()
        .find(|p| p.server_id.as_deref() == Some(detail.pack.id.as_str()))
        .map(|p| p.id.clone())
        .unwrap_or_else(|| format!("community-{}", detail.pack.id));

    let custom = CustomAddonPack {
        id: local_id.clone(),
        name: detail.pack.name.clone(),
        tagline: detail.pack.tagline.clone(),
        flavor: wire_to_flavor(&detail.pack.flavor),
        addons: parsed.addons,
        server_id: Some(detail.pack.id),
        author: Some(detail.pack.author_name),
        version: Some(detail.pack.version),
        tags: detail.pack.tags,
        downloads: Some(detail.pack.downloads.max(0) as u64),
        updated_at: Some(detail.pack.updated_at.max(0) as u64),
    };

    if let Some(existing) = cfg.custom_packs.iter_mut().find(|p| p.id == local_id) {
        *existing = custom.clone();
    } else {
        cfg.custom_packs.insert(0, custom.clone());
    }
    store.save_config(&cfg)?;
    Ok(custom)
}

pub async fn publish_leveling_pack(
    http: &Client,
    store: &Store,
    guide: &GuideService,
    local_pack_id: String,
    name: String,
    tagline: String,
    description: String,
    flavor: String,
    faction: String,
    version: String,
    tags: Vec<String>,
) -> Result<CommunityPackSummary, String> {
    let sess = require_auth_session(store)?;
    let mut pack_file = guide.read_pack_file(store, Some(&local_pack_id))?;

    pack_file.pack.name = name.trim().to_string();
    pack_file.pack.tagline = tagline.trim().to_string();
    pack_file.pack.description = description.trim().to_string();
    pack_file.pack.flavor = flavor.trim().to_string();
    pack_file.pack.faction = faction.trim().to_string();
    pack_file.pack.version = version.trim().to_string();
    pack_file.pack.tags = tags.clone();
    pack_file.pack.author = sess.user.battletag.clone();
    pack_file.dataset.title = pack_file.pack.name.clone();

    let server_id = if local_pack_id == BUILTIN_LEVELING_PACK_ID {
        None
    } else {
        pack_file.pack.server_id.clone()
    };

    let server_url = effective_server_url(store);
    let resp = http
        .post(format!("{}/api/v1/packs", server_url))
        .header("Authorization", format!("Bearer {}", sess.token))
        .json(&serde_json::json!({
            "id": server_id,
            "kind": "leveling",
            "name": pack_file.pack.name,
            "tagline": pack_file.pack.tagline,
            "description": pack_file.pack.description,
            "flavor": pack_file.pack.flavor,
            "faction": pack_file.pack.faction,
            "version": pack_file.pack.version,
            "tags": tags,
            "payload": pack_file,
        }))
        .send()
        .await
        .map_err(|e| format!("Failed uploading leveling pack: {}", e))?;

    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Server rejected leveling pack upload").await);
    }

    let summary: CommunityPackSummary = resp
        .json()
        .await
        .map_err(|e| format!("Invalid upload response: {}", e))?;

    let _ = guide.update_local_pack_server_meta(
        store,
        &local_pack_id,
        &summary.id,
        &summary.author_name,
        &summary.version,
        &summary.name,
        &summary.tagline,
        &summary.description,
        &summary.flavor,
        &summary.faction,
        &summary.tags,
    );

    Ok(summary)
}

pub async fn pull_community_leveling_pack(
    http: &Client,
    store: &Store,
    guide: &GuideService,
    client: Option<&WowClient>,
    server_pack_id: &str,
    activate: bool,
) -> Result<LevelingPackSummary, String> {
    let detail = fetch_community_pack(http, store, server_pack_id, false).await?;
    if detail.pack.kind != "leveling" {
        return Err("That community pack is not a Leveling Pack.".to_string());
    }

    let raw = serde_json::to_string(&detail.payload)
        .map_err(|e| format!("Failed decoding leveling pack payload: {}", e))?;
    let mut file = GuideService::parse_leveling_pack_input(&raw)?;

    file.pack.id = detail.pack.id.clone();
    file.pack.server_id = Some(detail.pack.id);
    file.pack.name = detail.pack.name;
    file.pack.tagline = detail.pack.tagline;
    file.pack.description = detail.pack.description;
    file.pack.flavor = detail.pack.flavor;
    file.pack.faction = detail.pack.faction;
    file.pack.version = detail.pack.version;
    file.pack.tags = detail.pack.tags;
    file.pack.author = detail.pack.author_name;

    guide.save_leveling_pack_file(store, client, file, activate)
}

pub async fn delete_server_pack(
    http: &Client,
    store: &Store,
    server_pack_id: &str,
) -> Result<(), String> {
    let sess = require_auth_session(store)?;
    let server_url = effective_server_url(store);
    let resp = http
        .delete(format!("{}/api/v1/packs/{}", server_url, server_pack_id.trim()))
        .header("Authorization", format!("Bearer {}", sess.token))
        .send()
        .await
        .map_err(|e| format!("Failed contacting server: {}", e))?;

    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Failed deleting pack from server").await);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn leveling_pack_json_and_lfg1_share_code_roundtrip_with_companion_sync() {
        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().to_path_buf());
        let svc = GuideService::new(&store);

        // Export built-in Forever 1-60 pack as clean JSON
        let exported_json = svc.export_pack_json(&store, None).unwrap();
        assert!(exported_json.contains("\"format\": \"liteforge-leveling-pack\""));
        assert!(exported_json.contains("Mount Hyjal"));

        // Customize it externally and import + activate
        let mut parsed = GuideService::parse_leveling_pack_input(&exported_json).unwrap();
        parsed.pack.id = "speedrun-fork".to_string();
        parsed.pack.name = "My Custom Hyjal Speedrun".to_string();
        parsed.dataset.title = "My Custom Hyjal Speedrun".to_string();
        parsed.dataset.steps.truncate(25);

        let custom_json = serde_json::to_string(&parsed).unwrap();
        let saved = svc
            .import_pack_input(&store, None, &custom_json, true)
            .unwrap();
        assert_eq!(saved.name, "My Custom Hyjal Speedrun");
        assert_eq!(saved.step_count, 25);
        assert!(saved.is_active);
        assert_eq!(svc.get_dataset().0.steps.len(), 25);

        // Encode LFG1: compressed share code and parse back
        let share_code = svc
            .encode_pack_share_code(&store, Some(&saved.id))
            .unwrap();
        assert!(share_code.starts_with("LFG1:"));
        let reparsed = GuideService::parse_leveling_pack_input(&share_code).unwrap();
        assert_eq!(reparsed.pack.name, "My Custom Hyjal Speedrun");
        assert_eq!(reparsed.dataset.steps.len(), 25);

        // Delete custom pack falls back cleanly to Official built-in pack
        let after_del = svc.delete_local_pack(&store, None, &saved.id).unwrap();
        assert_eq!(after_del.active_pack_id, BUILTIN_LEVELING_PACK_ID);
        assert!(svc.get_dataset().0.steps.len() > 2000);
    }
}
