use std::collections::HashMap;
use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect},
    Json,
};
use serde::{Deserialize, Serialize};

use crate::guild_ops::is_valid_discord_webhook;
use crate::{now_secs, sanitize_part, AppState};

fn strip_battletag(raw: &str) -> String {
    crate::util::strip_battletag(raw)
}

pub fn normalize_loot_rule(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "ms_os" | "ms>os" | "msos" => "ms_os",
        "sr" | "soft_reserve" | "soft reserve" => "sr",
        "plus_one" | "+1" | "plus1" => "plus_one",
        "loot_council" | "lc" | "loot council" => "loot_council",
        _ => "none",
    }
}

pub fn loot_rule_label(rule: &str) -> &'static str {
    match rule {
        "ms_os" => "MS > OS",
        "sr" => "Soft Reserve (SR)",
        "plus_one" => "+1",
        "loot_council" => "Loot Council",
        _ => "Not Set",
    }
}

fn normalize_role(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "tank" => "tank",
        "healer" | "heal" | "heals" => "healer",
        _ => "dps",
    }
}

fn normalize_signup_status(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "bench" | "tentative" => "bench",
        "late" => "late",
        "absent" | "out" => "absent",
        _ => "confirmed",
    }
}

// ============================================================================
// 1. Discord Account Linking (alongside Battle.net)
// ============================================================================

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn discord_oauth_config() -> Option<(String, String, String)> {
    let cid = std::env::var("DISCORD_CLIENT_ID").ok()?.trim().to_string();
    let secret = std::env::var("DISCORD_CLIENT_SECRET")
        .ok()?
        .trim()
        .to_string();
    let redirect = std::env::var("DISCORD_REDIRECT_URI")
        .ok()?
        .trim()
        .to_string();
    if cid.is_empty() || secret.is_empty() || redirect.is_empty() {
        return None;
    }
    Some((cid, secret, redirect))
}

pub async fn get_discord_link_status(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let configured = discord_oauth_config().is_some();
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::OK,
            Json(serde_json::json!({
                "configured": configured,
                "linked": false,
                "discordUsername": "",
            })),
        )
            .into_response();
    };
    let row = if let Some(client) = crate::pg::get_client().await {
        crate::db::guild_raids_repo::get_discord_link(&client, user.id)
            .await
            .ok()
            .flatten()
    } else {
        None
    };

    match row {
        Some((did, dname, linked_at)) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "configured": configured,
                "linked": true,
                "discordUserId": did,
                "discordUsername": dname,
                "linkedAt": linked_at,
            })),
        )
            .into_response(),
        None => (
            StatusCode::OK,
            Json(serde_json::json!({
                "configured": configured,
                "linked": false,
                "discordUsername": "",
            })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct DiscordStartQuery {
    #[serde(default)]
    pub return_to: String,
}

pub async fn start_discord_link(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<DiscordStartQuery>,
) -> impl IntoResponse {
    let Some((cid, _secret, redirect)) = discord_oauth_config() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "Discord account linking is not configured on this server yet."
            })),
        )
            .into_response();
    };
    let now = now_secs() as i64;
    let rand_state = format!("dl_{}", crate::packs_auth::random_hex(24));
    let safe_return =
        crate::security::validate_relative_return_to(Some(&q.return_to), "/forever/guilds");
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        )
            .into_response();
    };
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let _ = crate::db::guild_raids_repo::save_discord_oauth_state(
        &client,
        &rand_state,
        user.id,
        &safe_return,
        now + 600,
    )
    .await;

    let url = format!(
        "https://discord.com/api/oauth2/authorize?client_id={}&redirect_uri={}&response_type=code&scope=identify&state={}",
        percent_encode(&cid),
        percent_encode(&redirect),
        percent_encode(&rand_state),
    );
    (StatusCode::OK, Json(serde_json::json!({ "url": url }))).into_response()
}

#[derive(Debug, Deserialize)]
pub struct DiscordCallbackQuery {
    pub code: String,
    pub state: String,
}

