use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde_json::{json, Value};
use std::sync::Arc;

use crate::db::discord_repo;
use crate::{guild_raids, now_secs, AppState};

const INTERACTION_PING: u64 = 1;
const INTERACTION_APPLICATION_COMMAND: u64 = 2;
const INTERACTION_MESSAGE_COMPONENT: u64 = 3;
const INTERACTION_APPLICATION_COMMAND_AUTOCOMPLETE: u64 = 4;

const RESPONSE_PONG: u64 = 1;
const RESPONSE_CHANNEL_MESSAGE: u64 = 4;
const RESPONSE_AUTOCOMPLETE_RESULT: u64 = 8;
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

#[allow(clippy::too_many_arguments)]
async fn upsert_discord_signup(
    state: &Arc<AppState>,
    discord_user_id: &str,
    discord_username: &str,
    event_id: i64,
    character_name: Option<&str>,
    role: Option<&str>,
    status: &str,
    sr_item: Option<&str>,
) -> Result<String, String> {
    let Some(client) = crate::pg::get_client().await else {
        return Err("Database temporarily unavailable. Please try again in a moment.".to_string());
    };
    let linked = discord_repo::find_linked_user(&client, discord_user_id)
        .await
        .ok()
        .flatten();

    let Some(linked_user) = linked else {
        let base = std::env::var("LITEFORGE_PUBLIC_URL")
            .unwrap_or_else(|_| "https://liteforge-market.fly.dev".to_string());
        return Err(format!(
            "Your Discord account isn't linked to LiteForge yet. Visit **{base}/forever/guilds** to link Discord and sign up in one click."
        ));
    };
    let user_id = linked_user.user_id;
    let display_name = linked_user.display_name;

    let Some(ev) = discord_repo::find_raid_event(&client, event_id)
        .await
        .ok()
        .flatten()
    else {
        return Err(format!("Raid event #{event_id} was not found."));
    };
    let guild_id = ev.guild_id;
    let title = ev.title;

    let is_pug = !discord_repo::is_guild_member(&client, guild_id, user_id).await;
    let now = now_secs() as i64;

    let existing = discord_repo::find_user_signup(&client, event_id, user_id)
        .await
        .ok()
        .flatten();

    // Resolve character name and spec-inferred role from the user's Armory-linked characters.
    let armory_match: Option<(String, String)> = {
        if let Some(req_char) = character_name.map(str::trim).filter(|s| !s.is_empty()) {
            client
                .query_opt(
                    "SELECT name, spec_name FROM armory_characters
                     WHERE owner_user_id = $1 AND LOWER(name) = LOWER($2)
                     ORDER BY avg_item_level DESC, synced_at DESC LIMIT 1",
                    &[&user_id, &req_char],
                )
                .await
                .ok()
                .flatten()
                .map(|r| (r.get::<_, String>(0), r.get::<_, String>(1)))
        } else {
            client
                .query_opt(
                    "SELECT name, spec_name FROM armory_characters
                     WHERE owner_user_id = $1
                     ORDER BY avg_item_level DESC, level DESC, synced_at DESC LIMIT 1",
                    &[&user_id],
                )
                .await
                .ok()
                .flatten()
                .map(|r| (r.get::<_, String>(0), r.get::<_, String>(1)))
        }
    };

    let inferred_role_from_spec = |spec: &str| -> &'static str {
        let s = spec.to_ascii_lowercase();
        if s.contains("prot")
            || s.contains("blood")
            || s.contains("brew")
            || s.contains("veng")
            || s.contains("guard")
        {
            "tank"
        } else if s.contains("holy")
            || s.contains("disc")
            || s.contains("resto")
            || s.contains("mist")
            || s.contains("pres")
        {
            "healer"
        } else {
            "dps"
        }
    };

    let final_char: String = armory_match
        .as_ref()
        .map(|(n, _)| n.clone())
        .or_else(|| {
            character_name
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
        })
        .or_else(|| existing.as_ref().map(|e| e.character_name.clone()))
        .unwrap_or_else(|| discord_username.to_string())
        .chars()
        .take(40)
        .collect();
    let final_role = role
        .map(normalize_role)
        .or_else(|| {
            armory_match
                .as_ref()
                .filter(|(_, sp)| !sp.is_empty())
                .map(|(_, sp)| inferred_role_from_spec(sp))
        })
        .or_else(|| existing.as_ref().map(|e| normalize_role(&e.role)))
        .unwrap_or("dps");
    let final_sr: String = sr_item
        .map(str::trim)
        .map(String::from)
        .or_else(|| existing.as_ref().map(|e| e.sr_item.clone()))
        .unwrap_or_default()
        .chars()
        .take(120)
        .collect();
    let clean_status = normalize_status(status);

    if let Some(ex) = existing {
        let _ = discord_repo::update_discord_signup(
            &client,
            ex.id,
            &final_char,
            final_role,
            clean_status,
            &final_sr,
            now,
        )
        .await;
    } else {
        let _ = discord_repo::insert_discord_signup(
            &client,
            &discord_repo::NewDiscordSignup {
                event_id,
                user_id,
                display_name: &display_name,
                character_name: &final_char,
                role: final_role,
                status: clean_status,
                is_pug,
                sr_item: &final_sr,
                now,
            },
        )
        .await;
    }
    drop(client);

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
                {
                    "name": "raids",
                    "description": "View upcoming raids and manage your signups",
                    "options": [
                        { "type": 1, "name": "list", "description": "List upcoming raid events for your linked LiteForge guilds" },
                        { "type": 1, "name": "signup", "description": "Sign up, change status, or set a Soft Reserve on a raid event" }
                    ]
                }
            ]
        })),
    )
}

