use crate::companion;
use crate::models::{
    WclAbilityBreakdown, WclAuthStatus, WclBossRankingCard, WclBuffSummary, WclCharacterProfile,
    WclCoachingFinding, WclLinkedCharacter, WclPullAnalysis, WclRecentReportItem,
    WclReportAnalysis, WclReportPlayer, WclZoneOption, WowClient, WowFlavor, WtfCharacter,
};
use base64::Engine;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;
use url::Url;

const WCL_TOKEN_URL: &str = "https://www.warcraftlogs.com/oauth/token";

struct CachedWclToken {
    client_id: String,
    access_token: String,
    expires_at_unix: u64,
}

pub struct WclService {
    token_cache: Mutex<Option<CachedWclToken>>,
}

impl Default for WclService {
    fn default() -> Self {
        Self::new()
    }
}

impl WclService {
    pub fn new() -> Self {
        Self {
            token_cache: Mutex::new(None),
        }
    }

    pub async fn clear_token(&self) {
        let mut guard = self.token_cache.lock().await;
        *guard = None;
    }

    pub async fn get_token(
        &self,
        http: &Client,
        client_id: &str,
        client_secret: &str,
    ) -> Result<String, String> {
        let cid = client_id.trim();
        let csec = client_secret.trim();
        if cid.is_empty() || csec.is_empty() {
            return Err(
                "Warcraft Logs API credentials are not configured yet. Click (?) for the 30-second setup guide."
                    .to_string(),
            );
        }

        let now = now_unix();
        {
            let guard = self.token_cache.lock().await;
            if let Some(cached) = guard.as_ref() {
                if cached.client_id == cid && now + 120 < cached.expires_at_unix {
                    return Ok(cached.access_token.clone());
                }
            }
        }

        let basic = base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", cid, csec));
        let resp = http
            .post(WCL_TOKEN_URL)
            .header("Authorization", format!("Basic {}", basic))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body("grant_type=client_credentials")
            .send()
            .await
            .map_err(|e| format!("Could not reach Warcraft Logs OAuth server: {}", e))?;

        let status = resp.status();
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid OAuth response from Warcraft Logs: {}", e))?;

        if !status.is_success() {
            let desc = body
                .get("error_description")
                .and_then(|v| v.as_str())
                .or_else(|| body.get("error").and_then(|v| v.as_str()))
                .unwrap_or("Invalid client credentials");
            return Err(format!(
                "Warcraft Logs rejected your API credentials ({}). Make sure Public Client was left unchecked.",
                desc
            ));
        }

        let token = body
            .get("access_token")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Warcraft Logs OAuth response did not include an access_token.".to_string())?
            .to_string();
        let expires_in = body
            .get("expires_in")
            .and_then(|v| v.as_u64())
            .unwrap_or(86_400);

        let mut guard = self.token_cache.lock().await;
        *guard = Some(CachedWclToken {
            client_id: cid.to_string(),
            access_token: token.clone(),
            expires_at_unix: now.saturating_add(expires_in),
        });

        Ok(token)
    }

    pub async fn gql(
        &self,
        http: &Client,
        token: &str,
        api_url: &str,
        query: &str,
        variables: Value,
    ) -> Result<Value, String> {
        let resp = http
            .post(api_url)
            .header("Authorization", format!("Bearer {}", token))
            .header("Content-Type", "application/json")
            .json(&json!({
                "query": query,
                "variables": variables,
            }))
            .send()
            .await
            .map_err(|e| format!("Warcraft Logs API request failed: {}", e))?;

        let status = resp.status();
        let payload: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid JSON from Warcraft Logs API (HTTP {}): {}", status, e))?;

        if let Some(errs) = payload.get("errors").and_then(|v| v.as_array()) {
            if !errs.is_empty() {
                let first_msg = errs[0]
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("GraphQL error");
                return Err(format!("Warcraft Logs API error: {}", first_msg));
            }
        }

        if !status.is_success() {
            return Err(format!("Warcraft Logs API returned HTTP {}", status));
        }

        payload
            .get("data")
            .cloned()
            .ok_or_else(|| "Warcraft Logs API returned an empty data payload.".to_string())
    }

    pub async fn check_auth_status(
        &self,
        http: &Client,
        creds: Option<(String, String, &'static str)>,
        flavor: WowFlavor,
        verify_remote: bool,
    ) -> WclAuthStatus {
        let Some((cid, csec, source)) = creds else {
            return WclAuthStatus {
                configured: false,
                source: "none".to_string(),
                client_id_preview: None,
                verified: false,
                limit_per_hour: None,
                points_spent_this_hour: None,
                points_reset_in_sec: None,
                error: None,
            };
        };

        let preview = mask_client_id(&cid);
        if !verify_remote {
            return WclAuthStatus {
                configured: true,
                source: source.to_string(),
                client_id_preview: Some(preview),
                verified: false,
                limit_per_hour: None,
                points_spent_this_hour: None,
                points_reset_in_sec: None,
                error: None,
            };
        }

        match self.get_token(http, &cid, &csec).await {
            Ok(token) => {
                let api_url = api_url_for_flavor(flavor, None);
                let q = "query { rateLimitData { limitPerHour pointsSpentThisHour pointsResetIn } }";
                match self.gql(http, &token, api_url, q, json!({})).await {
                    Ok(data) => {
                        let rl = &data["rateLimitData"];
                        WclAuthStatus {
                            configured: true,
                            source: source.to_string(),
                            client_id_preview: Some(preview),
                            verified: true,
                            limit_per_hour: rl["limitPerHour"].as_u64().map(|v| v as u32),
                            points_spent_this_hour: rl["pointsSpentThisHour"].as_f64(),
                            points_reset_in_sec: rl["pointsResetIn"].as_u64().map(|v| v as u32),
                            error: None,
                        }
                    }
                    Err(e) => WclAuthStatus {
                        configured: true,
                        source: source.to_string(),
                        client_id_preview: Some(preview),
                        verified: false,
                        limit_per_hour: None,
                        points_spent_this_hour: None,
                        points_reset_in_sec: None,
                        error: Some(e),
                    },
                }
            }
            Err(e) => WclAuthStatus {
                configured: true,
                source: source.to_string(),
                client_id_preview: Some(preview),
                verified: false,
                limit_per_hour: None,
                points_spent_this_hour: None,
                points_reset_in_sec: None,
                error: Some(e),
            },
        }
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn mask_client_id(cid: &str) -> String {
    let trimmed = cid.trim();
    if trimmed.len() <= 8 {
        return "••••••••".to_string();
    }
    format!("{}…{}", &trimmed[..4], &trimmed[trimmed.len() - 4..])
}

pub fn api_url_for_flavor(flavor: WowFlavor, subdomain_hint: Option<&str>) -> &'static str {
    if let Some(sub) = subdomain_hint {
        match sub.to_ascii_lowercase().as_str() {
            "vanilla" | "sod" => return "https://vanilla.warcraftlogs.com/api/v2/client",
            "classic" => return "https://classic.warcraftlogs.com/api/v2/client",
            "fresh" | "forever" => return "https://fresh.warcraftlogs.com/api/v2/client",
            "www" => return "https://www.warcraftlogs.com/api/v2/client",
            _ => {}
        }
    }
    match flavor {
        WowFlavor::Forever | WowFlavor::ClassicAnniversary => {
            "https://fresh.warcraftlogs.com/api/v2/client"
        }
        WowFlavor::ClassicEra => "https://vanilla.warcraftlogs.com/api/v2/client",
        WowFlavor::Classic | WowFlavor::ClassicPtr => {
            "https://classic.warcraftlogs.com/api/v2/client"
        }
        _ => "https://www.warcraftlogs.com/api/v2/client",
    }
}

pub fn web_base_for_flavor(flavor: WowFlavor, subdomain_hint: Option<&str>) -> &'static str {
    if let Some(sub) = subdomain_hint {
        match sub.to_ascii_lowercase().as_str() {
            "forever" => return "https://forever.warcraftlogs.com",
            "fresh" => return "https://fresh.warcraftlogs.com",
            "vanilla" => return "https://vanilla.warcraftlogs.com",
            "sod" => return "https://sod.warcraftlogs.com",
            "classic" => return "https://classic.warcraftlogs.com",
            "www" => return "https://www.warcraftlogs.com",
            _ => {}
        }
    }
    match flavor {
        WowFlavor::Forever => "https://forever.warcraftlogs.com",
        WowFlavor::ClassicAnniversary => "https://fresh.warcraftlogs.com",
        WowFlavor::ClassicEra => "https://vanilla.warcraftlogs.com",
        WowFlavor::Classic | WowFlavor::ClassicPtr => "https://classic.warcraftlogs.com",
        _ => "https://www.warcraftlogs.com",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedReportInput {
    pub code: String,
    pub subdomain: Option<String>,
    pub fight_id: Option<u32>,
}

/// Parses a Warcraft Logs report URL or bare report code (`mRpPBynhgdXG84fk` or `a:AbCd...`).
pub fn parse_report_input(raw: &str) -> Result<ParsedReportInput, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Paste a Warcraft Logs report URL or 16-character report code.".to_string());
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.contains("warcraftlogs.com") {
        let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            trimmed.to_string()
        } else {
            format!("https://{}", trimmed)
        };
        let parsed = Url::parse(&with_scheme)
            .map_err(|_| "That doesn't look like a valid Warcraft Logs URL.".to_string())?;
        let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
        let subdomain = host
            .strip_suffix(".warcraftlogs.com")
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());

        let segments: Vec<&str> = parsed
            .path_segments()
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();

        let code = if let Some(idx) = segments.iter().position(|s| s.eq_ignore_ascii_case("reports")) {
            segments.get(idx + 1).copied()
        } else {
            None
        }
        .ok_or_else(|| {
            "That URL isn't a Warcraft Logs report link (expected /reports/<CODE>).".to_string()
        })?;

        if !is_valid_report_code(code) {
            return Err("Report code in URL looks malformed.".to_string());
        }

        let mut fight_id: Option<u32> = None;
        for (k, v) in parsed.query_pairs() {
            if k.eq_ignore_ascii_case("fight") {
                if let Ok(fid) = v.trim().parse::<u32>() {
                    fight_id = Some(fid);
                }
            }
        }
        if fight_id.is_none() {
            if let Some(frag) = parsed.fragment() {
                for part in frag.split('&') {
                    if let Some((k, v)) = part.split_once('=') {
                        if k.trim().eq_ignore_ascii_case("fight") {
                            if let Ok(fid) = v.trim().parse::<u32>() {
                                fight_id = Some(fid);
                            }
                        }
                    }
                }
            }
        }

        return Ok(ParsedReportInput {
            code: code.to_string(),
            subdomain,
            fight_id,
        });
    }

    if is_valid_report_code(trimmed) {
        return Ok(ParsedReportInput {
            code: trimmed.to_string(),
            subdomain: None,
            fight_id: None,
        });
    }

    Err("Enter a full Warcraft Logs report URL or a valid 16-character report code.".to_string())
}

fn is_valid_report_code(s: &str) -> bool {
    let core = s.strip_prefix("a:").unwrap_or(s);
    core.len() >= 12 && core.len() <= 24 && core.chars().all(|c| c.is_ascii_alphanumeric())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedCharacterInput {
    ById {
        id: u64,
        subdomain: Option<String>,
    },
    BySlug {
        region: String,
        server_slug: String,
        name: String,
        subdomain: Option<String>,
    },
}

/// Parses a WCL character URL (`/character/id/114362380` or `/character/us/pvp/blackhearts%20shadow`) or numeric ID.
pub fn parse_character_input(raw: &str) -> Option<ParsedCharacterInput> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(id) = trimmed.parse::<u64>() {
            if id > 0 {
                return Some(ParsedCharacterInput::ById {
                    id,
                    subdomain: None,
                });
            }
        }
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.contains("warcraftlogs.com/character/") {
        let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            trimmed.to_string()
        } else {
            format!("https://{}", trimmed)
        };
        let parsed = Url::parse(&with_scheme).ok()?;
        let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
        let subdomain = host
            .strip_suffix(".warcraftlogs.com")
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
        let segments: Vec<&str> = parsed
            .path_segments()
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();
        let c_idx = segments.iter().position(|s| s.eq_ignore_ascii_case("character"))?;
        if segments.get(c_idx + 1).map(|s| s.eq_ignore_ascii_case("id")) == Some(true) {
            let id = segments.get(c_idx + 2)?.parse::<u64>().ok()?;
            return Some(ParsedCharacterInput::ById { id, subdomain });
        }
        if let (Some(reg), Some(srv), Some(nm)) = (
            segments.get(c_idx + 1),
            segments.get(c_idx + 2),
            segments.get(c_idx + 3),
        ) {
            let decoded_name = urlencoding_decode(nm);
            return Some(ParsedCharacterInput::BySlug {
                region: reg.to_ascii_lowercase(),
                server_slug: srv.to_ascii_lowercase(),
                name: decoded_name,
                subdomain,
            });
        }
    }
    None
}