pub async fn discord_link_callback(
    State(state): State<Arc<AppState>>,
    Query(q): Query<DiscordCallbackQuery>,
) -> impl IntoResponse {
    let Some((cid, secret, redirect)) = discord_oauth_config() else {
        return Redirect::to("/forever/guilds?discord=unconfigured").into_response();
    };
    let now = now_secs() as i64;
    let row = if let Some(client) = crate::pg::get_client().await {
        crate::db::guild_raids_repo::consume_discord_oauth_state(&client, q.state.trim()).await
    } else {
        None
    };
    let Some((user_id, raw_return_to, exp)) = row else {
        return Redirect::to("/forever/guilds?discord=invalid_state").into_response();
    };
    let return_to =
        crate::security::validate_relative_return_to(Some(&raw_return_to), "/forever/guilds");
    let ret_sep = if return_to.contains('?') { '&' } else { '?' };
    if now > exp {
        return Redirect::to(&format!("{return_to}{ret_sep}discord=expired")).into_response();
    }

    let token_resp = state
        .http
        .post("https://discord.com/api/oauth2/token")
        .form(&[
            ("client_id", cid.as_str()),
            ("client_secret", secret.as_str()),
            ("grant_type", "authorization_code"),
            ("code", q.code.trim()),
            ("redirect_uri", redirect.as_str()),
        ])
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await;
    let Ok(tr) = token_resp else {
        return Redirect::to(&format!("{return_to}{ret_sep}discord=error")).into_response();
    };
    let Ok(tok_json) = tr.json::<serde_json::Value>().await else {
        return Redirect::to(&format!("{return_to}{ret_sep}discord=error")).into_response();
    };
    let Some(access_token) = tok_json.get("access_token").and_then(|v| v.as_str()) else {
        return Redirect::to(&format!("{return_to}{ret_sep}discord=error")).into_response();
    };

    let me_resp = state
        .http
        .get("https://discord.com/api/users/@me")
        .bearer_auth(access_token)
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await;
    let Ok(mr) = me_resp else {
        return Redirect::to(&format!("{return_to}{ret_sep}discord=error")).into_response();
    };
    let Ok(me) = mr.json::<serde_json::Value>().await else {
        return Redirect::to(&format!("{return_to}{ret_sep}discord=error")).into_response();
    };
    let Some(did) = me.get("id").and_then(|v| v.as_str()) else {
        return Redirect::to(&format!("{return_to}{ret_sep}discord=error")).into_response();
    };
    let dname = me
        .get("global_name")
        .or_else(|| me.get("username"))
        .and_then(|v| v.as_str())
        .unwrap_or("DiscordUser")
        .to_string();

    if let Some(client) = crate::pg::get_client().await {
        let _ = crate::db::guild_raids_repo::upsert_discord_link(&client, user_id, did, &dname, now)
            .await;
    }

    Redirect::to(&format!("{return_to}{ret_sep}discord=linked")).into_response()
}

