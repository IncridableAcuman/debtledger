//! Telegram integration tests against a mock Bot API server (no real Telegram needed).

mod common;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use common::*;
use qarzdaftar::state::AppState;
use qarzdaftar::telegram::client::Update;
use qarzdaftar::telegram::{bot, jobs, Telegram};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Chat id the mock treats as "user blocked the bot".
const BLOCKED: i64 = -1;

type Sent = Arc<Mutex<Vec<Value>>>;

async fn mock_handler(
    State(sent): State<Sent>,
    Path(path): Path<String>,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    if path.ends_with("/sendMessage") {
        if body["chat_id"].as_i64() == Some(BLOCKED) {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({ "ok": false, "description": "Forbidden: bot was blocked by the user" })),
            );
        }
        sent.lock().unwrap().push(body);
    }
    (StatusCode::OK, Json(json!({ "ok": true, "result": { "username": "qarz_test_bot" } })))
}

/// App state wired to a local mock of the Telegram Bot API.
async fn setup() -> (Router, AppState, Sent) {
    let sent: Sent = Arc::default();
    let mock = Router::new().route("/{*path}", post(mock_handler)).with_state(sent.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });

    let (state, _) = state_and_pool().await;
    let tg = Telegram::connect(&format!("http://{addr}"), "TEST:TOKEN").await.unwrap();
    assert_eq!(tg.username, "qarz_test_bot");
    let state = state.with_telegram(tg);
    (qarzdaftar::app(state.clone()), state, sent)
}

/// Unique chat ids per run (the test database persists between runs).
fn chat_id() -> i64 {
    (uuid::Uuid::new_v4().as_u128() % 1_000_000_000_000) as i64 + 1
}

fn update(chat: i64, text: &str) -> Update {
    serde_json::from_value(json!({
        "update_id": 1,
        "message": { "chat": { "id": chat, "type": "private" }, "text": text }
    }))
    .unwrap()
}