fn urlencoding_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h1), Some(h2)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((h1 << 4) | h2) as u8);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn slugify_server(realm: &str) -> String {
    let mut out = String::new();
    let mut last_hyphen = false;
    for ch in realm.trim().chars() {
        if ch == '\'' || ch == '’' {
            continue;
        }
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            last_hyphen = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !out.is_empty() && !last_hyphen
        {
            out.push('-');
            last_hyphen = true;
        }
    }
    out.trim_matches('-').to_string()
}

pub fn wcl_class_id_to_name(class_id: u32) -> &'static str {
    match class_id {
        1 => "DeathKnight",
        2 => "Druid",
        3 => "Hunter",
        4 => "Mage",
        5 => "Monk",
        6 => "Paladin",
        7 => "Priest",
        8 => "Rogue",
        9 => "Shaman",
        10 => "Warlock",
        11 => "Warrior",
        12 => "DemonHunter",
        13 => "Evoker",
        _ => "Unknown",
    }
}

/// Discovers local characters from `<client.path>/WTF/Account/<Acc>/<Realm>/<Char>/`
/// and overlays class/level from `LiteForgeCompanion.lua` + saved WCL character IDs.
pub fn discover_wtf_characters(
    client: &WowClient,
    linked: &[WclLinkedCharacter],
) -> Vec<WtfCharacter> {
    let ts_snap = companion::read_tradeskill_cooldowns(client);
    let mut companion_meta: HashMap<(String, String), (String, u32)> = HashMap::new();
    for ch in &ts_snap.characters {
        companion_meta.insert(
            (ch.realm.to_ascii_lowercase(), ch.name.to_ascii_lowercase()),
            (ch.class_file.clone(), ch.level),
        );
    }

    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut chars: Vec<WtfCharacter> = Vec::new();

    let account_root = Path::new(&client.path).join("WTF").join("Account");
    if let Ok(acc_entries) = fs::read_dir(&account_root) {
        for acc_ent in acc_entries.flatten() {
            let acc_path = acc_ent.path();
            if !acc_path.is_dir() {
                continue;
            }
            let acc_name = acc_ent.file_name().to_string_lossy().to_string();
            if acc_name.starts_with('.') || acc_name.eq_ignore_ascii_case("SavedVariables") {
                continue;
            }
            let Ok(realm_entries) = fs::read_dir(&acc_path) else {
                continue;
            };
            for realm_ent in realm_entries.flatten() {
                let realm_path = realm_ent.path();
                if !realm_path.is_dir() {
                    continue;
                }
                let realm_name = realm_ent.file_name().to_string_lossy().to_string();
                if realm_name.starts_with('.')
                    || realm_name.eq_ignore_ascii_case("SavedVariables")
                    || realm_name.eq_ignore_ascii_case("macros-cache.txt")
                {
                    continue;
                }
                let Ok(char_entries) = fs::read_dir(&realm_path) else {
                    continue;
                };
                for char_ent in char_entries.flatten() {
                    let char_path = char_ent.path();
                    if !char_path.is_dir() {
                        continue;
                    }
                    let char_name = char_ent.file_name().to_string_lossy().to_string();
                    if char_name.starts_with('.')
                        || char_name.eq_ignore_ascii_case("SavedVariables")
                        || char_name.eq_ignore_ascii_case("Unknown")
                    {
                        continue;
                    }
                    let key = (
                        realm_name.to_ascii_lowercase(),
                        char_name.to_ascii_lowercase(),
                    );
                    if !seen.insert(key.clone()) {
                        continue;
                    }

                    let (mut class_file, level) = companion_meta
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| ("UNKNOWN".to_string(), 0));

                    let linked_match = linked.iter().find(|lc| {
                        lc.name.eq_ignore_ascii_case(&char_name)
                            && (lc.flavor == client.flavor
                                || lc.server_name.eq_ignore_ascii_case(&realm_name)
                                || slugify_server(&realm_name) == lc.server_slug)
                    });
                    if class_file == "UNKNOWN" {
                        if let Some(lm) = linked_match {
                            class_file = lm.class_name.to_ascii_uppercase();
                        }
                    }

                    chars.push(WtfCharacter {
                        name: char_name,
                        realm: realm_name.clone(),
                        class_file,
                        level,
                        account: acc_name.clone(),
                        wcl_character_id: linked_match.map(|l| l.id),
                    });
                }
            }
        }
    }

    // Also include any linked WCL characters for this flavor even if played on another PC
    for lc in linked {
        if lc.flavor == client.flavor {
            let key = (
                lc.server_name.to_ascii_lowercase(),
                lc.name.to_ascii_lowercase(),
            );
            if seen.insert(key) {
                chars.push(WtfCharacter {
                    name: lc.name.clone(),
                    realm: lc.server_name.clone(),
                    class_file: lc.class_name.to_ascii_uppercase(),
                    level: 0,
                    account: "WCL".to_string(),
                    wcl_character_id: Some(lc.id),
                });
            }
        }
    }

    chars.sort_by(|a, b| {
        b.wcl_character_id
            .is_some()
            .cmp(&a.wcl_character_id.is_some())
            .then_with(|| b.level.cmp(&a.level))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    chars
}

/// Fetches a character's raid scorecard, recent reports, and 90%/95%/99% boss DPS targets.
#[allow(clippy::too_many_arguments)]
pub async fn fetch_character_profile(
    wcl: &WclService,
    http: &Client,
    token: &str,
    flavor: WowFlavor,
    character_id: Option<u64>,
    name: Option<&str>,
    realm: Option<&str>,
    region: Option<&str>,
    zone_id: Option<u32>,
    linked: &[WclLinkedCharacter],
) -> Result<(WclCharacterProfile, WclLinkedCharacter), String> {
    let mut resolved_id = character_id;
    let mut subdomain_hint: Option<String> = None;
    let mut slug_lookup: Option<(String, String, String)> = None;

    if let Some(raw_name) = name {
        if let Some(parsed) = parse_character_input(raw_name) {
            match parsed {
                ParsedCharacterInput::ById { id, subdomain } => {
                    resolved_id = Some(id);
                    subdomain_hint = subdomain;
                }
                ParsedCharacterInput::BySlug {
                    region: r,
                    server_slug: s,
                    name: n,
                    subdomain,
                } => {
                    subdomain_hint = subdomain;
                    slug_lookup = Some((n, s, r));
                }
            }
        }
    }

    if resolved_id.is_none() && slug_lookup.is_none() {
        let cname = name.map(|s| s.trim()).filter(|s| !s.is_empty()).ok_or_else(|| {
            "Select a character or paste your Warcraft Logs character/report URL.".to_string()
        })?;
        // Check saved linked characters first
        if let Some(found) = linked.iter().find(|lc| {
            lc.name.eq_ignore_ascii_case(cname)
                && (lc.flavor == flavor
                    || realm
                        .map(|r| {
                            lc.server_name.eq_ignore_ascii_case(r)
                                || lc.server_slug == slugify_server(r)
                        })
                        .unwrap_or(true))
        }) {
            resolved_id = Some(found.id);
        } else {
            let srv = realm
                .map(slugify_server)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "pvp".to_string());
            let reg = region
                .map(|r| r.trim().to_ascii_lowercase())
                .filter(|r| !r.is_empty())
                .unwrap_or_else(|| "us".to_string());
            slug_lookup = Some((cname.to_string(), srv, reg));
        }
    }

    let api_url = api_url_for_flavor(flavor, subdomain_hint.as_deref());
    let web_base = web_base_for_flavor(flavor, subdomain_hint.as_deref());

    // 1. Fetch character base metadata + recentReports + available raid zones
    let char_val = if let Some(cid) = resolved_id {
        let q = r#"
        query($id: Int!) {
          characterData {
            character(id: $id) {
              id
              name
              classID
              level
              server { name slug region { slug compactName } }
              recentReports(limit: 10) {
                data { code title startTime endTime zone { id name } }
              }
            }
          }
        }
        "#;
        let data = wcl.gql(http, token, api_url, q, json!({ "id": cid })).await?;
        data["characterData"]["character"].clone()
    } else if let Some((cname, sslug, sreg)) = &slug_lookup {
        let q = r#"
        query($name: String!, $server: String!, $region: String!) {
          characterData {
            character(name: $name, serverSlug: $server, serverRegion: $region) {
              id
              name
              classID
              level
              server { name slug region { slug compactName } }
              recentReports(limit: 10) {
                data { code title startTime endTime zone { id name } }
              }
            }
          }
        }
        "#;
        let data = wcl
            .gql(
                http,
                token,
                api_url,
                q,
                json!({ "name": cname, "server": sslug, "region": sreg }),
            )
            .await?;
        data["characterData"]["character"].clone()
    } else {
        Value::Null
    };

    if char_val.is_null() {
        if flavor == WowFlavor::Forever {
            return Err(
                "WoW Forever characters must be linked once via a Raid Report URL or your WCL Character URL (e.g. forever.warcraftlogs.com/character/id/...). Paste any report you appeared in under 'Report Coach' and LiteForge will link your character automatically!"
                    .to_string(),
            );
        }
        return Err(
            "Character not found on Warcraft Logs. Check character name, realm, and region—or paste a WCL report URL you appeared in."
                .to_string(),
        );
    }

    let cid = char_val["id"].as_u64().unwrap_or(0);
    let cname = char_val["name"].as_str().unwrap_or("Unknown").to_string();
    let class_id = char_val["classID"].as_u64().unwrap_or(0) as u32;
    let class_name = wcl_class_id_to_name(class_id).to_string();
    let level = char_val["level"].as_u64().unwrap_or(0) as u32;
    let server_name = char_val["server"]["name"]
        .as_str()
        .unwrap_or("Unknown")
        .to_string();
    let server_slug = char_val["server"]["slug"]
        .as_str()
        .unwrap_or("unknown")
        .to_string();
    let region_slug = char_val["server"]["region"]["compactName"]
        .as_str()
        .or_else(|| char_val["server"]["region"]["slug"].as_str())
        .unwrap_or("US")
        .to_string();

    let mut recent_reports = Vec::new();
    if let Some(arr) = char_val["recentReports"]["data"].as_array() {
        for r in arr {
            let code = r["code"].as_str().unwrap_or("").to_string();
            if code.is_empty() {
                continue;
            }
            let zid = r["zone"]["id"].as_u64().unwrap_or(0) as u32;
            let zname = r["zone"]["name"]
                .as_str()
                .unwrap_or("Raid / Dungeon")
                .to_string();
            recent_reports.push(WclRecentReportItem {
                web_url: format!("{}/reports/{}", web_base, code),
                code,
                title: r["title"].as_str().unwrap_or("Raid Report").to_string(),
                start_time: r["startTime"].as_u64().unwrap_or(0),
                end_time: r["endTime"].as_u64().unwrap_or(0),
                zone_id: zid,
                zone_name: zname,
            });
        }
    }

    // 2. Discover available raid zones for this flavor
    let zones_list = fetch_available_zones(wcl, http, token, api_url, flavor).await;

    // Pick active zone: explicit zone_id -> first recent raid report's zone (non-Dungeons) -> first available raid zone
    let active_zone_id = zone_id
        .or_else(|| {
            recent_reports
                .iter()
                .find(|r| {
                    r.zone_id > 0
                        && !r.zone_name.eq_ignore_ascii_case("Dungeons")
                        && zones_list.iter().any(|z| z.id == r.zone_id)
                })
                .map(|r| r.zone_id)
        })
        .or_else(|| {
            recent_reports
                .iter()
                .find(|r| r.zone_id > 0 && !r.zone_name.eq_ignore_ascii_case("Dungeons"))
                .map(|r| r.zone_id)
        })
        .or_else(|| zones_list.first().map(|z| z.id))
        .unwrap_or(3003);

    let active_zone_name = zones_list
        .iter()
        .find(|z| z.id == active_zone_id)
        .map(|z| z.name.clone())
        .or_else(|| {
            recent_reports
                .iter()
                .find(|r| r.zone_id == active_zone_id)
                .map(|r| r.zone_name.clone())
        })
        .unwrap_or_else(|| format!("Zone #{}", active_zone_id));

    // 3. Fetch zoneRankings for the active raid zone
    let q_zr = r#"
    query($id: Int!, $zid: Int!) {
      characterData {
        character(id: $id) {
          zoneRankings(zoneID: $zid, metric: dps)
        }
      }
    }
    "#;
    let zr_data = wcl
        .gql(
            http,
            token,
            api_url,
            q_zr,
            json!({ "id": cid, "zid": active_zone_id }),
        )
        .await?;
    let zr = &zr_data["characterData"]["character"]["zoneRankings"];

    let best_avg = zr["bestPerformanceAverage"].as_f64();
    let median_avg = zr["medianPerformanceAverage"].as_f64();
    let all_stars_first = zr["allStars"].as_array().and_then(|a| a.first());
    let all_stars_rank = all_stars_first
        .and_then(|a| a["rank"].as_u64())
        .map(|v| v as u32);
    let all_stars_percent = all_stars_first.and_then(|a| a["rankPercent"].as_f64());

    let mut bosses: Vec<WclBossRankingCard> = Vec::new();
    let mut benchmark_targets: Vec<(u32, String, Option<u32>)> = Vec::new();

    if let Some(r_arr) = zr["rankings"].as_array() {
        for r in r_arr {
            let enc_id = r["encounter"]["id"].as_u64().unwrap_or(0) as u32;
            let enc_name = r["encounter"]["name"]
                .as_str()
                .unwrap_or("Boss")
                .to_string();
            let rank_pct = r["rankPercent"].as_f64();
            let med_pct = r["medianPercent"].as_f64();
            let best_dps = r["bestAmount"].as_f64().unwrap_or(0.0);
            let total_kills = r["totalKills"].as_u64().unwrap_or(0) as u32;
            let fastest_ms = r["fastestKill"].as_u64().filter(|&v| v > 0);
            let spec = r["bestSpec"]
                .as_str()
                .or_else(|| r["spec"].as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty());
            let total_parses = r["allStars"]["total"].as_u64().map(|v| v as u32);

            if let Some(sp) = &spec {
                if enc_id > 0 && class_name != "Unknown" {
                    benchmark_targets.push((enc_id, sp.clone(), total_parses));
                }
            }

            bosses.push(WclBossRankingCard {
                encounter_id: enc_id,
                encounter_name: enc_name,
                rank_percent: rank_pct,
                median_percent: med_pct,
                best_dps,
                total_kills,
                fastest_kill_ms: fastest_ms,
                spec,
                target_90_dps: None,
                target_95_dps: None,
                target_99_dps: None,
                next_tier_label: None,
                dps_to_next_tier: None,
            });
        }
    }

    // 4. Fetch 90% / 95% / 99% DPS cutoffs for bosses with a known spec
    let cutoffs =
        fetch_percentile_cutoffs_batch(wcl, http, token, api_url, &class_name, &benchmark_targets)
            .await;

    for b in &mut bosses {
        if let Some((d90, d95, d99)) = cutoffs.get(&b.encounter_id).copied() {
            b.target_90_dps = d90;
            b.target_95_dps = d95;
            b.target_99_dps = d99;
            let pct = b.rank_percent.unwrap_or(0.0);
            if pct < 90.0 {
                if let Some(t) = d90 {
                    if t > b.best_dps {
                        b.next_tier_label = Some("90%".to_string());
                        b.dps_to_next_tier = Some(t - b.best_dps);
                    }
                }
            } else if pct < 95.0 {
                if let Some(t) = d95 {
                    if t > b.best_dps {
                        b.next_tier_label = Some("95%".to_string());
                        b.dps_to_next_tier = Some(t - b.best_dps);
                    }
                }
            } else if pct < 99.0 {
                if let Some(t) = d99 {
                    if t > b.best_dps {
                        b.next_tier_label = Some("99%".to_string());
                        b.dps_to_next_tier = Some(t - b.best_dps);
                    }
                }
            }
        }
    }

    let linked_record = WclLinkedCharacter {
        id: cid,
        name: cname.clone(),
        server_name: server_name.clone(),
        server_slug: server_slug.clone(),
        region: region_slug.clone(),
        class_name: class_name.clone(),
        flavor,
    };

    let profile = WclCharacterProfile {
        id: cid,
        name: cname,
        class_name,
        level,
        server_name,
        server_slug,
        region: region_slug,
        web_url: format!("{}/character/id/{}", web_base, cid),
        claim_url: format!("{}/profile", web_base),
        zone_id: active_zone_id,
        zone_name: active_zone_name,
        available_zones: zones_list,
        best_avg,
        median_avg,
        all_stars_rank,
        all_stars_percent,
        bosses,
        recent_reports,
    };

    Ok((profile, linked_record))
}

