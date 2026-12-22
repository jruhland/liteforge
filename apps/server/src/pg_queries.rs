//! Shared `deadpool-postgres` query functions for primary HTTP routes.
//!
//! Each function checks out a pooled connection from `crate::pg::get_client()`.
//! Returning `None` signals that Postgres is temporarily unavailable so callers
//! can degrade gracefully during migration verification.

use crate::armory::ArmoryCharacterSummary;
use crate::codex_areas::CodexAreaRow;
use crate::db::public_raids_repo::PublicRaidListing;
use crate::guild_progress::LfgPostView;
use crate::news::NewsPostSummary;
use crate::pg;
use crate::armory::strip_battletag_discriminator;

/// Lists news posts from Postgres (`news_posts`), optionally filtered by region & flavor.
#[allow(clippy::too_many_arguments)]
pub async fn list_news_posts(
    all_regions: bool,
    region: &str,
    all_flavors: bool,
    flavor: &str,
    badge: &str,
    has_search: bool,
    search_like: &str,
    limit: i64,
    offset: i64,
) -> Option<(i64, Vec<NewsPostSummary>)> {
    let client = pg::get_client().await?;
    let total: i64 = client
        .query_one(
            "SELECT COUNT(*)::BIGINT FROM news_posts
             WHERE ($1 OR region = $2)
               AND ($3 OR flavor = $4)
               AND ($5 = '' OR LOWER(badge) = LOWER($5))
               AND (NOT $6 OR LOWER(title) LIKE $7 OR LOWER(excerpt) LIKE $7 OR LOWER(author_name) LIKE $7)",
            &[&all_regions, &region, &all_flavors, &flavor, &badge, &has_search, &search_like],
        )
        .await
        .ok()?
        .get(0);

    let rows = client
        .query(
            "SELECT post_id, region, slug, flavor, category_id, category_label, badge,
                    topic_id, post_number, title, excerpt, (body_html <> ''),
                    author_name, author_role, author_avatar, source_url,
                    reply_count, is_pinned, published_at, GREATEST(published_at, updated_at)
             FROM news_posts
             WHERE ($1 OR region = $2)
               AND ($3 OR flavor = $4)
               AND ($5 = '' OR LOWER(badge) = LOWER($5))
               AND (NOT $6 OR LOWER(title) LIKE $7 OR LOWER(excerpt) LIKE $7 OR LOWER(author_name) LIKE $7)
             ORDER BY published_at DESC
             LIMIT $8 OFFSET $9",
            &[&all_regions, &region, &all_flavors, &flavor, &badge, &has_search, &search_like, &limit, &offset],
        )
        .await
        .ok()?;

    let posts = rows
        .into_iter()
        .map(|r| NewsPostSummary {
            post_id: r.get(0),
            region: r.get(1),
            slug: r.get(2),
            flavor: r.get(3),
            category_id: r.get::<_, i32>(4) as i64,
            category_label: r.get(5),
            badge: r.get(6),
            topic_id: r.get(7),
            post_number: r.get::<_, i32>(8) as i64,
            title: r.get(9),
            excerpt: r.get(10),
            has_full_body: r.get(11),
            author_name: r.get(12),
            author_role: r.get(13),
            author_avatar: r.get(14),
            source_url: r.get(15),
            reply_count: r.get::<_, i32>(16) as i64,
            is_pinned: r.get(17),
            published_at: r.get(18),
            updated_at: r.get(19),
        })
        .collect();
    Some((total, posts))
}

