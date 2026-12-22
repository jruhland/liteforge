//! Bounded in-memory TTL cache for hot API payloads and rendered PNG cards.
//!
//! Designed for small single-VM deployments (e.g. 512 MB RAM): enforces a strict
//! `max_entries` cap, evicts expired entries first, and clears oldest entries when
//! saturated so memory usage stays strictly bounded.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct TtlCache<V: Clone> {
    max_entries: usize,
    ttl: Duration,
    inner: Mutex<HashMap<String, (Instant, V)>>,
}

impl<V: Clone> TtlCache<V> {
    pub fn new(max_entries: usize, ttl: Duration) -> Self {
        Self {
            max_entries: max_entries.max(1),
            ttl,
            inner: Mutex::new(HashMap::new()),
        }
    }

    pub fn get(&self, key: &str) -> Option<V> {
        let guard = self.inner.lock().ok()?;
        let (at, val) = guard.get(key)?;
        if at.elapsed() < self.ttl {
            Some(val.clone())
        } else {
            None
        }
    }

    pub fn insert(&self, key: String, val: V) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        if guard.len() >= self.max_entries && !guard.contains_key(&key) {
            let ttl = self.ttl;
            guard.retain(|_, (at, _)| at.elapsed() < ttl);
            if guard.len() >= self.max_entries {
                if let Some(oldest_key) = guard
                    .iter()
                    .min_by_key(|(_, (at, _))| *at)
                    .map(|(k, _)| k.clone())
                {
                    guard.remove(&oldest_key);
                }
            }
        }
        guard.insert(key, (Instant::now(), val));
    }

    pub fn remove(&self, key: &str) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.remove(key);
        }
    }

    #[allow(dead_code)]
    pub fn clear(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.clear();
        }
    }
}
