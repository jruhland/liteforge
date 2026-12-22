//! Single-pass checkpointed SQLite -> Postgres backfill for all `V003` and `V004`
//! `market.db` tables (`guild_ops`, `guild_raids`, `guild_lfg`, `raid_event_assignments`,
//! `log_*`, `addon_*`, `news_posts`, `community_guides*`, `ui_strings`, `cloud_wtf_backups`).

use std::sync::Arc;

use crate::pg::fmt_pg_err;
use crate::pg_backfill_market::{is_completed, mark_completed, mark_paused};
use crate::AppState;

const CHUNK: usize = 100;

async fn reset_seq(client: &tokio_postgres::Client, table: &str, col: &str) {
    let sql = format!(
        "SELECT setval(pg_get_serial_sequence('{table}', '{col}'), COALESCE((SELECT MAX({col}) FROM {table}), 1), true)"
    );
    let _ = client.execute(&sql, &[]).await;
}

/// Runs all `V003` and `V004` backfills once, skipping any already marked `completed`.
pub async fn run_domain_backfills(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    let _ = client.execute("SET lock_timeout = '5s'", &[]).await;
    let _ = client.execute("SET statement_timeout = '30s'", &[]).await;

    // V003: Guilds, raids, signups, Discord links, LFG, assignments
    backfill_user_discord_links(state, client).await;
    backfill_discord_oauth_states(state, client).await;
    backfill_guild_teams(state, client).await;
    backfill_guild_raid_events(state, client).await;
    backfill_guild_raid_signups(state, client).await;
    backfill_raid_event_assignments(state, client).await;
    backfill_guild_recruitment_posts(state, client).await;
    backfill_guild_applications(state, client).await;
    backfill_guild_loot_wishlist(state, client).await;
    backfill_guild_loot_awards(state, client).await;
    backfill_guild_webhooks(state, client).await;
    backfill_guild_attendance(state, client).await;
    backfill_guild_lfg_posts(state, client).await;

    // V004: Combat logs, addons, news, guides, UI strings, cloud WTF backups
    backfill_log_reports(state, client).await;
    backfill_log_fights(state, client).await;
    backfill_log_rankings(state, client).await;
    backfill_addon_index(state, client).await;
    backfill_addon_files(state, client).await;
    backfill_news_posts(state, client).await;
    backfill_community_guides(state, client).await;
    backfill_community_guide_backlinks(state, client).await;
    backfill_ui_strings(state, client).await;
    backfill_cloud_wtf_backups(state, client).await;

    let _ = client.execute("RESET statement_timeout", &[]).await;
    let _ = client.execute("RESET lock_timeout", &[]).await;
    eprintln!("[pg] domain V003/V004 backfill pass finished");
}

macro_rules! simple_insert_chunks {
    ($client:expr, $job:expr, $rows:expr, $prefix:expr, $suffix:expr, $n:expr, |$r:ident| [$($val:expr),+ $(,)?]) => {{
        let mut count = 0i64;
        for chunk in $rows.chunks(CHUNK) {
            let mut sql = String::from($prefix);
            let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
                Vec::with_capacity(chunk.len() * $n);
            for (i, $r) in chunk.iter().enumerate() {
                if i > 0 {
                    sql.push(',');
                }
                sql.push('(');
                for j in 0..$n {
                    if j > 0 {
                        sql.push(',');
                    }
                    sql.push_str(&format!("${}", i * $n + j + 1));
                }
                sql.push(')');
                $(
                    params.push(&$val as &(dyn tokio_postgres::types::ToSql + Sync));
                )+
            }
            sql.push_str($suffix);
            if let Err(e) = $client.execute(&sql, &params).await {
                let msg = fmt_pg_err(&e);
                eprintln!("[pg] WARN {}: {msg}", $job);
                mark_paused($client, $job, count, &msg).await;
                return;
            }
            count += chunk.len() as i64;
        }
        count
    }};
}

