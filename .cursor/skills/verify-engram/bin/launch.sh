#!/usr/bin/env bash
# Start an isolated Engram API + rt_ DB for verification. Never touches knowledge or ops ports.
set -euo pipefail
# shellcheck source=common.sh
source "$(cd "$(dirname "$0")" && pwd)/common.sh"

ROOT="$(repo_root)"
BASE="$(base_config)"
if [[ ! -f "$BASE" ]]; then
  echo "verify-engram launch: base config missing at $BASE (set ENGRAM_TEST_CONFIG)" >&2
  exit 2
fi

if [[ -f "$(active_file)" ]]; then
  echo "verify-engram launch: ACTIVE instance exists; run cleanup first" >&2
  exit 2
fi

API_BIN="$(find_bin engram)"
CLI_BIN="$(find_bin engram-cli)"
MIGRATE_BIN="$(find_bin engram-migrate)"

RUN_ID="$(TZ=Asia/Seoul date +%Y%m%d-%H%M%S)-$$"
RUN_DIR="$(runs_root)/run/${RUN_ID}"
EVIDENCE_DIR="$(evidence_root)/${RUN_ID}"
mkdir -p "$RUN_DIR" "$EVIDENCE_DIR" "$RUN_DIR/state" "$RUN_DIR/tmp"

API_PORT="$(pick_free_port)"
assert_not_ops_port "$API_PORT"
DB_NAME="rt_verify_${RUN_ID//-/_}"
# Postgres names: lowercase only; collapse leftover punctuation.
DB_NAME="$(printf '%s' "$DB_NAME" | tr '[:upper:]' '[:lower:]' | tr -cd 'a-z0-9_')"
assert_rt_db "$DB_NAME"

HOST="$(/usr/sbin/scutil --get LocalHostName)"
CONFIG="$RUN_DIR/engram.toml"

python3 - "$BASE" "$CONFIG" "$DB_NAME" "$API_PORT" "$RUN_DIR" "$HOST" <<'PY'
import sys, tomllib
from pathlib import Path

base_path, out_path, db_name, api_port, run_dir, host = sys.argv[1:7]
raw = tomllib.loads(Path(base_path).expanduser().read_text())
db = dict(raw["db"])
db["name"] = db_name
paths = {
    "state_dir": f"{run_dir}/state",
    "backup_dir": f"{run_dir}/backup",
    "tmp_dir": f"{run_dir}/tmp",
}
# Minimal actor set for verification; keep owner_actor usable.
actors = ["mybot", "user", "cursor", "claude-code"]
lines = [
    f'primary_host = "{host}"',
    f'epoch = {raw["epoch"] if isinstance(raw["epoch"], int) else int(raw["epoch"])}',
    f'engram_url = "http://127.0.0.1:{api_port}"',
    "engram_allowed_hosts = []",
    f'status_url = "http://127.0.0.1:{api_port}"',
    "engram_actors = [" + ", ".join(f'"{a}"' for a in actors) + "]",
    'owner_actor = "user"',
    "engram_require_via = false",
    'bot_new_tags = ""',
    'models_url = ""',
    "models = false",
    "",
    "[db]",
]
for k, v in db.items():
    if isinstance(v, bool):
        lines.append(f"{k} = {'true' if v else 'false'}")
    elif isinstance(v, int):
        lines.append(f"{k} = {v}")
    else:
        lines.append(f'{k} = "{v}"')
lines += ["", "[paths]"]
for k, v in paths.items():
    lines.append(f'{k} = "{v}"')
lines += [
    "",
    "[status]",
    "tailnet = false",
    'tailscale_bin = "/Applications/Tailscale.app/Contents/MacOS/Tailscale"',
    "edit_devices = []",
    'dev_root = ""',
]
Path(out_path).write_text("\n".join(lines) + "\n")
PY

