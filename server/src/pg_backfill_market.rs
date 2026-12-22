//! Checkpointed SQLite -> Postgres backfill for `market.db` core tables (`V002`).
//!
//! Uses small 100-row chunks, zero `COUNT(*)` scans, and durable checkpoints in
//! `data_backfill_state` so each table runs once and resumes cleanly across restarts.

use std::sync::Arc;

use crate::pg::fmt_pg_err;
use crate::AppState;

const CHUNK: i64 = 100;

pub(crate) async fn is_completed(client: &tokio_postgres::Client, job: &str) -> bool {
    client
        .query_opt(
            "SELECT status FROM data_backfill_state WHERE job_name = $1",
            &[&job],
        )
        .await
        .ok()
        .flatten()
        .map(|r| r.get::<_, String>(0) == "completed")
        .unwrap_or(false)
}

pub(crate) async fn mark_completed(client: &tokio_postgres::Client, job: &str, rows: i64) {
    let _ = client
        .execute(
            "INSERT INTO data_backfill_state (job_name, status, rows_processed, last_error, updated_at)
             VALUES ($1, 'completed', $2, NULL, NOW())
             ON CONFLICT (job_name) DO UPDATE
             SET status = 'completed', rows_processed = EXCLUDED.rows_processed,
                 last_error = NULL, updated_at = NOW()",
            &[&job, &rows],
        )
        .await;
}

pub(crate) async fn mark_paused(client: &tokio_postgres::Client, job: &str, rows: i64, err: &str) {
    let _ = client
        .execute(
            "INSERT INTO data_backfill_state (job_name, status, rows_processed, last_error, updated_at)
             VALUES ($1, 'paused', $2, $3, NOW())
             ON CONFLICT (job_name) DO UPDATE
             SET status = 'paused', rows_processed = EXCLUDED.rows_processed,
                 last_error = EXCLUDED.last_error, updated_at = NOW()",
            &[&job, &rows, &err],
        )
        .await;
}

/// Runs all core `V002` `market.db` backfills once and skips any already completed.
pub async fn run_market_core_backfills(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    let _ = client.execute("SET lock_timeout = '5s'", &[]).await;
    let _ = client.execute("SET statement_timeout = '30s'", &[]).await;

    backfill_users(state, client).await;
    backfill_sessions(state, client).await;
    backfill_guilds(state, client).await;
    backfill_guild_members(state, client).await;
    backfill_armory_characters(state, client).await;
    backfill_uploads_log(state, client).await;
    backfill_candles(state, client).await;

    let _ = client.execute("RESET statement_timeout", &[]).await;
    let _ = client.execute("RESET lock_timeout", &[]).await;
}

async fn backfill_users(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "market_users_v1";
    if is_completed(client, JOB).await {
        return;
    }
    let st = Arc::clone(state);
    let rows: Vec<(i64, String, String, i64, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT id, bnet_sub, battletag, created_at, last_login_at FROM users ORDER BY id")
                .ok()
                .and_then(|mut s| {
                    s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
                        .ok()
                        .map(|it| it.flatten().collect())
                })
                .unwrap_or_default()
        })
    })
    .await
    .unwrap_or_default();

    let mut count = 0i64;
    for chunk in rows.chunks(CHUNK as usize) {
        let mut sql = String::from(
            "INSERT INTO users (id, bnet_sub, battletag, created_at, last_login_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(chunk.len() * 5);
        for (i, r) in chunk.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 5;
            sql.push_str(&format!("(${},${},${},${},${})", b + 1, b + 2, b + 3, b + 4, b + 5));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3, &r.4,
            ]);
        }
        sql.push_str(" ON CONFLICT (id) DO NOTHING");
        if let Err(e) = client.execute(&sql, &params).await {
            let msg = fmt_pg_err(&e);
            eprintln!("[pg] WARN {JOB}: {msg}");
            mark_paused(client, JOB, count, &msg).await;
            return;
        }
        count += chunk.len() as i64;
    }
    let _ = client
        .execute(
            "SELECT setval(pg_get_serial_sequence('users', 'id'), COALESCE((SELECT MAX(id) FROM users), 1), true)",
            &[],
        )
        .await;
    mark_completed(client, JOB, count).await;
    eprintln!("[pg] backfill {JOB} completed ({count} rows)");
}

