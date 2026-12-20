use rusqlite::{params, Connection, OptionalExtension};

pub fn get_content_hash(conn: &Connection, mod_id: i64) -> Option<String> {
    conn.query_row(
        "SELECT content_hash FROM addon_index WHERE mod_id = ?1",
        params![mod_id],
        |r| r.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

pub fn replace_fts_entry(
    conn: &Connection,
    mod_id: i64,
    name: &str,
    author: &str,
    summary: &str,
    categories: &str,
    slug: &str,
) -> rusqlite::Result<()> {
    let _ = conn.execute(
        "DELETE FROM addon_index_fts WHERE rowid = ?1",
        params![mod_id],
    );
    conn.execute(
        "INSERT INTO addon_index_fts (rowid, name, author, summary, categories, slug)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![mod_id, name, author, summary, categories, slug],
    )?;
    Ok(())
}

pub fn find_file_blob(
    conn: &Connection,
    mod_id: i64,
    file_id: i64,
) -> Option<(String, String, String)> {
    conn.query_row(
        "SELECT sha256, file_name, blob_rel_path FROM addon_files WHERE mod_id = ?1 AND file_id = ?2",
        params![mod_id, file_id],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
    )
    .optional()
    .ok()
    .flatten()
}