/// Lists deduplicated news articles (1 entry per `(region, topic_id)`) for RSS feeds & Discord webhook sync.
/// Returns `(summary, body_html, content_hash)` ordered newest-updated first.
pub async fn list_latest_news_articles(
    all_regions: bool,
    region: &str,
    all_flavors: bool,
    flavor: &str,
    badge: &str,
    limit: i64,
) -> Option<Vec<(NewsPostSummary, String, String)>> {
    let client = pg::get_client().await?;
    let rows = client
        .query(
            "SELECT post_id, region, slug, flavor, category_id, category_label, badge,
                    topic_id, post_number, title, excerpt, (body_html <> ''),
                    author_name, author_role, author_avatar, source_url,
                    reply_count, is_pinned, published_at, GREATEST(published_at, updated_at) AS eff_updated,
                    body_html, content_hash
             FROM (
                 SELECT DISTINCT ON (region, topic_id)
                        post_id, region, slug, flavor, category_id, category_label, badge,
                        topic_id, post_number, title, excerpt, body_html,
                        author_name, author_role, author_avatar, source_url,
                        reply_count, is_pinned, published_at, updated_at, content_hash
                 FROM news_posts
                 WHERE ($1 OR region = $2)
                   AND ($3 OR flavor = $4)
                   AND ($5 = '' OR LOWER(badge) = LOWER($5))
                 ORDER BY region, topic_id, published_at DESC, post_number DESC, post_id DESC
             ) dedup
             ORDER BY eff_updated DESC, published_at DESC
             LIMIT $6",
            &[&all_regions, &region, &all_flavors, &flavor, &badge, &limit],
        )
        .await
        .ok()?;

    let out = rows
        .into_iter()
        .map(|r| {
            let summary = NewsPostSummary {
                post_id: r.get(0),
                region: r.get(1),
                slug: r.get(2),
                flavor: r.get(3),
                category_id: r.get::<_, i32>(4) as i64,
                category_label: r.get(5),
                badge: r.get(6),
                topic_id: r.get(7),
                post_number: r.get::<_, i32>(8) as i64,
                title: r.get(9),
                excerpt: r.get(10),
                has_full_body: r.get(11),
                author_name: r.get(12),
                author_role: r.get(13),
                author_avatar: r.get(14),
                source_url: r.get(15),
                reply_count: r.get::<_, i32>(16) as i64,
                is_pinned: r.get(17),
                published_at: r.get(18),
                updated_at: r.get(19),
            };
            let body_html: String = r.get(20);
            let content_hash: String = r.get(21);
            (summary, body_html, content_hash)
        })
        .collect();
    Some(out)
}

/// Checks whether a Blizzard post already has cached HTML body text in Postgres.
pub async fn has_news_body(region: &str, post_id: i64) -> bool {
    let Some(client) = pg::get_client().await else {
        return false;
    };
    client
        .query_opt(
            "SELECT (body_html <> '') FROM news_posts WHERE region = $1 AND post_id = $2",
            &[&region, &post_id],
        )
        .await
        .ok()
        .flatten()
        .map(|r| r.get::<_, bool>(0))
        .unwrap_or(false)
}

/// Checks whether a Blizzard forum topic already has cached HTML body text in Postgres.
pub async fn has_news_topic_body(region: &str, topic_id: i64) -> bool {
    let Some(client) = pg::get_client().await else {
        return false;
    };
    client
        .query_one(
            "SELECT EXISTS(SELECT 1 FROM news_posts WHERE region = $1 AND topic_id = $2 AND body_html <> '')",
            &[&region, &topic_id],
        )
        .await
        .map(|r| r.get::<_, bool>(0))
        .unwrap_or(false)
}

/// Updates cached `body_html` and `content_hash` for a Blizzard blue post in Postgres.
pub async fn update_news_body_html(
    region: &str,
    post_id: i64,
    body_html: &str,
    content_hash: &str,
    now_ts: i64,
) -> bool {
    let Some(client) = pg::get_client().await else {
        return false;
    };
    client
        .execute(
            "UPDATE news_posts
             SET body_html = $3,
                 content_hash = CASE WHEN $4 <> '' THEN $4 ELSE content_hash END,
                 updated_at = CASE
                     WHEN body_html <> '' AND body_html <> $3 THEN GREATEST(updated_at, $5)
                     ELSE GREATEST(updated_at, published_at)
                 END
             WHERE region = $1 AND post_id = $2",
            &[&region, &post_id, &body_html, &content_hash, &now_ts],
        )
        .await
        .is_ok()
}

