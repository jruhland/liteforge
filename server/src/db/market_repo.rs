use tokio_postgres::{Client, GenericClient};

#[derive(Debug, Default, Clone)]
pub struct HealthCounts {
    pub candles: i64,
    pub news_posts: i64,
    pub realms: i64,
    pub packs: i64,
    pub users: i64,
    pub reports: i64,
    pub boss_kills: i64,
}

#[derive(Debug, Default, Clone)]
pub struct CodexHealthCounts {
    pub items: i64,
    pub quests: i64,
    pub npcs: i64,
    pub objects: i64,
    pub spells: i64,
    pub comments: i64,
}

#[allow(dead_code)]
pub async fn count_table(client: &Client, sql: &str) -> i64 {
    client
        .query_one(sql, &[])
        .await
        .map(|r| r.get(0))
        .unwrap_or(0)
}

pub async fn load_health_counts(client: &Client) -> HealthCounts {
    match client
        .query_one(
            "SELECT
                (SELECT COUNT(*)::BIGINT FROM candles),
                (SELECT COUNT(*)::BIGINT FROM news_posts),
                (SELECT COUNT(*)::BIGINT FROM (SELECT DISTINCT flavor, realm FROM candles) r),
                (SELECT COUNT(*)::BIGINT FROM community_packs),
                (SELECT COUNT(*)::BIGINT FROM users),
                (SELECT COUNT(*)::BIGINT FROM log_reports),
                (SELECT COALESCE(SUM(boss_kills), 0)::BIGINT FROM log_reports)",
            &[],
        )
        .await
    {
        Ok(r) => HealthCounts {
            candles: r.get(0),
            news_posts: r.get(1),
            realms: r.get(2),
            packs: r.get(3),
            users: r.get(4),
            reports: r.get(5),
            boss_kills: r.get(6),
        },
        Err(_) => HealthCounts::default(),
    }
}

pub async fn load_codex_health_counts(client: &Client) -> CodexHealthCounts {
    match client
        .query_one(
            "SELECT
                (SELECT COUNT(*)::BIGINT FROM codex_entries WHERE entry_type = 'item'),
                (SELECT COUNT(*)::BIGINT FROM codex_entries WHERE entry_type = 'quest'),
                (SELECT COUNT(*)::BIGINT FROM codex_entries WHERE entry_type = 'npc'),
                (SELECT COUNT(*)::BIGINT FROM codex_entries WHERE entry_type = 'object'),
                (SELECT COUNT(*)::BIGINT FROM codex_entries WHERE entry_type = 'spell'),
                (SELECT COUNT(*)::BIGINT FROM codex_comments)",
            &[],
        )
        .await
    {
        Ok(r) => CodexHealthCounts {
            items: r.get(0),
            quests: r.get(1),
            npcs: r.get(2),
            objects: r.get(3),
            spells: r.get(4),
            comments: r.get(5),
        },
        Err(_) => CodexHealthCounts::default(),
    }
}

#[allow(dead_code)]
pub async fn load_health_counts_pg() -> Option<HealthCounts> {
    let client = crate::pg::get_client().await?;
    Some(load_health_counts(&client).await)
}

#[allow(dead_code)]
pub async fn load_codex_health_counts_pg() -> Option<CodexHealthCounts> {
    let client = crate::pg::get_client().await?;
    Some(load_codex_health_counts(&client).await)
}

#[allow(dead_code, clippy::too_many_arguments)]
pub async fn upsert_candle(
    client: &(impl GenericClient + Sync),
    flavor: &str,
    region: &str,
    ruleset: &str,
    realm: &str,
    item_id: i64,
    day: &str,
    open_copper: i64,
    high_copper: i64,
    low_copper: i64,
    close_copper: i64,
    volume_qty: Option<i64>,
    ts: i64,
) -> Result<(), tokio_postgres::Error> {
    client
        .execute(
            "INSERT INTO candles (
                flavor, region, ruleset, realm, item_id, day,
                open_copper, high_copper, low_copper, close_copper,
                volume_qty, sample_count, first_seen_ts, last_seen_ts
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 1, $12, $12)
             ON CONFLICT (flavor, region, ruleset, realm, item_id, day) DO UPDATE SET
                open_copper   = CASE WHEN EXCLUDED.first_seen_ts < candles.first_seen_ts THEN EXCLUDED.open_copper ELSE candles.open_copper END,
                high_copper   = GREATEST(candles.high_copper, EXCLUDED.high_copper),
                low_copper    = LEAST(candles.low_copper, EXCLUDED.low_copper),
                close_copper  = CASE WHEN EXCLUDED.last_seen_ts >= candles.last_seen_ts THEN EXCLUDED.close_copper ELSE candles.close_copper END,
                volume_qty    = COALESCE(EXCLUDED.volume_qty, candles.volume_qty),
                sample_count  = candles.sample_count + 1,
                first_seen_ts = LEAST(candles.first_seen_ts, EXCLUDED.first_seen_ts),
                last_seen_ts  = GREATEST(candles.last_seen_ts, EXCLUDED.last_seen_ts)",
            &[
                &flavor,
                &region,
                &ruleset,
                &realm,
                &item_id,
                &day,
                &open_copper,
                &high_copper,
                &low_copper,
                &close_copper,
                &volume_qty,
                &ts,
            ],
        )
        .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_upload_log(
    client: &(impl GenericClient + Sync),
    flavor: &str,
    region: &str,
    ruleset: &str,
    realm: &str,
    uploader: &str,
    item_count: i64,
    backup_file: &str,
    uploaded_at: i64,
) -> Result<(), tokio_postgres::Error> {
    client
        .execute(
            "INSERT INTO uploads_log (flavor, region, ruleset, realm, uploader, item_count, backup_file, uploaded_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            &[
                &flavor,
                &region,
                &ruleset,
                &realm,
                &uploader,
                &item_count,
                &backup_file,
                &uploaded_at,
            ],
        )
        .await?;
    Ok(())
}
