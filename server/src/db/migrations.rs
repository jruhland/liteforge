use rusqlite::{params, Connection};

use crate::now_secs;

/// A single versioned schema migration.
pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub apply: fn(&Connection) -> rusqlite::Result<()>,
}

/// Checks whether a table exists in `sqlite_master`.
pub fn table_exists(conn: &Connection, table: &str) -> rusqlite::Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        params![table],
        |r| r.get(0),
    )?;
    Ok(count > 0)
}

/// Checks whether a column exists on `table` via `PRAGMA table_info`.
pub fn has_column(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    let sql = format!("PRAGMA table_info(\"{}\")", table.replace('"', ""));
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name.eq_ignore_ascii_case(column) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Adds `column` with `definition` if the table exists and the column is missing.
pub fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> rusqlite::Result<()> {
    if !table_exists(conn, table)? || has_column(conn, table, column)? {
        return Ok(());
    }
    let sql = format!(
        "ALTER TABLE \"{}\" ADD COLUMN \"{}\" {}",
        table.replace('"', ""),
        column.replace('"', ""),
        definition
    );
    conn.execute(&sql, [])?;
    Ok(())
}

fn m0001_groups_ruleset_and_kinds(conn: &Connection) -> rusqlite::Result<()> {
    ensure_column(conn, "guilds", "ruleset", "TEXT NOT NULL DEFAULT 'default'")?;
    ensure_column(conn, "guilds", "kind", "TEXT NOT NULL DEFAULT 'guild'")?;
    ensure_column(conn, "guilds", "source", "TEXT NOT NULL DEFAULT 'manual'")?;
    ensure_column(conn, "guilds", "visibility", "TEXT NOT NULL DEFAULT 'public'")?;
    ensure_column(
        conn,
        "guild_members",
        "auto_joined",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    Ok(())
}

fn m0002_raid_signups_sr_item_id(conn: &Connection) -> rusqlite::Result<()> {
    ensure_column(
        conn,
        "guild_raid_signups",
        "sr_item_id",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    Ok(())
}

fn m0003_loot_awards_dedup_index(conn: &Connection) -> rusqlite::Result<()> {
    if table_exists(conn, "guild_loot_awards")? {
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_guild_loot_awards_dedup
             ON guild_loot_awards (guild_id, item_id, item_name, awarded_to, awarded_at)",
            [],
        )?;
    }
    Ok(())
}

fn m0004_ui_strings(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS ui_strings (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            author_user_id INTEGER NOT NULL,
            author_name    TEXT NOT NULL,
            flavor         TEXT NOT NULL DEFAULT 'forever',
            class_name     TEXT NOT NULL DEFAULT '',
            spec_name      TEXT NOT NULL DEFAULT '',
            kind           TEXT NOT NULL DEFAULT 'macro',
            title          TEXT NOT NULL,
            version        TEXT NOT NULL DEFAULT '1.0.0',
            body_text      TEXT NOT NULL,
            visibility     TEXT NOT NULL DEFAULT 'public',
            group_id       INTEGER,
            downloads      INTEGER NOT NULL DEFAULT 0,
            created_at     INTEGER NOT NULL,
            updated_at     INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_ui_strings_lookup
            ON ui_strings (flavor, class_name, kind, visibility);",
    )
}

fn m0005_raid_assignments(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS raid_event_assignments (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            event_id      INTEGER NOT NULL,
            boss_name     TEXT NOT NULL DEFAULT 'General',
            slot_label    TEXT NOT NULL DEFAULT 'Task',
            assigned_char TEXT NOT NULL,
            role_type     TEXT NOT NULL DEFAULT 'task',
            note          TEXT NOT NULL DEFAULT '',
            updated_by    TEXT NOT NULL DEFAULT '',
            updated_at    INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_raid_event_assignments_event
            ON raid_event_assignments (event_id, boss_name);",
    )
}

fn m0006_raid_events_report_code(conn: &Connection) -> rusqlite::Result<()> {
    ensure_column(
        conn,
        "guild_raid_events",
        "report_code",
        "TEXT NOT NULL DEFAULT ''",
    )
}

/// Ordered, immutable list of schema migrations.
/// Append new migrations with strictly increasing `version` numbers.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "groups_ruleset_and_kinds",
        apply: m0001_groups_ruleset_and_kinds,
    },
    Migration {
        version: 2,
        name: "raid_signups_sr_item_id",
        apply: m0002_raid_signups_sr_item_id,
    },
    Migration {
        version: 3,
        name: "loot_awards_dedup_index",
        apply: m0003_loot_awards_dedup_index,
    },
    Migration {
        version: 4,
        name: "ui_strings",
        apply: m0004_ui_strings,
    },
    Migration {
        version: 5,
        name: "raid_assignments",
        apply: m0005_raid_assignments,
    },
    Migration {
        version: 6,
        name: "raid_events_report_code",
        apply: m0006_raid_events_report_code,
    },
];

/// Runs all pending versioned migrations transactionally and records them in `schema_migrations`.
/// Returns the number of newly applied migrations.
pub fn run_migrations(conn: &mut Connection) -> rusqlite::Result<usize> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version    INTEGER PRIMARY KEY,
            name       TEXT NOT NULL,
            applied_at INTEGER NOT NULL
        );",
    )?;

    let mut applied = 0usize;
    let now = now_secs() as i64;
    for m in MIGRATIONS {
        let already: i64 = conn.query_row(
            "SELECT COUNT(*) FROM schema_migrations WHERE version = ?1",
            params![m.version],
            |r| r.get(0),
        )?;
        if already > 0 {
            continue;
        }
        let tx = conn.transaction()?;
        (m.apply)(&tx)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
            params![m.version, m.name, now],
        )?;
        tx.commit()?;
        applied += 1;
    }
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_migrations_transactionally_and_idempotently() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE guilds (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
             CREATE TABLE guild_members (guild_id INTEGER NOT NULL, user_id INTEGER NOT NULL);
             CREATE TABLE guild_raid_signups (id INTEGER PRIMARY KEY, event_id INTEGER NOT NULL);
             CREATE TABLE guild_loot_awards (
                 id INTEGER PRIMARY KEY,
                 guild_id INTEGER NOT NULL,
                 item_id INTEGER NOT NULL,
                 item_name TEXT NOT NULL,
                 awarded_to TEXT NOT NULL,
                 awarded_at INTEGER NOT NULL
             );",
        )
        .unwrap();

        let first = run_migrations(&mut conn).unwrap();
        assert_eq!(first, MIGRATIONS.len());
        assert!(has_column(&conn, "guilds", "ruleset").unwrap());
        assert!(has_column(&conn, "guilds", "kind").unwrap());
        assert!(has_column(&conn, "guilds", "visibility").unwrap());
        assert!(has_column(&conn, "guild_members", "auto_joined").unwrap());
        assert!(has_column(&conn, "guild_raid_signups", "sr_item_id").unwrap());

        let second = run_migrations(&mut conn).unwrap();
        assert_eq!(second, 0);
    }
}
