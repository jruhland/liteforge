use rusqlite::{params, Connection, OptionalExtension};

pub fn replace_backlinks(conn: &Connection, guide_id: i64, links: &[(String, i64)]) {
    let _ = conn.execute(
        "DELETE FROM community_guide_backlinks WHERE guide_id = ?1",
        params![guide_id],
    );
    for (kind, entity_id) in links {
        let _ = conn.execute(
            "INSERT OR IGNORE INTO community_guide_backlinks (guide_id, kind, entity_id)
             VALUES (?1, ?2, ?3)",
            params![guide_id, kind, entity_id],
        );
    }
}

pub fn find_id_and_author_by_slug(
    conn: &Connection,
    slug: &str,
) -> rusqlite::Result<Option<(i64, i64)>> {
    conn.query_row(
        "SELECT id, author_user_id FROM community_guides WHERE slug = ?1",
        params![slug],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

pub struct UpdateGuideFields<'a> {
    pub guide_id: i64,
    pub title: &'a str,
    pub category: &'a str,
    pub class_tag: &'a str,
    pub summary: &'a str,
    pub body_md: &'a str,
    pub visibility: &'a str,
    pub guild_id: Option<i64>,
    pub review_status: &'a str,
    pub now: i64,
}

pub fn update_guide(conn: &Connection, fields: &UpdateGuideFields<'_>) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE community_guides
         SET title = ?1, category = ?2, class_tag = ?3, summary = ?4, body_md = ?5,
             visibility = ?6, guild_id = ?7, review_status = ?8, updated_at = ?9
         WHERE id = ?10",
        params![
            fields.title,
            fields.category,
            fields.class_tag,
            fields.summary,
            fields.body_md,
            fields.visibility,
            fields.guild_id,
            fields.review_status,
            fields.now,
            fields.guide_id
        ],
    )?;
    Ok(())
}

pub fn delete_guide_and_backlinks(conn: &Connection, guide_id: i64) -> rusqlite::Result<()> {
    let _ = conn.execute(
        "DELETE FROM community_guide_backlinks WHERE guide_id = ?1",
        params![guide_id],
    );
    conn.execute("DELETE FROM community_guides WHERE id = ?1", params![guide_id])?;
    Ok(())
}
