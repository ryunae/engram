#!/usr/bin/env bash
# Read-only check: is the ACTIVE verification instance worth driving?
set -euo pipefail
# shellcheck source=common.sh
source "$(cd "$(dirname "$0")" && pwd)/common.sh"

require_active
assert_not_ops_port "$API_PORT"
assert_rt_db "$DB_NAME"

FAIL=0
note() { printf 'doctor: %s\n' "$*"; }
bad() { printf 'doctor FAIL: %s\n' "$*" >&2; FAIL=1; }

if ! kill -0 "$API_PID" 2>/dev/null; then
  bad "API_PID $API_PID is not running"
else
  note "pid $API_PID alive"
fi

# Port must be owned by our PID (lsof may be missing; fall back to connect + pid file).
if command -v lsof >/dev/null 2>&1; then
  owners="$(lsof -nP -iTCP:"$API_PORT" -sTCP:LISTEN 2>/dev/null | awk 'NR>1 {print $2}' | sort -u | tr '\n' ' ')"
  if [[ -z "${owners// }" ]]; then
    bad "nothing listening on $API_PORT"
  elif [[ " $owners " != *" $API_PID "* ]]; then
    bad "port $API_PORT listeners ($owners) do not include API_PID $API_PID"
  else
    note "port $API_PORT owned by $API_PID"
  fi
else
  if ! python3 -c "import socket; s=socket.create_connection(('127.0.0.1', int('$API_PORT')), 1); s.close()"; then
    bad "cannot connect to 127.0.0.1:$API_PORT"
  else
    note "port $API_PORT accepts connections"
  fi
fi

if [[ ! -x "$CLI_BIN" ]]; then
  bad "CLI_BIN missing: $CLI_BIN"
else
  note "cli $CLI_BIN"
fi

STATUS_OUT="$(ENGRAM_CONFIG="$CONFIG" "$CLI_BIN" status 2>&1)" || true
STATUS_RC=$?
# status may exit non-zero on 503 with body; require db up text ("DB 켜짐").
if printf '%s' "$STATUS_OUT" | grep -q '^DB 켜짐$'; then
  note "status reports DB 켜짐"
else
  JSON_OUT="$(ENGRAM_CONFIG="$CONFIG" "$CLI_BIN" status --json 2>&1)" || true
  if printf '%s' "$JSON_OUT" | grep -Eq '"db"[[:space:]]*:[[:space:]]*"up"'; then
    note "status --json db=up"
  else
    bad "status does not report db up (rc=$STATUS_RC)"
    printf '%s\n' "$STATUS_OUT" | sed -n '1,20p' >&2
  fi
fi

# Config engram_url must point at our port.
if ! grep -q "engram_url = \"http://127.0.0.1:${API_PORT}\"" "$CONFIG"; then
  bad "config engram_url is not this instance's port"
else
  note "config engram_url matches port $API_PORT"
fi

if [[ ! "$DB_NAME" =~ ^rt_verify_ ]]; then
  bad "DB_NAME $DB_NAME is not an rt_verify_ isolation name"
else
  note "db $DB_NAME"
fi

if [[ $FAIL -ne 0 ]]; then
  echo "verify-engram doctor: FAIL" >&2
  exit 1
fi
echo "verify-engram doctor: OK (run_id=$RUN_ID port=$API_PORT db=$DB_NAME)"
exit 0