async fn backfill_sessions(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "market_sessions_v1";
    if is_completed(client, JOB).await {
        return;
    }
    let st = Arc::clone(state);
    let rows: Vec<(String, i64, i64, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT token_hash, user_id, created_at, expires_at FROM sessions")
                .ok()
                .and_then(|mut s| {
                    s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                        .ok()
                        .map(|it| it.flatten().collect())
                })
                .unwrap_or_default()
        })
    })
    .await
    .unwrap_or_default();

    let mut count = 0i64;
    for chunk in rows.chunks(CHUNK as usize) {
        let mut sql = String::from(
            "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(chunk.len() * 4);
        for (i, r) in chunk.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 4;
            sql.push_str(&format!("(${},${},${},${})", b + 1, b + 2, b + 3, b + 4));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3,
            ]);
        }
        sql.push_str(" ON CONFLICT (token_hash) DO NOTHING");
        if let Err(e) = client.execute(&sql, &params).await {
            let msg = fmt_pg_err(&e);
            eprintln!("[pg] WARN {JOB}: {msg}");
            mark_paused(client, JOB, count, &msg).await;
            return;
        }
        count += chunk.len() as i64;
    }
    mark_completed(client, JOB, count).await;
    eprintln!("[pg] backfill {JOB} completed ({count} rows)");
}

async fn backfill_guilds(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "market_guilds_v1";
    if is_completed(client, JOB).await {
        return;
    }
    let st = Arc::clone(state);
    let rows: Vec<(i64, String, String, String, String, String, String, i64, String, i64)> =
        tokio::task::spawn_blocking(move || {
            st.db_readers.with_conn_blocking(&st.db, |c| {
                c.prepare_cached(
                    "SELECT id, name, slug, realm, ruleset, flavor, faction, owner_user_id, invite_code, created_at FROM guilds ORDER BY id",
                )
                .ok()
                .and_then(|mut s| {
                    s.query_map([], |r| {
                        Ok((
                            r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                            r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
                        ))
                    })
                    .ok()
                    .map(|it| it.flatten().collect())
                })
                .unwrap_or_default()
            })
        })
        .await
        .unwrap_or_default();

    let mut count = 0i64;
    for chunk in rows.chunks(CHUNK as usize) {
        let mut sql = String::from(
            "INSERT INTO guilds (id, name, slug, realm, ruleset, flavor, faction, owner_user_id, invite_code, created_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(chunk.len() * 10);
        for (i, r) in chunk.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 10;
            sql.push_str(&format!(
                "(${},${},${},${},${},${},${},${},${},${})",
                b + 1, b + 2, b + 3, b + 4, b + 5, b + 6, b + 7, b + 8, b + 9, b + 10
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3, &r.4, &r.5, &r.6, &r.7, &r.8, &r.9,
            ]);
        }
        sql.push_str(" ON CONFLICT (id) DO NOTHING");
        if let Err(e) = client.execute(&sql, &params).await {
            let msg = fmt_pg_err(&e);
            eprintln!("[pg] WARN {JOB}: {msg}");
            mark_paused(client, JOB, count, &msg).await;
            return;
        }
        count += chunk.len() as i64;
    }
    let _ = client
        .execute(
            "SELECT setval(pg_get_serial_sequence('guilds', 'id'), COALESCE((SELECT MAX(id) FROM guilds), 1), true)",
            &[],
        )
        .await;
    mark_completed(client, JOB, count).await;
    eprintln!("[pg] backfill {JOB} completed ({count} rows)");
}

async fn backfill_guild_members(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "market_guild_members_v1";
    if is_completed(client, JOB).await {
        return;
    }
    let st = Arc::clone(state);
    let rows: Vec<(i64, i64, String, i64)> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached("SELECT guild_id, user_id, role, joined_at FROM guild_members")
                .ok()
                .and_then(|mut s| {
                    s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                        .ok()
                        .map(|it| it.flatten().collect())
                })
                .unwrap_or_default()
        })
    })
    .await
    .unwrap_or_default();

    let mut count = 0i64;
    for chunk in rows.chunks(CHUNK as usize) {
        let mut sql = String::from(
            "INSERT INTO guild_members (guild_id, user_id, role, joined_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(chunk.len() * 4);
        for (i, r) in chunk.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 4;
            sql.push_str(&format!("(${},${},${},${})", b + 1, b + 2, b + 3, b + 4));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3,
            ]);
        }
        sql.push_str(" ON CONFLICT (guild_id, user_id) DO NOTHING");
        if let Err(e) = client.execute(&sql, &params).await {
            let msg = fmt_pg_err(&e);
            eprintln!("[pg] WARN {JOB}: {msg}");
            mark_paused(client, JOB, count, &msg).await;
            return;
        }
        count += chunk.len() as i64;
    }
    mark_completed(client, JOB, count).await;
    eprintln!("[pg] backfill {JOB} completed ({count} rows)");
}

