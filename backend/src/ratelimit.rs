use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Small in-memory fixed-window limiter (per key). Good enough for a single instance;
/// swap for Redis when running several replicas.
pub struct Limiter {
    max: u32,
    window: Duration,
    hits: Mutex<HashMap<String, (u32, Instant)>>,
}

impl Limiter {
    pub fn new(max: u32, window: Duration) -> Self {
        Self { max, window, hits: Mutex::new(HashMap::new()) }
    }

    /// True if the key is currently blocked.
    pub fn is_blocked(&self, key: &str) -> bool {
        let hits = self.hits.lock().unwrap();
        matches!(hits.get(key), Some((n, start)) if *n >= self.max && start.elapsed() < self.window)
    }

    pub fn hit(&self, key: &str) {
        let mut hits = self.hits.lock().unwrap();
        if hits.len() > 100_000 {
            let window = self.window;
            hits.retain(|_, (_, start)| start.elapsed() < window);
        }
        let entry = hits.entry(key.to_string()).or_insert((0, Instant::now()));
        if entry.1.elapsed() >= self.window {
            *entry = (0, Instant::now());
        }
        entry.0 += 1;
    }

    pub fn reset(&self, key: &str) {
        self.hits.lock().unwrap().remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_max() {
        let l = Limiter::new(2, Duration::from_secs(60));
        assert!(!l.is_blocked("a"));
        l.hit("a");
        l.hit("a");
        assert!(l.is_blocked("a"));
        assert!(!l.is_blocked("b"));
        l.reset("a");
        assert!(!l.is_blocked("a"));
    }
}
