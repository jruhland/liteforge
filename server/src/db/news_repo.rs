use rusqlite::{params, Connection, OptionalExtension};

use crate::news::{row_to_summary, NewsPostSummary};

#[allow(dead_code)]
pub fn is_empty(conn: &Connection) -> bool {
    conn.query_row("SELECT COUNT(*) = 0 FROM news_posts", [], |r| r.get(0))
        .unwrap_or(false)
}

pub fn update_body_and_excerpt_if_empty(
    conn: &Connection,
    post_id: i64,
    body_html: &str,
    excerpt_if_empty: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE news_posts
         SET body_html = ?1,
             excerpt = CASE WHEN excerpt = '' THEN ?2 ELSE excerpt END
         WHERE post_id = ?3",
        params![body_html, excerpt_if_empty, post_id],
    )?;
    Ok(())
}

pub fn update_body_html(
    conn: &Connection,
    post_id: i64,
    body_html: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE news_posts SET body_html = ?1 WHERE post_id = ?2",
        params![body_html, post_id],
    )?;
    Ok(())
}

pub fn find_by_id_or_slug(
    conn: &Connection,
    parsed_id: Option<i64>,
    slug: &str,
) -> Option<(NewsPostSummary, String)> {
    let sql = if parsed_id.is_some() {
        "SELECT post_id, slug, flavor, category_id, category_label, badge,
                topic_id, post_number, title, excerpt, (body_html != ''),
                author_name, author_role, author_avatar, source_url,
                reply_count, is_pinned, published_at, body_html
         FROM news_posts
         WHERE post_id = ?1 OR slug = ?2
         LIMIT 1"
    } else {
        "SELECT post_id, slug, flavor, category_id, category_label, badge,
                topic_id, post_number, title, excerpt, (body_html != ''),
                author_name, author_role, author_avatar, source_url,
                reply_count, is_pinned, published_at, body_html
         FROM news_posts
         WHERE slug = ?2
         LIMIT 1"
    };
    conn.query_row(sql, params![parsed_id.unwrap_or(-1), slug], |r| {
        Ok((row_to_summary(r)?, r.get::<_, String>(18)?))
    })
    .optional()
    .unwrap_or(None)
}

pub fn list_related(
    conn: &Connection,
    flavor: &str,
    exclude_post_id: i64,
    limit: i64,
) -> Vec<NewsPostSummary> {
    conn.prepare(
        "SELECT post_id, slug, flavor, category_id, category_label, badge,
                topic_id, post_number, title, excerpt, (body_html != ''),
                author_name, author_role, author_avatar, source_url,
                reply_count, is_pinned, published_at
         FROM news_posts
         WHERE flavor = ?1 AND post_id != ?2
         ORDER BY published_at DESC
         LIMIT ?3",
    )
    .ok()
    .and_then(|mut stmt| {
        stmt.query_map(params![flavor, exclude_post_id, limit], row_to_summary)
            .ok()
            .map(|rows| rows.flatten().collect())
    })
    .unwrap_or_default()
}
