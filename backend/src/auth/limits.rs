//! In-memory sliding-window rate limits for the auth endpoints.
//!
//! - New guests per IP (see `guest::create`).
//! - Login attempts per IP, and failed logins per account name, so nobody
//!   can guess passwords at speed.
//! - New accounts per IP (each one runs the slow password hash).
//! - Wrong "current password" answers per account (password, email and
//!   delete changes).

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use uuid::Uuid;

/// Sliding-window counter per key.
pub struct Limiter<K> {
    hits: Mutex<HashMap<K, VecDeque<Instant>>>,
}

impl<K> Default for Limiter<K> {
    fn default() -> Self {
        Self { hits: Mutex::new(HashMap::new()) }
    }
}

impl<K: Hash + Eq + Clone> Limiter<K> {
    /// Hits for `key` inside `window`, after dropping old ones.
    fn with_queue<R>(&self, key: &K, now: Instant, window: Duration, f: impl FnOnce(&mut VecDeque<Instant>) -> R) -> R {
        let mut hits = self.hits.lock().unwrap_or_else(|e| e.into_inner());
        // Forget keys that have been quiet for a whole window.
        hits.retain(|_, q| q.back().is_some_and(|t| now.duration_since(*t) < window));
        let q = hits.entry(key.clone()).or_default();
        while q.front().is_some_and(|t| now.duration_since(*t) >= window) {
            q.pop_front();
        }
        f(q)
    }

    /// Count one hit; false (and not counted) if `key` already had `limit`
    /// hits in `window`.
    pub fn allow(&self, key: K, now: Instant, limit: usize, window: Duration) -> bool {
        self.with_queue(&key, now, window, |q| {
            if q.len() >= limit {
                return false;
            }
            q.push_back(now);
            true
        })
    }

    /// True if `key` already had `limit` hits in `window` (counts nothing).
    pub fn blocked(&self, key: &K, now: Instant, limit: usize, window: Duration) -> bool {
        self.with_queue(key, now, window, |q| q.len() >= limit)
    }

    /// Count one hit for `key`.
    pub fn record(&self, key: K, now: Instant, window: Duration) {
        self.with_queue(&key, now, window, |q| q.push_back(now));
    }
}

/// Login attempts (right or wrong) one IP may make per window.
pub const LOGINS_PER_IP: usize = 30;
/// Wrong passwords one account name may get per window, from anywhere.
pub const FAILED_LOGINS_PER_NAME: usize = 10;
/// New accounts one IP may register per window.
pub const REGISTERS_PER_IP: usize = 10;
/// Wrong "current password" answers per account per window.
pub const PASSWORD_CHECKS_PER_USER: usize = 10;
/// The window all auth limits use.
pub const WINDOW: Duration = Duration::from_secs(15 * 60);

pub const TOO_MANY: &str = "too many attempts. Wait 15 minutes and try again.";

/// The auth limits held by the server.
#[derive(Default)]
pub struct AuthLimits {
    pub guests: Limiter<IpAddr>,
    pub login_ip: Limiter<IpAddr>,
    pub login_name: Limiter<String>,
    pub register_ip: Limiter<IpAddr>,
    pub password_checks: Limiter<Uuid>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allow_counts_up_to_the_limit_per_key_and_window() {
        let l = Limiter::<IpAddr>::default();
        let a: IpAddr = "203.0.113.1".parse().unwrap();
        let b: IpAddr = "203.0.113.2".parse().unwrap();
        let t0 = Instant::now();
        let hour = Duration::from_secs(3600);
        for _ in 0..3 {
            assert!(l.allow(a, t0, 3, hour));
        }
        assert!(!l.allow(a, t0, 3, hour));
        assert!(l.allow(b, t0, 3, hour), "other keys are not affected");
        assert!(l.allow(a, t0 + hour, 3, hour), "the window slides");
    }

    #[test]
    fn blocked_only_looks_and_record_counts() {
        let l = Limiter::<String>::default();
        let t0 = Instant::now();
        let key = "alice".to_string();
        assert!(!l.blocked(&key, t0, 2, WINDOW));
        l.record(key.clone(), t0, WINDOW);
        assert!(!l.blocked(&key, t0, 2, WINDOW), "looking doesn't count");
        l.record(key.clone(), t0, WINDOW);
        assert!(l.blocked(&key, t0, 2, WINDOW));
        assert!(!l.blocked(&key, t0 + WINDOW, 2, WINDOW), "old failures expire");
    }
}
