//! Telegram bot integration (optional; enabled by TELEGRAM_BOT_TOKEN).
//!
//! - Customers opt in by opening `t.me/<bot>?start=c_<share_token>` and pressing Start.
//! - Staff link their own account with a one-time code: `t.me/<bot>?start=u_<code>`.
//! - Updates are received by long polling (no public URL or webhook needed).

pub mod bot;
pub mod client;
pub mod format;
pub mod jobs;
pub mod notify;

pub use client::Telegram;