/// Upserts an intraday OHLC market candle into Postgres (`candles`).
#[allow(dead_code, clippy::too_many_arguments)]
pub async fn upsert_candle(
    flavor: &str,
    region: &str,
    ruleset: &str,
    realm: &str,
    item_id: i64,
    day: &str,
    price_copper: i64,
    volume_qty: Option<i64>,
    ts: i64,
) -> bool {
    let Some(client) = pg::get_client().await else {
        return false;
    };
    client
        .execute(
            "INSERT INTO candles (
                flavor, region, ruleset, realm, item_id, day,
                open_copper, high_copper, low_copper, close_copper,
                volume_qty, sample_count, first_seen_ts, last_seen_ts
             ) VALUES ($1,$2,$3,$4,$5,$6,$7,$7,$7,$7,$8,1,$9,$9)
             ON CONFLICT (flavor, region, ruleset, realm, item_id, day) DO UPDATE SET
                high_copper   = GREATEST(candles.high_copper, EXCLUDED.high_copper),
                low_copper    = LEAST(candles.low_copper, EXCLUDED.low_copper),
                close_copper  = EXCLUDED.close_copper,
                volume_qty    = COALESCE(EXCLUDED.volume_qty, candles.volume_qty),
                sample_count  = candles.sample_count + 1,
                last_seen_ts  = GREATEST(candles.last_seen_ts, EXCLUDED.last_seen_ts)",
            &[&flavor, &region, &ruleset, &realm, &item_id, &day, &price_copper, &volume_qty, &ts],
        )
        .await
        .is_ok()
}

/// Records an upload log entry in Postgres (`uploads_log`).
#[allow(dead_code, clippy::too_many_arguments)]
pub async fn insert_upload_log(
    flavor: &str,
    region: &str,
    ruleset: &str,
    realm: &str,
    uploader: &str,
    item_count: i64,
    backup_file: &str,
    uploaded_at: i64,
) -> bool {
    let Some(client) = pg::get_client().await else {
        return false;
    };
    client
        .execute(
            "INSERT INTO uploads_log (flavor, region, ruleset, realm, uploader, item_count, backup_file, uploaded_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            &[&flavor, &region, &ruleset, &realm, &uploader, &item_count, &backup_file, &uploaded_at],
        )
        .await
        .is_ok()
}

/// Upserts a Blizzard news post into Postgres (`news_posts`), tracking content changes in `updated_at`.
#[allow(dead_code, clippy::too_many_arguments)]
pub async fn upsert_news_post(
    region: &str,
    post_id: i64,
    slug: &str,
    flavor: &str,
    category_id: i32,
    category_label: &str,
    badge: &str,
    topic_id: i64,
    post_number: i32,
    title: &str,
    excerpt: &str,
    body_html: &str,
    author_name: &str,
    author_role: &str,
    author_avatar: &str,
    source_url: &str,
    reply_count: i32,
    is_pinned: bool,
    published_at: i64,
    fetched_at: i64,
    content_hash: &str,
) -> bool {
    let Some(client) = pg::get_client().await else {
        return false;
    };
    client
        .execute(
            "INSERT INTO news_posts (
                region, post_id, slug, flavor, category_id, category_label, badge,
                topic_id, post_number, title, excerpt, body_html,
                author_name, author_role, author_avatar, source_url,
                reply_count, is_pinned, published_at, fetched_at, content_hash, updated_at
             ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$19)
             ON CONFLICT (region, post_id) DO UPDATE SET
                slug           = EXCLUDED.slug,
                flavor         = EXCLUDED.flavor,
                category_id    = EXCLUDED.category_id,
                category_label = EXCLUDED.category_label,
                badge          = EXCLUDED.badge,
                title          = EXCLUDED.title,
                excerpt        = EXCLUDED.excerpt,
                body_html      = CASE WHEN EXCLUDED.body_html <> '' THEN EXCLUDED.body_html ELSE news_posts.body_html END,
                author_name    = EXCLUDED.author_name,
                author_role    = EXCLUDED.author_role,
                author_avatar  = EXCLUDED.author_avatar,
                source_url     = EXCLUDED.source_url,
                reply_count    = GREATEST(news_posts.reply_count, EXCLUDED.reply_count),
                is_pinned      = EXCLUDED.is_pinned,
                fetched_at     = EXCLUDED.fetched_at,
                content_hash   = CASE
                    WHEN EXCLUDED.content_hash <> '' THEN EXCLUDED.content_hash
                    ELSE news_posts.content_hash
                END,
                updated_at     = CASE
                    WHEN news_posts.content_hash <> ''
                         AND EXCLUDED.content_hash <> ''
                         AND news_posts.content_hash <> EXCLUDED.content_hash
                    THEN EXCLUDED.fetched_at
                    ELSE GREATEST(news_posts.updated_at, news_posts.published_at)
                END",
            &[
                &region, &post_id, &slug, &flavor, &category_id, &category_label, &badge,
                &topic_id, &post_number, &title, &excerpt, &body_html,
                &author_name, &author_role, &author_avatar, &source_url,
                &reply_count, &is_pinned, &published_at, &fetched_at, &content_hash,
            ],
        )
        .await
        .is_ok()
}