async fn backfill_armory_characters(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "market_armory_characters_v1";
    if is_completed(client, JOB).await {
        return;
    }
    let st = Arc::clone(state);
    let rows: Vec<(
        i64, i64, String, String, String, String, String, String, i32,
        String, String, String, String, String, String, String, i32,
        String, String, String, String, String, String, String, i64,
    )> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |c| {
            c.prepare_cached(
                "SELECT id, owner_user_id, flavor, region, realm, realm_slug, name, name_lower, level,
                        race, class_name, faction, guild_name, title, spec_name, talent_summary, avg_item_level,
                        avatar_url, render_url, equipment_json, talents_json, stats_json, professions_json, source, synced_at
                 FROM armory_characters ORDER BY id",
            )
            .ok()
            .and_then(|mut s| {
                s.query_map([], |r| {
                    Ok((
                        r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?,
                        r.get::<_, i64>(8)? as i32,
                        r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?,
                        r.get::<_, i64>(16)? as i32,
                        r.get(17)?, r.get(18)?, r.get(19)?, r.get(20)?, r.get(21)?, r.get(22)?, r.get(23)?, r.get(24)?,
                    ))
                })
                .ok()
                .map(|it| it.flatten().collect())
            })
            .unwrap_or_default()
        })
    })
    .await
    .unwrap_or_default();

    let mut count = 0i64;
    for chunk in rows.chunks(CHUNK as usize) {
        let mut sql = String::from(
            "INSERT INTO armory_characters (
                id, owner_user_id, flavor, region, realm, realm_slug, name, name_lower, level,
                race, class_name, faction, guild_name, title, spec_name, talent_summary, avg_item_level,
                avatar_url, render_url, equipment, talents, stats, professions, source, synced_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(chunk.len() * 25);
        for (i, r) in chunk.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 25;
            sql.push_str(&format!(
                "(${},${},${},${},${},${},${},${},${},${},${},${},${},${},${},${},${},${},${},${}::text::jsonb,${}::text::jsonb,${}::text::jsonb,${}::text::jsonb,${},${})",
                b+1,b+2,b+3,b+4,b+5,b+6,b+7,b+8,b+9,b+10,b+11,b+12,b+13,b+14,b+15,b+16,b+17,b+18,b+19,b+20,b+21,b+22,b+23,b+24,b+25
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3, &r.4, &r.5, &r.6, &r.7, &r.8, &r.9, &r.10, &r.11, &r.12,
                &r.13, &r.14, &r.15, &r.16, &r.17, &r.18, &r.19, &r.20, &r.21, &r.22, &r.23, &r.24,
            ]);
        }
        sql.push_str(" ON CONFLICT (id) DO NOTHING");
        if let Err(e) = client.execute(&sql, &params).await {
            let msg = fmt_pg_err(&e);
            eprintln!("[pg] WARN {JOB}: {msg}");
            mark_paused(client, JOB, count, &msg).await;
            return;
        }
        count += chunk.len() as i64;
    }
    let _ = client
        .execute(
            "SELECT setval(pg_get_serial_sequence('armory_characters', 'id'), COALESCE((SELECT MAX(id) FROM armory_characters), 1), true)",
            &[],
        )
        .await;
    mark_completed(client, JOB, count).await;
    eprintln!("[pg] backfill {JOB} completed ({count} rows)");
}

