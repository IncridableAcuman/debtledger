#!/usr/bin/env bash
# Restore a QarzDaftar backup into an ISOLATED verification database and check that it is usable:
# schema, migrations, financial tables, relationships, ledger integrity and the audit trail.
#
# Usage: RESTORE_DATABASE_URL=postgres://user:pass@127.0.0.1:5434/qarzdaftar_restore_verify \
#          scripts/restore_verify.sh [backups/qarzdaftar_....dump]     (default: newest in BACKUP_DIR)
#
# Safety: the target database name must end with `_restore_verify`, must differ from the
# configured application database (DATABASE_URL / BACKUP_DATABASE_URL) and is the ONLY database
# this script drops/creates. Set RESTORE_KEEP=1 to keep it for inspection afterwards
# (default: dropped at the end, so no extra copy of customer data is left around).
set -euo pipefail
umask 077

BACKUP_DIR="${BACKUP_DIR:-./backups}"
die() { echo "restore-verify: $*" >&2; exit 1; }

URL="${RESTORE_DATABASE_URL:-}"
[ -n "$URL" ] || die "set RESTORE_DATABASE_URL (an isolated database whose name ends with _restore_verify)"

urldecode() { local s="${1//+/ }"; printf '%b' "${s//%/\\x}"; }
re='^postgres(ql)?://([^:@/]+)(:([^@/]*))?@([^:/?]+)(:([0-9]+))?/([^?]+)'
[[ "$URL" =~ $re ]] || die "cannot parse RESTORE_DATABASE_URL"
export PGUSER; PGUSER="$(urldecode "${BASH_REMATCH[2]}")"
if [ -n "${BASH_REMATCH[4]}" ]; then export PGPASSWORD; PGPASSWORD="$(urldecode "${BASH_REMATCH[4]}")"; fi
export PGHOST="${BASH_REMATCH[5]}"
export PGPORT="${BASH_REMATCH[7]:-5432}"
TARGET="$(urldecode "${BASH_REMATCH[8]}")"
unset PGDATABASE
# Keep sslmode from the URL query (Neon: sslmode=require); libpq reads it from PGSSLMODE.
if [[ "$URL" =~ [?\&]sslmode=([a-z-]+) ]]; then export PGSSLMODE="${BASH_REMATCH[1]}"; fi

[[ "$TARGET" =~ ^[A-Za-z0-9_]+_restore_verify$ ]] || die "refusing target database '$TARGET' (name must end with _restore_verify)"
for app_url in "${DATABASE_URL:-}" "${BACKUP_DATABASE_URL:-}"; do
  [ -n "$app_url" ] || continue
  app_db="${app_url##*/}"; app_db="${app_db%%\?*}"
  [ "$app_db" != "$TARGET" ] || die "target database equals the application database '$app_db'"
done

DUMP="${1:-}"
if [ -z "$DUMP" ]; then
  DUMP="$(ls -1t "$BACKUP_DIR"/qarzdaftar_*.dump 2>/dev/null | head -1 || true)"
  [ -n "$DUMP" ] || die "no dump given and none found in $BACKUP_DIR"
fi
[ -s "$DUMP" ] || die "dump '$DUMP' is missing or empty"
if [ -f "$DUMP.sha256" ]; then
  (cd "$(dirname "$DUMP")" && sha256sum --status -c "$(basename "$DUMP").sha256") || die "checksum mismatch for $DUMP"
  echo "checksum OK"
else
  echo "warning: no $DUMP.sha256, checksum not verified"
fi

psql_admin() { psql -X -v ON_ERROR_STOP=1 -q -d postgres "$@"; }
psql_t() { psql -X -v ON_ERROR_STOP=1 -q -d "$TARGET" "$@"; }

cleanup() {
  if [ "${RESTORE_KEEP:-0}" != "1" ]; then
    psql_admin -c "DROP DATABASE IF EXISTS \"$TARGET\" WITH (FORCE)" >/dev/null 2>&1 || true
  fi
}
trap cleanup EXIT

echo "restoring $(basename "$DUMP") -> $TARGET on $PGHOST:$PGPORT"
psql_admin -c "DROP DATABASE IF EXISTS \"$TARGET\" WITH (FORCE)"
psql_admin -c "CREATE DATABASE \"$TARGET\""
pg_restore --no-owner --no-privileges --exit-on-error -d "$TARGET" "$DUMP"
echo "restore OK"

# Each check returns the number of violations (0 = pass) plus a description.
fail=0
check() {
  local name="$1" sql="$2" n
  n="$(psql_t -tA -c "$sql" 2>&1)" || true
  if [ "$n" = "0" ]; then
    printf '  PASS  %s\n' "$name"
  else
    printf '  FAIL  %s (%s)\n' "$name" "$n"
    fail=1
  fi
}