/// Lists health counts across the single Postgres database.
#[allow(dead_code)]
pub async fn load_pg_health_counts() -> Option<(i64, i64, i64, i64, i64)> {
    let client = pg::get_client().await?;
    let row = client
        .query_one(
            "SELECT
                (SELECT COUNT(*)::BIGINT FROM news_posts),
                (SELECT COUNT(*)::BIGINT FROM users),
                (SELECT COUNT(*)::BIGINT FROM guilds),
                (SELECT COUNT(*)::BIGINT FROM armory_characters),
                (SELECT COUNT(*)::BIGINT FROM log_reports)",
            &[],
        )
        .await
        .ok()?;
    Some((row.get(0), row.get(1), row.get(2), row.get(3), row.get(4)))
}

/// Fetches a single news post + body HTML + related posts from Postgres (`news_posts`).
pub async fn get_news_post_detail(
    parsed_id: Option<i64>,
    region_hint: Option<&str>,
    slug: &str,
) -> Option<(NewsPostSummary, String, Vec<NewsPostSummary>)> {
    let client = pg::get_client().await?;
    // Prefer exact slug match first so `eu-<slug>-<id>` resolves unambiguously.
    let mut row = client
        .query_opt(
            "SELECT post_id, region, slug, flavor, category_id, category_label, badge,
                    topic_id, post_number, title, excerpt, (body_html <> ''),
                    author_name, author_role, author_avatar, source_url,
                    reply_count, is_pinned, published_at, GREATEST(published_at, updated_at), body_html
             FROM news_posts
             WHERE slug = $1
             LIMIT 1",
            &[&slug],
        )
        .await
        .ok()
        .flatten();

    if row.is_none() {
        if let Some(id) = parsed_id {
            if let Some(reg) = region_hint {
                row = client
                    .query_opt(
                        "SELECT post_id, region, slug, flavor, category_id, category_label, badge,
                                topic_id, post_number, title, excerpt, (body_html <> ''),
                                author_name, author_role, author_avatar, source_url,
                                reply_count, is_pinned, published_at, GREATEST(published_at, updated_at), body_html
                         FROM news_posts
                         WHERE region = $1 AND post_id = $2
                         LIMIT 1",
                        &[&reg, &id],
                    )
                    .await
                    .ok()
                    .flatten();
            }
            if row.is_none() {
                row = client
                    .query_opt(
                        "SELECT post_id, region, slug, flavor, category_id, category_label, badge,
                                topic_id, post_number, title, excerpt, (body_html <> ''),
                                author_name, author_role, author_avatar, source_url,
                                reply_count, is_pinned, published_at, GREATEST(published_at, updated_at), body_html
                         FROM news_posts
                         WHERE post_id = $1
                         ORDER BY (region = 'us') DESC
                         LIMIT 1",
                        &[&id],
                    )
                    .await
                    .ok()
                    .flatten();
            }
        }
    }

    let row = row?;
    let summary = NewsPostSummary {
        post_id: row.get(0),
        region: row.get(1),
        slug: row.get(2),
        flavor: row.get(3),
        category_id: row.get::<_, i32>(4) as i64,
        category_label: row.get(5),
        badge: row.get(6),
        topic_id: row.get(7),
        post_number: row.get::<_, i32>(8) as i64,
        title: row.get(9),
        excerpt: row.get(10),
        has_full_body: row.get(11),
        author_name: row.get(12),
        author_role: row.get(13),
        author_avatar: row.get(14),
        source_url: row.get(15),
        reply_count: row.get::<_, i32>(16) as i64,
        is_pinned: row.get(17),
        published_at: row.get(18),
        updated_at: row.get(19),
    };
    let body_html: String = row.get(20);
    let rel_rows = client
        .query(
            "SELECT post_id, region, slug, flavor, category_id, category_label, badge,
                    topic_id, post_number, title, excerpt, (body_html <> ''),
                    author_name, author_role, author_avatar, source_url,
                    reply_count, is_pinned, published_at, GREATEST(published_at, updated_at)
             FROM news_posts
             WHERE region = $1 AND flavor = $2 AND post_id <> $3
             ORDER BY published_at DESC
             LIMIT 6",
            &[&summary.region, &summary.flavor, &summary.post_id],
        )
        .await
        .unwrap_or_default();
    let related = rel_rows
        .into_iter()
        .map(|r| NewsPostSummary {
            post_id: r.get(0),
            region: r.get(1),
            slug: r.get(2),
            flavor: r.get(3),
            category_id: r.get::<_, i32>(4) as i64,
            category_label: r.get(5),
            badge: r.get(6),
            topic_id: r.get(7),
            post_number: r.get::<_, i32>(8) as i64,
            title: r.get(9),
            excerpt: r.get(10),
            has_full_body: r.get(11),
            author_name: r.get(12),
            author_role: r.get(13),
            author_avatar: r.get(14),
            source_url: r.get(15),
            reply_count: r.get::<_, i32>(16) as i64,
            is_pinned: r.get(17),
            published_at: r.get(18),
            updated_at: r.get(19),
        })
        .collect();
    Some((summary, body_html, related))
}

