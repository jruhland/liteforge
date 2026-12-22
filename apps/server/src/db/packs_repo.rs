use tokio_postgres::Client;

pub async fn is_guild_member(client: &Client, guild_id: i64, user_id: i64) -> bool {
    client
        .query_one(
            "SELECT EXISTS(SELECT 1 FROM guild_members WHERE guild_id = $1 AND user_id = $2)",
            &[&guild_id, &user_id],
        )
        .await
        .map(|r| r.get::<_, bool>(0))
        .unwrap_or(false)
}

pub async fn get_guild_name(client: &Client, guild_id: i64) -> Option<String> {
    client
        .query_opt("SELECT name FROM guilds WHERE id = $1", &[&guild_id])
        .await
        .ok()
        .flatten()
        .map(|r| r.get(0))
}

pub async fn delete_session_by_hash(
    client: &Client,
    token_hash: &str,
) -> Result<(), tokio_postgres::Error> {
    client
        .execute(
            "DELETE FROM sessions WHERE token_hash = $1",
            &[&token_hash],
        )
        .await?;
    Ok(())
}

pub async fn delete_expired_oauth_pending(
    client: &Client,
    now: i64,
) -> Result<(), tokio_postgres::Error> {
    client
        .execute("DELETE FROM oauth_pending WHERE expires_at < $1", &[&now])
        .await?;
    Ok(())
}

pub async fn delete_oauth_pending_by_poll_hash(
    client: &Client,
    poll_hash: &str,
) -> Result<(), tokio_postgres::Error> {
    client
        .execute(
            "DELETE FROM oauth_pending WHERE poll_hash = $1",
            &[&poll_hash],
        )
        .await?;
    Ok(())
}