echo "verify-engram: creating DB $DB_NAME"
admin_psql "$BASE" postgres "select pg_terminate_backend(pid) from pg_stat_activity where datname = '${DB_NAME}'" >/dev/null || true
admin_psql "$BASE" postgres "drop database if exists ${DB_NAME}" >/dev/null || true
OWNER="$(python3 -c "import tomllib;from pathlib import Path;print(tomllib.loads(Path('$BASE').expanduser().read_text())['db']['user'])")"
admin_psql "$BASE" postgres "create database ${DB_NAME} owner ${OWNER}"
admin_psql "$BASE" "$DB_NAME" "create extension vector; create extension pgroonga"

echo "verify-engram: migrating $DB_NAME"
"$MIGRATE_BIN" --config "$CONFIG" --db "$DB_NAME"

echo "verify-engram: starting API on 127.0.0.1:${API_PORT}"
: >"$RUN_DIR/api.log"
# New session so agent/shell teardown does not SIGHUP the API (tmux optional).
API_PID="$(
  python3 - "$API_BIN" "$CONFIG" "$DB_NAME" "$API_PORT" "$HOST" "$RUN_DIR/api.log" <<'PY'
import os, subprocess, sys
api_bin, config, db, port, host, log_path = sys.argv[1:7]
log = open(log_path, "ab", buffering=0)
env = os.environ.copy()
env["ENGRAM_SELF_HOST"] = host
env.pop("ENGRAM_MODELS", None)
proc = subprocess.Popen(
    [api_bin, "--config", config, "--db", db, "--port", port],
    stdin=subprocess.DEVNULL,
    stdout=log,
    stderr=log,
    env=env,
    start_new_session=True,
    close_fds=True,
)
print(proc.pid)
PY
)"
echo "$API_PID" >"$RUN_DIR/api.pid"

if ! wait_http "$API_PORT" "/health" 30; then
  echo "verify-engram: API failed to become ready; last log:" >&2
  tail -n 40 "$RUN_DIR/api.log" >&2 || true
  kill "$API_PID" 2>/dev/null || true
  wait "$API_PID" 2>/dev/null || true
  admin_psql "$BASE" postgres "select pg_terminate_backend(pid) from pg_stat_activity where datname = '${DB_NAME}'" >/dev/null || true
  admin_psql "$BASE" postgres "drop database if exists ${DB_NAME}" >/dev/null || true
  exit 1
fi

# Usable means health reports db up (not merely TCP accept).
python3 - "$API_PORT" <<'PY'
import json, socket, sys
port = int(sys.argv[1])
req = b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
s = socket.create_connection(("127.0.0.1", port), timeout=2)
s.sendall(req)
data = b""
while True:
    c = s.recv(4096)
    if not c:
        break
    data += c
s.close()
body = data.split(b"\r\n\r\n", 1)[-1]
h = json.loads(body.decode())
db = h.get("db")
ok = db in (True, "up", "ok") or (isinstance(db, dict) and db.get("ok"))
# Engram health uses string "up" / bools for embed/rerank.
if isinstance(db, str):
    ok = db == "up"
elif isinstance(db, bool):
    ok = db
if not ok:
    raise SystemExit(f"health db not up: {h}")
print(json.dumps(h, ensure_ascii=False))
PY

cat >"$(active_file)" <<EOF
RUN_ID=$RUN_ID
RUN_DIR=$RUN_DIR
EVIDENCE_DIR=$EVIDENCE_DIR
API_PORT=$API_PORT
DB_NAME=$DB_NAME
CONFIG=$CONFIG
API_PID=$API_PID
API_BIN=$API_BIN
CLI_BIN=$CLI_BIN
BASE_CONFIG=$BASE
REPO_ROOT=$ROOT
LAUNCHED_AT=$(TZ=Asia/Seoul date +%Y-%m-%dT%H:%M:%S+09:00)
EOF

{
  echo "run_id=$RUN_ID"
  echo "api=http://127.0.0.1:${API_PORT}"
  echo "db=$DB_NAME"
  echo "config=$CONFIG"
  echo "evidence=$EVIDENCE_DIR"
  echo "pid=$API_PID"
} | tee "$EVIDENCE_DIR/00-launch.txt"

echo "verify-engram launch: ready (run_id=$RUN_ID port=$API_PORT db=$DB_NAME)"