async fn backfill_user_discord_links(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_user_discord_links_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, String, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT user_id, discord_user_id, discord_username, linked_at FROM user_discord_links")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO user_discord_links (user_id, discord_user_id, discord_username, linked_at) VALUES ",
        " ON CONFLICT (user_id) DO NOTHING", 4, |r| [r.0, r.1, r.2, r.3]);
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_discord_oauth_states(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_discord_oauth_states_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(String, i64, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT state, user_id, return_to, expires_at FROM discord_oauth_states")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO discord_oauth_states (state, user_id, return_to, expires_at) VALUES ",
        " ON CONFLICT (state) DO NOTHING", 4, |r| [r.0, r.1, r.2, r.3]);
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_guild_teams(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_guild_teams_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, i64, String, String, String, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, guild_id, name, raid_days, default_loot_rule, description, created_at FROM guild_teams ORDER BY id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO guild_teams (id, guild_id, name, raid_days, default_loot_rule, description, created_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 7, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6]);
    reset_seq(client, "guild_teams", "id").await;
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_guild_raid_events(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_guild_raid_events_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, i64, Option<i64>, String, String, i64, i32, String, String, bool, String, String, String, i64, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, guild_id, team_id, title, instance_name, starts_at, max_size, loot_rule, loot_notes, allow_pugs, discord_message_id, report_code, created_by, created_at, updated_at FROM guild_raid_events ORDER BY id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?,
                    r.get::<_, i64>(6)? as i32, r.get(7)?, r.get(8)?,
                    r.get::<_, i64>(9)? != 0, r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?
                ))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO guild_raid_events (id, guild_id, team_id, title, instance_name, starts_at, max_size, loot_rule, loot_notes, allow_pugs, discord_message_id, report_code, created_by, created_at, updated_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 15, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, r.11, r.12, r.13, r.14]);
    reset_seq(client, "guild_raid_events", "id").await;
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_guild_raid_signups(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_guild_raid_signups_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, i64, Option<i64>, String, String, String, String, String, String, bool, String, i64, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, event_id, user_id, display_name, character_name, class_name, spec_note, role, status, is_pug, sr_item, sr_item_id, note, updated_at FROM guild_raid_signups ORDER BY id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?,
                    r.get(7)?, r.get(8)?, r.get::<_, i64>(9)? != 0, r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?
                ))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO guild_raid_signups (id, event_id, user_id, display_name, character_name, class_name, spec_note, role, status, is_pug, sr_item, sr_item_id, note, updated_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 14, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, r.11, r.12, r.13]);
    reset_seq(client, "guild_raid_signups", "id").await;
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_raid_event_assignments(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_raid_event_assignments_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, i64, String, String, String, String, String, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, event_id, boss_name, slot_label, assigned_char, role_type, note, updated_by, updated_at FROM raid_event_assignments ORDER BY id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO raid_event_assignments (id, event_id, boss_name, slot_label, assigned_char, role_type, note, updated_by, updated_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 9, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8]);
    reset_seq(client, "raid_event_assignments", "id").await;
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_guild_recruitment_posts(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_guild_recruitment_posts_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, String, String, String, String, String, String, bool, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT guild_id, flavor, title, role_tags, raid_times, loot_system, description, is_open, updated_at FROM guild_recruitment_posts")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get::<_, i64>(7)? != 0, r.get(8)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO guild_recruitment_posts (guild_id, flavor, title, role_tags, raid_times, loot_system, description, is_open, updated_at) VALUES ",
        " ON CONFLICT (guild_id) DO NOTHING", 9, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8]);
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_guild_applications(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_guild_applications_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, i64, i64, String, String, String, String, String, String, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, guild_id, applicant_user_id, applicant_name, character_name, realm, flavor, spec_note, message, status, created_at FROM guild_applications ORDER BY id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO guild_applications (id, guild_id, applicant_user_id, applicant_name, character_name, realm, flavor, spec_note, message, status, created_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 11, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10]);
    reset_seq(client, "guild_applications", "id").await;
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_guild_loot_wishlist(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_guild_loot_wishlist_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, i64, String, String, i64, String, String, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT guild_id, user_id, member_name, character_name, item_id, item_name, boss_name, priority, updated_at FROM guild_loot_wishlist")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO guild_loot_wishlist (guild_id, user_id, member_name, character_name, item_id, item_name, boss_name, priority, updated_at) VALUES ",
        " ON CONFLICT (guild_id, user_id, item_name) DO NOTHING", 9, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8]);
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_guild_loot_awards(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_guild_loot_awards_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, i64, i64, String, String, String, String, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, guild_id, item_id, item_name, boss_name, awarded_to, note, awarded_by, awarded_at FROM guild_loot_awards ORDER BY id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO guild_loot_awards (id, guild_id, item_id, item_name, boss_name, awarded_to, note, awarded_by, awarded_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 9, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8]);
    reset_seq(client, "guild_loot_awards", "id").await;
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_guild_webhooks(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_guild_webhooks_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, String, bool, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT guild_id, discord_webhook_url, enabled, updated_at FROM guild_webhooks")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0, r.get(3)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO guild_webhooks (guild_id, discord_webhook_url, enabled, updated_at) VALUES ",
        " ON CONFLICT (guild_id) DO NOTHING", 4, |r| [r.0, r.1, r.2, r.3]);
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_guild_attendance(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_guild_attendance_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, i64, String, String, String, String, i32, String, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, guild_id, raid_date, player_name, status, source, boss_kills, note, updated_by, updated_at FROM guild_attendance ORDER BY id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get::<_, i64>(6)? as i32, r.get(7)?, r.get(8)?, r.get(9)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO guild_attendance (id, guild_id, raid_date, player_name, status, source, boss_kills, note, updated_by, updated_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 10, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9]);
    reset_seq(client, "guild_attendance", "id").await;
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_guild_lfg_posts(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_guild_lfg_posts_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, i64, String, String, String, String, String, String, String, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, user_id, flavor, realm, character_name, class_name, spec_name, role, availability, note, updated_at FROM guild_lfg_posts ORDER BY id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO guild_lfg_posts (id, user_id, flavor, realm, character_name, class_name, spec_name, role, availability, note, updated_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 11, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10]);
    reset_seq(client, "guild_lfg_posts", "id").await;
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_log_reports(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_log_reports_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(String, String, String, String, String, Option<i64>, String, i64, i64, i32, i32, i32, bool, i64, Vec<u8>, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT code, title, zone_name, flavor, realm, author_user_id, author_name, started_at, duration_ms, boss_kills, wipes, player_count, has_raw_log, raw_gz_bytes, overview_gz, created_at FROM log_reports")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?,
                    r.get(7)?, r.get(8)?, r.get::<_, i64>(9)? as i32, r.get::<_, i64>(10)? as i32,
                    r.get::<_, i64>(11)? as i32, r.get::<_, i64>(12)? != 0, r.get(13)?, r.get(14)?, r.get(15)?
                ))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO log_reports (code, title, zone_name, flavor, realm, author_user_id, author_name, started_at, duration_ms, boss_kills, wipes, player_count, has_raw_log, raw_gz_bytes, overview_gz, created_at) VALUES ",
        " ON CONFLICT (code) DO NOTHING", 16, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, r.11, r.12, r.13, r.14, r.15]);
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_log_fights(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_log_fights_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(String, i32, i32, String, bool, bool, i64, i32, f64, f64, i32)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT report_code, fight_id, encounter_id, boss_name, is_boss, kill, duration_ms, raid_size, raid_dps, raid_hps, deaths FROM log_fights")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((
                    r.get(0)?, r.get::<_, i64>(1)? as i32, r.get::<_, i64>(2)? as i32, r.get(3)?,
                    r.get::<_, i64>(4)? != 0, r.get::<_, i64>(5)? != 0, r.get(6)?,
                    r.get::<_, i64>(7)? as i32, r.get(8)?, r.get(9)?, r.get::<_, i64>(10)? as i32
                ))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO log_fights (report_code, fight_id, encounter_id, boss_name, is_boss, kill, duration_ms, raid_size, raid_dps, raid_hps, deaths) VALUES ",
        " ON CONFLICT (report_code, fight_id) DO NOTHING", 11, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10]);
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_log_rankings(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_log_rankings_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, String, String, String, i32, String, String, String, String, String, String, f64, f64, i64, i32, String, i32, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, flavor, realm, zone_name, encounter_id, boss_name, char_name, char_lower, class_name, spec_name, role, dps, hps, duration_ms, deaths, report_code, fight_id, recorded_at FROM log_rankings ORDER BY id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)? as i32, r.get(5)?,
                    r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?,
                    r.get(13)?, r.get::<_, i64>(14)? as i32, r.get(15)?, r.get::<_, i64>(16)? as i32, r.get(17)?
                ))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO log_rankings (id, flavor, realm, zone_name, encounter_id, boss_name, char_name, char_lower, class_name, spec_name, role, dps, hps, duration_ms, deaths, report_code, fight_id, recorded_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 18, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, r.11, r.12, r.13, r.14, r.15, r.16, r.17]);
    reset_seq(client, "log_rankings", "id").await;
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_addon_index(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_addon_index_v1";
    if is_completed(client, JOB).await { return; }
    let mut offset = 0i64;
    loop {
        let st = Arc::clone(state);
        let rows: Vec<(i64, String, String, String, String, String, String, String, String, i64, Option<String>, Option<String>, Option<String>, Option<i64>, Option<String>, String, String, i64)> = tokio::task::spawn_blocking(move || {
            st.db_readers.with_conn_blocking(&st.db, |c| {
                c.prepare_cached("SELECT mod_id, provider, external_id, slug, name, author, summary, categories_json, flavors_json, download_count, thumbnail_url, website_url, latest_version, latest_file_id, last_updated, embedding_json, content_hash, mirrored_at FROM addon_index ORDER BY mod_id LIMIT ?1 OFFSET ?2")
                    .ok().and_then(|mut s| s.query_map(rusqlite::params![CHUNK as i64, offset], |r| Ok((
                        r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?,
                        r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?,
                        r.get(13)?, r.get(14)?, r.get(15)?, r.get(16)?, r.get(17)?
                    ))).ok().map(|it| it.flatten().collect()))
                    .unwrap_or_default()
            })
        }).await.unwrap_or_default();
        if rows.is_empty() { break; }
        let mut sql = String::from(
            "INSERT INTO addon_index (mod_id, provider, external_id, slug, name, author, summary, categories, flavors, download_count, thumbnail_url, website_url, latest_version, latest_file_id, last_updated, embedding, content_hash, mirrored_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> = Vec::with_capacity(rows.len() * 18);
        for (i, r) in rows.iter().enumerate() {
            if i > 0 { sql.push(','); }
            let b = i * 18;
            sql.push_str(&format!(
                "(${},${},${},${},${},${},${},${}::text::jsonb,${}::text::jsonb,${},${},${},${},${},${},${}::text::jsonb,${},${})",
                b+1,b+2,b+3,b+4,b+5,b+6,b+7,b+8,b+9,b+10,b+11,b+12,b+13,b+14,b+15,b+16,b+17,b+18
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1,&r.2,&r.3,&r.4,&r.5,&r.6,&r.7,&r.8,&r.9,&r.10,&r.11,&r.12,&r.13,&r.14,&r.15,&r.16,&r.17
            ]);
        }
        sql.push_str(" ON CONFLICT (mod_id) DO NOTHING");
        if let Err(e) = client.execute(&sql, &params).await {
            let msg = fmt_pg_err(&e);
            eprintln!("[pg] WARN {JOB}: {msg}");
            mark_paused(client, JOB, offset, &msg).await;
            return;
        }
        offset += rows.len() as i64;
    }
    mark_completed(client, JOB, offset).await;
    eprintln!("[pg] backfill {JOB} completed ({offset} rows)");
}

async fn backfill_addon_files(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_addon_files_v1";
    if is_completed(client, JOB).await { return; }
    let mut offset = 0i64;
    loop {
        let st = Arc::clone(state);
        let rows: Vec<(i64, i64, String, String, String, i32, String, String, i64, i64, String, String, i64)> = tokio::task::spawn_blocking(move || {
            st.db_readers.with_conn_blocking(&st.db, |c| {
                c.prepare_cached("SELECT file_id, mod_id, display_name, file_name, game_versions_json, release_type, file_date, sha256, byte_size, raw_size, blob_rel_path, fingerprints_json, mirrored_at FROM addon_files ORDER BY file_id LIMIT ?1 OFFSET ?2")
                    .ok().and_then(|mut s| s.query_map(rusqlite::params![CHUNK as i64, offset], |r| Ok((
                        r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                        r.get::<_, i64>(5)? as i32, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?
                    ))).ok().map(|it| it.flatten().collect()))
                    .unwrap_or_default()
            })
        }).await.unwrap_or_default();
        if rows.is_empty() { break; }
        let mut sql = String::from(
            "INSERT INTO addon_files (file_id, mod_id, display_name, file_name, game_versions, release_type, file_date, sha256, byte_size, raw_size, blob_rel_path, fingerprints, mirrored_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> = Vec::with_capacity(rows.len() * 13);
        for (i, r) in rows.iter().enumerate() {
            if i > 0 { sql.push(','); }
            let b = i * 13;
            sql.push_str(&format!(
                "(${},${},${},${},${}::text::jsonb,${},${},${},${},${},${},${}::text::jsonb,${})",
                b+1,b+2,b+3,b+4,b+5,b+6,b+7,b+8,b+9,b+10,b+11,b+12,b+13
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1,&r.2,&r.3,&r.4,&r.5,&r.6,&r.7,&r.8,&r.9,&r.10,&r.11,&r.12
            ]);
        }
        sql.push_str(" ON CONFLICT (file_id) DO NOTHING");
        if let Err(e) = client.execute(&sql, &params).await {
            let msg = fmt_pg_err(&e);
            eprintln!("[pg] WARN {JOB}: {msg}");
            mark_paused(client, JOB, offset, &msg).await;
            return;
        }
        offset += rows.len() as i64;
    }
    mark_completed(client, JOB, offset).await;
    eprintln!("[pg] backfill {JOB} completed ({offset} rows)");
}

async fn backfill_news_posts(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_news_posts_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, String, String, i32, String, String, i64, i32, String, String, String, String, String, String, String, i32, bool, i64, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT post_id, slug, flavor, category_id, category_label, badge, topic_id, post_number, title, excerpt, body_html, author_name, author_role, author_avatar, source_url, reply_count, is_pinned, published_at, fetched_at FROM news_posts ORDER BY post_id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? as i32, r.get(4)?, r.get(5)?,
                    r.get(6)?, r.get::<_, i64>(7)? as i32, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?,
                    r.get(12)?, r.get(13)?, r.get(14)?, r.get::<_, i64>(15)? as i32,
                    r.get::<_, i64>(16)? != 0, r.get(17)?, r.get(18)?
                ))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO news_posts (post_id, slug, flavor, category_id, category_label, badge, topic_id, post_number, title, excerpt, body_html, author_name, author_role, author_avatar, source_url, reply_count, is_pinned, published_at, fetched_at) VALUES ",
        " ON CONFLICT (post_id) DO NOTHING", 19, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, r.11, r.12, r.13, r.14, r.15, r.16, r.17, r.18]);
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_community_guides(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_community_guides_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, String, String, i64, String, String, String, String, String, String, String, Option<i64>, String, String, i64, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, slug, flavor, author_user_id, author_name, title, category, class_tag, summary, body_md, visibility, guild_id, review_status, review_note, created_at, updated_at FROM community_guides ORDER BY id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?,
                    r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?
                ))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO community_guides (id, slug, flavor, author_user_id, author_name, title, category, class_tag, summary, body_md, visibility, guild_id, review_status, review_note, created_at, updated_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 16, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, r.11, r.12, r.13, r.14, r.15]);
    reset_seq(client, "community_guides", "id").await;
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_community_guide_backlinks(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_community_guide_backlinks_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT guide_id, kind, entity_id FROM community_guide_backlinks")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO community_guide_backlinks (guide_id, kind, entity_id) VALUES ",
        " ON CONFLICT (guide_id, kind, entity_id) DO NOTHING", 3, |r| [r.0, r.1, r.2]);
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_ui_strings(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_ui_strings_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(i64, i64, String, String, String, String, String, String, String, String, String, Option<i64>, i64, i64, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, author_user_id, author_name, flavor, class_name, spec_name, kind, title, version, body_text, visibility, group_id, downloads, created_at, updated_at FROM ui_strings ORDER BY id")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?,
                    r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?
                ))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO ui_strings (id, author_user_id, author_name, flavor, class_name, spec_name, kind, title, version, body_text, visibility, group_id, downloads, created_at, updated_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 15, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, r.11, r.12, r.13, r.14]);
    reset_seq(client, "ui_strings", "id").await;
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}