pub async fn unlink_discord(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let _ = crate::db::guild_raids_repo::delete_discord_link(&client, user.id).await;
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

// ============================================================================
// 2. Multi-Team Support per Guild
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuildTeamView {
    pub id: i64,
    pub guild_id: i64,
    pub name: String,
    pub raid_days: String,
    pub default_loot_rule: String,
    pub default_loot_rule_label: String,
    pub description: String,
    pub created_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTeamRequest {
    pub name: String,
    #[serde(default)]
    pub raid_days: String,
    #[serde(default)]
    pub default_loot_rule: String,
    #[serde(default)]
    pub description: String,
}

pub async fn list_guild_teams(
    State(_state): State<Arc<AppState>>,
    Path(guild_id): Path<i64>,
) -> impl IntoResponse {
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let teams: Vec<GuildTeamView> = client
        .query(
            "SELECT id, guild_id, name, raid_days, default_loot_rule, description, created_at
             FROM guild_teams WHERE guild_id = $1 ORDER BY created_at ASC",
            &[&guild_id],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| {
                    let rule: String = r.get(4);
                    GuildTeamView {
                        id: r.get(0),
                        guild_id: r.get(1),
                        name: r.get(2),
                        raid_days: r.get(3),
                        default_loot_rule_label: loot_rule_label(&rule).to_string(),
                        default_loot_rule: rule,
                        description: r.get(5),
                        created_at: r.get(6),
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    (StatusCode::OK, Json(serde_json::json!({ "teams": teams }))).into_response()
}

pub async fn create_guild_team(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
    Json(req): Json<CreateTeamRequest>,
) -> impl IntoResponse {
    let name = req.name.trim();
    if name.is_empty() || name.len() > 64 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Team name must be 1–64 characters." })),
        )
            .into_response();
    }
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if crate::pg_auth::guild_member_role_pg(guild_id, user.id)
        .await
        .is_none()
    {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let rule = normalize_loot_rule(&req.default_loot_rule);
    let now = now_secs() as i64;
    let raid_days: String = req.raid_days.trim().chars().take(80).collect();
    let description: String = req.description.trim().chars().take(300).collect();
    let id = crate::db::guild_raids_repo::create_team(
        &client,
        guild_id,
        name,
        &raid_days,
        rule,
        &description,
        now,
    )
    .await
    .unwrap_or(0);
    (
        StatusCode::CREATED,
        Json(serde_json::json!({ "ok": true, "id": id })),
    )
        .into_response()
}

pub async fn delete_guild_team(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((guild_id, team_id)): Path<(i64, i64)>,
) -> impl IntoResponse {
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if crate::pg_auth::guild_member_role_pg(guild_id, user.id)
        .await
        .is_none()
    {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let _ = crate::db::guild_raids_repo::delete_team(&client, guild_id, team_id).await;
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

// ============================================================================
// 3. Raid Events, Signups, PUG Fills, Attendance & Auto-Updating Discord Embed
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RaidSignupView {
    pub id: i64,
    pub display_name: String,
    pub character_name: String,
    pub class_name: String,
    pub spec_note: String,
    pub role: String,
    pub status: String,
    pub is_pug: bool,
    pub sr_item: String,
    #[serde(default)]
    pub sr_item_id: i64,
    pub note: String,
    pub is_mine: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RaidEventView {
    pub id: i64,
    pub guild_id: i64,
    pub team_id: Option<i64>,
    pub team_name: String,
    pub title: String,
    pub instance_name: String,
    pub starts_at: i64,
    pub max_size: i64,
    pub loot_rule: String,
    pub loot_rule_label: String,
    pub loot_notes: String,
    pub allow_pugs: bool,
    pub discord_synced: bool,
    pub report_code: String,
    pub created_by: String,
    pub signups: Vec<RaidSignupView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttendanceRow {
    pub character_name: String,
    pub confirmed: i64,
    pub total: i64,
    pub pct: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRaidEventRequest {
    #[serde(default)]
    pub team_id: Option<i64>,
    pub title: String,
    #[serde(default)]
    pub instance_name: String,
    pub starts_at: i64,
    #[serde(default = "default_max_size")]
    pub max_size: i64,
    #[serde(default)]
    pub loot_rule: String,
    #[serde(default)]
    pub loot_notes: String,
    #[serde(default = "default_true")]
    pub allow_pugs: bool,
}

fn default_max_size() -> i64 {
    40
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertSignupRequest {
    pub character_name: String,
    #[serde(default)]
    pub class_name: String,
    #[serde(default)]
    pub spec_note: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub is_pug: bool,
    #[serde(default)]
    pub sr_item: String,
    #[serde(default)]
    pub sr_item_id: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    #[serde(default)]
    pub team_id: Option<i64>,
}

pub fn build_discord_event_embed(guild_name: &str, ev: &RaidEventView) -> serde_json::Value {
    let fmt_group = |role_filter: &str| -> String {
        let lines: Vec<String> = ev
            .signups
            .iter()
            .filter(|s| s.status == "confirmed" && s.role == role_filter)
            .map(|s| {
                let pug = if s.is_pug { " [PUG]" } else { "" };
                let sr = if ev.loot_rule == "sr" && !s.sr_item.is_empty() {
                    format!(" — SR: {}", s.sr_item)
                } else {
                    String::new()
                };
                let cls = if s.class_name.is_empty() {
                    ""
                } else {
                    &s.class_name
                };
                format!("• **{}** {} {}{}", s.character_name, cls, pug, sr)
                    .trim()
                    .to_string()
            })
            .collect();
        if lines.is_empty() {
            "_None yet_".into()
        } else {
            lines.join("\n")
        }
    };

    let bench_lines: Vec<String> = ev
        .signups
        .iter()
        .filter(|s| s.status != "confirmed")
        .map(|s| format!("{} ({})", s.character_name, s.status))
        .collect();

    let confirmed_count = ev
        .signups
        .iter()
        .filter(|s| s.status == "confirmed")
        .count();
    let team_label = if ev.team_name.is_empty() {
        guild_name.to_string()
    } else {
        format!("{guild_name} · {}", ev.team_name)
    };
    let mut fields = vec![
        serde_json::json!({
            "name": "Raid Info",
            "value": format!(
                "**Instance:** {}\n**When:** <t:{}:F>\n**Loot:** {}\n**Roster:** {}/{} confirmed{}",
                if ev.instance_name.is_empty() { "TBD" } else { &ev.instance_name },
                ev.starts_at,
                ev.loot_rule_label,
                confirmed_count,
                ev.max_size,
                if ev.allow_pugs { " (PUGs open)" } else { "" }
            ),
            "inline": false
        }),
        serde_json::json!({ "name": "Tanks", "value": fmt_group("tank"), "inline": true }),
        serde_json::json!({ "name": "Healers", "value": fmt_group("healer"), "inline": true }),
        serde_json::json!({ "name": "DPS", "value": fmt_group("dps"), "inline": true }),
    ];
    if !bench_lines.is_empty() {
        fields.push(serde_json::json!({
            "name": "Bench / Late / Absent",
            "value": bench_lines.join(", "),
            "inline": false
        }));
    }
    if !ev.loot_notes.is_empty() {
        fields.push(serde_json::json!({
            "name": "Loot Notes",
            "value": ev.loot_notes,
            "inline": false
        }));
    }

    serde_json::json!({
        "embeds": [{
            "title": format!("{} — {}", team_label, ev.title),
            "color": 13936723,
            "fields": fields,
            "footer": { "text": "Auto-updated by LiteForge Raid Signups" }
        }]
    })
}

pub(crate) fn spawn_discord_event_sync(state: Arc<AppState>, event_id: i64) {
    tokio::spawn(async move {
        let sync_ctx = {
            let Some(client) = crate::pg::get_client().await else {
                return;
            };
            let row = client
                .query_opt(
                    "SELECT e.guild_id, g.name, COALESCE(t.name, ''), e.title, e.instance_name,
                            e.starts_at, e.max_size::BIGINT, e.loot_rule, e.loot_notes, e.allow_pugs,
                            e.discord_message_id, e.created_by, e.team_id,
                            COALESCE(w.discord_webhook_url, ''), COALESCE(w.enabled, FALSE)
                     FROM guild_raid_events e
                     JOIN guilds g ON g.id = e.guild_id
                     LEFT JOIN guild_teams t ON t.id = e.team_id
                     LEFT JOIN guild_webhooks w ON w.guild_id = e.guild_id
                     WHERE e.id = $1",
                    &[&event_id],
                )
                .await
                .ok()
                .flatten();
            let Some(r) = row else {
                return;
            };
            let guild_id: i64 = r.get(0);
            let gname: String = r.get(1);
            let tname: String = r.get(2);
            let title: String = r.get(3);
            let inst: String = r.get(4);
            let starts_at: i64 = r.get(5);
            let max_size: i64 = r.get(6);
            let loot_rule: String = r.get(7);
            let loot_notes: String = r.get(8);
            let allow_pugs: bool = r.get(9);
            let msg_id: String = r.get(10);
            let created_by: String = r.get(11);
            let team_id: Option<i64> = r.get(12);
            let webhook_url: String = r.get(13);
            let wh_enabled: bool = r.get(14);

            if !wh_enabled
                || webhook_url.trim().is_empty()
                || !is_valid_discord_webhook(&webhook_url)
            {
                return;
            }
            let signups: Vec<RaidSignupView> = client
                .query(
                    "SELECT id, display_name, character_name, class_name, spec_note, role,
                            status, is_pug, sr_item, note, sr_item_id
                     FROM guild_raid_signups WHERE event_id = $1 ORDER BY updated_at ASC",
                    &[&event_id],
                )
                .await
                .map(|rows| {
                    rows.into_iter()
                        .map(|r| RaidSignupView {
                            id: r.get(0),
                            display_name: r.get(1),
                            character_name: r.get(2),
                            class_name: r.get(3),
                            spec_note: r.get(4),
                            role: r.get(5),
                            status: r.get(6),
                            is_pug: r.get(7),
                            sr_item: r.get(8),
                            sr_item_id: r.get(10),
                            note: r.get(9),
                            is_mine: false,
                        })
                        .collect()
                })
                .unwrap_or_default();

            let ev = RaidEventView {
                id: event_id,
                guild_id,
                team_id,
                team_name: tname,
                title,
                instance_name: inst,
                starts_at,
                max_size,
                loot_rule_label: loot_rule_label(&loot_rule).to_string(),
                loot_rule,
                loot_notes,
                allow_pugs,
                discord_synced: !msg_id.is_empty(),
                report_code: String::new(),
                created_by,
                signups,
            };
            (webhook_url, msg_id, build_discord_event_embed(&gname, &ev))
        };

        let (webhook_url, existing_msg_id, body) = sync_ctx;
        if existing_msg_id.is_empty() {
            let post_url = format!("{webhook_url}?wait=true");
            if let Ok(resp) = state
                .http
                .post(&post_url)
                .json(&body)
                .timeout(std::time::Duration::from_secs(6))
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(v) = resp.json::<serde_json::Value>().await {
                        if let Some(new_id) = v.get("id").and_then(|x| x.as_str()) {
                            if let Some(client) = crate::pg::get_client().await {
                                let _ =
                                    crate::db::guild_raids_repo::set_event_discord_message_id(
                                        &client, event_id, new_id,
                                    )
                                    .await;
                            }
                        }
                    }
                }
            }
        } else {
            let patch_url = format!("{webhook_url}/messages/{existing_msg_id}");
            let _ = state
                .http
                .patch(&patch_url)
                .json(&body)
                .timeout(std::time::Duration::from_secs(6))
                .send()
                .await;
        }
    });
}

pub async fn list_guild_raid_events(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
    Query(q): Query<EventsQuery>,
) -> impl IntoResponse {
    let viewer_id = crate::pg_auth::authenticate_headers_pg(&headers)
        .await
        .map(|u| u.id);
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };

    let events: Vec<RaidEventView> = client
        .query(
            "SELECT e.id, e.guild_id, e.team_id, COALESCE(t.name, ''), e.title, e.instance_name,
                    e.starts_at, e.max_size::BIGINT, e.loot_rule, e.loot_notes, e.allow_pugs,
                    e.discord_message_id, e.created_by, COALESCE(e.report_code, '')
             FROM guild_raid_events e
             LEFT JOIN guild_teams t ON t.id = e.team_id
             WHERE e.guild_id = $1 AND ($2::BIGINT IS NULL OR e.team_id = $2)
             ORDER BY e.starts_at DESC
             LIMIT 40",
            &[&guild_id, &q.team_id],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| {
                    let rule: String = r.get(8);
                    let msg_id: String = r.get(11);
                    RaidEventView {
                        id: r.get(0),
                        guild_id: r.get(1),
                        team_id: r.get(2),
                        team_name: r.get(3),
                        title: r.get(4),
                        instance_name: r.get(5),
                        starts_at: r.get(6),
                        max_size: r.get(7),
                        loot_rule_label: loot_rule_label(&rule).to_string(),
                        loot_rule: rule,
                        loot_notes: r.get(9),
                        allow_pugs: r.get(10),
                        discord_synced: !msg_id.is_empty(),
                        report_code: r.get(13),
                        created_by: r.get(12),
                        signups: Vec::new(),
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let mut out_events = Vec::with_capacity(events.len());
    let mut att_map: HashMap<String, (i64, i64)> = HashMap::new();

    for mut ev in events {
        let signups: Vec<RaidSignupView> = client
            .query(
                "SELECT id, user_id, display_name, character_name, class_name, spec_note,
                        role, status, is_pug, sr_item, note, sr_item_id
                 FROM guild_raid_signups WHERE event_id = $1
                 ORDER BY CASE status WHEN 'confirmed' THEN 0 WHEN 'late' THEN 1 WHEN 'bench' THEN 2 ELSE 3 END, updated_at ASC",
                &[&ev.id],
            )
            .await
            .map(|rows| {
                rows.into_iter()
                    .map(|r| {
                        let uid: Option<i64> = r.get(1);
                        RaidSignupView {
                            id: r.get(0),
                            display_name: r.get(2),
                            character_name: r.get(3),
                            class_name: r.get(4),
                            spec_note: r.get(5),
                            role: r.get(6),
                            status: r.get(7),
                            is_pug: r.get(8),
                            sr_item: r.get(9),
                            sr_item_id: r.get(11),
                            note: r.get(10),
                            is_mine: viewer_id.is_some() && viewer_id == uid,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        for s in &signups {
            if !s.is_pug {
                let e = att_map.entry(s.character_name.clone()).or_insert((0, 0));
                e.1 += 1;
                if s.status == "confirmed" || s.status == "late" {
                    e.0 += 1;
                }
            }
        }
        ev.signups = signups;
        out_events.push(ev);
    }

    let mut attendance: Vec<AttendanceRow> = att_map
        .into_iter()
        .map(|(character_name, (confirmed, total))| AttendanceRow {
            character_name,
            confirmed,
            total,
            pct: if total > 0 {
                (confirmed * 100) / total
            } else {
                0
            },
        })
        .collect();
    attendance.sort_by(|a, b| b.pct.cmp(&a.pct).then_with(|| b.confirmed.cmp(&a.confirmed)));

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "events": out_events,
            "attendance": attendance,
        })),
    )
        .into_response()
}

pub async fn create_guild_raid_event(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
    Json(req): Json<CreateRaidEventRequest>,
) -> impl IntoResponse {
    let title = req.title.trim();
    if title.is_empty() || title.len() > 100 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Event title must be 1–100 characters." })),
        )
            .into_response();
    }
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if crate::pg_auth::guild_member_role_pg(guild_id, user.id)
        .await
        .is_none()
    {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let rule = normalize_loot_rule(&req.loot_rule);
    let now = now_secs() as i64;
    let max_size = req.max_size.clamp(5, 40) as i32;
    let instance_name: String = req.instance_name.trim().chars().take(80).collect();
    let loot_notes: String = req.loot_notes.trim().chars().take(300).collect();
    let created_by = strip_battletag(&user.battletag);
    let event_id: i64 = match client
        .query_one(
            "INSERT INTO guild_raid_events
                (guild_id, team_id, title, instance_name, starts_at, max_size, loot_rule, loot_notes, allow_pugs, discord_message_id, created_by, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, '', $10, $11, $11)
             RETURNING id",
            &[
                &guild_id,
                &req.team_id,
                &title,
                &instance_name,
                &req.starts_at,
                &max_size,
                &rule,
                &loot_notes,
                &req.allow_pugs,
                &created_by,
                &now,
            ],
        )
        .await
    {
        Ok(row) => row.get(0),
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("Failed creating raid event: {}", crate::pg::fmt_pg_err(&e)) })),
            )
                .into_response();
        }
    };
    drop(client);

    spawn_discord_event_sync(state.clone(), event_id);
    (
        StatusCode::CREATED,
        Json(serde_json::json!({ "ok": true, "id": event_id })),
    )
        .into_response()
}

pub async fn upsert_raid_signup(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((guild_id, event_id)): Path<(i64, i64)>,
    Json(req): Json<UpsertSignupRequest>,
) -> impl IntoResponse {
    let char_name = req.character_name.trim();
    if char_name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Character name is required." })),
        )
            .into_response();
    }
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to sign up." })),
        )
            .into_response();
    };
    let is_member = crate::pg_auth::guild_member_role_pg(guild_id, user.id)
        .await
        .is_some();
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let allow_pugs: Option<bool> = client
        .query_opt(
            "SELECT allow_pugs FROM guild_raid_events WHERE id = $1 AND guild_id = $2",
            &[&event_id, &guild_id],
        )
        .await
        .ok()
        .flatten()
        .map(|r| r.get(0));
    let Some(pugs_allowed) = allow_pugs else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Raid event not found." })),
        )
            .into_response();
    };
    if !is_member && !pugs_allowed {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "This event is guild members only." })),
        )
            .into_response();
    }
    let role = normalize_role(&req.role);
    let status = normalize_signup_status(&req.status);
    let now = now_secs() as i64;
    let is_pug = !is_member || req.is_pug;
    let clean_char: String = char_name.chars().take(64).collect();
    let clean_class: String = req.class_name.trim().chars().take(32).collect();
    let clean_spec: String = req.spec_note.trim().chars().take(64).collect();
    let clean_sr: String = req.sr_item.trim().chars().take(100).collect();
    let clean_note: String = req.note.trim().chars().take(200).collect();
    let sr_item_id = req.sr_item_id.max(0);

    // Members manually adding a PUG pass is_pug=true without overwriting their own signup
    if req.is_pug && is_member {
        let _ = client
            .execute(
                "INSERT INTO guild_raid_signups
                    (event_id, user_id, display_name, character_name, class_name, spec_note, role, status, is_pug, sr_item, sr_item_id, note, updated_at)
                 VALUES ($1, NULL, $2, $3, $4, $5, $6, $7, TRUE, $8, $9, $10, $11)",
                &[
                    &event_id,
                    &char_name,
                    &clean_char,
                    &clean_class,
                    &clean_spec,
                    &role,
                    &status,
                    &clean_sr,
                    &sr_item_id,
                    &clean_note,
                    &now,
                ],
            )
            .await;
    } else {
        let existing: Option<i64> = client
            .query_opt(
                "SELECT id FROM guild_raid_signups WHERE event_id = $1 AND user_id = $2 LIMIT 1",
                &[&event_id, &user.id],
            )
            .await
            .ok()
            .flatten()
            .map(|r| r.get(0));
        if let Some(sid) = existing {
            let _ = client
                .execute(
                    "UPDATE guild_raid_signups
                     SET character_name = $1, class_name = $2, spec_note = $3,
                         role = $4, status = $5, sr_item = $6, sr_item_id = $7, note = $8, updated_at = $9
                     WHERE id = $10",
                    &[
                        &clean_char,
                        &clean_class,
                        &clean_spec,
                        &role,
                        &status,
                        &clean_sr,
                        &sr_item_id,
                        &clean_note,
                        &now,
                        &sid,
                    ],
                )
                .await;
        } else {
            let display_name = strip_battletag(&user.battletag);
            let _ = client
                .execute(
                    "INSERT INTO guild_raid_signups
                        (event_id, user_id, display_name, character_name, class_name, spec_note, role, status, is_pug, sr_item, sr_item_id, note, updated_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
                    &[
                        &event_id,
                        &user.id,
                        &display_name,
                        &clean_char,
                        &clean_class,
                        &clean_spec,
                        &role,
                        &status,
                        &is_pug,
                        &clean_sr,
                        &sr_item_id,
                        &clean_note,
                        &now,
                    ],
                )
                .await;
        }
    }
    let _ = sanitize_part(char_name, 32);
    drop(client);

    spawn_discord_event_sync(state.clone(), event_id);
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub async fn delete_raid_signup(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((guild_id, event_id, signup_id)): Path<(i64, i64, i64)>,
) -> impl IntoResponse {
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let is_member = crate::pg_auth::guild_member_role_pg(guild_id, user.id)
        .await
        .is_some();
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let owner: Option<Option<i64>> = client
        .query_opt(
            "SELECT user_id FROM guild_raid_signups WHERE id = $1 AND event_id = $2",
            &[&signup_id, &event_id],
        )
        .await
        .ok()
        .flatten()
        .map(|r| r.get(0));
    let Some(owner_uid) = owner else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Signup not found." })),
        )
            .into_response();
    };
    if owner_uid != Some(user.id) && !is_member {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Cannot remove another player's signup." })),
        )
            .into_response();
    }
    let deleted = crate::db::guild_raids_repo::delete_signup(&client, signup_id)
        .await
        .unwrap_or(0)
        > 0;
    drop(client);

    if deleted {
        spawn_discord_event_sync(state.clone(), event_id);
    }
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