async fn backfill_uploads_log(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "market_uploads_log_v1";
    if is_completed(client, JOB).await {
        return;
    }
    let st = Arc::clone(state);
    let rows: Vec<(i64, String, String, String, String, String, i64, String, i64)> =
        tokio::task::spawn_blocking(move || {
            st.db_readers.with_conn_blocking(&st.db, |c| {
                c.prepare_cached(
                    "SELECT id, flavor, region, ruleset, realm, uploader, item_count, backup_file, uploaded_at FROM uploads_log ORDER BY id",
                )
                .ok()
                .and_then(|mut s| {
                    s.query_map([], |r| {
                        Ok((
                            r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                            r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?,
                        ))
                    })
                    .ok()
                    .map(|it| it.flatten().collect())
                })
                .unwrap_or_default()
            })
        })
        .await
        .unwrap_or_default();

    let mut count = 0i64;
    for chunk in rows.chunks(CHUNK as usize) {
        let mut sql = String::from(
            "INSERT INTO uploads_log (id, flavor, region, ruleset, realm, uploader, item_count, backup_file, uploaded_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(chunk.len() * 9);
        for (i, r) in chunk.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 9;
            sql.push_str(&format!(
                "(${},${},${},${},${},${},${},${},${})",
                b + 1, b + 2, b + 3, b + 4, b + 5, b + 6, b + 7, b + 8, b + 9
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3, &r.4, &r.5, &r.6, &r.7, &r.8,
            ]);
        }
        sql.push_str(" ON CONFLICT (id) DO NOTHING");
        if let Err(e) = client.execute(&sql, &params).await {
            let msg = fmt_pg_err(&e);
            eprintln!("[pg] WARN {JOB}: {msg}");
            mark_paused(client, JOB, count, &msg).await;
            return;
        }
        count += chunk.len() as i64;
    }
    let _ = client
        .execute(
            "SELECT setval(pg_get_serial_sequence('uploads_log', 'id'), COALESCE((SELECT MAX(id) FROM uploads_log), 1), true)",
            &[],
        )
        .await;
    mark_completed(client, JOB, count).await;
    eprintln!("[pg] backfill {JOB} completed ({count} rows)");
}

async fn backfill_candles(state: &Arc<AppState>, client: &tokio_postgres::Client) {
    const JOB: &str = "market_candles_v1";
    if is_completed(client, JOB).await {
        return;
    }
    let mut offset = 0i64;
    let mut loops = 0usize;
    loop {
        let st = Arc::clone(state);
        let rows: Vec<(
            String, String, String, String, i64, String,
            i64, i64, i64, i64, Option<i64>, i64, i64, i64,
        )> = tokio::task::spawn_blocking(move || {
            st.db_readers.with_conn_blocking(&st.db, |c| {
                c.prepare_cached(
                    "SELECT flavor, region, ruleset, realm, item_id, day,
                            open_copper, high_copper, low_copper, close_copper,
                            volume_qty, sample_count, first_seen_ts, last_seen_ts
                     FROM candles
                     ORDER BY flavor, region, ruleset, realm, item_id, day
                     LIMIT ?1 OFFSET ?2",
                )
                .ok()
                .and_then(|mut s| {
                    s.query_map(rusqlite::params![CHUNK, offset], |r| {
                        Ok((
                            r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?,
                            r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
                            r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?,
                        ))
                    })
                    .ok()
                    .map(|it| it.flatten().collect())
                })
                .unwrap_or_default()
            })
        })
        .await
        .unwrap_or_default();

        if rows.is_empty() {
            break;
        }
        let mut sql = String::from(
            "INSERT INTO candles (flavor, region, ruleset, realm, item_id, day, open_copper, high_copper, low_copper, close_copper, volume_qty, sample_count, first_seen_ts, last_seen_ts) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(rows.len() * 14);
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 14;
            sql.push_str(&format!(
                "(${},${},${},${},${},${},${},${},${},${},${},${},${},${})",
                b+1,b+2,b+3,b+4,b+5,b+6,b+7,b+8,b+9,b+10,b+11,b+12,b+13,b+14
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3, &r.4, &r.5, &r.6, &r.7, &r.8, &r.9, &r.10, &r.11, &r.12, &r.13,
            ]);
        }
        sql.push_str(" ON CONFLICT (flavor, region, ruleset, realm, item_id, day) DO NOTHING");
        if let Err(e) = client.execute(&sql, &params).await {
            let msg = fmt_pg_err(&e);
            eprintln!("[pg] WARN {JOB}: {msg}");
            mark_paused(client, JOB, offset, &msg).await;
            return;
        }
        offset += rows.len() as i64;
        loops += 1;
        if loops == 1 || loops % 100 == 0 {
            eprintln!("[pg] backfill {JOB}: processed={offset}");
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    mark_completed(client, JOB, offset).await;
    eprintln!("[pg] backfill {JOB} completed ({offset} rows)");
}
