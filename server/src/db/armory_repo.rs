use rusqlite::{params, Connection, OptionalExtension};

pub fn build_code_exists(conn: &Connection, code: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM armory_builds WHERE code = ?1",
        params![code],
        |_| Ok(true),
    )
    .optional()
    .unwrap_or(None)
    .unwrap_or(false)
}

pub fn delete_build_for_author(
    conn: &Connection,
    code: &str,
    author_user_id: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM armory_builds WHERE code = ?1 AND author_user_id = ?2",
        params![code, author_user_id],
    )
}

pub fn delete_crafter_recipes_for_char(
    conn: &Connection,
    flavor: &str,
    realm_slug: &str,
    char_lower: &str,
    profession: &str,
) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM crafter_recipes
         WHERE flavor = ?1 AND realm_slug = ?2 AND char_name_lower = ?3 AND profession = ?4",
        params![flavor, realm_slug, char_lower, profession],
    )
}