// ============================================================================
// 4. Public PUG Raid Finder Board (`GET /api/v1/raids/public`)
// ============================================================================

#[derive(Debug, Deserialize)]
pub struct PublicRaidsQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub instance: String,
    #[serde(default)]
    pub loot_rule: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkReportRequest {
    #[serde(default)]
    pub report_code: String,
}

pub async fn link_raid_event_report(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((guild_id, event_id)): Path<(i64, i64)>,
    Json(req): Json<LinkReportRequest>,
) -> impl IntoResponse {
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        );
    };
    if crate::pg_auth::guild_member_role_pg(guild_id, user.id)
        .await
        .is_none()
    {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Only guild members can link raid logs." })),
        );
    }
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let clean_code = sanitize_part(req.report_code.trim(), 32);
    let updated = client
        .execute(
            "UPDATE guild_raid_events SET report_code = $1 WHERE id = $2 AND guild_id = $3",
            &[&clean_code, &event_id, &guild_id],
        )
        .await
        .unwrap_or(0);
    if updated == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Raid event not found." })),
        );
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "reportCode": clean_code })),
    )
}

pub async fn list_public_raids(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<PublicRaidsQuery>,
) -> impl IntoResponse {
    let now = now_secs() as i64;
    let flavor = if q.flavor.trim().is_empty() {
        "all".to_string()
    } else {
        crate::game_scope::normalize_flavor(&q.flavor).to_string()
    };
    match crate::pg_queries::list_upcoming_public_raids(
        &flavor,
        &q.instance,
        &q.loot_rule,
        now - 3600,
    )
    .await
    {
        Some(raids) => (
            StatusCode::OK,
            [
                (
                    axum::http::header::CACHE_CONTROL,
                    "public, max-age=30, stale-while-revalidate=60",
                ),
                (
                    axum::http::header::HeaderName::from_static("x-liteforge-db"),
                    "postgres",
                ),
            ],
            Json(serde_json::json!({ "raids": raids })),
        ),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            [
                (axum::http::header::CACHE_CONTROL, "no-store"),
                (
                    axum::http::header::HeaderName::from_static("x-liteforge-db"),
                    "postgres",
                ),
            ],
            Json(serde_json::json!({ "error": "Database unavailable", "raids": [] })),
        ),
    }
}

