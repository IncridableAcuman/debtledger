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
        let c = &state.config;
        let ip =
            client_ip(&parts.headers, peer, c.trust_proxy, c.trust_proxy_hops, c.client_ip_header.as_deref());
        if c.debug_client_ip {
            log_client_ip(&parts.headers, peer, ip);
        }
        Ok(ClientIp(ip))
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

/// The caller's IP address.
///
/// Behind a reverse proxy (`TRUST_PROXY=true`):
/// 1. `CLIENT_IP_HEADER` (e.g. `true-client-ip`) when set: used only if it occurs exactly once and
///    holds exactly one IP. A duplicated or comma-separated value means something upstream did not
///    overwrite it (or a client smuggled a second copy), so it is ignored.
///    Trusting this header at all is only safe when the edge overwrites it on every request; that
///    is a property of the hosting platform and must be verified live (docs/DEPLOY_RENDER.md).
/// 2. Otherwise `X-Forwarded-For`, counting `hops` trusted proxies from the right (Caddy: 1). If the
///    chain is shorter than `hops`, every entry may be client-written, so the TCP peer is used.
///    The left-most entries are never trusted: clients can put anything there.
///
/// Without a proxy it is always the TCP peer.
pub fn client_ip(
    headers: &HeaderMap,
    peer: Option<SocketAddr>,
    trust_proxy: bool,
    hops: u32,
    ip_header: Option<&str>,
) -> Option<IpAddr> {
    if trust_proxy {
        if let Some(ip) = ip_header.and_then(|name| single_ip_header(headers, name)) {
            return Some(ip);
        }
        let chain: Vec<IpAddr> = headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .filter_map(|s| s.trim().parse::<IpAddr>().ok())
            .collect();
        if !chain.is_empty() {
            let hops = hops.max(1) as usize;
            return match chain.len().checked_sub(hops) {
                Some(i) => Some(chain[i]),
                None => peer.map(|p| p.ip()),
            };
        }
    }
    peer.map(|p| p.ip())
}

/// The header's IP if it occurs exactly once and contains a single address.
fn single_ip_header(headers: &HeaderMap, name: &str) -> Option<IpAddr> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?;
    if values.next().is_some() {
        return None;
    }
    let value = value.to_str().ok()?.trim();
    if value.contains(',') {
        return None;
    }
    value.parse().ok()
}

