//! Minimal Telegram Bot API client (only what we use).

use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum TgError {
    /// The user blocked the bot or deleted the chat: we should unlink them.
    #[error("chat unavailable: {0}")]
    ChatGone(String),
    #[error("telegram error: {0}")]
    Api(String),
    #[error("network error: {0}")]
    Network(String),
}

#[derive(Debug, Deserialize)]
pub struct Update {
    pub update_id: i64,
    pub message: Option<Message>,
}

#[derive(Debug, Deserialize)]
pub struct Message {
    pub chat: Chat,
    pub text: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Chat {
    pub id: i64,
    #[serde(rename = "type", default)]
    pub kind: String,
}

pub struct Telegram {
    http: reqwest::Client,
    /// `<api base>/bot<token>`
    base: String,
    pub username: String,
}

impl Telegram {
    pub fn new(api_base: &str, token: &str, username: String) -> Self {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(60)).build().expect("http client");
        Self { http, base: format!("{}/bot{}", api_base.trim_end_matches('/'), token), username }
    }

    /// Resolve the bot's username via getMe.
    pub async fn connect(api_base: &str, token: &str) -> Result<Self, TgError> {
        let mut tg = Self::new(api_base, token, String::new());
        let me = tg.call("getMe", json!({})).await?;
        tg.username = me["username"].as_str().unwrap_or_default().to_string();
        Ok(tg)
    }

    async fn call(&self, method: &str, body: Value) -> Result<Value, TgError> {
        let res = self
            .http
            .post(format!("{}/{method}", self.base))
            .json(&body)
            .send()
            .await
            .map_err(|e| TgError::Network(e.without_url().to_string()))?;
        let status = res.status();
        let data: Value = res.json().await.map_err(|e| TgError::Network(e.without_url().to_string()))?;
        if data["ok"].as_bool() == Some(true) {
            return Ok(data["result"].clone());
        }
        let desc = data["description"].as_str().unwrap_or("unknown error").to_string();
        if status == reqwest::StatusCode::FORBIDDEN || desc.contains("chat not found") {
            return Err(TgError::ChatGone(desc));
        }
        Err(TgError::Api(desc))
    }

    pub async fn send_message(&self, chat_id: i64, html: &str) -> Result<(), TgError> {
        self.call(
            "sendMessage",
            json!({ "chat_id": chat_id, "text": html, "parse_mode": "HTML", "disable_web_page_preview": true }),
        )
        .await
        .map(|_| ())
    }

    pub async fn get_updates(&self, offset: i64, timeout_secs: u64) -> Result<Vec<Update>, TgError> {
        let v = self
            .call(
                "getUpdates",
                json!({ "offset": offset, "timeout": timeout_secs, "allowed_updates": ["message"] }),
            )
            .await?;
        serde_json::from_value(v).map_err(|e| TgError::Api(e.to_string()))
    }

    /// Long polling and webhooks are mutually exclusive: make sure no webhook is set.
    pub async fn delete_webhook(&self) -> Result<(), TgError> {
        self.call("deleteWebhook", json!({})).await.map(|_| ())
    }
}
