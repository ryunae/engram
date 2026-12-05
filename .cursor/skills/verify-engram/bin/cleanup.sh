#!/usr/bin/env bash
# Tear down the ACTIVE verification instance. Keeps evidence under tmp/verify-engram/evidence/<run-id>/.
set -euo pipefail
# shellcheck source=common.sh
source "$(cd "$(dirname "$0")" && pwd)/common.sh"

if [[ ! -f "$(active_file)" ]]; then
  echo "verify-engram cleanup: nothing active"
  exit 0
fi

require_active
assert_not_ops_port "$API_PORT"
assert_rt_db "$DB_NAME"

echo "verify-engram cleanup: stopping API pid=$API_PID port=$API_PORT"
if kill -0 "$API_PID" 2>/dev/null; then
  kill "$API_PID" 2>/dev/null || true
  for _ in $(seq 1 50); do
    if ! kill -0 "$API_PID" 2>/dev/null; then
      break
    fi
    sleep 0.1
  done
  if kill -0 "$API_PID" 2>/dev/null; then
    kill -9 "$API_PID" 2>/dev/null || true
    wait "$API_PID" 2>/dev/null || true
  fi
fi

# Never kill by process name; only the PID we started.
echo "verify-engram cleanup: dropping DB $DB_NAME"
admin_psql "$BASE_CONFIG" postgres "select pg_terminate_backend(pid) from pg_stat_activity where datname = '${DB_NAME}'" >/dev/null || true
admin_psql "$BASE_CONFIG" postgres "drop database if exists ${DB_NAME}" >/dev/null || true

# Remove instance scratch; keep evidence.
if [[ -d "$RUN_DIR" ]]; then
  rm -rf "$RUN_DIR"
fi
rm -f "$(active_file)"

{
  echo "cleaned_at=$(TZ=Asia/Seoul date +%Y-%m-%dT%H:%M:%S+09:00)"
  echo "kept_evidence=$EVIDENCE_DIR"
  echo "dropped_db=$DB_NAME"
  echo "killed_pid=$API_PID"
} >>"$EVIDENCE_DIR/99-cleanup.txt"

if [[ ! -d "$EVIDENCE_DIR" ]]; then
  echo "verify-engram cleanup: ERROR evidence dir missing after teardown: $EVIDENCE_DIR" >&2
  exit 1
fi

echo "verify-engram cleanup: done (evidence kept at $EVIDENCE_DIR)"
