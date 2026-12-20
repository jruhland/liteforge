use rusqlite::{params, Connection, OptionalExtension};

pub fn find_report_owner(conn: &Connection, code: &str) -> Option<(String, Option<i64>)> {
    conn.query_row(
        "SELECT code, author_user_id FROM log_reports WHERE UPPER(code) = UPPER(?1)",
        params![code],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .unwrap_or(None)
}

pub fn get_report_overview_gz(conn: &Connection, code: &str) -> Option<Vec<u8>> {
    conn.query_row(
        "SELECT overview_gz FROM log_reports WHERE UPPER(code) = UPPER(?1)",
        params![code],
        |r| r.get(0),
    )
    .optional()
    .unwrap_or(None)
}

pub fn delete_report_cascade(conn: &Connection, real_code: &str) {
    let _ = conn.execute(
        "DELETE FROM log_rankings WHERE report_code = ?1",
        params![real_code],
    );
    let _ = conn.execute(
        "DELETE FROM log_fights WHERE report_code = ?1",
        params![real_code],
    );
    let _ = conn.execute(
        "DELETE FROM log_reports WHERE code = ?1",
        params![real_code],
    );
}

pub fn ranking_percentile_counts(
    conn: &Connection,
    flavor: &str,
    encounter_id: i64,
    class_name: &str,
    use_hps: bool,
    val: f64,
) -> (i64, i64) {
    let (total_sql, below_sql) = if use_hps {
        (
            "SELECT COUNT(*) FROM log_rankings WHERE flavor = ?1 AND encounter_id = ?2 AND class_name = ?3 AND role = 'healer'",
            "SELECT COUNT(*) FROM log_rankings WHERE flavor = ?1 AND encounter_id = ?2 AND class_name = ?3 AND role = 'healer' AND hps < ?4",
        )
    } else {
        (
            "SELECT COUNT(*) FROM log_rankings WHERE flavor = ?1 AND encounter_id = ?2 AND class_name = ?3 AND role != 'healer'",
            "SELECT COUNT(*) FROM log_rankings WHERE flavor = ?1 AND encounter_id = ?2 AND class_name = ?3 AND role != 'healer' AND dps < ?4",
        )
    };
    let total: i64 = conn
        .query_row(total_sql, params![flavor, encounter_id, class_name], |r| r.get(0))
        .unwrap_or(0);
    if total <= 1 {
        return (total, 0);
    }
    let below: i64 = conn
        .query_row(below_sql, params![flavor, encounter_id, class_name, val], |r| r.get(0))
        .unwrap_or(0);
    (total, below)
}
