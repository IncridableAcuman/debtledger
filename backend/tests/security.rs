//! Security regression tests (M9-6): session invalidation, refresh-token reuse detection,
//! rate limiting, ledger immutability and response headers.
mod common;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Request, StatusCode};
use common::*;
use serde_json::json;
use std::net::SocketAddr;
use tower::ServiceExt;

async fn add_seller(app: &axum::Router, owner: &str) -> (String, String, String) {
    let phone = random_phone();
    let r = call(
        app,
        "POST",
        "/api/staff",
        Some(owner),
        Some(json!({ "full_name": "Sotuvchi", "phone": phone, "password": "sotuvchi123" })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let id = r.body["user_id"].as_str().unwrap().to_string();
    let r = call(
        app,
        "POST",
        "/api/auth/login",
        None,
        Some(json!({ "phone": phone, "password": "sotuvchi123" })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    (id, r.body["access_token"].as_str().unwrap().to_string(), r.set_cookie.unwrap())
}

#[tokio::test]
async fn deactivated_seller_is_locked_out_immediately() {
    let app = app().await;
    let (owner, _) = register(&app).await;
    let (seller_id, seller, seller_cookie) = add_seller(&app, &owner).await;
    assert_eq!(call(&app, "GET", "/api/dashboard", Some(&seller), None).await.status, StatusCode::OK);

    let r = call(&app, "DELETE", &format!("/api/staff/{seller_id}"), Some(&owner), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    // The still-unexpired access token no longer works, and neither does the refresh token.
    let r = call(&app, "GET", "/api/dashboard", Some(&seller), None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = call_with_cookie(&app, "POST", "/api/auth/refresh", None, None, Some(&seller_cookie)).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn suspended_shop_tokens_stop_working() {
    let (app, pool) = app_and_pool().await;
    let (owner, _) = register(&app).await;
    let me = call(&app, "GET", "/api/auth/me", Some(&owner), None).await;
    let shop_id = me.body["shop"]["id"].as_str().unwrap().to_string();
    sqlx::query("UPDATE shops SET is_active = FALSE WHERE id = $1::uuid")
        .bind(&shop_id)
        .execute(&pool)
        .await
        .unwrap();
    let r = call(&app, "GET", "/api/customers", Some(&owner), None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn refresh_token_reuse_revokes_all_sessions() {
    let (app, pool) = app_and_pool().await;
    let (_, cookie) = register(&app).await;
    let r = call_with_cookie(&app, "POST", "/api/auth/refresh", None, None, Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK);
    let current = r.set_cookie.unwrap();

    // Within the grace period a stale token is just refused; the live session survives.
    let r = call_with_cookie(&app, "POST", "/api/auth/refresh", None, None, Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = call_with_cookie(&app, "POST", "/api/auth/refresh", None, None, Some(&current)).await;
    assert_eq!(r.status, StatusCode::OK);
    let current = r.set_cookie.unwrap();

    // Later, presenting the old rotated token again = theft: every session is revoked.
    let old_hash = qarzdaftar::auth::sha256_hex(cookie.split_once('=').unwrap().1);
    sqlx::query("UPDATE refresh_tokens SET replaced_at = now() - INTERVAL '5 minutes' WHERE token_hash = $1")
        .bind(&old_hash)
        .execute(&pool)
        .await
        .unwrap();
    let r = call_with_cookie(&app, "POST", "/api/auth/refresh", None, None, Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = call_with_cookie(&app, "POST", "/api/auth/refresh", None, None, Some(&current)).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "live session must be revoked after reuse");

    let (n,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM audit_logs a JOIN refresh_tokens t ON t.user_id = a.user_id
         WHERE t.token_hash = $1 AND a.action = 'auth.refresh_token_reuse'",
    )
    .bind(&old_hash)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn password_change_revokes_sessions() {
    let app = app().await;
    let (token, cookie) = register(&app).await;
    let r = call(
        &app,
        "POST",
        "/api/shop/password",
        Some(&token),
        Some(json!({ "current_password": "parol1234", "new_password": "yangiparol99" })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let r = call_with_cookie(&app, "POST", "/api/auth/refresh", None, None, Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_is_limited_per_phone_with_429() {
    let app = app().await;
    let phone = random_phone();
    for _ in 0..10 {
        let r = call(
            &app,
            "POST",
            "/api/auth/login",
            None,
            Some(json!({ "phone": phone, "password": "xato-parol" })),
        )
        .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST);
    }
    let r = call(
        &app,
        "POST",
        "/api/auth/login",
        None,
        Some(json!({ "phone": phone, "password": "xato-parol" })),
    )
    .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.body["error"]["code"], "too_many_requests");
}

async fn call_from(
    app: &axum::Router,
    ip: &str,
    method: &str,
    path: &str,
    body: Option<serde_json::Value>,
) -> StatusCode {
    let mut req = Request::builder().method(method).uri(path);
    if body.is_some() {
        req = req.header(header::CONTENT_TYPE, "application/json");
    }
    let mut req = req.body(body.map(|b| Body::from(b.to_string())).unwrap_or_else(Body::empty)).unwrap();
    let addr: SocketAddr = format!("{ip}:40000").parse().unwrap();
    req.extensions_mut().insert(ConnectInfo(addr));
    app.clone().oneshot(req).await.unwrap().status()
}

#[tokio::test]
async fn public_statement_and_auth_are_rate_limited_per_ip() {
    let app = app().await; // public: 120/min, auth: 30/15 min per IP
    let mut last = StatusCode::OK;
    for _ in 0..121 {
        last = call_from(
            &app,
            "203.0.113.10",
            "GET",
            "/api/public/statement/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            None,
        )
        .await;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    // Another IP is unaffected.
    let other = call_from(
        &app,
        "203.0.113.11",
        "GET",
        "/api/public/statement/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        None,
    )
    .await;
    assert_eq!(other, StatusCode::NOT_FOUND);

    let body = || Some(json!({ "phone": random_phone(), "password": "xato-parol" }));
    for _ in 0..30 {
        assert_eq!(
            call_from(&app, "203.0.113.20", "POST", "/api/auth/login", body()).await,
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        call_from(&app, "203.0.113.20", "POST", "/api/auth/login", body()).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        call_from(
            &app,
            "203.0.113.20",
            "POST",
            "/api/auth/register",
            Some(json!({ "shop_name": "D", "full_name": "E", "phone": random_phone(), "password": "parol1234" }))
        )
        .await,
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn ledger_rows_and_items_cannot_be_rewritten() {
    let (app, pool) = app_and_pool().await;
    let (token, _) = register(&app).await;
    let c = new_customer(&app, &token, "Immutable").await;
    let r = call(
        &app,
        "POST",
        "/api/transactions/debt",
        Some(&token),
        Some(json!({ "customer_id": c, "items": [{ "name": "Non", "quantity": "2", "unit_price": 4000 }], "note": "asl" })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let id = r.body["id"].as_str().unwrap().to_string();
    for sql in [
        "UPDATE transactions SET note = 'soxta' WHERE id = $1::uuid",
        "UPDATE transactions SET created_by = created_by, due_date = '2020-01-01' WHERE id = $1::uuid",
        "UPDATE transactions SET client_id = gen_random_uuid() WHERE id = $1::uuid",
        "UPDATE transaction_items SET total = 1 WHERE transaction_id = $1::uuid",
        "DELETE FROM transaction_items WHERE transaction_id = $1::uuid",
    ] {
        let res = sqlx::query(sql).bind(&id).execute(&pool).await;
        assert!(res.is_err(), "must be rejected by trigger: {sql}");
    }
    // The single allowed change (reversal flag) still works through the ledger.
    let r = call(
        &app,
        "POST",
        &format!("/api/transactions/{id}/reverse"),
        Some(&token),
        Some(json!({ "reason": "xato" })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
}

#[tokio::test]
async fn security_headers_are_set() {
    let app = app().await;
    let req = Request::builder().uri("/api/health").body(Body::empty()).unwrap();
    let res = app.oneshot(req).await.unwrap();
    let h = res.headers();
    assert!(h
        .get(header::CONTENT_SECURITY_POLICY)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("frame-ancestors 'none'"));
    assert_eq!(h.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
    assert_eq!(h.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    assert_eq!(h.get(header::CACHE_CONTROL).unwrap(), "no-store");
    assert!(h.get("permissions-policy").is_some());
}

#[tokio::test]
async fn concurrent_replays_of_one_client_id_return_the_same_row() {
    let app = app().await;
    let (token, _) = register(&app).await;
    let c = new_customer(&app, &token, "Parallel replay").await;
    let client_id = uuid::Uuid::new_v4().to_string();
    let mut handles = Vec::new();
    for _ in 0..8 {
        let (app, token, c, client_id) = (app.clone(), token.clone(), c.clone(), client_id.clone());
        handles.push(tokio::spawn(async move {
            call(
                &app,
                "POST",
                "/api/transactions/debt",
                Some(&token),
                Some(json!({ "customer_id": c, "amount": 7000, "client_id": client_id })),
            )
            .await
        }));
    }
    let mut ids = std::collections::HashSet::new();
    for h in handles {
        let r = h.await.unwrap();
        assert_eq!(r.status, StatusCode::OK, "every replay must succeed: {}", r.body);
        ids.insert(r.body["id"].as_str().unwrap().to_string());
    }
    assert_eq!(ids.len(), 1, "all replays must return the same transaction");
    assert_eq!(balance(&app, &token, &c).await, 7000);
}

/// App as deployed behind Render's edge: TRUST_PROXY, CLIENT_IP_HEADER=true-client-ip, 2 hops.
async fn proxied_app(client_ip_header: Option<&str>) -> axum::Router {
    let (state, pool) = state_and_pool().await;
    let mut config = (*state.config).clone();
    config.trust_proxy = true;
    config.trust_proxy_hops = 2;
    config.client_ip_header = client_ip_header.map(str::to_string);
    qarzdaftar::app(qarzdaftar::state::AppState::new(pool, config))
}

/// Login attempt from TCP peer `peer` with arbitrary extra headers (repeated names are appended).
async fn login_with_headers(app: &axum::Router, peer: &str, headers: &[(&str, &str)]) -> StatusCode {
    let mut req = Request::builder()
        .method("POST")
        .uri("/api/auth/login")
        .header(header::CONTENT_TYPE, "application/json");
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let body = json!({ "phone": random_phone(), "password": "xato-parol" }).to_string();
    let mut req = req.body(Body::from(body)).unwrap();
    let addr: SocketAddr = format!("{peer}:40000").parse().unwrap();
    req.extensions_mut().insert(ConnectInfo(addr));
    app.clone().oneshot(req).await.unwrap().status()
}

#[tokio::test]
async fn forged_ip_headers_are_ignored_without_trust_proxy() {
    let app = app().await; // TRUST_PROXY=false (direct exposure / local)
    for i in 0..30 {
        let fake = format!("198.51.100.{i}");
        let st = login_with_headers(
            &app,
            "203.0.113.30",
            &[
                ("true-client-ip", &fake),
                ("cf-connecting-ip", &fake),
                ("x-forwarded-for", &fake),
                ("x-real-ip", &fake),
            ],
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
    }
    // Rotating forged headers did not create fresh buckets: the peer is blocked.
    assert_eq!(
        login_with_headers(&app, "203.0.113.30", &[("true-client-ip", "198.51.100.250")]).await,
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn smuggled_or_malformed_edge_header_cannot_pick_a_bucket() {
    let app = proxied_app(Some("true-client-ip")).await;
    // The edge (simulated) puts the real client 203.0.113.40 second-from-right in X-Forwarded-For.
    // The attacker rotates a forged True-Client-IP, each time smuggled next to a second copy or
    // as a comma list: such values are ignored, so every request lands in the real client's bucket.
    for i in 0..30 {
        let fake = format!("198.51.100.{i}");
        let xff = format!("{fake}, 203.0.113.40, 172.70.9.9");
        let list = format!("{fake}, 203.0.113.40");
        let headers: Vec<(&str, &str)> = if i % 2 == 0 {
            vec![("true-client-ip", &fake), ("true-client-ip", "203.0.113.40"), ("x-forwarded-for", &xff)]
        } else {
            vec![("true-client-ip", &list), ("x-forwarded-for", &xff)]
        };
        assert_eq!(login_with_headers(&app, "10.0.0.5", &headers).await, StatusCode::BAD_REQUEST);
    }
    assert_eq!(
        login_with_headers(
            &app,
            "10.0.0.5",
            &[("x-forwarded-for", "198.51.100.99, 203.0.113.40, 172.70.9.9")]
        )
        .await,
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn one_client_exhausting_its_limit_does_not_block_others() {
    let app = proxied_app(Some("true-client-ip")).await;
    for _ in 0..31 {
        login_with_headers(&app, "10.0.0.5", &[("true-client-ip", "203.0.113.50")]).await;
    }
    assert_eq!(
        login_with_headers(&app, "10.0.0.5", &[("true-client-ip", "203.0.113.50")]).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    // Same proxy peer, different client as reported by the edge: own bucket.
    assert_eq!(
        login_with_headers(&app, "10.0.0.5", &[("true-client-ip", "203.0.113.51")]).await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn short_forwarded_chain_falls_back_to_peer_not_forged_entry() {
    // No edge header configured; X-Forwarded-For shorter than the trusted hop count means no proxy
    // appended anything, so its single entry may be forged: the peer is used instead.
    let app = proxied_app(None).await;
    for i in 0..30 {
        let fake = format!("198.51.100.{i}");
        assert_eq!(
            login_with_headers(&app, "203.0.113.60", &[("x-forwarded-for", &fake)]).await,
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        login_with_headers(&app, "203.0.113.60", &[("x-forwarded-for", "198.51.100.200")]).await,
        StatusCode::TOO_MANY_REQUESTS
    );
}
