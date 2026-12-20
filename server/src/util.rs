//! Shared, canonical utility helpers for `liteforge-market-server`.
//! Centralizes helpers previously duplicated across `armory`, `guides`,
//! `guild_ops`, `guild_raids`, `news`, `packs_auth`, and `security`.

use std::time::{SystemTime, UNIX_EPOCH};

/// Current Unix timestamp in seconds (`u64`).
pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Strips the private `#12345` discriminator from a Battle.net BattleTag
/// before displaying it publicly.
pub fn strip_battletag(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some((head, tail)) = trimmed.rsplit_once('#') {
        if !head.is_empty() && !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            return head.trim().to_string();
        }
    }
    trimmed.to_string()
}

/// Converts arbitrary text into a lowercase URL-safe slug capped at `max_len`.
#[allow(dead_code)]
pub fn slugify(raw: &str, max_len: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_len));
    let mut last_dash = false;
    for c in raw.trim().to_ascii_lowercase().chars() {
        if out.len() >= max_len {
            break;
        }
        if c.is_ascii_alphanumeric() {
            out.push(c);
            last_dash = false;
        } else if (c == '-' || c == '_' || c == ' ') && !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_battletag_discriminator_and_slugifies() {
        assert_eq!(strip_battletag("Thrall#12345"), "Thrall");
        assert_eq!(strip_battletag(" Jaina "), "Jaina");
        assert_eq!(slugify("Onyxia's Lair — 40", 32), "onyxias-lair-40");
    }
}
