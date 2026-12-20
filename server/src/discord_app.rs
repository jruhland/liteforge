use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::sync::Arc;

use crate::{guild_raids, now_secs, AppState};

const INTERACTION_PING: u64 = 1;
const INTERACTION_APPLICATION_COMMAND: u64 = 2;
const INTERACTION_MESSAGE_COMPONENT: u64 = 3;

const RESPONSE_PONG: u64 = 1;
const RESPONSE_CHANNEL_MESSAGE: u64 = 4;
const EPHEMERAL_FLAG: u64 = 1 << 6;

fn decode_hex(input: &str) -> Option<Vec<u8>> {
    let s = input.trim();
    if s.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16)?;
        let lo = (bytes[i + 1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
        i += 2;
    }
    Some(out)
}

/// Verifies Discord's `X-Signature-Ed25519` over `timestamp || raw_body`.
pub fn verify_discord_signature(
    public_key_hex: &str,
    signature_hex: &str,
    timestamp: &str,
    body: &[u8],
) -> bool {
    let Some(pk_bytes) = decode_hex(public_key_hex) else {
        return false;
    };
    let Ok(pk_arr): Result<[u8; 32], _> = pk_bytes.try_into() else {
        return false;
    };
    let Ok(verifying_key) = VerifyingKey::from_bytes(&pk_arr) else {
        return false;
    };
    let Some(sig_bytes) = decode_hex(signature_hex) else {
        return false;
    };
    let Ok(sig_arr): Result<[u8; 64], _> = sig_bytes.try_into() else {
        return false;
    };
    let signature = Signature::from_bytes(&sig_arr);

    let mut message = Vec::with_capacity(timestamp.len() + body.len());
    message.extend_from_slice(timestamp.as_bytes());
    message.extend_from_slice(body);
    verifying_key.verify(&message, &signature).is_ok()
}

fn ephemeral_msg(content: impl Into<String>) -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "type": RESPONSE_CHANNEL_MESSAGE,
            "data": {
                "content": content.into(),
                "flags": EPHEMERAL_FLAG,
            }
        })),
    )
        .into_response()
}

fn normalize_role(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "tank" | "t" => "tank",
        "healer" | "heal" | "h" => "healer",
        _ => "dps",
    }
}

fn normalize_status(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "tentative" | "maybe" => "tentative",
        "bench" | "waitlist" => "bench",
        "declined" | "out" | "decline" => "declined",
        _ => "confirmed",
    }
}

