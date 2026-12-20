use rusqlite::{params, Connection, OptionalExtension};

pub fn get_config_json(
    conn: &Connection,
    flavor: &str,
    config_key: &str,
) -> rusqlite::Result<Option<(i64, String)>> {
    conn.query_row(
        "SELECT version, payload_json FROM game_config WHERE flavor = ?1 AND config_key = ?2",
        params![flavor, config_key],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

pub fn seed_config_if_missing(
    conn: &Connection,
    flavor: &str,
    config_key: &str,
    payload_json: &str,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO game_config (flavor, config_key, version, payload_json, updated_at)
         VALUES (?1, ?2, 1, ?3, ?4)",
        params![flavor, config_key, payload_json, now],
    )?;
    Ok(())
}