/// Lists Codex areas directly from the unified `codex_entries` table (`entry_type = 'area'`).
pub async fn list_codex_areas(
    flavor: &str,
    has_search: bool,
    search_like: &str,
    limit: i64,
) -> Option<Vec<CodexAreaRow>> {
    let client = pg::get_client().await?;
    let rows = client
        .query(
            "SELECT a.entry_id, a.zone_name, a.name,
                    COALESCE((a.data->>'continent_id')::bigint, 0),
                    COALESCE((a.data->>'parent_area_id')::bigint, 0),
                    COALESCE(p.name, ''),
                    COALESCE((a.data->>'exploration_level')::bigint, 0)
             FROM codex_entries a
             LEFT JOIN codex_entries p
               ON p.flavor = a.flavor
              AND p.entry_type = 'area'
              AND p.entry_id = COALESCE((a.data->>'parent_area_id')::bigint, 0)
             WHERE a.flavor = $1
               AND a.entry_type = 'area'
               AND (NOT $2 OR a.name_lower LIKE $3 OR a.zone_name LIKE $3)
             ORDER BY COALESCE((a.data->>'parent_area_id')::bigint, 0) ASC,
                      COALESCE((a.data->>'exploration_level')::bigint, 0) ASC,
                      a.name ASC
             LIMIT $4",
            &[&flavor, &has_search, &search_like, &limit],
        )
        .await
        .ok()?;

    Some(
        rows.into_iter()
            .map(|r| CodexAreaRow {
                area_id: r.get(0),
                zone_key: r.get(1),
                name: r.get(2),
                continent_id: r.get(3),
                parent_area_id: r.get(4),
                parent_name: r.get(5),
                exploration_level: r.get(6),
            })
            .collect(),
    )
}

/// Lists public Armory characters from Postgres (`armory_characters JOIN users`).
pub async fn list_public_armory_characters(
    all_flavors: bool,
    flavor: &str,
    q_like: &str,
    class_lower: &str,
    limit: i64,
) -> Option<Vec<ArmoryCharacterSummary>> {
    let client = pg::get_client().await?;
    let rows = client
        .query(
            "SELECT a.id, a.flavor, a.region, a.realm, a.realm_slug, a.name, a.level, a.race,
                    a.class_name, a.faction, a.guild_name, a.title, a.spec_name, a.talent_summary,
                    a.avg_item_level, COALESCE(u.battletag, ''), a.avatar_url, a.source, a.synced_at
             FROM armory_characters a
             LEFT JOIN users u ON u.id = a.owner_user_id
             WHERE ($1 OR a.flavor = $2)
               AND ($3 = '%%' OR a.name_lower LIKE $3 OR LOWER(a.realm) LIKE $3 OR LOWER(a.guild_name) LIKE $3)
               AND ($4 = '' OR LOWER(a.class_name) = $4)
             ORDER BY a.avg_item_level DESC, a.level DESC, a.synced_at DESC
             LIMIT $5",
            &[&all_flavors, &flavor, &q_like, &class_lower, &limit],
        )
        .await
        .ok()?;

    Some(
        rows.into_iter()
            .map(|r| {
                let raw_bt: String = r.get(15);
                ArmoryCharacterSummary {
                    id: r.get(0),
                    flavor: r.get(1),
                    region: r.get(2),
                    realm: r.get(3),
                    realm_slug: r.get(4),
                    name: r.get(5),
                    level: r.get::<_, i32>(6) as i64,
                    race: r.get(7),
                    class_name: r.get(8),
                    faction: r.get(9),
                    guild_name: r.get(10),
                    title: r.get(11),
                    spec_name: r.get(12),
                    talent_summary: r.get(13),
                    avg_item_level: r.get::<_, i32>(14) as i64,
                    owner_name: strip_battletag_discriminator(&raw_bt),
                    avatar_url: r.get(16),
                    source: r.get(17),
                    synced_at: r.get(18),
                }
            })
            .collect(),
    )
}

