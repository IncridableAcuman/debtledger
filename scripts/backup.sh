#!/usr/bin/env bash
# QarzDaftar PostgreSQL backup: pg_dump custom format, verified, checksummed, with retention.
#
# Connection (pick one; credentials are never stored in this script):
#   BACKUP_DATABASE_URL / DATABASE_URL  postgres://user:pass@host:port/db   (parsed into libpq env vars,
#                                       so the password never appears on a command line)
#   PGHOST / PGPORT / PGUSER / PGPASSWORD / PGDATABASE (or ~/.pgpass)        standard libpq variables
#   BACKUP_COMPOSE_FILE (+ BACKUP_COMPOSE_SERVICE=db, BACKUP_DB_USER=qarz, BACKUP_DB_NAME=qarzdaftar)
#                                       run pg_dump inside the Docker Compose database container
#                                       (same major version as the server; no published port needed)
# Options:
#   BACKUP_DIR=./backups                where dumps go (created 0700)
#   BACKUP_RETENTION_DAYS=14            delete dumps older than this ...
#   BACKUP_KEEP_MIN=7                   ... but always keep at least this many newest dumps
#
# Usage: scripts/backup.sh          create a backup
#        scripts/backup.sh --list   list backups
set -euo pipefail
umask 077

BACKUP_DIR="${BACKUP_DIR:-./backups}"
RETENTION_DAYS="${BACKUP_RETENTION_DAYS:-14}"
KEEP_MIN="${BACKUP_KEEP_MIN:-7}"
PREFIX="qarzdaftar_"

die() { echo "backup: $*" >&2; exit 1; }

[[ "$RETENTION_DAYS" =~ ^[0-9]+$ ]] || die "BACKUP_RETENTION_DAYS must be a whole number"
[[ "$KEEP_MIN" =~ ^[0-9]+$ && "$KEEP_MIN" -ge 1 ]] || die "BACKUP_KEEP_MIN must be >= 1"
[ -n "$BACKUP_DIR" ] || die "BACKUP_DIR is empty"

mkdir -p "$BACKUP_DIR"
chmod 700 "$BACKUP_DIR"
BACKUP_DIR="$(cd "$BACKUP_DIR" && pwd -P)"
case "$BACKUP_DIR" in
  / | /bin | /boot | /dev | /etc | /home | /lib | /proc | /root | /sbin | /sys | /usr | /var) die "refusing BACKUP_DIR=$BACKUP_DIR" ;;
esac
LOG="$BACKUP_DIR/backup.log"

log() {
  local line
  line="$(date -u +%Y-%m-%dT%H:%M:%SZ) $*"
  echo "$line"
  echo "$line" >> "$LOG"
}