fn extract_discord_user(payload: &Value) -> (String, String) {
    let user_obj = payload
        .get("member")
        .and_then(|m| m.get("user"))
        .or_else(|| payload.get("user"));
    let id = user_obj
        .and_then(|u| u.get("id"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let username = user_obj
        .and_then(|u| u.get("global_name").or_else(|| u.get("username")))
        .and_then(|v| v.as_str())
        .unwrap_or("Raider")
        .to_string();
    (id, username)
}

fn extract_option_str(options: &[Value], name: &str) -> Option<String> {
    options.iter().find_map(|o| {
        if o.get("name").and_then(|v| v.as_str()) == Some(name) {
            o.get("value").and_then(|v| v.as_str()).map(String::from)
        } else {
            None
        }
    })
}

fn extract_option_i64(options: &[Value], name: &str) -> Option<i64> {
    options.iter().find_map(|o| {
        if o.get("name").and_then(|v| v.as_str()) == Some(name) {
            o.get("value").and_then(|v| v.as_i64())
        } else {
            None
        }
    })
}

/// Parses component button `custom_id` format: `lf_signup:<event_id>:<confirmed|tentative|declined>`
pub fn parse_signup_custom_id(custom_id: &str) -> Option<(i64, &'static str)> {
    let mut parts = custom_id.trim().split(':');
    if parts.next()? != "lf_signup" {
        return None;
    }
    let event_id: i64 = parts.next()?.parse().ok()?;
    if event_id <= 0 {
        return None;
    }
    let status = normalize_status(parts.next()?);
    Some((event_id, status))
}

fn upsert_discord_signup(
    state: &Arc<AppState>,
    discord_user_id: &str,
    discord_username: &str,
    event_id: i64,
    character_name: Option<&str>,
    role: Option<&str>,
    status: &str,
    sr_item: Option<&str>,
) -> Result<String, String> {
    let db = state.db.lock().expect("db mutex poisoned");
    let linked: Option<(i64, String)> = db
        .query_row(
            "SELECT l.user_id, COALESCE(u.battletag, l.discord_username)
             FROM user_discord_links l
             LEFT JOIN users u ON u.id = l.user_id
             WHERE l.discord_user_id = ?1",
            params![discord_user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .unwrap_or(None);

    let Some((user_id, display_name)) = linked else {
        return Err(
            "Your Discord account isn't linked to LiteForge yet. Visit **https://liteforge.gg/forever/guilds** to link Discord and sign up in one click."
                .to_string(),
        );
    };

    let event_exists: Option<(i64, String)> = db
        .query_row(
            "SELECT guild_id, title FROM guild_raid_events WHERE id = ?1",
            params![event_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .unwrap_or(None);
    let Some((guild_id, title)) = event_exists else {
        return Err(format!("Raid event #{event_id} was not found."));
    };

    let is_member: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM guild_members WHERE guild_id = ?1 AND user_id = ?2",
            params![guild_id, user_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let is_pug = if is_member > 0 { 0 } else { 1 };
    let now = now_secs() as i64;

    let existing: Option<(i64, String, String, String)> = db
        .query_row(
            "SELECT id, character_name, role, sr_item
             FROM guild_raid_signups
             WHERE event_id = ?1 AND user_id = ?2
             LIMIT 1",
            params![event_id, user_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .unwrap_or(None);

    let final_char: String = character_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| existing.as_ref().map(|e| e.1.clone()))
        .unwrap_or_else(|| discord_username.to_string())
        .chars()
        .take(40)
        .collect();
    let final_role = role
        .map(normalize_role)
        .or_else(|| existing.as_ref().map(|e| normalize_role(&e.2)))
        .unwrap_or("dps");
    let final_sr: String = sr_item
        .map(str::trim)
        .map(String::from)
        .or_else(|| existing.as_ref().map(|e| e.3.clone()))
        .unwrap_or_default()
        .chars()
        .take(120)
        .collect();
    let clean_status = normalize_status(status);

    if let Some((signup_id, _, _, _)) = existing {
        let _ = db.execute(
            "UPDATE guild_raid_signups
             SET character_name = ?1, role = ?2, status = ?3, sr_item = ?4, updated_at = ?5
             WHERE id = ?6",
            params![final_char, final_role, clean_status, final_sr, now, signup_id],
        );
    } else {
        let _ = db.execute(
            "INSERT INTO guild_raid_signups
                (event_id, user_id, display_name, character_name, class_name, spec_note, role, status, is_pug, sr_item, sr_item_id, note, updated_at)
             VALUES (?1, ?2, ?3, ?4, '', '', ?5, ?6, ?7, ?8, 0, 'via Discord', ?9)",
            params![
                event_id,
                user_id,
                display_name,
                final_char,
                final_role,
                clean_status,
                is_pug,
                final_sr,
                now
            ],
        );
    }
    drop(db);

    guild_raids::spawn_discord_event_sync(state.clone(), event_id);
    let sr_suffix = if final_sr.is_empty() {
        String::new()
    } else {
        format!(" · SR: **{final_sr}**")
    };
    Ok(format!(
        "Updated **{final_char}** ({final_role}) → **{clean_status}** for **{title}**{sr_suffix}."
    ))
}

/// Returns public install metadata for the optional LiteForge Discord App.
pub async fn get_discord_app_info() -> impl IntoResponse {
    let client_id = std::env::var("DISCORD_CLIENT_ID")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let has_public_key = std::env::var("DISCORD_PUBLIC_KEY")
        .ok()
        .map(|s| s.trim().len() == 64)
        .unwrap_or(false);
    let install_url = client_id.as_ref().map(|cid| {
        format!(
            "https://discord.com/oauth2/authorize?client_id={cid}&permissions=2147485696&scope=bot%20applications.commands"
        )
    });
    (
        StatusCode::OK,
        Json(json!({
            "configured": client_id.is_some() && has_public_key,
            "installUrl": install_url,
            "interactionsEndpoint": "/api/v1/discord/interactions",
            "commands": [
                { "name": "raid-list", "description": "List upcoming raid events for your linked LiteForge guilds" },
                { "name": "raid-signup", "description": "Sign up, change status, or set a Soft Reserve on a raid event" }
            ]
        })),
    )
}

/// Discord HTTP Interactions Endpoint (`POST /api/v1/discord/interactions`).
/// Verifies Ed25519 signature against `DISCORD_PUBLIC_KEY`, handles `PING`,
/// slash commands (`/raid-list`, `/raid-signup`), and signup buttons.
pub async fn handle_discord_interaction(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Ok(public_key) = std::env::var("DISCORD_PUBLIC_KEY") else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "DISCORD_PUBLIC_KEY not configured" })),
        )
            .into_response();
    };
    let sig = headers
        .get("x-signature-ed25519")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let ts = headers
        .get("x-signature-timestamp")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if sig.is_empty() || ts.is_empty() || !verify_discord_signature(&public_key, sig, ts, &body) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Invalid request signature" })),
        )
            .into_response();
    }

    let Ok(payload): Result<Value, _> = serde_json::from_slice(&body) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Invalid JSON" }))).into_response();
    };

    let interaction_type = payload.get("type").and_then(|v| v.as_u64()).unwrap_or(0);
    match interaction_type {
        INTERACTION_PING => (StatusCode::OK, Json(json!({ "type": RESPONSE_PONG }))).into_response(),
        INTERACTION_APPLICATION_COMMAND => {
            let (discord_uid, discord_name) = extract_discord_user(&payload);
            let cmd = payload
                .get("data")
                .and_then(|d| d.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let options = payload
                .get("data")
                .and_then(|d| d.get("options"))
                .and_then(|v| v.as_array())
                .map(Vec::as_slice)
                .unwrap_or(&[]);

            match cmd {
                "raid-list" => {
                    let db = state.db.lock().expect("db mutex poisoned");
                    let user_id: Option<i64> = db
                        .query_row(
                            "SELECT user_id FROM user_discord_links WHERE discord_user_id = ?1",
                            params![discord_uid],
                            |r| r.get(0),
                        )
                        .optional()
                        .unwrap_or(None);
                    let Some(uid) = user_id else {
                        return ephemeral_msg(
                            "Link your Discord account at **https://liteforge.gg/forever/guilds** to view your guild's raids.",
                        );
                    };
                    let now = now_secs() as i64;
                    let mut lines = Vec::new();
                    if let Ok(mut stmt) = db.prepare(
                        "SELECT e.id, g.name, e.title, e.starts_at, e.loot_rule
                         FROM guild_raid_events e
                         JOIN guilds g ON g.id = e.guild_id
                         JOIN guild_members m ON m.guild_id = e.guild_id AND m.user_id = ?1
                         WHERE e.starts_at >= ?2
                         ORDER BY e.starts_at ASC
                         LIMIT 8",
                    ) {
                        if let Ok(rows) = stmt.query_map(params![uid, now - 3600], |r| {
                            Ok((
                                r.get::<_, i64>(0)?,
                                r.get::<_, String>(1)?,
                                r.get::<_, String>(2)?,
                                r.get::<_, i64>(3)?,
                                r.get::<_, String>(4)?,
                            ))
                        }) {
                            for row in rows.flatten() {
                                lines.push(format!(
                                    "• **`#{}`** **{}** ({}) — <t:{}:F> · `{}`",
                                    row.0, row.2, row.1, row.3, row.4
                                ));
                            }
                        }
                    }
                    if lines.is_empty() {
                        ephemeral_msg("No upcoming raid events found for your guilds.")
                    } else {
                        ephemeral_msg(format!(
                            "**Upcoming LiteForge Raids**\n{}\n\nUse `/raid-signup event_id:<#> role:<tank|healer|dps> character:<name>` to sign up.",
                            lines.join("\n")
                        ))
                    }
                }
                "raid-signup" => {
                    let Some(event_id) = extract_option_i64(options, "event_id") else {
                        return ephemeral_msg("Please provide a valid `event_id`.");
                    };
                    let role = extract_option_str(options, "role");
                    let character = extract_option_str(options, "character");
                    let status = extract_option_str(options, "status").unwrap_or_else(|| "confirmed".into());
                    let sr = extract_option_str(options, "sr");
                    match upsert_discord_signup(
                        &state,
                        &discord_uid,
                        &discord_name,
                        event_id,
                        character.as_deref(),
                        role.as_deref(),
                        &status,
                        sr.as_deref(),
                    ) {
                        Ok(msg) => ephemeral_msg(msg),
                        Err(msg) => ephemeral_msg(msg),
                    }
                }
                _ => ephemeral_msg(format!("Unknown LiteForge command: `/{cmd}`")),
            }
        }
        INTERACTION_MESSAGE_COMPONENT => {
            let (discord_uid, discord_name) = extract_discord_user(&payload);
            let custom_id = payload
                .get("data")
                .and_then(|d| d.get("custom_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let Some((event_id, status)) = parse_signup_custom_id(custom_id) else {
                return ephemeral_msg("Unrecognized LiteForge button action.");
            };
            match upsert_discord_signup(
                &state,
                &discord_uid,
                &discord_name,
                event_id,
                None,
                None,
                status,
                None,
            ) {
                Ok(msg) => ephemeral_msg(msg),
                Err(msg) => ephemeral_msg(msg),
            }
        }
        _ => ephemeral_msg("Unsupported interaction type."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn verifies_discord_ed25519_signature_strictly() {
        let sk = SigningKey::from_bytes(&[42u8; 32]);
        let pk_hex = sk
            .verifying_key()
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let ts = "1765000000";
        let body = br#"{"type":1}"#;

        let mut msg = Vec::new();
        msg.extend_from_slice(ts.as_bytes());
        msg.extend_from_slice(body);
        let sig_hex = sk
            .sign(&msg)
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();

        assert!(verify_discord_signature(&pk_hex, &sig_hex, ts, body));
        assert!(!verify_discord_signature(&pk_hex, &sig_hex, ts, br#"{"type":2}"#));
        assert!(!verify_discord_signature(&pk_hex, &sig_hex, "999", body));
        assert!(!verify_discord_signature("badhex", &sig_hex, ts, body));
    }

    #[test]
    fn parses_signup_component_custom_id() {
        assert_eq!(
            parse_signup_custom_id("lf_signup:12:confirmed"),
            Some((12, "confirmed"))
        );
        assert_eq!(
            parse_signup_custom_id("lf_signup:7:tentative"),
            Some((7, "tentative"))
        );
        assert_eq!(parse_signup_custom_id("lf_signup:0:confirmed"), None);
        assert_eq!(parse_signup_custom_id("other:1:confirmed"), None);
    }
}