echo "schema"
check "core tables exist" "
  SELECT 9 - COUNT(*) FROM information_schema.tables WHERE table_schema = 'public' AND table_name IN
  ('users','shops','shop_members','refresh_tokens','customers','transactions','transaction_items','audit_logs','_sqlx_migrations')"
check "all migrations applied successfully" "SELECT COUNT(*) FROM _sqlx_migrations WHERE NOT success"
check "ledger immutability triggers present" "
  SELECT 2 - COUNT(*) FROM pg_trigger WHERE NOT tgisinternal AND tgname IN ('transactions_immutable_trg','transaction_items_immutable_trg')"
check "FIFO view and local_today() present" "
  SELECT 2 - (SELECT COUNT(*) FROM pg_views WHERE viewname = 'customer_unpaid_debts')
           - (SELECT COUNT(*) FROM pg_proc WHERE proname = 'local_today')"

echo "relationships"
check "transaction shop matches its customer's shop" "
  SELECT COUNT(*) FROM transactions t JOIN customers c ON c.id = t.customer_id WHERE t.shop_id <> c.shop_id"
check "customers belong to existing shops" "SELECT COUNT(*) FROM customers c LEFT JOIN shops s ON s.id = c.shop_id WHERE s.id IS NULL"
check "transaction authors exist" "SELECT COUNT(*) FROM transactions t LEFT JOIN users u ON u.id = t.created_by WHERE u.id IS NULL"
check "product lines belong to debts" "
  SELECT COUNT(*) FROM transaction_items i JOIN transactions t ON t.id = i.transaction_id WHERE t.kind <> 'debt'"

echo "ledger integrity"
check "customer balance = sum of ledger deltas" "
  SELECT COUNT(*) FROM customers c
  LEFT JOIN (SELECT customer_id, SUM(delta) AS s FROM transactions GROUP BY customer_id) x ON x.customer_id = c.id
  WHERE c.balance <> COALESCE(x.s, 0)"
check "amounts positive and deltas signed by kind" "
  SELECT COUNT(*) FROM transactions WHERE amount <= 0
     OR (kind = 'debt' AND delta <> amount) OR (kind = 'payment' AND delta <> -amount)
     OR (kind = 'reversal' AND abs(delta) <> amount)"
check "debt with items: amount = sum of line totals" "
  SELECT COUNT(*) FROM (SELECT t.id FROM transactions t JOIN transaction_items i ON i.transaction_id = t.id
                        GROUP BY t.id, t.amount HAVING SUM(i.total) <> t.amount) x"
check "every reversal mirrors a reversed row of the same customer" "
  SELECT COUNT(*) FROM transactions r LEFT JOIN transactions o ON o.id = r.reverses_id
  WHERE r.kind = 'reversal' AND (o.id IS NULL OR NOT o.reversed OR o.customer_id <> r.customer_id OR r.delta <> -o.delta)"
check "every reversed row has exactly one reversal" "
  SELECT COUNT(*) FROM transactions o WHERE o.reversed
     AND (SELECT COUNT(*) FROM transactions r WHERE r.reverses_id = o.id) <> 1"
check "immutability trigger active after restore" "
  DO \$\$ BEGIN
    BEGIN
      UPDATE transactions SET amount = amount + 1 WHERE id = (SELECT id FROM transactions LIMIT 1);
      IF FOUND THEN RAISE EXCEPTION 'update was allowed'; END IF;
    EXCEPTION WHEN raise_exception THEN
      IF SQLERRM = 'update was allowed' THEN RAISE; END IF;
    END;
  END \$\$; SELECT 0"

echo "audit trail"
check "every debt/payment has its audit record" "
  SELECT COUNT(*) FROM transactions t WHERE t.kind IN ('debt','payment') AND NOT EXISTS
    (SELECT 1 FROM audit_logs a WHERE a.entity_id = t.id AND a.action IN ('transaction.debt','transaction.payment'))"
check "every reversal has its audit record" "
  SELECT COUNT(*) FROM transactions t WHERE t.kind = 'reversal' AND NOT EXISTS
    (SELECT 1 FROM audit_logs a WHERE a.entity_id = t.reverses_id AND a.action = 'transaction.reverse')"

echo "contents"
psql_t -c "SELECT
  (SELECT COUNT(*) FROM shops) AS shops, (SELECT COUNT(*) FROM users) AS users,
  (SELECT COUNT(*) FROM customers) AS customers, (SELECT COUNT(*) FROM transactions) AS transactions,
  (SELECT COUNT(*) FROM transaction_items) AS items, (SELECT COUNT(*) FROM audit_logs) AS audit_logs,
  (SELECT COALESCE(SUM(balance) FILTER (WHERE balance > 0), 0) FROM customers) AS outstanding_som,
  (SELECT MAX(version) FROM _sqlx_migrations) AS schema_version"

if [ $fail -ne 0 ]; then
  echo "RESTORE VERIFICATION FAILED"
  exit 1
fi
echo "RESTORE VERIFICATION PASSED"
