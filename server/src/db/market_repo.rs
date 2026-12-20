use rusqlite::{params, Connection};

pub struct HealthCounts {
    pub candles: i64,
    pub news_posts: i64,
    pub realms: i64,
    pub packs: i64,
    pub users: i64,
    pub reports: i64,
    pub boss_kills: i64,
}

pub struct CodexHealthCounts {
    pub items: i64,
    pub quests: i64,
    pub npcs: i64,
    pub objects: i64,
    pub spells: i64,
    pub comments: i64,
}

pub fn count_table(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
}

pub fn load_health_counts(conn: &Connection) -> HealthCounts {
    HealthCounts {
        candles: count_table(conn, "SELECT COUNT(*) FROM candles"),
        news_posts: count_table(conn, "SELECT COUNT(*) FROM news_posts"),
        realms: count_table(
            conn,
            "SELECT COUNT(*) FROM (SELECT DISTINCT flavor, realm FROM candles)",
        ),
        packs: count_table(conn, "SELECT COUNT(*) FROM community_packs"),
        users: count_table(conn, "SELECT COUNT(*) FROM users"),
        reports: count_table(conn, "SELECT COUNT(*) FROM log_reports"),
        boss_kills: count_table(conn, "SELECT COALESCE(SUM(boss_kills), 0) FROM log_reports"),
    }
}

pub fn load_codex_health_counts(conn: &Connection) -> CodexHealthCounts {
    CodexHealthCounts {
        items: count_table(conn, "SELECT COUNT(*) FROM codex_items"),
        quests: count_table(conn, "SELECT COUNT(*) FROM codex_quests"),
        npcs: count_table(conn, "SELECT COUNT(*) FROM codex_npcs"),
        objects: count_table(conn, "SELECT COUNT(*) FROM codex_objects"),
        spells: count_table(conn, "SELECT COUNT(*) FROM codex_spells"),
        comments: count_table(conn, "SELECT COUNT(*) FROM codex_comments"),
    }
}

pub fn insert_upload_log(
    conn: &Connection,
    flavor: &str,
    region: &str,
    ruleset: &str,
    realm: &str,
    uploader: &str,
    item_count: i64,
    backup_file: &str,
    uploaded_at: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO uploads_log (flavor, region, ruleset, realm, uploader, item_count, backup_file, uploaded_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![flavor, region, ruleset, realm, uploader, item_count, backup_file, uploaded_at],
    )?;
    Ok(())
}
