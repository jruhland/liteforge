use rusqlite::{params, Connection};

use crate::game_scope::{normalize_ruleset_label, GameScope};

/// Input for auto-creating and joining a synced in-game guild group.
pub struct SyncedGuildGroupInput<'a> {
    pub user_id: i64,
    pub scope: &'a GameScope,
    pub guild_name: &'a str,
    pub slug: &'a str,
    pub faction: &'a str,
    pub source: &'a str,
    pub invite_code: &'a str,
    pub now: i64,
}

/// Idempotently creates a `kind = 'guild'` Group keyed by `GameScope` if missing,
/// and joins `user_id` with `auto_joined = 1`.
pub fn ensure_synced_guild(
    conn: &Connection,
    input: &SyncedGuildGroupInput<'_>,
) -> Option<i64> {
    if input.user_id <= 0 || input.guild_name.trim().is_empty() {
        return None;
    }
    let clean_name: String = input.guild_name.trim().chars().take(64).collect();
    let flavor = input.scope.flavor.as_str();
    let realm_display = if input.scope.flavor == "forever" {
        normalize_ruleset_label(&input.scope.ruleset)
    } else {
        input.scope.realm.clone()
    };

    let _ = conn.execute(
        "INSERT OR IGNORE INTO guilds
            (name, slug, realm, ruleset, flavor, faction, kind, source, visibility, owner_user_id, invite_code, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'guild', ?7, 'public', ?8, ?9, ?10)",
        params![
            clean_name,
            input.slug,
            realm_display,
            input.scope.ruleset,
            flavor,
            input.faction,
            input.source,
            input.user_id,
            input.invite_code,
            input.now
        ],
    );

    let gid: i64 = conn
        .query_row(
            "SELECT id FROM guilds WHERE flavor = ?1 AND slug = ?2",
            params![flavor, input.slug],
            |r| r.get(0),
        )
        .ok()?;

    let _ = conn.execute(
        "INSERT OR IGNORE INTO guild_members (guild_id, user_id, role, joined_at, auto_joined)
         VALUES (?1, ?2, 'member', ?3, 1)",
        params![gid, input.user_id, input.now],
    );

    Some(gid)
}
