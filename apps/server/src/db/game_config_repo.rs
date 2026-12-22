use tokio_postgres::Client;

pub async fn get_config_json(
    client: &Client,
    flavor: &str,
    config_key: &str,
) -> Result<Option<(i64, String)>, tokio_postgres::Error> {
    let row = client
        .query_opt(
            "SELECT version, payload::TEXT FROM game_config WHERE flavor = $1 AND config_key = $2",
            &[&flavor, &config_key],
        )
        .await?;
    Ok(row.map(|r| (r.get::<_, i32>(0) as i64, r.get(1))))
}

pub async fn seed_config_if_missing(
    client: &Client,
    flavor: &str,
    config_key: &str,
    payload_json: &str,
    now: i64,
) -> Result<(), tokio_postgres::Error> {
    client
        .execute(
            "INSERT INTO game_config (flavor, config_key, version, payload, updated_at)
             VALUES ($1, $2, 1, $3::text::jsonb, $4)
             ON CONFLICT (flavor, config_key) DO NOTHING",
            &[&flavor, &config_key, &payload_json, &now],
        )
        .await?;
    Ok(())
}
