-- Telegram integration (M8).
-- A customer links their Telegram by pressing Start in the bot via a deep link the shop shares
-- (t.me/<bot>?start=c_<share_token>), so messages are only ever sent after the customer opted in.

ALTER TABLE customers
    ADD COLUMN telegram_chat_id   BIGINT,
    ADD COLUMN telegram_linked_at TIMESTAMPTZ;
CREATE INDEX customers_telegram_idx ON customers (telegram_chat_id) WHERE telegram_chat_id IS NOT NULL;

ALTER TABLE users
    ADD COLUMN telegram_chat_id BIGINT;

ALTER TABLE shops
    ADD COLUMN tg_notify_transactions BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN tg_reminders_enabled   BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN tg_reminder_days       INT NOT NULL DEFAULT 3 CHECK (tg_reminder_days BETWEEN 1 AND 30),
    ADD COLUMN tg_daily_summary       BOOLEAN NOT NULL DEFAULT TRUE;

-- One-time codes for linking a staff user's Telegram (t.me/<bot>?start=u_<code>).
CREATE TABLE telegram_link_codes (
    code       TEXT PRIMARY KEY,
    user_id    UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ NOT NULL
);

-- Outgoing message log: delivery status, and de-duplication of reminders / daily summaries.
CREATE TABLE telegram_messages (
    id          UUID PRIMARY KEY,
    shop_id     UUID REFERENCES shops(id) ON DELETE CASCADE,
    customer_id UUID REFERENCES customers(id) ON DELETE CASCADE,
    user_id     UUID REFERENCES users(id) ON DELETE CASCADE,
    kind        TEXT NOT NULL CHECK (kind IN ('transaction', 'reminder', 'daily_summary', 'link')),
    status      TEXT NOT NULL CHECK (status IN ('sent', 'failed')),
    error       TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX telegram_messages_customer_idx ON telegram_messages (customer_id, kind, created_at DESC);
CREATE INDEX telegram_messages_user_idx ON telegram_messages (user_id, kind, created_at DESC);