/// Lists LFG posts from Postgres (`guild_lfg_posts LEFT JOIN armory_characters`).
pub async fn list_lfg_posts(
    flavor: &str,
    viewer_uid: Option<i64>,
) -> Option<Vec<LfgPostView>> {
    let client = pg::get_client().await?;
    let rows = client
        .query(
            "SELECT l.id, l.user_id, l.flavor, l.realm, l.character_name,
                    COALESCE(NULLIF(a.class_name, ''), l.class_name),
                    COALESCE(NULLIF(a.spec_name, ''), l.spec_name),
                    COALESCE(a.level, 0)::BIGINT,
                    COALESCE(a.avg_item_level, 0)::BIGINT,
                    COALESCE(a.realm_slug, ''),
                    COALESCE(a.avatar_url, ''),
                    (a.id IS NOT NULL),
                    l.role, l.availability, l.note, l.updated_at
             FROM guild_lfg_posts l
             LEFT JOIN armory_characters a
               ON a.flavor = l.flavor
              AND LOWER(a.name) = LOWER(l.character_name)
              AND LOWER(a.realm) = LOWER(l.realm)
             WHERE l.flavor = $1
             ORDER BY l.updated_at DESC
             LIMIT 120",
            &[&flavor],
        )
        .await
        .ok()?;

    Some(
        rows.into_iter()
            .map(|r| {
                let uid: i64 = r.get(1);
                let realm: String = r.get(3);
                let db_slug: String = r.get(9);
                let realm_slug = if db_slug.is_empty() {
                    realm.to_ascii_lowercase().replace(' ', "-")
                } else {
                    db_slug
                };
                LfgPostView {
                    id: r.get(0),
                    flavor: r.get(2),
                    realm,
                    realm_slug,
                    character_name: r.get(4),
                    class_name: r.get(5),
                    spec_name: r.get(6),
                    level: r.get(7),
                    avg_item_level: r.get(8),
                    avatar_url: r.get(10),
                    has_armory: r.get(11),
                    role: r.get(12),
                    availability: r.get(13),
                    note: r.get(14),
                    is_mine: viewer_uid.map(|v| v == uid).unwrap_or(false),
                    updated_at: r.get(15),
                }
            })
            .collect(),
    )
}

/// Lists character boss kills summary from Postgres (`log_rankings`).
pub async fn list_character_boss_kills(
    flavor: &str,
    char_lower: &str,
) -> Option<Vec<serde_json::Value>> {
    let client = pg::get_client().await?;
    let rows = client
        .query(
            "SELECT boss_name, zone_name, COUNT(*)::BIGINT,
                    MIN(CASE WHEN duration_ms > 0 THEN duration_ms END),
                    MAX(dps), MAX(hps), MAX(report_code)
             FROM log_rankings
             WHERE flavor = $1 AND char_lower = $2
             GROUP BY boss_name, zone_name
             ORDER BY COUNT(*) DESC, boss_name ASC
             LIMIT 50",
            &[&flavor, &char_lower],
        )
        .await
        .ok()?;
    Some(
        rows.into_iter()
            .map(|r| {
                serde_json::json!({
                    "bossName": r.get::<_, String>(0),
                    "zoneName": r.get::<_, String>(1),
                    "kills": r.get::<_, i64>(2),
                    "bestDurationMs": r.get::<_, Option<i64>>(3),
                    "bestDps": r.get::<_, f64>(4),
                    "bestHps": r.get::<_, f64>(5),
                    "latestReportCode": r.get::<_, String>(6),
                })
            })
            .collect(),
    )
}

