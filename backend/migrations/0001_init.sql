-- QarzDaftar initial schema.
-- Money is stored as BIGINT so'm (UZS, whole units). Ledger rows are immutable:
-- corrections are made with a 'reversal' transaction, never UPDATE/DELETE of amounts.

CREATE TABLE users (
    id             UUID PRIMARY KEY,
    phone          TEXT NOT NULL UNIQUE,
    full_name      TEXT NOT NULL,
    password_hash  TEXT NOT NULL,
    is_super_admin BOOLEAN NOT NULL DEFAULT FALSE,
    is_active      BOOLEAN NOT NULL DEFAULT TRUE,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE shops (
    id         UUID PRIMARY KEY,
    name       TEXT NOT NULL,
    address    TEXT,
    phone      TEXT,
    plan       TEXT NOT NULL DEFAULT 'free' CHECK (plan IN ('free', 'standard', 'pro')),
    is_active  BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- MVP: a user belongs to at most one shop (UNIQUE user_id).
CREATE TABLE shop_members (
    shop_id    UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    user_id    UUID NOT NULL UNIQUE REFERENCES users(id) ON DELETE CASCADE,
    role       TEXT NOT NULL CHECK (role IN ('owner', 'seller')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (shop_id, user_id)
);

CREATE TABLE refresh_tokens (
    id         UUID PRIMARY KEY,
    user_id    UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE customers (
    id          UUID PRIMARY KEY,
    shop_id     UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    full_name   TEXT NOT NULL,
    phone       TEXT,
    address     TEXT,
    note        TEXT,
    -- Cached running balance (sum of ledger deltas), updated in the same DB
    -- transaction as every ledger insert. Positive = customer owes the shop.
    balance     BIGINT NOT NULL DEFAULT 0,
    share_token TEXT NOT NULL UNIQUE,
    archived    BOOLEAN NOT NULL DEFAULT FALSE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX customers_shop_idx ON customers (shop_id, archived);
CREATE UNIQUE INDEX customers_shop_phone_uq ON customers (shop_id, phone) WHERE phone IS NOT NULL;

CREATE TABLE transactions (
    id             UUID PRIMARY KEY,
    shop_id        UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    customer_id    UUID NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    kind           TEXT NOT NULL CHECK (kind IN ('debt', 'payment', 'reversal')),
    amount         BIGINT NOT NULL CHECK (amount > 0),
    -- Signed effect on the customer balance: debt +, payment -, reversal = -(original delta)
    delta          BIGINT NOT NULL,
    -- Customer balance right after this row was applied (for statements/receipts).
    balance_after  BIGINT NOT NULL,
    payment_method TEXT CHECK (payment_method IN ('cash', 'card', 'transfer', 'other')),
    note           TEXT,
    due_date       DATE,
    reverses_id    UUID UNIQUE REFERENCES transactions(id),
    -- Set on the original row when a reversal is recorded (the only mutable column).
    reversed       BOOLEAN NOT NULL DEFAULT FALSE,
    -- Client-generated idempotency key (offline sync). Replays return the existing row.
    client_id      UUID,
    created_by     UUID NOT NULL REFERENCES users(id),
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (shop_id, client_id),
    CHECK ((kind = 'payment') = (payment_method IS NOT NULL)),
    CHECK ((kind = 'reversal') = (reverses_id IS NOT NULL))
);
CREATE INDEX transactions_customer_idx ON transactions (customer_id, created_at);
CREATE INDEX transactions_shop_idx ON transactions (shop_id, created_at);

CREATE TABLE transaction_items (
    id             UUID PRIMARY KEY,
    transaction_id UUID NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
    name           TEXT NOT NULL,
    quantity       NUMERIC(12, 3) NOT NULL CHECK (quantity > 0),
    unit           TEXT,
    unit_price     BIGINT NOT NULL CHECK (unit_price >= 0),
    total          BIGINT NOT NULL CHECK (total >= 0),
    position       INT NOT NULL
);
CREATE INDEX transaction_items_tx_idx ON transaction_items (transaction_id);

CREATE TABLE audit_logs (
    id          UUID PRIMARY KEY,
    shop_id     UUID REFERENCES shops(id) ON DELETE CASCADE,
    user_id     UUID REFERENCES users(id) ON DELETE SET NULL,
    action      TEXT NOT NULL,
    entity      TEXT NOT NULL,
    entity_id   UUID,
    details     JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX audit_logs_shop_idx ON audit_logs (shop_id, created_at DESC);

-- Block any UPDATE of ledger amounts and any DELETE of ledger rows at the DB level.
CREATE FUNCTION transactions_immutable() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'transactions are immutable';
    END IF;
    IF NEW.amount <> OLD.amount OR NEW.delta <> OLD.delta OR NEW.kind <> OLD.kind
       OR NEW.customer_id <> OLD.customer_id OR NEW.shop_id <> OLD.shop_id
       OR NEW.created_at <> OLD.created_at OR NEW.balance_after <> OLD.balance_after OR (OLD.reversed AND NOT NEW.reversed) THEN
        RAISE EXCEPTION 'transactions are immutable';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER transactions_immutable_trg
    BEFORE UPDATE OR DELETE ON transactions
    FOR EACH ROW EXECUTE FUNCTION transactions_immutable();

-- All shops are in Uzbekistan: "today" and daily reports use Asia/Tashkent.
CREATE FUNCTION local_today() RETURNS DATE AS $$
    SELECT (now() AT TIME ZONE 'Asia/Tashkent')::date
$$ LANGUAGE sql STABLE;

-- Unpaid debts per customer, allocating payments FIFO (oldest debt is paid first).
-- `remaining` is how much of each debt is still unpaid.
CREATE VIEW customer_unpaid_debts AS
WITH debts AS (
    SELECT t.id, t.customer_id, t.shop_id, t.amount, t.due_date, t.created_at,
           SUM(t.amount) OVER (PARTITION BY t.customer_id ORDER BY t.created_at, t.id) AS cum
    FROM transactions t
    WHERE t.kind = 'debt' AND NOT t.reversed
), paid AS (
    SELECT customer_id, SUM(amount) AS total
    FROM transactions
    WHERE kind = 'payment' AND NOT reversed
    GROUP BY customer_id
)
SELECT d.id, d.customer_id, d.shop_id, d.due_date, d.created_at,
       LEAST(d.amount, d.cum - COALESCE(p.total, 0)) AS remaining
FROM debts d
LEFT JOIN paid p USING (customer_id)
WHERE d.cum - COALESCE(p.total, 0) > 0;