/// Discord HTTP Interactions Endpoint (`POST /api/v1/discord/interactions`).
/// Verifies Ed25519 signature against `DISCORD_PUBLIC_KEY`, handles `PING`,
/// slash commands (`/raids list`, `/raids signup`), and signup buttons.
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

            let (effective_cmd, effective_opts): (&str, &[Value]) = if cmd == "raids" {
                match options.first() {
                    Some(sub) if sub.get("type").and_then(|v| v.as_u64()) == Some(1) => {
                        let sub_name = sub.get("name").and_then(|v| v.as_str()).unwrap_or("list");
                        let sub_opts = sub
                            .get("options")
                            .and_then(|v| v.as_array())
                            .map(Vec::as_slice)
                            .unwrap_or(&[]);
                        match sub_name {
                            "signup" => ("raid-signup", sub_opts),
                            _ => ("raid-list", sub_opts),
                        }
                    }
                    _ => ("raid-list", options),
                }
            } else {
                (cmd, options)
            };

            match effective_cmd {
                "raid-list" => {
                    let Some(client) = crate::pg::get_client().await else {
                        return ephemeral_msg(
                            "Database temporarily unavailable. Please try again in a moment.",
                        );
                    };
                    let uid_opt = discord_repo::find_linked_user_id(&client, &discord_uid)
                        .await
                        .ok()
                        .flatten();
                    let Some(uid) = uid_opt else {
                        let base = std::env::var("LITEFORGE_PUBLIC_URL")
                            .unwrap_or_else(|_| "https://liteforge-market.fly.dev".to_string());
                        return ephemeral_msg(format!(
                            "Link your Discord account at **{base}/forever/guilds** to view your guild's raids."
                        ));
                    };
                    let now = now_secs() as i64;
                    let lines: Vec<String> =
                        discord_repo::list_upcoming_raids_for_user(&client, uid, now - 3600, 8)
                            .await
                            .into_iter()
                            .map(|row| {
                                format!(
                                    "• **`#{}`** **{}** ({}) — <t:{}:F> · `{}`",
                                    row.event_id,
                                    row.title,
                                    row.guild_name,
                                    row.starts_at,
                                    row.loot_rule
                                )
                            })
                            .collect();
                    if lines.is_empty() {
                        ephemeral_msg("No upcoming raid events found for your guilds.")
                    } else {
                        ephemeral_msg(format!(
                            "**Upcoming LiteForge Raids**\n{}\n\nUse `/raids signup event_id:<#> role:<tank|healer|dps> character:<name>` to sign up (defaults to your highest-iLvl Armory character).",
                            lines.join("\n")
                        ))
                    }
                }
                "raid-signup" => {
                    let Some(event_id) = extract_option_i64(effective_opts, "event_id") else {
                        return ephemeral_msg("Please provide a valid `event_id`.");
                    };
                    let role = extract_option_str(effective_opts, "role");
                    let character = extract_option_str(effective_opts, "character");
                    let status = extract_option_str(effective_opts, "status")
                        .unwrap_or_else(|| "confirmed".into());
                    let sr = extract_option_str(effective_opts, "sr");
                    match upsert_discord_signup(
                        &state,
                        &discord_uid,
                        &discord_name,
                        event_id,
                        character.as_deref(),
                        role.as_deref(),
                        &status,
                        sr.as_deref(),
                    )
                    .await
                    {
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
            )
            .await
            {
                Ok(msg) => ephemeral_msg(msg),
                Err(msg) => ephemeral_msg(msg),
            }
        }
        INTERACTION_APPLICATION_COMMAND_AUTOCOMPLETE => {
            let (discord_uid, _) = extract_discord_user(&payload);
            let options = payload
                .get("data")
                .and_then(|d| d.get("options"))
                .and_then(|v| v.as_array())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let active_opts = match options.first() {
                Some(sub) if sub.get("type").and_then(|v| v.as_u64()) == Some(1) => sub
                    .get("options")
                    .and_then(|v| v.as_array())
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                _ => options,
            };
            let focused_val = active_opts
                .iter()
                .find(|o| o.get("focused").and_then(|v| v.as_bool()) == Some(true))
                .and_then(|o| o.get("value").and_then(|v| v.as_str()))
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let choices: Vec<Value> = if let Some(client) = crate::pg::get_client().await {
                if let Some(uid) = discord_repo::find_linked_user_id(&client, &discord_uid)
                    .await
                    .ok()
                    .flatten()
                {
                    client
                        .query(
                            "SELECT name, class_name, spec_name, avg_item_level::BIGINT, realm
                             FROM armory_characters
                             WHERE owner_user_id = $1
                             ORDER BY avg_item_level DESC, level DESC, synced_at DESC
                             LIMIT 25",
                            &[&uid],
                        )
                        .await
                        .map(|rows| {
                            rows.into_iter()
                                .map(|r| {
                                    (
                                        r.get::<_, String>(0),
                                        r.get::<_, String>(1),
                                        r.get::<_, String>(2),
                                        r.get::<_, i64>(3),
                                        r.get::<_, String>(4),
                                    )
                                })
                                .filter(|(name, _, _, _, _)| {
                                    focused_val.is_empty()
                                        || name.to_ascii_lowercase().contains(&focused_val)
                                })
                                .take(25)
                                .map(|(name, cls, spec, ilvl, realm)| {
                                    let label = if ilvl > 0 {
                                        format!("{name} — {spec} {cls} (iLvl {ilvl}, {realm})")
                                    } else {
                                        format!("{name} — {spec} {cls} ({realm})")
                                    };
                                    json!({ "name": label.chars().take(100).collect::<String>(), "value": name })
                                })
                                .collect()
                        })
                        .unwrap_or_default()
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
            (
                StatusCode::OK,
                Json(json!({
                    "type": RESPONSE_AUTOCOMPLETE_RESULT,
                    "data": { "choices": choices }
                })),
            )
                .into_response()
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
