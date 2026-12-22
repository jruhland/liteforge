use std::collections::HashMap;
use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::guild_ops::is_valid_discord_webhook;
use crate::{now_secs, packs_auth, sanitize_part, AppState};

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

pub fn init_guild_raid_tables(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS user_discord_links (
            user_id          INTEGER PRIMARY KEY,
            discord_user_id  TEXT NOT NULL UNIQUE,
            discord_username TEXT NOT NULL DEFAULT '',
            linked_at        INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS discord_oauth_states (
            state       TEXT PRIMARY KEY,
            user_id     INTEGER NOT NULL,
            return_to   TEXT NOT NULL DEFAULT '',
            expires_at  INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS guild_teams (
            id                INTEGER PRIMARY KEY AUTOINCREMENT,
            guild_id          INTEGER NOT NULL,
            name              TEXT NOT NULL,
            raid_days         TEXT NOT NULL DEFAULT '',
            default_loot_rule TEXT NOT NULL DEFAULT 'ms_os',
            description       TEXT NOT NULL DEFAULT '',
            created_at        INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_guild_teams_guild
            ON guild_teams (guild_id, created_at ASC);

        CREATE TABLE IF NOT EXISTS guild_raid_events (
            id                 INTEGER PRIMARY KEY AUTOINCREMENT,
            guild_id           INTEGER NOT NULL,
            team_id            INTEGER,
            title              TEXT NOT NULL,
            instance_name      TEXT NOT NULL DEFAULT '',
            starts_at          INTEGER NOT NULL,
            max_size           INTEGER NOT NULL DEFAULT 40,
            loot_rule          TEXT NOT NULL DEFAULT 'ms_os',
            loot_notes         TEXT NOT NULL DEFAULT '',
            allow_pugs         INTEGER NOT NULL DEFAULT 1,
            discord_message_id TEXT NOT NULL DEFAULT '',
            created_by         TEXT NOT NULL DEFAULT '',
            created_at         INTEGER NOT NULL,
            updated_at         INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_guild_raid_events_guild
            ON guild_raid_events (guild_id, starts_at DESC);

        CREATE TABLE IF NOT EXISTS guild_raid_signups (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            event_id       INTEGER NOT NULL,
            user_id        INTEGER,
            display_name   TEXT NOT NULL,
            character_name TEXT NOT NULL,
            class_name     TEXT NOT NULL DEFAULT '',
            spec_note      TEXT NOT NULL DEFAULT '',
            role           TEXT NOT NULL DEFAULT 'dps',
            status         TEXT NOT NULL DEFAULT 'confirmed',
            is_pug         INTEGER NOT NULL DEFAULT 0,
            sr_item        TEXT NOT NULL DEFAULT '',
            sr_item_id     INTEGER NOT NULL DEFAULT 0,
            note           TEXT NOT NULL DEFAULT '',
            updated_at     INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_guild_raid_signups_event
            ON guild_raid_signups (event_id, status, role);
        ",
    )?;
    let _ = conn.execute(
        "ALTER TABLE guild_raid_signups ADD COLUMN sr_item_id INTEGER NOT NULL DEFAULT 0",
        [],
    );
    Ok(())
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
    let secret = std::env::var("DISCORD_CLIENT_SECRET").ok()?.trim().to_string();
    let redirect = std::env::var("DISCORD_REDIRECT_URI").ok()?.trim().to_string();
    if cid.is_empty() || secret.is_empty() || redirect.is_empty() {
        return None;
    }
    Some((cid, secret, redirect))
}

pub async fn get_discord_link_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let configured = discord_oauth_config().is_some();
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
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
    let row = crate::db::guild_raids_repo::get_discord_link(&db, user.id)
        .ok()
        .flatten();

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
    State(state): State<Arc<AppState>>,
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
    let rand_state = format!("dl_{}_{:x}", now, now.wrapping_mul(2654435761) & 0xFFFF_FFFF);
    let safe_return = if q.return_to.starts_with('/') {
        q.return_to
    } else {
        "/forever/guilds".to_string()
    };
    {
        let db = state.db.lock().expect("db mutex poisoned");
        let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
            )
                .into_response();
        };
        let _ = crate::db::guild_raids_repo::save_discord_oauth_state(
            &db,
            &rand_state,
            user.id,
            &safe_return,
            now + 600,
        );
    }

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
    let row = {
        let db = state.db.lock().expect("db mutex poisoned");
        crate::db::guild_raids_repo::consume_discord_oauth_state(&db, q.state.trim())
    };
    let Some((user_id, return_to, exp)) = row else {
        return Redirect::to("/forever/guilds?discord=invalid_state").into_response();
    };
    if now > exp {
        return Redirect::to("/forever/guilds?discord=expired").into_response();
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
        return Redirect::to(&format!("{return_to}?discord=error")).into_response();
    };
    let Ok(tok_json) = tr.json::<serde_json::Value>().await else {
        return Redirect::to(&format!("{return_to}?discord=error")).into_response();
    };
    let Some(access_token) = tok_json.get("access_token").and_then(|v| v.as_str()) else {
        return Redirect::to(&format!("{return_to}?discord=error")).into_response();
    };

    let me_resp = state
        .http
        .get("https://discord.com/api/users/@me")
        .bearer_auth(access_token)
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await;
    let Ok(mr) = me_resp else {
        return Redirect::to(&format!("{return_to}?discord=error")).into_response();
    };
    let Ok(me) = mr.json::<serde_json::Value>().await else {
        return Redirect::to(&format!("{return_to}?discord=error")).into_response();
    };
    let Some(did) = me.get("id").and_then(|v| v.as_str()) else {
        return Redirect::to(&format!("{return_to}?discord=error")).into_response();
    };
    let dname = me
        .get("global_name")
        .or_else(|| me.get("username"))
        .and_then(|v| v.as_str())
        .unwrap_or("DiscordUser")
        .to_string();

    {
        let db = state.db.lock().expect("db mutex poisoned");
        let _ = crate::db::guild_raids_repo::upsert_discord_link(&db, user_id, did, &dname, now);
    }

    Redirect::to(&format!("{return_to}?discord=linked")).into_response()
}

pub async fn unlink_discord(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let _ = crate::db::guild_raids_repo::delete_discord_link(&db, user.id);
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
    State(state): State<Arc<AppState>>,
    Path(guild_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let teams: Vec<GuildTeamView> = db
        .prepare(
            "SELECT id, guild_id, name, raid_days, default_loot_rule, description, created_at
             FROM guild_teams WHERE guild_id = ?1 ORDER BY created_at ASC",
        )
        .and_then(|mut stmt| {
            let it = stmt.query_map(params![guild_id], |r| {
                let rule: String = r.get(4)?;
                Ok(GuildTeamView {
                    id: r.get(0)?,
                    guild_id: r.get(1)?,
                    name: r.get(2)?,
                    raid_days: r.get(3)?,
                    default_loot_rule_label: loot_rule_label(&rule).to_string(),
                    default_loot_rule: rule,
                    description: r.get(5)?,
                    created_at: r.get(6)?,
                })
            })?;
            Ok(it.filter_map(Result::ok).collect())
        })
        .unwrap_or_default();

    (StatusCode::OK, Json(serde_json::json!({ "teams": teams }))).into_response()
}

pub async fn create_guild_team(
    State(state): State<Arc<AppState>>,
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
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let rule = normalize_loot_rule(&req.default_loot_rule);
    let now = now_secs() as i64;
    let id = crate::db::guild_raids_repo::create_team(
        &db,
        guild_id,
        name,
        &req.raid_days.trim().chars().take(80).collect::<String>(),
        rule,
        &req.description.trim().chars().take(300).collect::<String>(),
        now,
    )
    .unwrap_or(0);
    (StatusCode::CREATED, Json(serde_json::json!({ "ok": true, "id": id }))).into_response()
}

pub async fn delete_guild_team(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((guild_id, team_id)): Path<(i64, i64)>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let _ = crate::db::guild_raids_repo::delete_team(&db, guild_id, team_id);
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

pub fn build_discord_event_embed(
    guild_name: &str,
    ev: &RaidEventView,
) -> serde_json::Value {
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
                let cls = if s.class_name.is_empty() { "" } else { &s.class_name };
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

    let confirmed_count = ev.signups.iter().filter(|s| s.status == "confirmed").count();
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
            let db = state.db.lock().expect("db mutex poisoned");
            let row = db
                .query_row(
                    "SELECT e.guild_id, g.name, COALESCE(t.name, ''), e.title, e.instance_name,
                            e.starts_at, e.max_size, e.loot_rule, e.loot_notes, e.allow_pugs,
                            e.discord_message_id, e.created_by, e.team_id,
                            COALESCE(w.discord_webhook_url, ''), COALESCE(w.enabled, 0)
                     FROM guild_raid_events e
                     JOIN guilds g ON g.id = e.guild_id
                     LEFT JOIN guild_teams t ON t.id = e.team_id
                     LEFT JOIN guild_webhooks w ON w.guild_id = e.guild_id
                     WHERE e.id = ?1",
                    params![event_id],
                    |r| {
                        Ok((
                            r.get::<_, i64>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                            r.get::<_, i64>(5)?,
                            r.get::<_, i64>(6)?,
                            r.get::<_, String>(7)?,
                            r.get::<_, String>(8)?,
                            r.get::<_, i64>(9)? != 0,
                            r.get::<_, String>(10)?,
                            r.get::<_, String>(11)?,
                            r.get::<_, Option<i64>>(12)?,
                            r.get::<_, String>(13)?,
                            r.get::<_, i64>(14)? != 0,
                        ))
                    },
                )
                .optional()
                .unwrap_or(None);
            let Some((
                guild_id, gname, tname, title, inst, starts_at, max_size, loot_rule,
                loot_notes, allow_pugs, msg_id, created_by, team_id, webhook_url, wh_enabled,
            )) = row
            else {
                return;
            };
            if !wh_enabled || webhook_url.trim().is_empty() || !is_valid_discord_webhook(&webhook_url) {
                return;
            }
            let signups: Vec<RaidSignupView> = db
                .prepare(
                    "SELECT id, display_name, character_name, class_name, spec_note, role,
                            status, is_pug, sr_item, note, sr_item_id
                     FROM guild_raid_signups WHERE event_id = ?1 ORDER BY updated_at ASC",
                )
                .and_then(|mut s| {
                    let it = s.query_map(params![event_id], |r| {
                        Ok(RaidSignupView {
                            id: r.get(0)?,
                            display_name: r.get(1)?,
                            character_name: r.get(2)?,
                            class_name: r.get(3)?,
                            spec_note: r.get(4)?,
                            role: r.get(5)?,
                            status: r.get(6)?,
                            is_pug: r.get::<_, i64>(7)? != 0,
                            sr_item: r.get(8)?,
                            sr_item_id: r.get(10)?,
                            note: r.get(9)?,
                            is_mine: false,
                        })
                    })?;
                    Ok(it.filter_map(Result::ok).collect())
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
                            let db = state.db.lock().expect("db mutex poisoned");
                            let _ = crate::db::guild_raids_repo::set_event_discord_message_id(
                                &db,
                                event_id,
                                new_id,
                            );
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
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
    Query(q): Query<EventsQuery>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let viewer_id = packs_auth::authenticate_headers(&db, &headers).map(|u| u.id);

    let events: Vec<RaidEventView> = db
        .prepare(
            "SELECT e.id, e.guild_id, e.team_id, COALESCE(t.name, ''), e.title, e.instance_name,
                    e.starts_at, e.max_size, e.loot_rule, e.loot_notes, e.allow_pugs,
                    e.discord_message_id, e.created_by, COALESCE(e.report_code, '')
             FROM guild_raid_events e
             LEFT JOIN guild_teams t ON t.id = e.team_id
             WHERE e.guild_id = ?1 AND (?2 IS NULL OR e.team_id = ?2)
             ORDER BY e.starts_at DESC
             LIMIT 40",
        )
        .and_then(|mut stmt| {
            let it = stmt.query_map(params![guild_id, q.team_id], |r| {
                let id: i64 = r.get(0)?;
                let rule: String = r.get(8)?;
                let msg_id: String = r.get(11)?;
                Ok(RaidEventView {
                    id,
                    guild_id: r.get(1)?,
                    team_id: r.get(2)?,
                    team_name: r.get(3)?,
                    title: r.get(4)?,
                    instance_name: r.get(5)?,
                    starts_at: r.get(6)?,
                    max_size: r.get(7)?,
                    loot_rule_label: loot_rule_label(&rule).to_string(),
                    loot_rule: rule,
                    loot_notes: r.get(9)?,
                    allow_pugs: r.get::<_, i64>(10)? != 0,
                    discord_synced: !msg_id.is_empty(),
                    report_code: r.get(13).unwrap_or_default(),
                    created_by: r.get(12)?,
                    signups: Vec::new(),
                })
            })?;
            Ok(it.filter_map(Result::ok).collect())
        })
        .unwrap_or_default();

    let mut out_events = Vec::with_capacity(events.len());
    let mut att_map: HashMap<String, (i64, i64)> = HashMap::new();

    for mut ev in events {
        let signups: Vec<RaidSignupView> = db
            .prepare(
                "SELECT id, user_id, display_name, character_name, class_name, spec_note,
                        role, status, is_pug, sr_item, note, sr_item_id
                 FROM guild_raid_signups WHERE event_id = ?1
                 ORDER BY CASE status WHEN 'confirmed' THEN 0 WHEN 'late' THEN 1 WHEN 'bench' THEN 2 ELSE 3 END, updated_at ASC",
            )
            .and_then(|mut stmt| {
                let it = stmt.query_map(params![ev.id], |r| {
                    let uid: Option<i64> = r.get(1)?;
                    let cname: String = r.get(3)?;
                    let st: String = r.get(7)?;
                    Ok((
                        RaidSignupView {
                            id: r.get(0)?,
                            display_name: r.get(2)?,
                            character_name: cname,
                            class_name: r.get(4)?,
                            spec_note: r.get(5)?,
                            role: r.get(6)?,
                            status: st,
                            is_pug: r.get::<_, i64>(8)? != 0,
                            sr_item: r.get(9)?,
                            sr_item_id: r.get(11)?,
                            note: r.get(10)?,
                            is_mine: viewer_id.is_some() && viewer_id == uid,
                        },
                    ))
                })?;
                Ok(it.filter_map(Result::ok).map(|(s,)| s).collect())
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
    let event_id = {
        let db = state.db.lock().expect("db mutex poisoned");
        let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "Sign in required." })),
            )
                .into_response();
        };
        if !packs_auth::is_guild_member(&db, guild_id, user.id) {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": "Guild membership required." })),
            )
                .into_response();
        }
        let rule = normalize_loot_rule(&req.loot_rule);
        let now = now_secs() as i64;
        let max_size = req.max_size.clamp(5, 40);
        let _ = db.execute(
            "INSERT INTO guild_raid_events
                (guild_id, team_id, title, instance_name, starts_at, max_size, loot_rule, loot_notes, allow_pugs, discord_message_id, created_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, '', ?10, ?11, ?11)",
            params![
                guild_id,
                req.team_id,
                title,
                req.instance_name.trim().chars().take(80).collect::<String>(),
                req.starts_at,
                max_size,
                rule,
                req.loot_notes.trim().chars().take(300).collect::<String>(),
                req.allow_pugs as i64,
                strip_battletag(&user.battletag),
                now
            ],
        );
        db.last_insert_rowid()
    };

    spawn_discord_event_sync(state.clone(), event_id);
    (StatusCode::CREATED, Json(serde_json::json!({ "ok": true, "id": event_id }))).into_response()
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
    let ok = {
        let db = state.db.lock().expect("db mutex poisoned");
        let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "Sign in with Battle.net to sign up." })),
            )
                .into_response();
        };
        let is_member = packs_auth::is_guild_member(&db, guild_id, user.id);
        let allow_pugs: Option<bool> = db
            .query_row(
                "SELECT allow_pugs FROM guild_raid_events WHERE id = ?1 AND guild_id = ?2",
                params![event_id, guild_id],
                |r| Ok(r.get::<_, i64>(0)? != 0),
            )
            .optional()
            .unwrap_or(None);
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
        let is_pug = (!is_member || req.is_pug) as i64;

        // Members manually adding a PUG pass is_pug=true without overwriting their own signup
        if req.is_pug && is_member {
            let _ = db.execute(
                "INSERT INTO guild_raid_signups
                    (event_id, user_id, display_name, character_name, class_name, spec_note, role, status, is_pug, sr_item, sr_item_id, note, updated_at)
                 VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?11, ?9, ?10)",
                params![
                    event_id,
                    char_name,
                    char_name.chars().take(64).collect::<String>(),
                    req.class_name.trim().chars().take(32).collect::<String>(),
                    req.spec_note.trim().chars().take(64).collect::<String>(),
                    role,
                    status,
                    req.sr_item.trim().chars().take(100).collect::<String>(),
                    req.note.trim().chars().take(200).collect::<String>(),
                    now,
                    req.sr_item_id.max(0)
                ],
            );
        } else {
            let existing: Option<i64> = db
                .query_row(
                    "SELECT id FROM guild_raid_signups WHERE event_id = ?1 AND user_id = ?2",
                    params![event_id, user.id],
                    |r| r.get(0),
                )
                .optional()
                .unwrap_or(None);
            if let Some(sid) = existing {
                let _ = db.execute(
                    "UPDATE guild_raid_signups
                     SET character_name = ?1, class_name = ?2, spec_note = ?3,
                         role = ?4, status = ?5, sr_item = ?6, sr_item_id = ?10, note = ?7, updated_at = ?8
                     WHERE id = ?9",
                    params![
                        char_name.chars().take(64).collect::<String>(),
                        req.class_name.trim().chars().take(32).collect::<String>(),
                        req.spec_note.trim().chars().take(64).collect::<String>(),
                        role,
                        status,
                        req.sr_item.trim().chars().take(100).collect::<String>(),
                        req.note.trim().chars().take(200).collect::<String>(),
                        now,
                        sid,
                        req.sr_item_id.max(0)
                    ],
                );
            } else {
                let _ = db.execute(
                    "INSERT INTO guild_raid_signups
                        (event_id, user_id, display_name, character_name, class_name, spec_note, role, status, is_pug, sr_item, sr_item_id, note, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?13, ?11, ?12)",
                    params![
                        event_id,
                        user.id,
                        strip_battletag(&user.battletag),
                        char_name.chars().take(64).collect::<String>(),
                        req.class_name.trim().chars().take(32).collect::<String>(),
                        req.spec_note.trim().chars().take(64).collect::<String>(),
                        role,
                        status,
                        is_pug,
                        req.sr_item.trim().chars().take(100).collect::<String>(),
                        req.note.trim().chars().take(200).collect::<String>(),
                        now,
                        req.sr_item_id.max(0)
                    ],
                );
            }
        }
        let _ = sanitize_part(char_name, 32);
        true
    };

    if ok {
        spawn_discord_event_sync(state.clone(), event_id);
    }
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub async fn delete_raid_signup(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((guild_id, event_id, signup_id)): Path<(i64, i64, i64)>,
) -> impl IntoResponse {
    let deleted = {
        let db = state.db.lock().expect("db mutex poisoned");
        let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "Sign in required." })),
            )
                .into_response();
        };
        let is_member = packs_auth::is_guild_member(&db, guild_id, user.id);
        let owner: Option<Option<i64>> = db
            .query_row(
                "SELECT user_id FROM guild_raid_signups WHERE id = ?1 AND event_id = ?2",
                params![signup_id, event_id],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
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
        crate::db::guild_raids_repo::delete_signup(&db, signup_id).unwrap_or(0) > 0
    };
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
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((guild_id, event_id)): Path<(i64, i64)>,
    Json(req): Json<LinkReportRequest>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        );
    };
    let is_member: bool = db
        .query_row(
            "SELECT COUNT(*) FROM guild_members WHERE guild_id = ?1 AND user_id = ?2",
            params![guild_id, user.id],
            |r| r.get::<_, i64>(0),
        )
        .map(|c| c > 0)
        .unwrap_or(false);
    if !is_member {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Only guild members can link raid logs." })),
        );
    }
    let clean_code = crate::sanitize_part(req.report_code.trim(), 32);
    let updated = db
        .execute(
            "UPDATE guild_raid_events SET report_code = ?1 WHERE id = ?2 AND guild_id = ?3",
            params![clean_code, event_id, guild_id],
        )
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
    State(state): State<Arc<AppState>>,
    Query(q): Query<PublicRaidsQuery>,
) -> impl IntoResponse {
    let now = now_secs() as i64;
    let flavor = if q.flavor.trim().is_empty() {
        "all".to_string()
    } else {
        crate::game_scope::normalize_flavor(&q.flavor).to_string()
    };
    if let Some(raids) = crate::pg_queries::list_upcoming_public_raids(
        &flavor,
        &q.instance,
        &q.loot_rule,
        now - 3600,
    )
    .await
    {
        return (
            StatusCode::OK,
            [
                (axum::http::header::CACHE_CONTROL, "public, max-age=30, stale-while-revalidate=60"),
                (axum::http::header::HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(serde_json::json!({ "raids": raids })),
        );
    }

    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let inst = q.instance.clone();
    let lr = q.loot_rule.clone();
    let raids = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |db| {
            crate::db::public_raids_repo::list_upcoming_public_raids(
                db,
                &fl,
                &inst,
                &lr,
                now - 3600,
            )
        })
    })
    .await
    .unwrap_or_default();
    (
        StatusCode::OK,
        [
            (axum::http::header::CACHE_CONTROL, "public, max-age=30, stale-while-revalidate=60"),
            (axum::http::header::HeaderName::from_static("x-liteforge-db"), "sqlite"),
        ],
        Json(serde_json::json!({ "raids": raids })),
    )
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
    State(state): State<Arc<AppState>>,
    Path((_guild_id, event_id)): Path<(i64, i64)>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let assignments = crate::db::assignments_repo::list_assignments(&db, event_id);
    (StatusCode::OK, Json(serde_json::json!({ "assignments": assignments })))
}

pub async fn create_raid_assignment(
    State(state): State<Arc<AppState>>,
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
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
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
        &db,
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
    ) {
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
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((guild_id, event_id, assign_id)): Path<(i64, i64, i64)>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let _ = crate::db::assignments_repo::delete_assignment(&db, event_id, assign_id);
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

    #[test]
    fn initializes_guild_raid_and_discord_link_tables() {
        let conn = Connection::open_in_memory().unwrap();
        packs_auth::init_auth_and_packs_tables(&conn).unwrap();
        init_guild_raid_tables(&conn).unwrap();
    }
}