async fn fetch_available_zones(
    wcl: &WclService,
    http: &Client,
    token: &str,
    api_url: &str,
    flavor: WowFlavor,
) -> Vec<WclZoneOption> {
    let mut out = Vec::new();
    if flavor == WowFlavor::Forever {
        let q = r#"
        query {
          worldData {
            expansion(id: 3001) {
              zones { id name encounters { id } }
            }
          }
        }
        "#;
        if let Ok(data) = wcl.gql(http, token, api_url, q, json!({})).await {
            if let Some(arr) = data["worldData"]["expansion"]["zones"].as_array() {
                // Keep real raid zones (prefer primary raid IDs 3001..3004 first, skip Complete Raid meta-zones)
                let mut seen_names = HashSet::new();
                let mut sorted_zones: Vec<&Value> = arr.iter().collect();
                sorted_zones.sort_by_key(|z| z["id"].as_u64().unwrap_or(99999));
                for z in sorted_zones {
                    let id = z["id"].as_u64().unwrap_or(0) as u32;
                    let name = z["name"].as_str().unwrap_or("").trim().to_string();
                    let enc_cnt = z["encounters"].as_array().map(|a| a.len()).unwrap_or(0);
                    if id == 0
                        || enc_cnt == 0
                        || name.contains("Complete Raid")
                        || name.eq_ignore_ascii_case("Dungeons")
                    {
                        continue;
                    }
                    let label = if seen_names.insert(name.to_ascii_lowercase()) {
                        name
                    } else {
                        format!("{} (#{})", name, id)
                    };
                    out.push(WclZoneOption {
                        id,
                        name: label,
                        encounter_count: enc_cnt,
                    });
                }
            }
        }
        // Put multi-boss raids (Barrow Deeps, Hyjal Summit) ahead of 1-boss lairs
        out.sort_by(|a, b| {
            (b.encounter_count > 1)
                .cmp(&(a.encounter_count > 1))
                .then_with(|| b.id.cmp(&a.id))
        });
        return out;
    }

    let q = r#"
    query {
      worldData {
        expansions {
          id
          zones { id name encounters { id } }
        }
      }
    }
    "#;
    if let Ok(data) = wcl.gql(http, token, api_url, q, json!({})).await {
        if let Some(exps) = data["worldData"]["expansions"].as_array() {
            for exp in exps.iter().take(2) {
                if let Some(zones) = exp["zones"].as_array() {
                    for z in zones {
                        let id = z["id"].as_u64().unwrap_or(0) as u32;
                        let name = z["name"].as_str().unwrap_or("").trim().to_string();
                        let enc_cnt = z["encounters"].as_array().map(|a| a.len()).unwrap_or(0);
                        if id == 0
                            || enc_cnt == 0
                            || name.contains("Complete Raid")
                            || name.contains("Dungeons")
                        {
                            continue;
                        }
                        out.push(WclZoneOption {
                            id,
                            name,
                            encounter_count: enc_cnt,
                        });
                    }
                }
            }
        }
    }
    out.truncate(16);
    out
}

/// Fetches 90%, 95%, and 99% DPS cutoffs per encounter for `(className, specName)`.
async fn fetch_percentile_cutoffs_batch(
    wcl: &WclService,
    http: &Client,
    token: &str,
    api_url: &str,
    class_name: &str,
    targets: &[(u32, String, Option<u32>)],
) -> HashMap<u32, (Option<f64>, Option<f64>, Option<f64>)> {
    let mut out = HashMap::new();
    let mut unique: HashMap<u32, (String, Option<u32>)> = HashMap::new();
    for (enc_id, spec, tot) in targets {
        unique
            .entry(*enc_id)
            .or_insert_with(|| (spec.clone(), *tot));
    }
    if unique.is_empty() {
        return out;
    }

    // Build one batched query fetching page 1 + estimated 90% and 95% pages (capped inside WCL's 20-page limit)
    let mut fields = Vec::new();
    let mut meta_plan: Vec<(u32, u32, usize, u32, usize, u32, usize)> = Vec::new();
    for (&enc_id, (spec, total_opt)) in &unique {
        let est_total = total_opt.unwrap_or(2000).max(50);
        let rk90 = ((est_total as f64 * 0.10).round() as u32).max(1);
        let rk95 = ((est_total as f64 * 0.05).round() as u32).max(1);
        let rk99 = ((est_total as f64 * 0.01).round() as u32).max(1);

        let (p90, i90) = (((rk90 - 1) / 100 + 1).min(20), ((rk90 - 1) % 100) as usize);
        let (p95, i95) = (((rk95 - 1) / 100 + 1).min(20), ((rk95 - 1) % 100) as usize);
        let (p99, i99) = (((rk99 - 1) / 100 + 1).min(20), ((rk99 - 1) % 100) as usize);

        let mut pages = vec![p90, p95, p99];
        pages.sort_unstable();
        pages.dedup();

        let mut sub = Vec::new();
        for pg in pages {
            sub.push(format!(
                "p{pg}: characterRankings(className: \"{cls}\", specName: \"{sp}\", metric: dps, page: {pg})",
                pg = pg,
                cls = escape_gql_str(class_name),
                sp = escape_gql_str(spec),
            ));
        }
        fields.push(format!(
            "e{enc}: encounter(id: {enc}) {{ {sub} }}",
            enc = enc_id,
            sub = sub.join(" ")
        ));
        meta_plan.push((enc_id, p90, i90, p95, i95, p99, i99));
    }

    let q = format!("query {{ worldData {{ {} }} }}", fields.join(" "));
    if let Ok(data) = wcl.gql(http, token, api_url, &q, json!({})).await {
        let wd = &data["worldData"];
        for (enc_id, p90, i90, p95, i95, p99, i99) in meta_plan {
            let node = &wd[format!("e{}", enc_id)];
            let d90 = extract_rank_dps(&node[format!("p{}", p90)], i90);
            let d95 = extract_rank_dps(&node[format!("p{}", p95)], i95);
            let d99 = extract_rank_dps(&node[format!("p{}", p99)], i99);
            out.insert(enc_id, (d90, d95, d99));
        }
    }

    out
}

fn extract_rank_dps(page_val: &Value, idx: usize) -> Option<f64> {
    let arr = page_val["rankings"].as_array()?;
    if arr.is_empty() {
        return None;
    }
    let target = arr.get(idx).or_else(|| arr.last())?;
    target["amount"].as_f64()
}

fn escape_gql_str(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '_' || *c == '-')
        .collect()
}

// --- Deep Report & Pull-by-Pull Parse Coaching Engine ---

#[derive(Default, Clone)]
struct TopBossBenchmark {
    top1_dps: Option<f64>,
    top1_player: Option<String>,
    target_90_dps: Option<f64>,
    target_95_dps: Option<f64>,
    target_99_dps: Option<f64>,
    off_target_pct: Option<f64>,
    ability_shares: HashMap<u32, (String, f64, f64, Option<f64>)>, // id -> (name, share_pct, cpm, ticks_per_cast)
    consumable_buffs: Vec<(u32, String)>,
    has_temp_weapon_enchant: bool,
    enchanted_slots: HashMap<usize, u32>, // gear slot idx -> permEnchant
}