/// Lists guild recruitment posts directly from Postgres (`guild_recruitment_posts JOIN guilds`).
pub async fn list_recruitment_posts(
    flavor: &str,
    role_filter: &str,
) -> Option<Vec<crate::guild_ops::RecruitmentPostView>> {
    let client = pg::get_client().await?;
    let rows = client
        .query(
            "SELECT p.guild_id, g.name, g.slug, g.realm, g.faction, p.flavor,
                    p.title, p.role_tags, p.raid_times, p.loot_system,
                    p.description, p.is_open, p.updated_at
             FROM guild_recruitment_posts p
             JOIN guilds g ON g.id = p.guild_id
             WHERE p.flavor = $1 AND p.is_open = TRUE
             ORDER BY p.updated_at DESC
             LIMIT 100",
            &[&flavor],
        )
        .await
        .ok()?;
    let rf = role_filter.trim().to_ascii_lowercase();
    Some(
        rows.into_iter()
            .map(|r| crate::guild_ops::RecruitmentPostView {
                guild_id: r.get(0),
                guild_name: r.get(1),
                guild_slug: r.get(2),
                realm: r.get(3),
                faction: r.get(4),
                flavor: r.get(5),
                title: r.get(6),
                role_tags: r.get(7),
                raid_times: r.get(8),
                loot_system: r.get(9),
                description: r.get(10),
                is_open: r.get(11),
                updated_at: r.get(12),
            })
            .filter(|p| rf.is_empty() || p.role_tags.to_lowercase().contains(&rf))
            .collect(),
    )
}

/// Lists upcoming public raid listings from Postgres (`guild_raid_events JOIN guilds`).
pub async fn list_upcoming_public_raids(
    flavor: &str,
    instance_filter: &str,
    loot_rule_filter: &str,
    min_starts_at: i64,
) -> Option<Vec<PublicRaidListing>> {
    let client = pg::get_client().await?;
    let fl = flavor.trim().to_ascii_lowercase();
    let inst = instance_filter.trim().to_ascii_lowercase();
    let lr = loot_rule_filter.trim().to_ascii_lowercase();
    let rows = client
        .query(
            "SELECT
                e.id, e.guild_id, g.name, g.slug, g.faction, g.flavor, COALESCE(g.ruleset, 'default'), g.realm,
                COALESCE(t.name, ''), e.title, e.instance_name, e.starts_at, e.max_size::BIGINT,
                e.loot_rule, e.loot_notes, (e.discord_message_id <> ''),
                (SELECT COUNT(*)::BIGINT FROM guild_raid_signups s WHERE s.event_id = e.id AND s.status = 'confirmed' AND s.role = 'tank'),
                (SELECT COUNT(*)::BIGINT FROM guild_raid_signups s WHERE s.event_id = e.id AND s.status = 'confirmed' AND s.role = 'healer'),
                (SELECT COUNT(*)::BIGINT FROM guild_raid_signups s WHERE s.event_id = e.id AND s.status = 'confirmed' AND s.role = 'dps')
             FROM guild_raid_events e
             JOIN guilds g ON g.id = e.guild_id
             LEFT JOIN guild_teams t ON t.id = e.team_id
             WHERE e.allow_pugs = TRUE
               AND e.starts_at >= $1
               AND ($2 = '' OR $2 = 'all' OR g.flavor = $2)
               AND ($3 = '' OR LOWER(e.instance_name) = $3)
               AND ($4 = '' OR $4 = 'all' OR LOWER(e.loot_rule) = $4)
             ORDER BY e.starts_at ASC
             LIMIT 100",
            &[&min_starts_at, &fl, &inst, &lr],
        )
        .await
        .ok()?;

    Some(
        rows.into_iter()
            .map(|r| PublicRaidListing {
                event_id: r.get(0),
                guild_id: r.get(1),
                guild_name: r.get(2),
                guild_slug: r.get(3),
                guild_faction: r.get(4),
                flavor: r.get(5),
                ruleset: r.get(6),
                realm: r.get(7),
                team_name: r.get(8),
                title: r.get(9),
                instance_name: r.get(10),
                starts_at: r.get(11),
                max_size: r.get(12),
                loot_rule: r.get(13),
                loot_notes: r.get(14),
                discord_synced: r.get(15),
                tanks_confirmed: r.get(16),
                healers_confirmed: r.get(17),
                dps_confirmed: r.get(18),
            })
            .collect(),
    )
}