fn messages_to(sent: &Sent, chat: i64) -> Vec<String> {
    sent.lock()
        .unwrap()
        .iter()
        .filter(|m| m["chat_id"].as_i64() == Some(chat))
        .map(|m| m["text"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// Notifications are sent in a background task: wait for the n-th message to a chat.
async fn wait_for(sent: &Sent, chat: i64, n: usize) -> Vec<String> {
    for _ in 0..100 {
        let msgs = messages_to(sent, chat);
        if msgs.len() >= n {
            return msgs;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("expected {n} messages to {chat}, got {:?}", messages_to(sent, chat));
}

async fn link_customer(app: &Router, state: &AppState, token: &str, customer: &str, chat: i64) {
    let r = call(app, "GET", &format!("/api/customers/{customer}"), Some(token), None).await;
    let url = r.body["telegram_url"].as_str().expect("owner gets telegram_url").to_string();
    assert!(url.starts_with("https://t.me/qarz_test_bot?start=c_"), "{url}");
    let start = url.split("start=").nth(1).unwrap();
    bot::handle_update(state, update(chat, &format!("/start {start}"))).await;
}

#[tokio::test]
async fn customer_links_and_gets_transaction_notices() {
    let (app, state, sent) = setup().await;
    let (token, _) = register(&app).await;
    let c = new_customer(&app, &token, "Aliyev <Sardor>").await;
    let chat = chat_id();

    link_customer(&app, &state, &token, &c, chat).await;
    let msgs = wait_for(&sent, chat, 1).await;
    assert!(msgs[0].contains("Aliyev &lt;Sardor&gt;"), "names are HTML-escaped: {}", msgs[0]);
    let r = call(&app, "GET", &format!("/api/customers/{c}"), Some(&token), None).await;
    assert_eq!(r.body["telegram_linked"], true);

    // Debt with items -> itemized notice with new balance.
    let client_id = uuid::Uuid::new_v4();
    let debt = json!({
        "customer_id": c, "client_id": client_id, "due_date": "2099-01-15",
        "items": [{ "name": "Un", "quantity": "2.5", "unit": "kg", "unit_price": 8000 }]
    });
    let r = call(&app, "POST", "/api/transactions/debt", Some(&token), Some(debt.clone())).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let msgs = wait_for(&sent, chat, 2).await;
    assert!(msgs[1].contains("Qarz yozildi") && msgs[1].contains("+20 000 so'm"), "{}", msgs[1]);
    assert!(msgs[1].contains("Un — 2.5 kg × 8 000 = 20 000"), "{}", msgs[1]);
    assert!(msgs[1].contains("15.01.2099"));
    assert!(msgs[1].contains("Joriy qarzingiz: <b>20 000 so'm</b>"));

    // Offline replay of the same operation must not notify twice.
    let r = call(&app, "POST", "/api/transactions/debt", Some(&token), Some(debt)).await;
    assert_eq!(r.status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(messages_to(&sent, chat).len(), 2);

    // Payment notice.
    let r = call(
        &app,
        "POST",
        "/api/transactions/payment",
        Some(&token),
        Some(json!({ "customer_id": c, "amount": 5000, "method": "card" })),
    )
    .await;
    let pay_id = r.body["id"].as_str().unwrap().to_string();
    let msgs = wait_for(&sent, chat, 3).await;
    assert!(msgs[2].contains("To'lov qabul qilindi: <b>5 000 so'm</b> (plastik karta)"), "{}", msgs[2]);
    assert!(msgs[2].contains("15 000 so'm"));

    // Reversal notice.
    call(
        &app,
        "POST",
        &format!("/api/transactions/{pay_id}/reverse"),
        Some(&token),
        Some(json!({ "reason": "xato" })),
    )
    .await;
    let msgs = wait_for(&sent, chat, 4).await;
    assert!(
        msgs[3].contains("To'lov (5 000 so'm) bekor qilindi") && msgs[3].contains("20 000 so'm"),
        "{}",
        msgs[3]
    );

    // Bot commands.
    bot::handle_update(&state, update(chat, "/balans")).await;
    let msgs = wait_for(&sent, chat, 5).await;
    assert!(msgs[4].contains("20 000 so'm"), "{}", msgs[4]);
    bot::handle_update(&state, update(chat, "/tarix")).await;
    let msgs = wait_for(&sent, chat, 6).await;
    assert!(msgs[5].contains("Qarz +20 000"), "{}", msgs[5]);

    // Manual reminder: allowed once, then rate-limited.
    let r = call(&app, "POST", &format!("/api/customers/{c}/telegram/remind"), Some(&token), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let msgs = wait_for(&sent, chat, 7).await;
    assert!(msgs[6].contains("Eslatma"));
    let r = call(&app, "POST", &format!("/api/customers/{c}/telegram/remind"), Some(&token), None).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // /stop unlinks; further operations send nothing.
    bot::handle_update(&state, update(chat, "/stop")).await;
    wait_for(&sent, chat, 8).await;
    call(
        &app,
        "POST",
        "/api/transactions/debt",
        Some(&token),
        Some(json!({ "customer_id": c, "amount": 1000 })),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(messages_to(&sent, chat).len(), 8);
    let r = call(&app, "GET", &format!("/api/customers/{c}"), Some(&token), None).await;
    assert_eq!(r.body["telegram_linked"], false);
}

#[tokio::test]
async fn overdue_reminders_and_daily_summary() {
    let (app, state, sent) = setup().await;
    let (token, _) = register(&app).await;
    let overdue = new_customer(&app, &token, "Muddati o'tgan").await;
    let fine = new_customer(&app, &token, "Muddati bor").await;
    let (chat_overdue, chat_fine) = (chat_id(), chat_id());
    link_customer(&app, &state, &token, &overdue, chat_overdue).await;
    link_customer(&app, &state, &token, &fine, chat_fine).await;

    let yesterday =
        (chrono::Utc::now() + chrono::Duration::hours(5) - chrono::Duration::days(1)).date_naive();
    call(
        &app,
        "POST",
        "/api/transactions/debt",
        Some(&token),
        Some(json!({ "customer_id": overdue, "amount": 30000, "due_date": yesterday })),
    )
    .await;
    call(
        &app,
        "POST",
        "/api/transactions/debt",
        Some(&token),
        Some(json!({ "customer_id": fine, "amount": 10000, "due_date": "2099-01-01" })),
    )
    .await;
    wait_for(&sent, chat_overdue, 2).await;
    wait_for(&sent, chat_fine, 2).await;

    jobs::run_reminders(&state).await.unwrap();
    let msgs = messages_to(&sent, chat_overdue);
    assert_eq!(msgs.len(), 3);
    assert!(msgs[2].contains("muddati") && msgs[2].contains("30 000 so'm"), "{}", msgs[2]);
    assert_eq!(messages_to(&sent, chat_fine).len(), 2, "not overdue -> no reminder");

    // Within the reminder interval nothing is sent again.
    jobs::run_reminders(&state).await.unwrap();
    assert_eq!(messages_to(&sent, chat_overdue).len(), 3);

    // Owner links their own Telegram with a one-time code and gets the daily summary once.
    let r = call(&app, "POST", "/api/telegram/link", Some(&token), None).await;
    let url = r.body["url"].as_str().unwrap().to_string();
    let start = url.split("start=").nth(1).unwrap().to_string();
    let owner_chat = chat_id();
    bot::handle_update(&state, update(owner_chat, &format!("/start {start}"))).await;
    wait_for(&sent, owner_chat, 1).await;
    let r = call(&app, "GET", "/api/telegram/status", Some(&token), None).await;
    assert_eq!(r.body, json!({ "enabled": true, "bot_username": "qarz_test_bot", "linked": true }));
    // The code is single-use.
    bot::handle_update(&state, update(chat_id(), &format!("/start {start}"))).await;

    jobs::run_daily_summaries(&state).await.unwrap();
    let msgs = messages_to(&sent, owner_chat);
    assert_eq!(msgs.len(), 2);
    assert!(msgs[1].contains("kunlik hisobot") && msgs[1].contains("40 000 so'm"), "{}", msgs[1]);
    jobs::run_daily_summaries(&state).await.unwrap();
    assert_eq!(messages_to(&sent, owner_chat).len(), 2, "one summary per day");
}

#[tokio::test]
async fn blocked_bot_unlinks_and_groups_are_ignored() {
    let (app, state, sent) = setup().await;
    let (token, _) = register(&app).await;
    let c = new_customer(&app, &token, "Bloklagan").await;
    link_customer(&app, &state, &token, &c, BLOCKED).await;
    let r = call(&app, "GET", &format!("/api/customers/{c}"), Some(&token), None).await;
    // The welcome message already failed with 403, so the link was dropped.
    assert_eq!(r.body["telegram_linked"], false);

    // Group chats never get balances.
    let group = chat_id();
    let u: Update = serde_json::from_value(json!({
        "update_id": 2, "message": { "chat": { "id": group, "type": "group" }, "text": "/balans" }
    }))
    .unwrap();
    bot::handle_update(&state, u).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(messages_to(&sent, group).is_empty());

    // Invalid deep link is answered, nothing is linked.
    let stranger = chat_id();
    bot::handle_update(&state, update(stranger, "/start c_not-a-real-token-xxxxxxxx")).await;
    assert!(wait_for(&sent, stranger, 1).await[0].contains("noto'g'ri"));

    // Without a configured bot the API says so.
    let (plain_app, _) = app_and_pool().await;
    let r = call(&plain_app, "GET", "/api/telegram/status", Some(&token), None).await;
    assert_eq!(r.body["enabled"], false);
    let r =
        call(&plain_app, "POST", &format!("/api/customers/{c}/telegram/remind"), Some(&token), None).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}
