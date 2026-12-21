//! Lightweight read-only SQLite WAL connection pool.
//!
//! SQLite in WAL mode allows unlimited concurrent readers alongside a single writer,
//! without blocking on the writer mutex. Keeping a small pool of read-only connections
//! and running queries inside `tokio::task::spawn_blocking` prevents:
//!   1. Reads queuing behind slow writes or background workers on `Mutex<Connection>`.
//!   2. Synchronous SQLite I/O stalling Tokio async worker threads.

use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};

struct PoolInner {
    idle: Mutex<Vec<Connection>>,
    avail: Condvar,
}

#[derive(Clone)]
pub struct SqliteReadPool {
    inner: Option<Arc<PoolInner>>,
}

impl SqliteReadPool {
    /// Opens `pool_size` read-only WAL connections to `path`.
    /// If opening fails (e.g., transient file path in tests), falls back to `empty()`.
    pub fn open(path: &Path, pool_size: usize, cache_kb: i64) -> Self {
        let mut conns = Vec::with_capacity(pool_size);
        for _ in 0..pool_size {
            match open_read_only(path, cache_kb) {
                Ok(c) => conns.push(c),
                Err(e) => {
                    eprintln!(
                        "[db_pool] WARN: failed to open read-only connection to {}: {}",
                        path.display(),
                        e
                    );
                    break;
                }
            }
        }
        if conns.is_empty() {
            return Self::empty();
        }
        Self {
            inner: Some(Arc::new(PoolInner {
                idle: Mutex::new(conns),
                avail: Condvar::new(),
            })),
        }
    }

    /// Empty fallback pool (used by unit tests with in-memory SQLite connections).
    pub fn empty() -> Self {
        Self { inner: None }
    }

    /// Runs `f` on a Tokio blocking thread using a pooled read-only connection if available,
    /// or falling back to locking `fallback_writer`.
    #[allow(dead_code)]
    pub async fn read<F, R>(&self, fallback_writer: &Mutex<Connection>, f: F) -> R
    where
        F: FnOnce(&Connection) -> R + Send + 'static,
        R: Send + 'static,
    {
        if let Some(inner) = self.inner.clone() {
            return tokio::task::spawn_blocking(move || {
                let conn = checkout(&inner);
                let res = f(&conn);
                checkin(&inner, conn);
                res
            })
            .await
            .expect("sqlite read task panicked");
        }
        // Fallback for unit tests using in-memory DBs (cannot be reopened read-only).
        let guard = fallback_writer.lock().expect("sqlite fallback mutex poisoned");
        f(&guard)
    }

    /// Runs `f` synchronously on a pooled read-only connection if available,
    /// otherwise locks `fallback_writer`.
    pub fn with_conn_blocking<F, R>(&self, fallback_writer: &Mutex<Connection>, f: F) -> R
    where
        F: FnOnce(&Connection) -> R,
    {
        if let Some(inner) = &self.inner {
            let conn = checkout(inner);
            let res = f(&conn);
            checkin(inner, conn);
            res
        } else {
            let guard = fallback_writer.lock().expect("sqlite fallback mutex poisoned");
            f(&guard)
        }
    }
}

fn open_read_only(path: &Path, cache_kb: i64) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags)?;
    let pragmas = format!(
        "PRAGMA query_only = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -{};
         PRAGMA mmap_size = 268435456;",
        cache_kb.max(1024)
    );
    conn.execute_batch(&pragmas)?;
    Ok(conn)
}

fn checkout(inner: &PoolInner) -> Connection {
    let mut guard = inner.idle.lock().expect("db_pool mutex poisoned");
    loop {
        if let Some(conn) = guard.pop() {
            return conn;
        }
        guard = inner.avail.wait(guard).expect("db_pool condvar poisoned");
    }
}

fn checkin(inner: &PoolInner, conn: Connection) {
    let mut guard = inner.idle.lock().expect("db_pool mutex poisoned");
    guard.push(conn);
    inner.avail.notify_one();
}