/// `DEBUG_CLIENT_IP=true`: log the raw proxy headers next to the resolved IP, to verify on the live
/// platform which header the edge overwrites (see docs/DEPLOY_RENDER.md). Keep it off otherwise:
/// it writes client IPs to the logs.
fn log_client_ip(headers: &HeaderMap, peer: Option<SocketAddr>, resolved: Option<IpAddr>) {
    let all =
        |name: &str| -> Vec<&str> { headers.get_all(name).iter().filter_map(|v| v.to_str().ok()).collect() };
    tracing::info!(
        ?peer,
        ?resolved,
        x_forwarded_for = ?all("x-forwarded-for"),
        true_client_ip = ?all("true-client-ip"),
        cf_connecting_ip = ?all("cf-connecting-ip"),
        x_real_ip = ?all("x-real-ip"),
        "client ip debug"
    );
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
        assert_eq!(client_ip(&h, Some(peer), true, 1, None), Some("203.0.113.7".parse().unwrap()));
        assert_eq!(client_ip(&h, Some(peer), false, 1, None), Some("10.0.0.2".parse().unwrap()));
        assert_eq!(
            client_ip(&HeaderMap::new(), Some(peer), true, 1, None),
            Some("10.0.0.2".parse().unwrap())
        );
        assert_eq!(client_ip(&HeaderMap::new(), None, false, 1, None), None);
    }

    #[test]
    fn client_ip_hops_and_edge_header() {
        let peer: SocketAddr = "10.0.0.2:5000".parse().unwrap();
        let mut h = HeaderMap::new();
        // client forged "6.6.6.6"; edge appended the real client, then an inner proxy appended itself
        h.insert("x-forwarded-for", "6.6.6.6, 203.0.113.7, 172.70.1.1".parse().unwrap());
        assert_eq!(client_ip(&h, Some(peer), true, 2, None), Some("203.0.113.7".parse().unwrap()));
        // more hops than entries: every entry may be forged, so the TCP peer is used
        assert_eq!(client_ip(&h, Some(peer), true, 9, None), Some("10.0.0.2".parse().unwrap()));
        // edge header wins when present, ignored without TRUST_PROXY
        h.insert("true-client-ip", "198.51.100.4".parse().unwrap());
        assert_eq!(
            client_ip(&h, Some(peer), true, 2, Some("true-client-ip")),
            Some("198.51.100.4".parse().unwrap())
        );
        assert_eq!(
            client_ip(&h, Some(peer), false, 2, Some("true-client-ip")),
            Some("10.0.0.2".parse().unwrap())
        );
        // unparsable edge header falls back to X-Forwarded-For
        h.insert("true-client-ip", "garbage".parse().unwrap());
        assert_eq!(
            client_ip(&h, Some(peer), true, 2, Some("true-client-ip")),
            Some("203.0.113.7".parse().unwrap())
        );
    }

    #[test]
    fn edge_header_spoofing_is_rejected() {
        let peer: SocketAddr = "10.0.0.2:5000".parse().unwrap();
        let tci = Some("true-client-ip");
        let mut base = HeaderMap::new();
        base.insert("x-forwarded-for", "198.51.100.1, 203.0.113.7, 172.70.1.1".parse().unwrap());
        let xff_client: IpAddr = "203.0.113.7".parse().unwrap();

        // Client smuggles a second copy next to the edge's value: ambiguous, ignored.
        let mut h = base.clone();
        h.append("true-client-ip", "198.51.100.1".parse().unwrap());
        h.append("true-client-ip", "203.0.113.7".parse().unwrap());
        assert_eq!(client_ip(&h, Some(peer), true, 2, tci), Some(xff_client));

        // Comma-joined values (an upstream appended instead of overwriting): ignored.
        let mut h = base.clone();
        h.insert("true-client-ip", "198.51.100.1, 203.0.113.7".parse().unwrap());
        assert_eq!(client_ip(&h, Some(peer), true, 2, tci), Some(xff_client));

        // Empty / non-IP values: ignored.
        for bad in ["", "unknown", "198.51.100.1:443", "::ffff:zzz"] {
            let mut h = base.clone();
            h.insert("true-client-ip", bad.parse().unwrap());
            assert_eq!(client_ip(&h, Some(peer), true, 2, tci), Some(xff_client), "value {bad:?}");
        }

        // Headers the app was not told to trust are never used, whatever their value.
        let mut h = base.clone();
        h.insert("cf-connecting-ip", "198.51.100.1".parse().unwrap());
        h.insert("x-real-ip", "198.51.100.1".parse().unwrap());
        h.insert("true-client-ip", "198.51.100.1".parse().unwrap());
        assert_eq!(client_ip(&h, Some(peer), true, 2, None), Some(xff_client));
        assert_eq!(client_ip(&h, Some(peer), false, 2, tci), Some("10.0.0.2".parse().unwrap()));

        // A forged X-Forwarded-For sent as a separate header instance still only prepends entries.
        let mut h = HeaderMap::new();
        h.append("x-forwarded-for", "198.51.100.1".parse().unwrap());
        h.append("x-forwarded-for", "203.0.113.7, 172.70.1.1".parse().unwrap());
        assert_eq!(client_ip(&h, Some(peer), true, 2, None), Some(xff_client));

        // IPv6 client in the edge header is accepted as-is.
        let mut h = base.clone();
        h.insert("true-client-ip", "2001:db8::7".parse().unwrap());
        assert_eq!(client_ip(&h, Some(peer), true, 2, tci), Some("2001:db8::7".parse().unwrap()));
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
