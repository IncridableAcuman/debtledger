-- M9 security hardening. Additive only: no data is changed or removed.

-- Refresh token rotation bookkeeping: `replaced_at` is set when a token is rotated by /auth/refresh
-- (as opposed to being revoked by logout/admin). Presenting a rotated token again after a short
-- grace period is treated as token theft and revokes all of the user's sessions.
ALTER TABLE refresh_tokens ADD COLUMN replaced_at TIMESTAMPTZ;
CREATE INDEX refresh_tokens_user_active_idx ON refresh_tokens (user_id) WHERE revoked_at IS NULL;

-- Ledger immutability: the original trigger guarded amounts, kind, owner and time. Extend it to
-- every column, so note, payment method, due date, author, idempotency key and the reversal link
-- cannot be rewritten either. The only permitted change is `reversed` going FALSE -> TRUE.
CREATE OR REPLACE FUNCTION transactions_immutable() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'transactions are immutable';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id
       OR NEW.shop_id IS DISTINCT FROM OLD.shop_id
       OR NEW.customer_id IS DISTINCT FROM OLD.customer_id
       OR NEW.kind IS DISTINCT FROM OLD.kind
       OR NEW.amount IS DISTINCT FROM OLD.amount
       OR NEW.delta IS DISTINCT FROM OLD.delta
       OR NEW.balance_after IS DISTINCT FROM OLD.balance_after
       OR NEW.payment_method IS DISTINCT FROM OLD.payment_method
       OR NEW.note IS DISTINCT FROM OLD.note
       OR NEW.due_date IS DISTINCT FROM OLD.due_date
       OR NEW.reverses_id IS DISTINCT FROM OLD.reverses_id
       OR NEW.client_id IS DISTINCT FROM OLD.client_id
       OR NEW.created_by IS DISTINCT FROM OLD.created_by
       OR NEW.created_at IS DISTINCT FROM OLD.created_at
       OR (OLD.reversed AND NOT NEW.reversed) THEN
        RAISE EXCEPTION 'transactions are immutable';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

-- Product lines belong to an immutable ledger row: block edits and deletes (cascade from a
-- transaction delete is already impossible because that delete is blocked).
CREATE FUNCTION transaction_items_immutable() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'transaction items are immutable';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER transaction_items_immutable_trg
    BEFORE UPDATE OR DELETE ON transaction_items
    FOR EACH ROW EXECUTE FUNCTION transaction_items_immutable();