if [ "${1:-}" = "--list" ]; then
  shopt -s nullglob
  files=("$BACKUP_DIR/$PREFIX"*.dump)
  if [ ${#files[@]} -eq 0 ]; then echo "No backups in $BACKUP_DIR"; exit 0; fi
  printf '%-52s %10s  %s\n' "FILE" "SIZE" "SHA256 OK"
  for f in $(ls -1t "${files[@]}"); do
    ok="missing"
    if [ -f "$f.sha256" ]; then
      (cd "$BACKUP_DIR" && sha256sum --status -c "$(basename "$f").sha256" 2>/dev/null) && ok="yes" || ok="NO"
    fi
    printf '%-52s %10s  %s\n' "$(basename "$f")" "$(du -h "$f" | cut -f1)" "$ok"
  done
  exit 0
fi

# One backup at a time.
exec 9> "$BACKUP_DIR/.backup.lock"
flock -n 9 || die "another backup is running"

# Percent-decode (for passwords in URLs).
urldecode() { local s="${1//+/ }"; printf '%b' "${s//%/\\x}"; }

MODE="libpq"
URL="${BACKUP_DATABASE_URL:-${DATABASE_URL:-}}"
if [ -n "${BACKUP_COMPOSE_FILE:-}" ]; then
  MODE="compose"
  DB_NAME="${BACKUP_DB_NAME:-qarzdaftar}"
elif [ -n "$URL" ]; then
  re='^postgres(ql)?://([^:@/]+)(:([^@/]*))?@([^:/?]+)(:([0-9]+))?/([^?]+)'
  [[ "$URL" =~ $re ]] || die "cannot parse database URL (expected postgres://user:pass@host:port/db)"
  export PGUSER; PGUSER="$(urldecode "${BASH_REMATCH[2]}")"
  if [ -n "${BASH_REMATCH[4]}" ]; then export PGPASSWORD; PGPASSWORD="$(urldecode "${BASH_REMATCH[4]}")"; fi
  export PGHOST="${BASH_REMATCH[5]}"
  export PGPORT="${BASH_REMATCH[7]:-5432}"
  export PGDATABASE; PGDATABASE="$(urldecode "${BASH_REMATCH[8]}")"
  DB_NAME="$PGDATABASE"
  # Keep sslmode from the URL query (Neon: sslmode=require); libpq reads it from PGSSLMODE.
  if [[ "$URL" =~ [?\&]sslmode=([a-z-]+) ]]; then export PGSSLMODE="${BASH_REMATCH[1]}"; fi
else
  DB_NAME="${PGDATABASE:-}"
  [ -n "$DB_NAME" ] || die "no database configured (set BACKUP_DATABASE_URL, DATABASE_URL, PGDATABASE or BACKUP_COMPOSE_FILE)"
fi
[[ "$DB_NAME" =~ ^[A-Za-z0-9_]+$ ]] || die "unexpected database name '$DB_NAME'"

TS="$(date -u +%Y%m%dT%H%M%SZ)"
FILE="$BACKUP_DIR/${PREFIX}${DB_NAME}_${TS}.dump"
TMP="$FILE.partial"
trap 'rm -f "$TMP"' EXIT

log "START db=$DB_NAME mode=$MODE file=$(basename "$FILE")"
set +e
if [ "$MODE" = "compose" ]; then
  docker compose -f "$BACKUP_COMPOSE_FILE" exec -T "${BACKUP_COMPOSE_SERVICE:-db}" \
    pg_dump --format=custom --compress=6 -U "${BACKUP_DB_USER:-qarz}" -d "$DB_NAME" > "$TMP" 2> "$TMP.err"
else
  pg_dump --format=custom --compress=6 --file="$TMP" 2> "$TMP.err"
fi
rc=$?
set -e
if [ $rc -ne 0 ]; then
  log "FAILED pg_dump exit=$rc: $(tr '\n' ' ' < "$TMP.err" | cut -c1-500)"
  rm -f "$TMP.err"
  exit 1
fi
rm -f "$TMP.err"

# A zero exit code is not proof of a usable dump: check size and that the archive is readable
# and contains the ledger tables.
size=$(stat -c %s "$TMP")
if [ "$size" -le 0 ]; then log "FAILED empty dump"; exit 1; fi
if [ "$MODE" = "compose" ]; then
  toc_cmd() { docker compose -f "$BACKUP_COMPOSE_FILE" exec -T "${BACKUP_COMPOSE_SERVICE:-db}" pg_restore --list < "$TMP"; }
else
  toc_cmd() { pg_restore --list "$TMP"; }
fi
if ! toc="$(toc_cmd 2>&1)"; then
  log "FAILED archive unreadable by pg_restore: $(echo "$toc" | head -3 | tr '\n' ' ')"
  exit 1
fi
for t in transactions customers audit_logs _sqlx_migrations; do
  if ! grep -Eq "TABLE DATA public $t " <<< "$toc"; then
    log "FAILED dump has no data section for table '$t'"
    exit 1
  fi
done

mv "$TMP" "$FILE"
chmod 600 "$FILE"
(cd "$BACKUP_DIR" && sha256sum "$(basename "$FILE")" > "$(basename "$FILE").sha256")
chmod 600 "$FILE.sha256"
log "OK size=${size}B entries=$(grep -c '^[0-9]' <<< "$toc") sha256=$(cut -d' ' -f1 < "$FILE.sha256")"

# Retention: only files matching our own naming pattern, only directly inside BACKUP_DIR,
# and never the newest KEEP_MIN dumps (so a long outage can't delete every backup).
mapfile -t all < <(find "$BACKUP_DIR" -maxdepth 1 -type f -name "${PREFIX}*.dump" -printf '%T@ %p\n' | sort -rn | cut -d' ' -f2-)
removed=0
for ((i = KEEP_MIN; i < ${#all[@]}; i++)); do
  f="${all[$i]}"
  [ "$(dirname "$f")" = "$BACKUP_DIR" ] || continue
  if [ -n "$(find "$f" -maxdepth 0 -mtime +"$RETENTION_DAYS")" ]; then
    rm -f -- "$f" "$f.sha256"
    removed=$((removed + 1))
    log "RETENTION removed $(basename "$f")"
  fi
done
log "DONE kept=$(( ${#all[@]} - removed )) removed=$removed"
echo "$FILE"
