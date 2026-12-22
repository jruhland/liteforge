use std::collections::HashSet;

use tokio_postgres::Client;

pub async fn replace_backlinks(client: &Client, guide_id: i64, links: &[(String, i64)]) {
    let _ = client
        .execute(
            "DELETE FROM community_guide_backlinks WHERE guide_id = $1",
            &[&guide_id],
        )
        .await;
    for (kind, entity_id) in links {
        let _ = client
            .execute(
                "INSERT INTO community_guide_backlinks (guide_id, kind, entity_id)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (guide_id, kind, entity_id) DO NOTHING",
                &[&guide_id, kind, entity_id],
            )
            .await;
    }
}

pub async fn find_id_and_author_by_slug(
    client: &Client,
    slug: &str,
) -> Result<Option<(i64, i64)>, tokio_postgres::Error> {
    let row = client
        .query_opt(
            "SELECT id, author_user_id FROM community_guides WHERE slug = $1",
            &[&slug],
        )
        .await?;
    Ok(row.map(|r| (r.get(0), r.get(1))))
}

pub async fn is_guild_member(client: &Client, guild_id: i64, user_id: i64) -> bool {
    client
        .query_opt(
            "SELECT 1 FROM guild_members WHERE guild_id = $1 AND user_id = $2 LIMIT 1",
            &[&guild_id, &user_id],
        )
        .await
        .ok()
        .flatten()
        .is_some()
}

pub async fn user_guild_ids(client: &Client, user_id: i64) -> HashSet<i64> {
    client
        .query(
            "SELECT guild_id FROM guild_members WHERE user_id = $1",
            &[&user_id],
        )
        .await
        .map(|rows| rows.into_iter().map(|r| r.get::<_, i64>(0)).collect())
        .unwrap_or_default()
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

pub async fn update_guide(
    client: &Client,
    fields: &UpdateGuideFields<'_>,
) -> Result<(), tokio_postgres::Error> {
    client
        .execute(
            "UPDATE community_guides
             SET title = $1, category = $2, class_tag = $3, summary = $4, body_md = $5,
                 visibility = $6, guild_id = $7, review_status = $8, updated_at = $9
             WHERE id = $10",
            &[
                &fields.title,
                &fields.category,
                &fields.class_tag,
                &fields.summary,
                &fields.body_md,
                &fields.visibility,
                &fields.guild_id,
                &fields.review_status,
                &fields.now,
                &fields.guide_id,
            ],
        )
        .await?;
    Ok(())
}

pub async fn delete_guide_and_backlinks(
    client: &Client,
    guide_id: i64,
) -> Result<(), tokio_postgres::Error> {
    let _ = client
        .execute(
            "DELETE FROM community_guide_backlinks WHERE guide_id = $1",
            &[&guide_id],
        )
        .await;
    client
        .execute("DELETE FROM community_guides WHERE id = $1", &[&guide_id])
        .await?;
    Ok(())
}
