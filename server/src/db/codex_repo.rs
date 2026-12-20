use rusqlite::{params, Connection};

pub fn count_by_flavor(conn: &Connection, sql: &str, all_flavors: bool, flavor: &str) -> i64 {
    conn.query_row(sql, params![i64::from(all_flavors), flavor], |r| r.get(0))
        .unwrap_or(0)
}

pub fn comment_exists_active(conn: &Connection, comment_id: i64) -> bool {
    conn.query_row(
        "SELECT COUNT(*) > 0 FROM codex_comments WHERE id = ?1 AND COALESCE(is_deleted, 0) = 0",
        params![comment_id],
        |r| r.get(0),
    )
    .unwrap_or(false)
}

pub fn delete_comment_vote(
    conn: &Connection,
    comment_id: i64,
    user_id: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM codex_comment_votes WHERE comment_id = ?1 AND user_id = ?2",
        params![comment_id, user_id],
    )
}

pub fn comment_has_replies(conn: &Connection, parent_id: i64) -> bool {
    conn.query_row(
        "SELECT COUNT(*) > 0 FROM codex_comments WHERE parent_id = ?1",
        params![parent_id],
        |r| r.get(0),
    )
    .unwrap_or(false)
}

pub fn delete_comment_votes_for_comment(
    conn: &Connection,
    comment_id: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM codex_comment_votes WHERE comment_id = ?1",
        params![comment_id],
    )
}
