use tokio_postgres::Client;

pub async fn count_by_flavor(
    client: &Client,
    sql: &str,
    all_flavors: bool,
    flavor: &str,
) -> i64 {
    client
        .query_one(sql, &[&all_flavors, &flavor])
        .await
        .ok()
        .map(|r| r.get::<_, i64>(0))
        .unwrap_or(0)
}

pub async fn comment_exists_active(client: &Client, comment_id: i64) -> bool {
    client
        .query_one(
            "SELECT EXISTS(SELECT 1 FROM codex_comments WHERE id = $1 AND NOT is_deleted)",
            &[&comment_id],
        )
        .await
        .ok()
        .map(|r| r.get::<_, bool>(0))
        .unwrap_or(false)
}

pub async fn delete_comment_vote(
    client: &Client,
    comment_id: i64,
    user_id: i64,
) -> Result<u64, tokio_postgres::Error> {
    client
        .execute(
            "DELETE FROM codex_comment_votes WHERE comment_id = $1 AND user_id = $2",
            &[&comment_id, &user_id],
        )
        .await
}

pub async fn comment_has_replies(client: &Client, parent_id: i64) -> bool {
    client
        .query_one(
            "SELECT EXISTS(SELECT 1 FROM codex_comments WHERE parent_id = $1)",
            &[&parent_id],
        )
        .await
        .ok()
        .map(|r| r.get::<_, bool>(0))
        .unwrap_or(false)
}

pub async fn delete_comment_votes_for_comment(
    client: &Client,
    comment_id: i64,
) -> Result<u64, tokio_postgres::Error> {
    client
        .execute(
            "DELETE FROM codex_comment_votes WHERE comment_id = $1",
            &[&comment_id],
        )
        .await
}
