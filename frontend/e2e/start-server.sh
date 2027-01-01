#!/usr/bin/env bash
# Starts the QarzDaftar API for Playwright, serving the production frontend build (same origin,
# like production) against an ISOLATED local database. Never point this at real data.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
DB_URL="${E2E_DATABASE_URL:-postgres://qarz:qarz@127.0.0.1:5434/qarzdaftar_e2e}"
PORT="${E2E_PORT:-18090}"

# Safety guards: local host and a database whose name ends with _e2e only.
db_name="${DB_URL##*/}"; db_name="${db_name%%\?*}"
hostport="${DB_URL#*@}"; host="${hostport%%[:/]*}"
case "$db_name" in *_e2e) ;; *) echo "start-server: refusing database '$db_name' (name must end with _e2e)" >&2; exit 1 ;; esac
case "$host" in 127.0.0.1|localhost) ;; *) echo "start-server: refusing non-local database host '$host'" >&2; exit 1 ;; esac

# Create the e2e database if needed. Nothing is dropped: every test registers its own shop,
# so runs are independent and old test data is harmless.
admin_url="${DB_URL%/*}/postgres"
if ! psql "$admin_url" -tAc "SELECT 1 FROM pg_database WHERE datname = '$db_name'" | grep -q 1; then
  psql "$admin_url" -v ON_ERROR_STOP=1 -qc "CREATE DATABASE \"$db_name\""
fi

if [ ! -f "$ROOT/frontend/dist/index.html" ]; then
  echo "start-server: frontend/dist missing, run 'npm run build' first" >&2; exit 1
fi

BIN="${QD_BIN:-}"
if [ -z "$BIN" ]; then
  (cd "$ROOT/backend" && cargo build --quiet)
  BIN="$ROOT/backend/target/debug/qarzdaftar"
fi

export DATABASE_URL="$DB_URL"
export JWT_SECRET="e2e-only-secret-never-use-in-production"
export BIND_ADDR="127.0.0.1:$PORT"
export STATIC_DIR="$ROOT/frontend/dist"
export COOKIE_SECURE=false
export CORS_ORIGINS=""
export TELEGRAM_BOT_TOKEN=""
export SUPER_ADMIN_PHONE="" SUPER_ADMIN_PASSWORD=""
# Many shops are registered from 127.0.0.1 during a run.
export AUTH_RATE_LIMIT_PER_IP=100000
export PUBLIC_RATE_LIMIT_PER_IP=100000
export RUST_LOG="${RUST_LOG:-warn}"
exec "$BIN"
