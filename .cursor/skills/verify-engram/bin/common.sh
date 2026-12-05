#!/usr/bin/env bash
# Shared paths and guards for verify-engram. Sourced by other helpers; not run alone.
set -euo pipefail

OPS_PORTS="8765 8766 8768"

skill_root() {
  cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd
}

repo_root() {
  # bin/ → verify-engram/ → skills/ → .cursor/ → checkout root
  local here
  here="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
  if [[ ! -f "$here/Cargo.toml" ]] || ! grep -q '^\[workspace\]' "$here/Cargo.toml" 2>/dev/null; then
    echo "verify-engram: run from the Engram checkout (Cargo.toml workspace missing at $here)" >&2
    exit 2
  fi
  printf '%s\n' "$here"
}

# Active run pointer lives under the checkout's gitignored tmp/.
runs_root() {
  printf '%s/tmp/verify-engram\n' "$(repo_root)"
}

active_file() {
  printf '%s/ACTIVE\n' "$(runs_root)"
}

# Evidence survives instance cleanup. Named path for the skill.
evidence_root() {
  printf '%s/evidence\n' "$(runs_root)"
}

require_active() {
  local f
  f="$(active_file)"
  if [[ ! -f "$f" ]]; then
    echo "verify-engram: no active instance (run launch first)" >&2
    exit 2
  fi
  # shellcheck disable=SC1090
  source "$f"
  : "${RUN_ID:?}" "${RUN_DIR:?}" "${EVIDENCE_DIR:?}" "${API_PORT:?}" "${DB_NAME:?}" "${CONFIG:?}" "${API_PID:?}"
}

assert_not_ops_port() {
  local p="$1"
  case " $OPS_PORTS " in
    *" $p "*)
      echo "verify-engram: refused ops port $p (never use 8765/8766/8768)" >&2
      exit 2
      ;;
  esac
}

assert_rt_db() {
  local n="$1"
  if [[ ! "$n" =~ ^rt_[a-z0-9_]+$ ]]; then
    echo "verify-engram: refused DB name '$n' (must match rt_[a-z0-9_]+)" >&2
    exit 2
  fi
  case "$n" in
    knowledge|engram_restore_check)
      echo "verify-engram: refused production DB name" >&2
      exit 2
      ;;
  esac
}

base_config() {
  if [[ -n "${ENGRAM_TEST_CONFIG:-}" ]]; then
    printf '%s\n' "$ENGRAM_TEST_CONFIG"
    return
  fi
  printf '%s\n' "${HOME}/engram/config/engram.toml"
}

find_bin() {
  local name="$1"
  local root
  root="$(repo_root)"
  if [[ -n "${ENGRAM_BIN_DIR:-}" && -x "${ENGRAM_BIN_DIR}/${name}" ]]; then
    printf '%s\n' "${ENGRAM_BIN_DIR}/${name}"
    return
  fi
  if [[ -x "$root/target/release/${name}" ]]; then
    printf '%s\n' "$root/target/release/${name}"
    return
  fi
  if [[ -x "$root/target/debug/${name}" ]]; then
    printf '%s\n' "$root/target/debug/${name}"
    return
  fi
  echo "verify-engram: missing binary ${name} (build with: cargo build --release --locked -j 4 -p engram-api -p engram-cli -p engram-ops)" >&2
  exit 2
}

pg_bin() {
  python3 - "$1" <<'PY'
import sys, tomllib
from pathlib import Path
raw = tomllib.loads(Path(sys.argv[1]).expanduser().read_text())
print(raw["db"]["pg_bin"])
PY
}

admin_psql() {
  local cfg="$1" db="$2" sql="$3"
  local bin
  bin="$(pg_bin "$cfg")"
  "$bin/psql" -X -At -v ON_ERROR_STOP=1 -d "$db" -c "$sql"
}

pick_free_port() {
  # Same band as engram-testkit (avoid macOS ephemeral >=49152). Probe by connect, do not bind.
  python3 - <<'PY'
import os, socket
ops = {8765, 8766, 8768}
start = (os.getpid() * 7919) % 25000
for i in range(25000):
    p = 20000 + (start + i) % 25000
    if p in ops:
        continue
    try:
        socket.create_connection(("127.0.0.1", p), timeout=0.05).close()
    except OSError:
        print(p)
        break
else:
    raise SystemExit("no free port in 20000..44999 outside ops ports")
PY
}

wait_http() {
  local port="$1" path="$2" secs="${3:-20}"
  assert_not_ops_port "$port"
  python3 - "$port" "$path" "$secs" <<'PY'
import socket, sys, time
port, path, secs = int(sys.argv[1]), sys.argv[2], float(sys.argv[3])
deadline = time.time() + secs
req = f"GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n".encode()
last = ""
while time.time() < deadline:
    try:
        s = socket.create_connection(("127.0.0.1", port), timeout=0.5)
        s.sendall(req)
        data = b""
        while True:
            chunk = s.recv(4096)
            if not chunk:
                break
            data += chunk
        s.close()
        text = data.decode("utf-8", "replace")
        last = text[:200]
        if "HTTP/1.1 200" in text or "HTTP/1.0 200" in text or '"db"' in text:
            sys.exit(0)
    except OSError as e:
        last = str(e)
    time.sleep(0.1)
print(f"verify-engram: port {port}{path} not ready in {secs}s: {last}", file=sys.stderr)
sys.exit(1)
PY
}