pub async fn analyze_report(
    wcl: &WclService,
    http: &Client,
    token: &str,
    flavor: WowFlavor,
    report_input: &str,
    requested_player: Option<&str>,
    wtf_chars: &[WtfCharacter],
) -> Result<(WclReportAnalysis, Vec<WclLinkedCharacter>), String> {
    let parsed = parse_report_input(report_input)?;
    let api_url = api_url_for_flavor(flavor, parsed.subdomain.as_deref());
    let web_base = web_base_for_flavor(flavor, parsed.subdomain.as_deref());

    // 1. Fetch Report Overview, Actors, Abilities, Fights, Rankings, CombatantInfo, Deaths
    let q_overview = r#"
    query($code: String!) {
      reportData {
        report(code: $code) {
          title
          startTime
          endTime
          zone { id name }
          masterData {
            actors(type: "Player") { id name subType server }
            npcs: actors(type: "NPC") { id gameID name subType }
            abilities { gameID name type }
          }
          fights {
            id
            encounterID
            name
            kill
            startTime
            endTime
            bossPercentage
            fightPercentage
            friendlyPlayers
          }
          rankings
        }
      }
    }
    "#;

    let ov_data = wcl
        .gql(http, token, api_url, q_overview, json!({ "code": parsed.code }))
        .await?;
    let rep = &ov_data["reportData"]["report"];
    if rep.is_null() {
        return Err(
            "Report not found on Warcraft Logs (check the report code or whether it is marked private)."
                .to_string(),
        );
    }

    let title = rep["title"].as_str().unwrap_or("Raid Report").to_string();
    let start_time = rep["startTime"].as_u64().unwrap_or(0);
    let mut zone_name = rep["zone"]["name"]
        .as_str()
        .unwrap_or("Raid")
        .to_string();

    let mut ability_names: HashMap<u32, String> = HashMap::new();
    if let Some(abs) = rep["masterData"]["abilities"].as_array() {
        for a in abs {
            if let (Some(id), Some(nm)) = (a["gameID"].as_u64(), a["name"].as_str()) {
                ability_names.insert(id as u32, nm.to_string());
            }
        }
    }

    // Parse rankings per fight to extract spec, parse %, totalParses, and WCL character IDs
    // Map: (fight_id, player_name_lower) -> (parse_pct, spec, wcl_char_id, total_parses)
    let mut rank_lookup: HashMap<(u32, String), (Option<f64>, Option<String>, Option<u64>, Option<u32>)> =
        HashMap::new();
    let mut char_meta_by_name: HashMap<String, (Option<u64>, Option<String>, Option<String>)> =
        HashMap::new(); // lower name -> (wcl_id, spec, server)
    let mut discovered_links: Vec<WclLinkedCharacter> = Vec::new();

    if let Some(r_fights) = rep["rankings"]["data"].as_array() {
        for rf in r_fights {
            let fid = rf["fightID"].as_u64().unwrap_or(0) as u32;
            if let Some(roles) = rf["roles"].as_object() {
                for (_role_key, rinfo) in roles {
                    if let Some(chars) = rinfo["characters"].as_array() {
                        for ch in chars {
                            let Some(nm) = ch["name"].as_str() else {
                                continue;
                            };
                            let lower = nm.to_ascii_lowercase();
                            let pct = ch["rankPercent"].as_f64();
                            let spec = ch["spec"].as_str().map(|s| s.to_string());
                            let wcl_id = ch["id"].as_u64().filter(|&v| v > 0);
                            let tot_parses = ch["totalParses"].as_u64().map(|v| v as u32);
                            let srv_name = ch["server"]["name"].as_str().map(|s| s.to_string());
                            let reg_name = ch["server"]["region"].as_str().map(|s| s.to_string());
                            let cls_name = ch["class"].as_str().unwrap_or("Unknown").to_string();

                            rank_lookup.insert((fid, lower.clone()), (pct, spec.clone(), wcl_id, tot_parses));
                            char_meta_by_name
                                .entry(lower)
                                .and_modify(|e| {
                                    if e.0.is_none() {
                                        e.0 = wcl_id;
                                    }
                                    if e.1.is_none() {
                                        e.1 = spec.clone();
                                    }
                                    if e.2.is_none() {
                                        e.2 = srv_name.clone();
                                    }
                                })
                                .or_insert((wcl_id, spec, srv_name.clone()));

                            if let (Some(cid), Some(sname)) = (wcl_id, srv_name) {
                                if wtf_chars
                                    .iter()
                                    .any(|w| w.name.eq_ignore_ascii_case(nm))
                                    && !discovered_links.iter().any(|l| l.id == cid)
                                {
                                    discovered_links.push(WclLinkedCharacter {
                                        id: cid,
                                        name: nm.to_string(),
                                        server_slug: slugify_server(&sname),
                                        server_name: sname,
                                        region: reg_name.unwrap_or_else(|| "US".to_string()),
                                        class_name: cls_name,
                                        flavor,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Collect boss fights (encounterID > 0). Ignore 0-2s zone-header stub pulls with <= 2 players if real boss pulls exist.
    let raw_fights = rep["fights"].as_array().cloned().unwrap_or_default();
    let mut boss_fights: Vec<Value> = raw_fights
        .into_iter()
        .filter(|f| f["encounterID"].as_u64().unwrap_or(0) > 0)
        .collect();
    if boss_fights.len() > 1 {
        let has_raid_boss = boss_fights.iter().any(|f| {
            let dur = f["endTime"].as_f64().unwrap_or(0.0) - f["startTime"].as_f64().unwrap_or(0.0);
            let pcnt = f["friendlyPlayers"].as_array().map(|a| a.len()).unwrap_or(0);
            dur >= 15_000.0 && pcnt >= 4
        });
        if has_raid_boss {
            boss_fights.retain(|f| {
                let dur =
                    f["endTime"].as_f64().unwrap_or(0.0) - f["startTime"].as_f64().unwrap_or(0.0);
                let pcnt = f["friendlyPlayers"].as_array().map(|a| a.len()).unwrap_or(0);
                dur >= 10_000.0 && pcnt >= 3
            });
        }
    }

    if boss_fights.is_empty() {
        return Err("This report doesn't contain any boss pulls (only trash or short stub fights).".to_string());
    }

    // Collect friendly player actors participating in at least one boss pull
    let mut boss_player_ids: HashSet<u32> = HashSet::new();
    for f in &boss_fights {
        if let Some(arr) = f["friendlyPlayers"].as_array() {
            for pid in arr {
                if let Some(id) = pid.as_u64() {
                    boss_player_ids.insert(id as u32);
                }
            }
        }
    }

    let mut players: Vec<WclReportPlayer> = Vec::new();
    let mut friendly_actor_ids: HashSet<u32> = HashSet::new();
    if let Some(actors) = rep["masterData"]["actors"].as_array() {
        for a in actors {
            let id = a["id"].as_u64().unwrap_or(0) as u32;
            let nm = a["name"].as_str().unwrap_or("").trim().to_string();
            let cls = a["subType"].as_str().unwrap_or("Unknown").to_string();
            if id == 0 || nm.is_empty() || cls == "Unknown" || cls == "NPC" || cls == "Pet" {
                continue;
            }
            friendly_actor_ids.insert(id);
            if !boss_player_ids.is_empty() && !boss_player_ids.contains(&id) {
                continue;
            }
            let meta = char_meta_by_name.get(&nm.to_ascii_lowercase());
            players.push(WclReportPlayer {
                id,
                wcl_character_id: meta.and_then(|m| m.0),
                name: nm,
                class_name: cls,
                spec: meta.and_then(|m| m.1.clone()),
                server: a["server"]
                    .as_str()
                    .map(|s| s.to_string())
                    .or_else(|| meta.and_then(|m| m.2.clone())),
            });
        }
    }
    players.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

    if players.is_empty() {
        return Err("No friendly players were found in the boss pulls of this report.".to_string());
    }

    // Auto-select player: explicit request -> local WTF character match -> first player with spec -> first player
    let selected_player = requested_player
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .and_then(|req| {
            players
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(req))
                .or_else(|| {
                    players
                        .iter()
                        .find(|p| p.name.to_ascii_lowercase().contains(&req.to_ascii_lowercase()))
                })
        })
        .or_else(|| {
            players.iter().find(|p| {
                wtf_chars
                    .iter()
                    .any(|w| w.name.eq_ignore_ascii_case(&p.name))
            })
        })
        .or_else(|| players.iter().find(|p| p.spec.is_some()))
        .unwrap_or(&players[0])
        .clone();

    // Filter boss_fights to ones where selected_player participated (or keep all if friendlyPlayers is empty)
    let player_fights: Vec<&Value> = boss_fights
        .iter()
        .filter(|f| {
            f["friendlyPlayers"]
                .as_array()
                .map(|arr| {
                    arr.is_empty()
                        || arr
                            .iter()
                            .any(|v| v.as_u64() == Some(selected_player.id as u64))
                })
                .unwrap_or(true)
        })
        .collect();
    let active_fights = if player_fights.is_empty() {
        boss_fights.iter().collect::<Vec<&Value>>()
    } else {
        player_fights
    };

    let fight_ids: Vec<u32> = active_fights
        .iter()
        .filter_map(|f| f["id"].as_u64().map(|v| v as u32))
        .collect();

    // 2. Fetch CombatantInfo, Deaths, Cast Events, Damage Events, and Self-Buff Events for selected_player
    let fids_csv = fight_ids
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let q_events = format!(
        r#"
        query($code: String!, $pid: Int!) {{
          reportData {{
            report(code: $code) {{
              ci: events(fightIDs: [{fids}], dataType: CombatantInfo, sourceID: $pid, limit: 100) {{ data }}
              deaths: events(fightIDs: [{fids}], dataType: Deaths, targetID: $pid, limit: 100) {{ data }}
              casts: events(fightIDs: [{fids}], dataType: Casts, sourceID: $pid, limit: 10000) {{ data }}
              dmg: events(fightIDs: [{fids}], dataType: DamageDone, sourceID: $pid, limit: 10000) {{ data }}
              buffs: events(fightIDs: [{fids}], dataType: Buffs, targetID: $pid, limit: 5000) {{ data }}
            }}
          }}
        }}
        "#,
        fids = fids_csv
    );
    let ev_data = wcl
        .gql(
            http,
            token,
            api_url,
            &q_events,
            json!({ "code": parsed.code, "pid": selected_player.id }),
        )
        .await?;
    let ev_rep = &ev_data["reportData"]["report"];
    let ci_events = ev_rep["ci"]["data"].as_array().cloned().unwrap_or_default();
    let death_events = ev_rep["deaths"]["data"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let cast_events = ev_rep["casts"]["data"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let dmg_events = ev_rep["dmg"]["data"].as_array().cloned().unwrap_or_default();
    let buff_events = ev_rep["buffs"]["data"]
        .as_array()
        .cloned()
        .unwrap_or_default();

    // 3. Fetch Per-Fight Tables in Batches of 5 Fights
    let mut fight_tables: HashMap<u32, (Value, Value, Value, Value)> = HashMap::new();
    for chunk in fight_ids.chunks(5) {
        let mut parts = Vec::new();
        for &fid in chunk {
            parts.push(format!(
                r#"
                f{fid}_raid: table(fightIDs: [{fid}], dataType: DamageDone)
                f{fid}_pdmg: table(fightIDs: [{fid}], dataType: DamageDone, sourceID: $pid)
                f{fid}_pcasts: table(fightIDs: [{fid}], dataType: Casts, sourceID: $pid)
                f{fid}_pbuffs: table(fightIDs: [{fid}], dataType: Buffs, sourceID: $pid)
                "#,
                fid = fid
            ));
        }
        let q_batch = format!(
            "query($code: String!, $pid: Int!) {{ reportData {{ report(code: $code) {{ {} }} }} }}",
            parts.join("\n")
        );
        let b_res = wcl
            .gql(
                http,
                token,
                api_url,
                &q_batch,
                json!({ "code": parsed.code, "pid": selected_player.id }),
            )
            .await?;
        let brep = &b_res["reportData"]["report"];
        for &fid in chunk {
            fight_tables.insert(
                fid,
                (
                    brep[format!("f{}_raid", fid)].clone(),
                    brep[format!("f{}_pdmg", fid)].clone(),
                    brep[format!("f{}_pcasts", fid)].clone(),
                    brep[format!("f{}_pbuffs", fid)].clone(),
                ),
            );
        }
    }

    // 4. Fetch Top-10 Same-Spec Benchmarks for the Unique Encounters in This Report
    let primary_spec = selected_player.spec.clone().or_else(|| {
        rank_lookup
            .iter()
            .find_map(|((_, nm), (_, sp, _, _))| {
                if nm.eq_ignore_ascii_case(&selected_player.name) {
                    sp.clone()
                } else {
                    None
                }
            })
    });

    let mut unique_encounters: Vec<(u32, String, Option<u32>, f64)> = Vec::new();
    for f in &active_fights {
        let enc_id = f["encounterID"].as_u64().unwrap_or(0) as u32;
        let bname = f["name"].as_str().unwrap_or("Boss").to_string();
        let fid = f["id"].as_u64().unwrap_or(0) as u32;
        let dur_s = (f["endTime"].as_f64().unwrap_or(0.0)
            - f["startTime"].as_f64().unwrap_or(0.0))
            / 1000.0;
        let tot_parses = rank_lookup
            .get(&(fid, selected_player.name.to_ascii_lowercase()))
            .and_then(|x| x.3);
        if enc_id > 0 && !unique_encounters.iter().any(|e| e.0 == enc_id) {
            unique_encounters.push((enc_id, bname, tot_parses, dur_s));
        }
    }

    // Resolve true raid zone name if report zone was generic "Dungeons"
    if zone_name.eq_ignore_ascii_case("Dungeons") {
        if let Some((first_enc, _, _, _)) = unique_encounters.first() {
            let q_z = "query($e: Int!) { worldData { encounter(id: $e) { zone { name } } } }";
            if let Ok(zd) = wcl.gql(http, token, api_url, q_z, json!({ "e": first_enc })).await {
                if let Some(real_zn) = zd["worldData"]["encounter"]["zone"]["name"].as_str() {
                    if !real_zn.is_empty() {
                        zone_name = real_zn.to_string();
                    }
                }
            }
        }
    }

    let benchmarks = if let Some(spec_name) = &primary_spec {
        fetch_top_benchmarks(
            wcl,
            http,
            token,
            api_url,
            &selected_player.class_name,
            spec_name,
            &unique_encounters,
        )
        .await
    } else {
        HashMap::new()
    };

    // 5. Build Pull-by-Pull Analyses & Collect Raid-Wide Coaching Signals
    let mut pulls: Vec<WclPullAnalysis> = Vec::new();
    let mut total_misses = 0u32;
    let mut miss_by_ability: HashMap<String, u32> = HashMap::new();
    let mut total_deaths = 0usize;
    let mut death_causes: Vec<String> = Vec::new();
    let mut kill_parses: Vec<f64> = Vec::new();

    // Detect any permanent class buff that appeared on earlier death `removebuff` (e.g. Burning Shadow 18789)
    // and was missing on a subsequent pull where another death occurred without `removebuff`!
    let saw_burning_shadow = buff_events
        .iter()
        .any(|b| b["abilityGameID"].as_u64() == Some(18789));

    let mut missing_consume_counts: HashMap<String, usize> = HashMap::new();
    let mut cleave_gaps: Vec<String> = Vec::new();
    let mut early_weakness_analyzer_drops = 0usize;
    let mut total_friendly_casts = 0u32;
    let mut friendly_cast_pulls: Vec<String> = Vec::new();
    let mut nightfall_procs_total = 0u32;
    let mut nightfall_munched_total = 0u32;
    let mut shadow_bolt_casts_total = 0u32;
    let mut missed_second_amp_curse_pulls: Vec<String> = Vec::new();
    let mut channel_clip_notes: Vec<String> = Vec::new();

    for f in &active_fights {
        let fid = f["id"].as_u64().unwrap_or(0) as u32;
        let enc_id = f["encounterID"].as_u64().unwrap_or(0) as u32;
        let bname = f["name"].as_str().unwrap_or("Boss").to_string();
        let kill = f["kill"].as_bool().unwrap_or(false);
        let fstart = f["startTime"].as_f64().unwrap_or(0.0);
        let fend = f["endTime"].as_f64().unwrap_or(0.0);
        let dur_sec = ((fend - fstart) / 1000.0).max(1.0);
        let boss_pct = f["bossPercentage"].as_f64();

        let (raid_tbl, pdmg_tbl, pcasts_tbl, pbuffs_tbl) = fight_tables
            .get(&fid)
            .cloned()
            .unwrap_or((Value::Null, Value::Null, Value::Null, Value::Null));

        // Raid rank & player active time
        let mut raid_entries = raid_tbl["data"]["entries"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        raid_entries.sort_by(|a, b| {
            b["total"]
                .as_u64()
                .unwrap_or(0)
                .cmp(&a["total"].as_u64().unwrap_or(0))
        });
        let raid_dps_count = raid_entries.len();
        let raid_rank = raid_entries
            .iter()
            .position(|e| e["id"].as_u64() == Some(selected_player.id as u64))
            .map(|i| i + 1)
            .unwrap_or(raid_dps_count.max(1));

        let my_raid_entry = raid_entries
            .iter()
            .find(|e| e["id"].as_u64() == Some(selected_player.id as u64));
        let total_damage = my_raid_entry
            .and_then(|e| e["total"].as_u64())
            .unwrap_or(0);
        let dps = total_damage as f64 / dur_sec;
        let active_ms = my_raid_entry
            .and_then(|e| e["activeTime"].as_f64())
            .unwrap_or(0.0);
        let active_pct = ((active_ms / (dur_sec * 1000.0)) * 100.0).clamp(0.0, 100.0);

        let r_meta = rank_lookup.get(&(fid, selected_player.name.to_ascii_lowercase()));
        let parse_pct = r_meta.and_then(|m| m.0);
        let pull_spec = r_meta
            .and_then(|m| m.1.clone())
            .or_else(|| primary_spec.clone());
        if kill {
            if let Some(p) = parse_pct {
                kill_parses.push(p);
            }
        }

        let bench = benchmarks.get(&enc_id);

        // Cast counts by ability
        let mut cast_counts: HashMap<u32, u32> = HashMap::new();
        let mut total_casts = 0u32;
        if let Some(carr) = pcasts_tbl["data"]["entries"].as_array() {
            for ce in carr {
                let aid = ce["guid"].as_u64().unwrap_or(0) as u32;
                let cnt = ce["total"].as_u64().unwrap_or(0) as u32;
                cast_counts.insert(aid, cnt);
                total_casts += cnt;
            }
        }
        let cpm = total_casts as f64 / (dur_sec / 60.0);

        // Fight-scoped raw events
        let f_dmg_evs: Vec<&Value> = dmg_events
            .iter()
            .filter(|e| {
                let ts = e["timestamp"].as_f64().unwrap_or(-1.0);
                ts >= fstart && ts <= fend
            })
            .collect();
        let f_cast_evs: Vec<&Value> = cast_events
            .iter()
            .filter(|e| {
                let ts = e["timestamp"].as_f64().unwrap_or(-1.0);
                ts >= fstart && ts <= fend && e["type"].as_str() == Some("cast")
            })
            .collect();
        let f_buff_evs: Vec<&Value> = buff_events
            .iter()
            .filter(|e| {
                let ts = e["timestamp"].as_f64().unwrap_or(-1.0);
                ts >= fstart && ts <= fend
            })
            .collect();

        // Full misses (hitType == 0) in this pull
        let mut pull_misses = 0u32;
        let mut pull_miss_by_ab: HashMap<u32, u32> = HashMap::new();
        for de in &f_dmg_evs {
            if de.get("hitType").and_then(|v| v.as_u64()) == Some(0) {
                let aid = de["abilityGameID"].as_u64().unwrap_or(0) as u32;
                if aid != 1 {
                    // ignore auto-attack melee offhand/wand misses for casters if ability 1, or keep for melee
                    let is_caster = matches!(
                        selected_player.class_name.as_str(),
                        "Warlock" | "Mage" | "Priest"
                    );
                    if !(is_caster && aid == 1) {
                        pull_misses += 1;
                        *pull_miss_by_ab.entry(aid).or_insert(0) += 1;
                        let aname = ability_names
                            .get(&aid)
                            .cloned()
                            .unwrap_or_else(|| format!("Ability #{}", aid));
                        *miss_by_ability.entry(aname).or_insert(0) += 1;
                    }
                }
            }
        }
        total_misses += pull_misses;

        // Friendly-target offensive casts (e.g. casts onto Primal Attraction charmed teammates)
        let mut pull_friendly_casts = 0u32;
        for ce in &f_cast_evs {
            let tgt = ce["targetID"].as_u64().unwrap_or(0) as u32;
            let src = ce["sourceID"].as_u64().unwrap_or(0) as u32;
            if tgt > 0 && tgt != src && friendly_actor_ids.contains(&tgt) {
                pull_friendly_casts += 1;
            }
        }
        if pull_friendly_casts >= 3 {
            total_friendly_casts += pull_friendly_casts;
            friendly_cast_pulls.push(format!(
                "{} (#{} — {} casts on teammates)",
                bname, fid, pull_friendly_casts
            ));
        }

        // Death check in this pull
        let pull_death = death_events.iter().find(|d| {
            let ts = d["timestamp"].as_f64().unwrap_or(-1.0);
            ts >= fstart && ts <= fend
        });
        let mut died = false;
        let mut death_time_sec = None;
        let mut death_ability = None;
        let mut est_death_loss = None;
        if let Some(d) = pull_death {
            died = true;
            total_deaths += 1;
            let dt = ((d["timestamp"].as_f64().unwrap_or(fend) - fstart) / 1000.0).max(0.0);
            death_time_sec = Some(dt);
            let kab = d["killingAbilityGameID"]
                .as_u64()
                .and_then(|id| ability_names.get(&(id as u32)).cloned())
                .unwrap_or_else(|| "Boss Mechanic".to_string());
            death_ability = Some(kab.clone());
            death_causes.push(format!("{} (#{} at {:.0}s to {})", bname, fid, dt, kab));

            if kill && dt > 15.0 && dur_sec - dt > 8.0 {
                let alive_dps = total_damage as f64 / dt;
                est_death_loss = Some((alive_dps - dps).max(0.0));
            }
        }

        // Ability breakdown + off-target cleave share
        let mut abilities: Vec<WclAbilityBreakdown> = Vec::new();
        let mut target_totals: HashMap<String, u64> = HashMap::new();
        if let Some(darr) = pdmg_tbl["data"]["entries"].as_array() {
            let sum_dmg: u64 = darr.iter().map(|e| e["total"].as_u64().unwrap_or(0)).sum();
            for e in darr {
                let aid = e["guid"].as_u64().unwrap_or(0) as u32;
                let nm = e["name"].as_str().unwrap_or("Ability").to_string();
                let tot = e["total"].as_u64().unwrap_or(0);
                let share = if sum_dmg > 0 {
                    (tot as f64 / sum_dmg as f64) * 100.0
                } else {
                    0.0
                };
                let casts = cast_counts
                    .get(&aid)
                    .copied()
                    .unwrap_or_else(|| e["uses"].as_u64().unwrap_or(0) as u32);
                let ab_cpm = casts as f64 / (dur_sec / 60.0);
                let hits = e["hitCount"].as_u64().unwrap_or(0) as u32;
                let ticks = e["tickCount"].as_u64().unwrap_or(0) as u32;
                let crits = e["critHitCount"].as_u64().unwrap_or(0) as u32
                    + e["critTickCount"].as_u64().unwrap_or(0) as u32;
                let denom = hits + ticks;
                let crit_pct = if denom > 0 {
                    (crits as f64 / denom as f64) * 100.0
                } else {
                    0.0
                };
                let tpc = if ticks > 0 && casts > 0 {
                    Some(ticks as f64 / casts as f64)
                } else {
                    None
                };

                let mut tgts_vec: Vec<(String, u64)> = Vec::new();
                if let Some(tarr) = e["targets"].as_array() {
                    for tg in tarr {
                        let tnm = tg["name"].as_str().unwrap_or("Target").to_string();
                        let tval = tg["total"].as_u64().unwrap_or(0);
                        *target_totals.entry(tnm.clone()).or_insert(0) += tval;
                        tgts_vec.push((tnm, tval));
                    }
                }
                tgts_vec.sort_by(|a, b| b.1.cmp(&a.1));
                let targets_summary = tgts_vec
                    .iter()
                    .take(3)
                    .map(|(n, v)| {
                        let p = if tot > 0 {
                            (*v as f64 / tot as f64) * 100.0
                        } else {
                            0.0
                        };
                        format!("{}: {:.0}%", n, p)
                    })
                    .collect::<Vec<_>>()
                    .join(", ");

                let b_ab = bench.and_then(|b| b.ability_shares.get(&aid));

                abilities.push(WclAbilityBreakdown {
                    ability_id: aid,
                    name: nm,
                    total: tot,
                    share_pct: share,
                    casts,
                    cpm: ab_cpm,
                    hits,
                    ticks,
                    ticks_per_cast: tpc,
                    crit_pct,
                    misses: pull_miss_by_ab.get(&aid).copied().unwrap_or(0),
                    top_benchmark_share_pct: b_ab.map(|x| x.1),
                    top_benchmark_cpm: b_ab.map(|x| x.2),
                    targets_summary,
                });
            }
        }
        abilities.sort_by(|a, b| b.total.cmp(&a.total));

        let sum_all_tgts: u64 = target_totals.values().sum();
        let max_single_tgt: u64 = target_totals.values().copied().max().unwrap_or(0);
        let off_target_pct = if sum_all_tgts > 0 {
            ((sum_all_tgts - max_single_tgt) as f64 / sum_all_tgts as f64) * 100.0
        } else {
            0.0
        };

        if kill {
            if let Some(b) = bench {
                if let Some(top_off) = b.off_target_pct {
                    if top_off >= 22.0 && top_off - off_target_pct >= 18.0 {
                        // Also check if top benchmark used an ability with >= 10% share that player didn't cast
                        let missing_big_ab = b
                            .ability_shares
                            .iter()
                            .filter(|(aid, (_, sh, _, _))| {
                                *sh >= 10.0 && !abilities.iter().any(|a| a.ability_id == **aid && a.total > 0)
                            })
                            .map(|(_, (nm, sh, _, _))| format!("{} ({:.0}% of top parse)", nm, sh))
                            .collect::<Vec<_>>();
                        let extra = if missing_big_ab.is_empty() {
                            String::new()
                        } else {
                            format!(" + {}", missing_big_ab.join(", "))
                        };
                        cleave_gaps.push(format!(
                            "{}: top {} dealt {:.0}% multi-target/cleave damage{} vs. your {:.0}%",
                            bname,
                            pull_spec.as_deref().unwrap_or(&selected_player.class_name),
                            top_off,
                            extra,
                            off_target_pct
                        ));
                    }
                }

                // Channel ticks/cast efficiency check (e.g. Wrack / Mind Flay / Arcane Missiles)
                for ab in &abilities {
                    if let (Some(my_tpc), Some((_, _, _, Some(top_tpc)))) =
                        (ab.ticks_per_cast, b.ability_shares.get(&ab.ability_id))
                    {
                        if ab.share_pct >= 15.0 && ab.casts >= 12 && top_tpc - my_tpc >= 0.55 {
                            channel_clip_notes.push(format!(
                                "{} on {} ({:.2} ticks/cast vs. {:.2} on #1 benchmark)",
                                ab.name, bname, my_tpc, top_tpc
                            ));
                        }
                    }
                }
            }
        }

        // Buffs summary + CombatantInfo snapshot for this fight
        let mut buffs: Vec<WclBuffSummary> = Vec::new();
        let mut active_buff_ids: HashSet<u32> = HashSet::new();
        let mut active_buff_names_lower: HashSet<String> = HashSet::new();
        if let Some(barr) = pbuffs_tbl["data"]["auras"].as_array() {
            for ba in barr {
                let aid = ba["guid"].as_u64().unwrap_or(0) as u32;
                let nm = ba["name"].as_str().unwrap_or("Buff").to_string();
                let up_ms = ba["totalUptime"].as_f64().unwrap_or(0.0);
                let up_pct = ((up_ms / (dur_sec * 1000.0)) * 100.0).clamp(0.0, 100.0);
                let uses = ba["totalUses"].as_u64().unwrap_or(0) as u32;
                active_buff_ids.insert(aid);
                active_buff_names_lower.insert(nm.to_ascii_lowercase());
                buffs.push(WclBuffSummary {
                    ability_id: aid,
                    name: nm,
                    uptime_pct: up_pct,
                    uses,
                });
            }
        }
        buffs.sort_by(|a, b| {
            b.uptime_pct
                .partial_cmp(&a.uptime_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let pull_ci = ci_events
            .iter()
            .find(|c| c["fight"].as_u64() == Some(fid as u64));
        if let Some(ci) = pull_ci {
            if let Some(auras) = ci["auras"].as_array() {
                for a in auras {
                    if let Some(aid) = a["ability"].as_u64() {
                        active_buff_ids.insert(aid as u32);
                    }
                    if let Some(nm) = a["name"].as_str() {
                        active_buff_names_lower.insert(nm.to_ascii_lowercase());
                    }
                }
            }
        }

        // Check missing consumables against top benchmark on this boss
        let mut pull_missing_consumes: Vec<String> = Vec::new();
        let mut pull_notes: Vec<String> = Vec::new();
        if let Some(b) = bench {
            for (cid, cname) in &b.consumable_buffs {
                if !active_buff_ids.contains(cid)
                    && !active_buff_names_lower.contains(&cname.to_ascii_lowercase())
                {
                    pull_missing_consumes.push(cname.clone());
                    *missing_consume_counts.entry(cname.clone()).or_insert(0) += 1;
                }
            }
            if b.has_temp_weapon_enchant {
                if let Some(ci) = pull_ci {
                    let has_temp = ci["gear"]
                        .as_array()
                        .map(|garr| {
                            garr.iter()
                                .any(|g| g.get("temporaryEnchant").and_then(|v| v.as_u64()).unwrap_or(0) > 0)
                        })
                        .unwrap_or(true);
                    if !has_temp {
                        let oil_label = if matches!(
                            selected_player.class_name.as_str(),
                            "Warlock" | "Mage" | "Priest" | "Druid" | "Shaman" | "Paladin"
                        ) {
                            "Wizard Oil".to_string()
                        } else {
                            "Weapon Stone / Oil".to_string()
                        };
                        pull_missing_consumes.push(oil_label.clone());
                        *missing_consume_counts.entry(oil_label).or_insert(0) += 1;
                    }
                }
            }
        }

        // Check if Burning Shadow (Demonic Sacrifice +15% Shadow) was missing on a pull where player died (so all active buffs fired removebuff!)
        if saw_burning_shadow && died && !active_buff_ids.contains(&18789) && pull_spec.as_deref() == Some("Affliction") {
            let has_pet_dmg = abilities
                .iter()
                .any(|a| a.ability_id == 688 || a.ability_id == 712);
            if !has_pet_dmg {
                let lbl = "Burning Shadow (Demonic Sacrifice +15%)".to_string();
                pull_notes.push("Missing Burning Shadow (+15% Shadow) & no active pet!".to_string());
                *missing_consume_counts.entry(lbl).or_insert(0) += 1;
            }
        }

        // Check Weakness Analyzer (1291101) early consumption (< 17.5s duration)
        let mut wa_apply: Option<f64> = None;
        for be in &f_buff_evs {
            if be["abilityGameID"].as_u64() == Some(1291101) {
                match be["type"].as_str() {
                    Some("applybuff") => wa_apply = Some(be["timestamp"].as_f64().unwrap_or(0.0)),
                    Some("removebuff") => {
                        if let Some(t0) = wa_apply.take() {
                            let dur_wa = (be["timestamp"].as_f64().unwrap_or(0.0) - t0) / 1000.0;
                            if dur_wa > 0.5 && dur_wa < 17.5 {
                                early_weakness_analyzer_drops += 1;
                                pull_notes.push(format!(
                                    "Weakness Analyzer consumed early after {:.1}s / 20s by a direct crit",
                                    dur_wa
                                ));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        // Check Shadow Trance (17941) procs vs Shadow Bolt (11661) casts on kills
        if kill && selected_player.class_name == "Warlock" {
            let st_app = f_buff_evs
                .iter()
                .filter(|b| b["abilityGameID"].as_u64() == Some(17941) && b["type"].as_str() == Some("applybuff"))
                .count() as u32;
            let st_ref = f_buff_evs
                .iter()
                .filter(|b| b["abilityGameID"].as_u64() == Some(17941) && b["type"].as_str() == Some("refreshbuff"))
                .count() as u32;
            let sb_casts = cast_counts.get(&11661).copied().unwrap_or(0);
            nightfall_procs_total += st_app + st_ref;
            nightfall_munched_total += st_ref;
            shadow_bolt_casts_total += sb_casts;

            // 3-minute Amplify Curse (18288) second cast check on fights >= 198s
            if dur_sec >= 198.0 && active_buff_ids.contains(&18288) {
                let amp_casts = cast_counts.get(&18288).copied().unwrap_or(1);
                if amp_casts < 2 {
                    missed_second_amp_curse_pulls.push(format!("{} ({:.0}s)", bname, dur_sec));
                }
            }
        }

        if pull_misses > 0 {
            pull_notes.push(format!("{} full spell/attack miss(es)", pull_misses));
        }
        if pull_friendly_casts >= 3 {
            pull_notes.push(format!(
                "{} casts into charmed teammates (0 boss DPS credit)",
                pull_friendly_casts
            ));
        }
        if let Some(loss) = est_death_loss {
            pull_notes.push(format!(
                "Died {:.0}s before kill (~{:.0} DPS lost)",
                dur_sec - death_time_sec.unwrap_or(dur_sec),
                loss
            ));
        }

        let t90 = bench.and_then(|b| b.target_90_dps);
        let t95 = bench.and_then(|b| b.target_95_dps);
        let t99 = bench.and_then(|b| b.target_99_dps);
        let dps_to_90 = t90.map(|t| (t - dps).max(0.0));

        pulls.push(WclPullAnalysis {
            fight_id: fid,
            encounter_id: enc_id,
            boss_name: bname,
            kill,
            boss_pct,
            duration_sec: dur_sec,
            dps,
            total_damage,
            raid_rank,
            raid_dps_count,
            parse_percent: parse_pct,
            spec: pull_spec,
            active_pct,
            cpm,
            miss_count: pull_misses,
            friendly_cast_count: pull_friendly_casts,
            died,
            death_time_sec,
            death_ability,
            estimated_death_dps_loss: est_death_loss,
            off_target_damage_pct: off_target_pct,
            top_benchmark_off_target_pct: bench.and_then(|b| b.off_target_pct),
            top1_dps: bench.and_then(|b| b.top1_dps),
            top1_player: bench.and_then(|b| b.top1_player.clone()),
            target_90_dps: t90,
            target_95_dps: t95,
            target_99_dps: t99,
            dps_to_90,
            missing_consumables: pull_missing_consumes,
            pull_notes,
            abilities,
            buffs,
            fight_web_url: format!(
                "{}/reports/{}?type=damage-done&fight={}&source={}",
                web_base, parsed.code, fid, selected_player.id
            ),
        });
    }

    // 6. Gear & Permanent Enchant Audit against Top Benchmarks
    let mut missing_enchants: Vec<String> = Vec::new();
    if let Some(first_ci) = ci_events.first() {
        if let Some(gear_arr) = first_ci["gear"].as_array() {
            // Merge enchanted slots seen across top benchmarks
            let mut expected_slots: HashMap<usize, u32> = HashMap::new();
            for b in benchmarks.values() {
                for (&slot_idx, &ench_id) in &b.enchanted_slots {
                    expected_slots.entry(slot_idx).or_insert(ench_id);
                }
            }
            for (&slot_idx, &top_ench) in &expected_slots {
                if !matches!(slot_idx, 0 | 4 | 6 | 7 | 8 | 9 | 15) {
                    continue; // focus on throughput armor/weapon slots
                }
                if let Some(g) = gear_arr.get(slot_idx) {
                    let item_id = g["id"].as_u64().unwrap_or(0);
                    if item_id == 0 {
                        continue;
                    }
                    let my_ench = g
                        .get("permanentEnchant")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u32;
                    let sname = gear_slot_name(slot_idx);
                    if my_ench == 0 {
                        missing_enchants.push(format!("{} (unenchanted)", sname));
                    } else if slot_idx == 8 && my_ench == 929 && top_ench == 7665 {
                        missing_enchants.push(
                            "Wrist (+7 Stamina equipped — top parses run +16 Greater Spellpower)"
                                .to_string(),
                        );
                    } else if slot_idx == 15
                        && my_ench == 8217
                        && top_ench == 7662
                        && primary_spec.as_deref() == Some("Affliction")
                    {
                        missing_enchants.push(
                            "Weapon (Revelation non-periodic crit proc equipped — top Affliction parses run 2H +65 Spellblasting or +30 Spell Power)"
                                .to_string(),
                        );
                    }
                }
            }
        }
    }
    missing_enchants.sort();

    // 7. Synthesize Prioritized Action Plan Findings
    let mut findings: Vec<WclCoachingFinding> = Vec::new();
    let total_pulls = pulls.len();

    // Finding 1: Multi-Target / Cleave & Target Priority
    if !cleave_gaps.is_empty() {
        findings.push(WclCoachingFinding {
            severity: "high".to_string(),
            category: "Cleave & Target Priority".to_string(),
            title: "Massive Multi-Target / Cleave Damage Left on the Table".to_string(),
            estimated_dps_gain: Some("+120 to +300 DPS on multi-target bosses".to_string()),
            detail: cleave_gaps.join(" • "),
            action: "All boss & add damage on these encounters counts toward WCL rankings. Maintain multi-DoTs / cleave on secondary bosses and long-lived adds (e.g. Bane of Doom on one boss + Bane of Agony on the second, plus Corruption/cleave on adds living ≥12s).".to_string(),
            market_search_terms: Vec::new(),
        });
    }

    // Finding 2: Missing Consumables & Post-Wipe Buffs (linked to Market!)
    if !missing_consume_counts.is_empty() {
        let mut items_sorted: Vec<(String, usize)> = missing_consume_counts.into_iter().collect();
        items_sorted.sort_by(|a, b| b.1.cmp(&a.1));
        let summary_list = items_sorted
            .iter()
            .take(6)
            .map(|(nm, cnt)| format!("{} (missed on {}/{} pulls)", nm, cnt, total_pulls))
            .collect::<Vec<_>>()
            .join(", ");
        let market_terms = items_sorted
            .iter()
            .filter_map(|(nm, _)| consumable_to_market_term(nm))
            .collect::<Vec<_>>();

        findings.push(WclCoachingFinding {
            severity: "high".to_string(),
            category: "Consumables & Pre-Pull".to_string(),
            title: "Missing Consumables or Post-Wipe Buffs vs. Top-10 Logs".to_string(),
            estimated_dps_gain: Some("+75 to +140 DPS".to_string()),
            detail: format!(
                "Compared against #1 same-spec logs on these bosses, you missed: {}.",
                summary_list
            ),
            action: "Use a pre-pull ready-check list after every wipe so full stacking elixirs, weapon oil, combat spell/haste potions, and permanent class buffs (like Demonic Sacrifice / auras) have 100% uptime from Boss #1.".to_string(),
            market_search_terms: market_terms,
        });
    }

    // Finding 3: Hit Cap & Missing Enchants
    if total_misses >= 4 || !missing_enchants.is_empty() {
        let mut top_missed: Vec<(String, u32)> = miss_by_ability.into_iter().collect();
        top_missed.sort_by(|a, b| b.1.cmp(&a.1));
        let miss_detail = if total_misses > 0 {
            let breakdown = top_missed
                .iter()
                .take(5)
                .map(|(n, c)| format!("{}: {}", n, c))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "{} full misses across {} pulls ({}). ",
                total_misses, total_pulls, breakdown
            )
        } else {
            String::new()
        };
        let ench_detail = if !missing_enchants.is_empty() {
            format!("Gear enchant gaps vs. top parses: {}.", missing_enchants.join("; "))
        } else {
            String::new()
        };

        findings.push(WclCoachingFinding {
            severity: if total_misses >= 10 || missing_enchants.len() >= 2 {
                "high".to_string()
            } else {
                "medium".to_string()
            },
            category: "Gear & Hit Cap".to_string(),
            title: "Full Misses (Under Hit Cap) & Enchant Upgrades".to_string(),
            estimated_dps_gain: Some("+45 to +85 DPS".to_string()),
            detail: format!("{}{}", miss_detail, ench_detail).trim().to_string(),
            action: "Prioritize hit-rating pieces toward the +3 boss hit cap (e.g. +6% gear spell hit with 5/5 Suppression) and fill every throughput enchant slot (Head +8 SP, Bracers +16 SP, 2H +65 Spellblasting / +30 SP).".to_string(),
            market_search_terms: Vec::new(),
        });
    }

    // Finding 4: Deaths & Friendly-Fire Charmed Casts
    if total_deaths > 0 || total_friendly_casts > 0 {
        let mut parts = Vec::new();
        if total_deaths > 0 {
            parts.push(format!(
                "Died {} time(s): {}",
                total_deaths,
                death_causes.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        if total_friendly_casts > 0 {
            parts.push(format!(
                "Spent {} casts attacking mind-controlled teammates on {} (0 WCL boss DPS credit, and persistent DoTs keep ticking on teammates after MC breaks)",
                total_friendly_casts,
                friendly_cast_pulls.join(", ")
            ));
        }
        findings.push(WclCoachingFinding {
            severity: "high".to_string(),
            category: "Survival & Mechanics".to_string(),
            title: "Early Deaths & Zero-Credit Mind-Control Swaps".to_string(),
            estimated_dps_gain: Some("+80 to +160 DPS on affected bosses".to_string()),
            detail: parts.join(". "),
            action: "Pre-move using instant GCDs (Life Tap / instant refreshes) + proactive Healthstone/wards for lethal mechanics. On mind-control bosses, let melee/instant shocks & slows break charms—never apply persistent DoTs or Death Coil to teammates.".to_string(),
            market_search_terms: Vec::new(),
        });
    }

    // Finding 5: Cast Efficiency, Channel Ticks, Procs & Cooldowns
    let low_active_kills: Vec<String> = pulls
        .iter()
        .filter(|p| p.kill && !p.died && p.active_pct < 95.0)
        .map(|p| format!("{} ({:.1}% active)", p.boss_name, p.active_pct))
        .collect();
    if early_weakness_analyzer_drops > 0
        || !channel_clip_notes.is_empty()
        || !missed_second_amp_curse_pulls.is_empty()
        || (nightfall_procs_total > shadow_bolt_casts_total + 2)
        || !low_active_kills.is_empty()
    {
        let mut details = Vec::new();
        if !channel_clip_notes.is_empty() {
            details.push(format!(
                "Lower ticks/cast on channeled filler: {}",
                channel_clip_notes.join("; ")
            ));
        }
        if early_weakness_analyzer_drops > 0 {
            details.push(format!(
                "Weakness Analyzer (+5% crit for 20s) was deleted early on {} pull(s) by a non-periodic direct crit",
                early_weakness_analyzer_drops
            ));
        }
        if nightfall_procs_total > shadow_bolt_casts_total + 1 {
            details.push(format!(
                "On kills, procced {} Shadow Trance (Nightfall) buffs ({} munched) vs. {} total Shadow Bolts cast",
                nightfall_procs_total, nightfall_munched_total, shadow_bolt_casts_total
            ));
        }
        if !missed_second_amp_curse_pulls.is_empty() {
            details.push(format!(
                "Only used 1 Amplify Curse (3m CD) on >3:15 kills: {}",
                missed_second_amp_curse_pulls.join(", ")
            ));
        }
        if !low_active_kills.is_empty() {
            details.push(format!(
                "Movement/idle downtime on kills: {}",
                low_active_kills.join(", ")
            ));
        }

        findings.push(WclCoachingFinding {
            severity: "medium".to_string(),
            category: "Cast Efficiency & Cooldowns".to_string(),
            title: "Opener Sequencing, Channel Sub-Ticks & Proc Discipline".to_string(),
            estimated_dps_gain: Some("+35 to +70 DPS".to_string()),
            detail: details.join(" • "),
            action: "Pre-cast on pull (-2.5s), pop 20s burst trinkets/potions AFTER DoTs are applied (and hold direct Shadow Bolts while Weakness Analyzer is active), use `[nochanneling:Wrack]` on Wrack so you never self-clip tick #6 while clipping right *after* a tick bar for DoTs/procs, and spend movement GCDs on Life Tap.".to_string(),
            market_search_terms: Vec::new(),
        });
    }

    if findings.is_empty() {
        findings.push(WclCoachingFinding {
            severity: "good".to_string(),
            category: "Execution".to_string(),
            title: "Clean Fundamentals Across Boss Pulls".to_string(),
            estimated_dps_gain: None,
            detail: "High active time, clean consumable/enchant coverage, and solid target selection compared to top same-spec benchmarks.".to_string(),
            action: "Focus on tighter raid kill times, pre-casting at -2.5s on pull, and syncing 2nd combat potions with execute/cooldown windows.".to_string(),
            market_search_terms: Vec::new(),
        });
    }

    let kills_count = pulls.iter().filter(|p| p.kill).count();
    let wipes_count = pulls.len().saturating_sub(kills_count);
    let avg_kill_parse = if !kill_parses.is_empty() {
        Some(kill_parses.iter().sum::<f64>() / kill_parses.len() as f64)
    } else {
        None
    };
    let best_kill_parse = kill_parses
        .iter()
        .copied()
        .fold(None, |acc: Option<f64>, x| Some(acc.map_or(x, |a| a.max(x))));

    let analysis = WclReportAnalysis {
        code: parsed.code.clone(),
        title,
        zone_name,
        start_time,
        web_url: format!("{}/reports/{}", web_base, parsed.code),
        players,
        selected_player,
        kills_count,
        wipes_count,
        avg_kill_parse,
        best_kill_parse,
        total_misses,
        total_deaths,
        missing_enchants,
        findings,
        pulls,
    };

    Ok((analysis, discovered_links))
}

async fn fetch_top_benchmarks(
    wcl: &WclService,
    http: &Client,
    token: &str,
    api_url: &str,
    class_name: &str,
    spec_name: &str,
    encounters: &[(u32, String, Option<u32>, f64)],
) -> HashMap<u32, TopBossBenchmark> {
    let mut out: HashMap<u32, TopBossBenchmark> = HashMap::new();
    if encounters.is_empty() || class_name == "Unknown" {
        return out;
    }

    let cutoff_targets: Vec<(u32, String, Option<u32>)> = encounters
        .iter()
        .map(|(eid, _, tot, _)| (*eid, spec_name.to_string(), *tot))
        .collect();
    let cutoffs =
        fetch_percentile_cutoffs_batch(wcl, http, token, api_url, class_name, &cutoff_targets).await;

    // Fetch page 1 top-100 rankings for each encounter in one batched query
    let mut rank_fields = Vec::new();
    for (eid, _, _, _) in encounters {
        rank_fields.push(format!(
            "e{eid}: encounter(id: {eid}) {{ characterRankings(className: \"{cls}\", specName: \"{sp}\", metric: dps, page: 1) }}",
            eid = eid,
            cls = escape_gql_str(class_name),
            sp = escape_gql_str(spec_name),
        ));
    }
    let q_top = format!("query {{ worldData {{ {} }} }}", rank_fields.join(" "));
    let Ok(top_data) = wcl.gql(http, token, api_url, &q_top, json!({})).await else {
        return out;
    };

    // Pick 1 representative public top-15 report per encounter (preferring similar kill duration >= 70% of player's fight)
    let mut chosen_reports: Vec<(u32, String, u32, String)> = Vec::new(); // (enc_id, code, fight_id, player_name)
    for (eid, _, _, my_dur) in encounters {
        let mut bm = TopBossBenchmark::default();
        if let Some((d90, d95, d99)) = cutoffs.get(eid).copied() {
            bm.target_90_dps = d90;
            bm.target_95_dps = d95;
            bm.target_99_dps = d99;
        }
        if let Some(arr) = top_data["worldData"][format!("e{}", eid)]["characterRankings"]["rankings"]
            .as_array()
        {
            if let Some(first) = arr.first() {
                bm.top1_dps = first["amount"].as_f64();
                bm.top1_player = first["name"].as_str().map(|s| s.to_string());
            }
            let min_dur_ms = (my_dur * 0.68 * 1000.0).max(45_000.0);
            let chosen = arr
                .iter()
                .take(25)
                .find(|r| {
                    let rcode = r["report"]["code"].as_str().unwrap_or("");
                    let rfid = r["report"]["fightID"].as_u64().unwrap_or(0);
                    let rdur = r["duration"].as_f64().unwrap_or(0.0);
                    !rcode.is_empty() && rfid > 0 && rdur >= min_dur_ms
                })
                .or_else(|| {
                    arr.iter().take(15).find(|r| {
                        !r["report"]["code"].as_str().unwrap_or("").is_empty()
                            && r["report"]["fightID"].as_u64().unwrap_or(0) > 0
                    })
                });
            if let Some(ch) = chosen {
                chosen_reports.push((
                    *eid,
                    ch["report"]["code"].as_str().unwrap_or("").to_string(),
                    ch["report"]["fightID"].as_u64().unwrap_or(0) as u32,
                    ch["name"].as_str().unwrap_or("").to_string(),
                ));
            }
        }
        out.insert(*eid, bm);
    }

    // Fetch actors + fights + CombatantInfo for chosen benchmark reports in 1 batched query
    if chosen_reports.is_empty() {
        return out;
    }
    let mut rep_meta_fields = Vec::new();
    for (idx, (_, code, fid, _)) in chosen_reports.iter().enumerate() {
        rep_meta_fields.push(format!(
            r#"
            r{idx}: report(code: "{code}") {{
              masterData {{ actors(type: "Player") {{ id name }} }}
              fights(fightIDs: [{fid}]) {{ id startTime endTime }}
              ci: events(fightIDs: [{fid}], dataType: CombatantInfo, limit: 50) {{ data }}
            }}
            "#,
            idx = idx,
            code = escape_gql_str(code),
            fid = fid
        ));
    }
    let q_rmeta = format!("query {{ reportData {{ {} }} }}", rep_meta_fields.join("\n"));
    let Ok(rmeta_data) = wcl.gql(http, token, api_url, &q_rmeta, json!({})).await else {
        return out;
    };

    // Resolve sourceID of the top player in each benchmark report and batch-fetch their Damage/Casts/Buffs tables
    let mut detail_fields = Vec::new();
    let mut detail_plan: Vec<(u32, usize, f64)> = Vec::new();
    for (idx, (eid, code, fid, pname)) in chosen_reports.iter().enumerate() {
        let rnode = &rmeta_data["reportData"][format!("r{}", idx)];
        let Some(pid) = rnode["masterData"]["actors"]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .find(|a| a["name"].as_str() == Some(pname.as_str()))
                    .and_then(|a| a["id"].as_u64())
            })
        else {
            continue;
        };
        let dur_s = rnode["fights"]
            .as_array()
            .and_then(|a| a.first())
            .map(|f| {
                ((f["endTime"].as_f64().unwrap_or(0.0) - f["startTime"].as_f64().unwrap_or(0.0))
                    / 1000.0)
                    .max(1.0)
            })
            .unwrap_or(120.0);

        // Extract CombatantInfo gear enchants & pull consumable auras
        if let Some(bm) = out.get_mut(eid) {
            if let Some(ci) = rnode["ci"]["data"]
                .as_array()
                .and_then(|arr| arr.iter().find(|c| c["sourceID"].as_u64() == Some(pid)))
            {
                if let Some(garr) = ci["gear"].as_array() {
                    for (s_idx, g) in garr.iter().enumerate() {
                        if let Some(pe) = g.get("permanentEnchant").and_then(|v| v.as_u64()) {
                            if pe > 0 {
                                bm.enchanted_slots.insert(s_idx, pe as u32);
                            }
                        }
                        if g.get("temporaryEnchant")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0)
                            > 0
                        {
                            bm.has_temp_weapon_enchant = true;
                        }
                    }
                }
                if let Some(auras) = ci["auras"].as_array() {
                    for a in auras {
                        let aid = a["ability"].as_u64().unwrap_or(0) as u32;
                        let nm = a["name"].as_str().unwrap_or("").trim().to_string();
                        if is_consumable_buff_name(&nm) && !bm.consumable_buffs.iter().any(|x| x.1.eq_ignore_ascii_case(&nm)) {
                            bm.consumable_buffs.push((aid, nm));
                        }
                    }
                }
            }
        }

        detail_fields.push(format!(
            r#"
            d{idx}: report(code: "{code}") {{
              pdmg: table(fightIDs: [{fid}], dataType: DamageDone, sourceID: {pid})
              pcasts: table(fightIDs: [{fid}], dataType: Casts, sourceID: {pid})
              pbuffs: table(fightIDs: [{fid}], dataType: Buffs, sourceID: {pid})
            }}
            "#,
            idx = idx,
            code = escape_gql_str(code),
            fid = fid,
            pid = pid
        ));
        detail_plan.push((*eid, idx, dur_s));
    }

    if !detail_fields.is_empty() {
        let q_det = format!("query {{ reportData {{ {} }} }}", detail_fields.join("\n"));
        if let Ok(det_data) = wcl.gql(http, token, api_url, &q_det, json!({})).await {
            for (eid, idx, dur_s) in detail_plan {
                let dnode = &det_data["reportData"][format!("d{}", idx)];
                let Some(bm) = out.get_mut(&eid) else {
                    continue;
                };

                let mut top_casts: HashMap<u32, u32> = HashMap::new();
                if let Some(carr) = dnode["pcasts"]["data"]["entries"].as_array() {
                    for ce in carr {
                        let aid = ce["guid"].as_u64().unwrap_or(0) as u32;
                        let cnt = ce["total"].as_u64().unwrap_or(0) as u32;
                        top_casts.insert(aid, cnt);
                    }
                }

                if let Some(darr) = dnode["pdmg"]["data"]["entries"].as_array() {
                    let sum_dmg: u64 = darr.iter().map(|e| e["total"].as_u64().unwrap_or(0)).sum();
                    let mut tgt_totals: HashMap<String, u64> = HashMap::new();
                    for e in darr {
                        let aid = e["guid"].as_u64().unwrap_or(0) as u32;
                        let nm = e["name"].as_str().unwrap_or("Ability").to_string();
                        let tot = e["total"].as_u64().unwrap_or(0);
                        let share = if sum_dmg > 0 {
                            (tot as f64 / sum_dmg as f64) * 100.0
                        } else {
                            0.0
                        };
                        let casts = top_casts
                            .get(&aid)
                            .copied()
                            .unwrap_or_else(|| e["uses"].as_u64().unwrap_or(0) as u32);
                        let cpm = casts as f64 / (dur_s / 60.0);
                        let ticks = e["tickCount"].as_u64().unwrap_or(0) as u32;
                        let tpc = if ticks > 0 && casts > 0 {
                            Some(ticks as f64 / casts as f64)
                        } else {
                            None
                        };
                        bm.ability_shares.insert(aid, (nm, share, cpm, tpc));

                        if let Some(tarr) = e["targets"].as_array() {
                            for tg in tarr {
                                let tnm = tg["name"].as_str().unwrap_or("Target").to_string();
                                *tgt_totals.entry(tnm).or_insert(0) +=
                                    tg["total"].as_u64().unwrap_or(0);
                            }
                        }
                    }
                    let all_t: u64 = tgt_totals.values().sum();
                    let max_t: u64 = tgt_totals.values().copied().max().unwrap_or(0);
                    if all_t > 0 {
                        bm.off_target_pct = Some(((all_t - max_t) as f64 / all_t as f64) * 100.0);
                    }
                }

                if let Some(barr) = dnode["pbuffs"]["data"]["auras"].as_array() {
                    for ba in barr {
                        let aid = ba["guid"].as_u64().unwrap_or(0) as u32;
                        let nm = ba["name"].as_str().unwrap_or("").trim().to_string();
                        if is_consumable_buff_name(&nm)
                            && !bm
                                .consumable_buffs
                                .iter()
                                .any(|x| x.1.eq_ignore_ascii_case(&nm))
                        {
                            bm.consumable_buffs.push((aid, nm));
                        }
                    }
                }
            }
        }
    }

    out
}

fn gear_slot_name(idx: usize) -> &'static str {
    match idx {
        0 => "Head",
        1 => "Neck",
        2 => "Shoulder",
        4 => "Chest",
        5 => "Waist",
        6 => "Legs",
        7 => "Feet",
        8 => "Wrist",
        9 => "Hands",
        10 | 11 => "Ring",
        12 | 13 => "Trinket",
        14 => "Back",
        15 => "Main Hand",
        16 => "Off Hand",
        17 => "Ranged / Wand",
        _ => "Gear Slot",
    }
}

fn is_consumable_buff_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() || lower.contains("xp boost") || lower.contains("noggenfogger") {
        return false;
    }
    const EXACT_OR_SUBSTR: &[&str] = &[
        "supreme power",
        "distilled wisdom",
        "flask of",
        "shadow power",
        "greater arcane elixir",
        "arcane elixir",
        "greater firepower",
        "fire power",
        "frost power",
        "elixir of the mongoose",
        "elixir of giants",
        "elixir of brute force",
        "greater agility",
        "mageblood",
        "major spellblasting potion",
        "potion of elemental purging",
        "destruction potion",
        "haste potion",
        "potion of speed",
        "potion of wild magic",
        "mighty rage",
        "winterfall firewater",
        "juju power",
        "juju might",
        "well fed",
        "blessed sunfruit",
        "increased intellect",
        "cerebral cortex",
        "gizzard gum",
        "roids",
        "ground scorpok",
    ];
    EXACT_OR_SUBSTR.iter().any(|pat| lower.contains(pat))
}

fn consumable_to_market_term(buff_name: &str) -> Option<String> {
    let lower = buff_name.to_ascii_lowercase();
    if lower.contains("supreme power") {
        Some("Flask of Supreme Power".to_string())
    } else if lower.contains("distilled wisdom") {
        Some("Flask of Distilled Wisdom".to_string())
    } else if lower.contains("shadow power") {
        Some("Elixir of Shadow Power".to_string())
    } else if lower.contains("greater arcane elixir") {
        Some("Greater Arcane Elixir".to_string())
    } else if lower.contains("mongoose") {
        Some("Elixir of the Mongoose".to_string())
    } else if lower.contains("spellblasting") {
        Some("Major Spellblasting Potion".to_string())
    } else if lower.contains("elemental purging") {
        Some("Potion of Elemental Purging".to_string())
    } else if lower.contains("wizard oil") {
        Some("Wizard Oil".to_string())
    } else if lower.contains("firepower") {
        Some("Elixir of Greater Firepower".to_string())
    } else if lower.contains("giants") {
        Some("Elixir of Giants".to_string())
    } else if lower.contains("firewater") {
        Some("Winterfall Firewater".to_string())
    } else if lower.contains("mighty rage") {
        Some("Mighty Rage Potion".to_string())
    } else if lower.contains("destruction potion") {
        Some("Destruction Potion".to_string())
    } else if lower.contains("haste potion") {
        Some("Haste Potion".to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_forever_and_retail_report_urls_and_bare_codes() {
        let p1 = parse_report_input(
            "https://forever.warcraftlogs.com/reports/mRpPBynhgdXG84fk?type=damage-done&fight=5",
        )
        .unwrap();
        assert_eq!(p1.code, "mRpPBynhgdXG84fk");
        assert_eq!(p1.subdomain.as_deref(), Some("forever"));
        assert_eq!(p1.fight_id, Some(5));

        let p2 = parse_report_input("https://www.warcraftlogs.com/reports/a:AbCdEf1234567890#fight=12")
            .unwrap();
        assert_eq!(p2.code, "a:AbCdEf1234567890");
        assert_eq!(p2.subdomain.as_deref(), Some("www"));
        assert_eq!(p2.fight_id, Some(12));

        let p3 = parse_report_input("  mRpPBynhgdXG84fk ").unwrap();
        assert_eq!(p3.code, "mRpPBynhgdXG84fk");
        assert_eq!(p3.subdomain, None);
        assert_eq!(p3.fight_id, None);

        assert!(parse_report_input("not a report").is_err());
    }

    #[test]
    fn parses_character_id_and_slug_urls() {
        assert_eq!(
            parse_character_input("https://forever.warcraftlogs.com/character/id/114362380"),
            Some(ParsedCharacterInput::ById {
                id: 114362380,
                subdomain: Some("forever".to_string())
            })
        );
        assert_eq!(
            parse_character_input("114362380"),
            Some(ParsedCharacterInput::ById {
                id: 114362380,
                subdomain: None
            })
        );
        assert_eq!(
            parse_character_input(
                "https://forever.warcraftlogs.com/character/us/pvp/Blackhearts%20Shadow"
            ),
            Some(ParsedCharacterInput::BySlug {
                region: "us".to_string(),
                server_slug: "pvp".to_string(),
                name: "Blackhearts Shadow".to_string(),
                subdomain: Some("forever".to_string())
            })
        );
    }

    #[test]
    fn slugifies_wow_realm_names_correctly() {
        assert_eq!(slugify_server("Area 52"), "area-52");
        assert_eq!(slugify_server("Mal'Ganis"), "malganis");
        assert_eq!(slugify_server("Roleplay PvP"), "roleplay-pvp");
        assert_eq!(slugify_server("PvP"), "pvp");
    }
}