// ============================================================================
// 5. Boss Assignment Sheets Tied to Live Raid Roster
// ============================================================================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAssignmentRequest {
    #[serde(default)]
    pub boss_name: String,
    #[serde(default)]
    pub slot_label: String,
    pub assigned_char: String,
    #[serde(default)]
    pub role_type: String,
    #[serde(default)]
    pub note: String,
}

pub async fn list_raid_assignments(
    State(_state): State<Arc<AppState>>,
    Path((_guild_id, event_id)): Path<(i64, i64)>,
) -> impl IntoResponse {
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let assignments = crate::db::assignments_repo::list_assignments(&client, event_id).await;
    (
        StatusCode::OK,
        Json(serde_json::json!({ "assignments": assignments })),
    )
        .into_response()
}

pub async fn create_raid_assignment(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((guild_id, event_id)): Path<(i64, i64)>,
    Json(req): Json<CreateAssignmentRequest>,
) -> impl IntoResponse {
    let assigned_char: String = req.assigned_char.trim().chars().take(48).collect();
    if assigned_char.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Select a confirmed player from the roster." })),
        )
            .into_response();
    }
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if crate::pg_auth::guild_member_role_pg(guild_id, user.id)
        .await
        .is_none()
    {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let boss_name: String = if req.boss_name.trim().is_empty() {
        "General".to_string()
    } else {
        req.boss_name.trim().chars().take(80).collect()
    };
    let slot_label: String = if req.slot_label.trim().is_empty() {
        "Task".to_string()
    } else {
        req.slot_label.trim().chars().take(48).collect()
    };
    let role_type = match req.role_type.trim().to_ascii_lowercase().as_str() {
        "tank" | "interrupt" | "dispel" | "healer_cd" | "soak" | "puller" | "decurse" | "cc" => {
            req.role_type.trim().to_ascii_lowercase()
        }
        _ => "task".to_string(),
    };
    let note: String = req.note.trim().chars().take(160).collect();
    let updated_by = strip_battletag(&user.battletag);
    let now = now_secs() as i64;
    match crate::db::assignments_repo::insert_assignment(
        &client,
        &crate::db::assignments_repo::NewAssignment {
            event_id,
            boss_name: &boss_name,
            slot_label: &slot_label,
            assigned_char: &assigned_char,
            role_type: &role_type,
            note: &note,
            updated_by: &updated_by,
            now,
        },
    )
    .await
    {
        Ok(id) => (
            StatusCode::CREATED,
            Json(serde_json::json!({ "ok": true, "id": id })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed saving assignment: {e}") })),
        )
            .into_response(),
    }
}

pub async fn delete_raid_assignment(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((guild_id, event_id, assign_id)): Path<(i64, i64, i64)>,
) -> impl IntoResponse {
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if crate::pg_auth::guild_member_role_pg(guild_id, user.id)
        .await
        .is_none()
    {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let _ = crate::db::assignments_repo::delete_assignment(&client, event_id, assign_id).await;
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_all_loot_rules_and_builds_discord_embed() {
        assert_eq!(normalize_loot_rule("MS>OS"), "ms_os");
        assert_eq!(normalize_loot_rule("SR"), "sr");
        assert_eq!(normalize_loot_rule("+1"), "plus_one");
        assert_eq!(normalize_loot_rule("Loot Council"), "loot_council");
        assert_eq!(normalize_loot_rule(""), "none");
        assert_eq!(loot_rule_label("sr"), "Soft Reserve (SR)");

        let ev = RaidEventView {
            id: 1,
            guild_id: 1,
            team_id: Some(1),
            team_name: "Team Alpha".into(),
            title: "Onyxia Clear".into(),
            instance_name: "Onyxia's Lair".into(),
            starts_at: 1800000000,
            max_size: 40,
            loot_rule: "sr".into(),
            loot_rule_label: "Soft Reserve (SR)".into(),
            loot_notes: "2x SR per raider".into(),
            allow_pugs: true,
            discord_synced: false,
            report_code: String::new(),
            created_by: "Leader".into(),
            signups: vec![RaidSignupView {
                id: 1,
                display_name: "Tank".into(),
                character_name: "Bulwark".into(),
                class_name: "Warrior".into(),
                spec_note: "Prot".into(),
                role: "tank".into(),
                status: "confirmed".into(),
                is_pug: true,
                sr_item: "Vis'kag".into(),
                sr_item_id: 17075,
                note: String::new(),
                is_mine: false,
            }],
        };
        let embed = build_discord_event_embed("LiteForge", &ev);
        let text = embed.to_string();
        assert!(text.contains("Team Alpha"));
        assert!(text.contains("[PUG]"));
        assert!(text.contains("Vis'kag"));
        assert!(text.contains("Soft Reserve (SR)"));
    }
}