async fn backfill_cloud_wtf_backups(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "domain_cloud_wtf_backups_v1";
    if is_completed(client, JOB).await { return; }
    let st = Arc::clone(state);
    let rows: Vec<(String, i64, String, String, String, String, String, i64, String, String, String, String, String, String, i64, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, owner_user_id, flavor, flavor_dir, client_name, label, sha256, size_bytes, file_rel_path, machine_name, machine_os, machine_arch, machine_id, app_version, original_ts, uploaded_at FROM cloud_wtf_backups")
                .ok().and_then(|mut s| s.query_map([], |r| Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?,
                    r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?
                ))).ok().map(|it| it.flatten().collect()))
                .unwrap_or_default()
        })
    }).await.unwrap_or_default();
    let n = simple_insert_chunks!(client, JOB, rows,
        "INSERT INTO cloud_wtf_backups (id, owner_user_id, flavor, flavor_dir, client_name, label, sha256, size_bytes, file_rel_path, machine_name, machine_os, machine_arch, machine_id, app_version, original_ts, uploaded_at) VALUES ",
        " ON CONFLICT (id) DO NOTHING", 16, |r| [r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, r.11, r.12, r.13, r.14, r.15]);
    mark_completed(client, JOB, n).await;
    eprintln!("[pg] backfill {JOB} completed ({n} rows)");
}
