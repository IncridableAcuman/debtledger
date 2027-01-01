use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::HeaderMap;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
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

    /// Count one request for `key`; false once the key has exceeded `max` in the current window.
    pub fn allow(&self, key: &str) -> bool {
        self.hit(key);
        !self.is_blocked_over(key)
    }

    fn is_blocked_over(&self, key: &str) -> bool {
        let hits = self.hits.lock().unwrap();
        matches!(hits.get(key), Some((n, start)) if *n > self.max && start.elapsed() < self.window)
    }

    pub fn reset(&self, key: &str) {
        self.hits.lock().unwrap().remove(key);
    }
}

/// Extractor for the caller's IP (see [`client_ip`]). `None` only when the server was started
/// without connect info (in-process tests); rate limits keyed by IP are then skipped.
pub struct ClientIp(pub Option<IpAddr>);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
        Ok(ClientIp(client_ip(&parts.headers, peer, state.config.trust_proxy)))
    }
}

impl ClientIp {
    /// Count this request against `limiter`; `Err(429)` when the IP is over its limit.
    pub fn check(&self, limiter: &Limiter) -> AppResult<()> {
        match self.0 {
            Some(ip) if !limiter.allow(&ip.to_string()) => {
                Err(AppError::TooManyRequests("Juda ko'p so'rov. Birozdan so'ng qayta urinib ko'ring".into()))
            }
            _ => Ok(()),
        }
    }
}

/// The caller's IP address. Behind a reverse proxy (`TRUST_PROXY=true`, e.g. Caddy) it is the
/// right-most `X-Forwarded-For` entry, i.e. the address the proxy itself saw; otherwise the TCP peer.
/// Never trust the left-most entries: clients can put anything there.
pub fn client_ip(headers: &HeaderMap, peer: Option<SocketAddr>, trust_proxy: bool) -> Option<IpAddr> {
    if trust_proxy {
        let forwarded = headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .filter_map(|s| s.trim().parse::<IpAddr>().ok())
            .next_back();
        if forwarded.is_some() {
            return forwarded;
        }
    }
    peer.map(|p| p.ip())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allow_counts_requests() {
        let l = Limiter::new(2, Duration::from_secs(60));
        assert!(l.allow("ip"));
        assert!(l.allow("ip"));
        assert!(!l.allow("ip"));
        assert!(l.allow("other"));
    }

    #[test]
    fn client_ip_uses_rightmost_forwarded_only_behind_proxy() {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", "6.6.6.6, 203.0.113.7".parse().unwrap());
        let peer: SocketAddr = "10.0.0.2:5000".parse().unwrap();
        assert_eq!(client_ip(&h, Some(peer), true), Some("203.0.113.7".parse().unwrap()));
        assert_eq!(client_ip(&h, Some(peer), false), Some("10.0.0.2".parse().unwrap()));
        assert_eq!(client_ip(&HeaderMap::new(), Some(peer), true), Some("10.0.0.2".parse().unwrap()));
        assert_eq!(client_ip(&HeaderMap::new(), None, false), None);
    }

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
