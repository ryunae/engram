#!/usr/bin/env bash
# Capture command + stdout/stderr/exit into the ACTIVE run's evidence dir.
# Usage: evidence.sh <label> -- <command...>
#        evidence.sh <label> --stdin <file> -- <command...>   # feed stdin from file
set -euo pipefail
# shellcheck source=common.sh
source "$(cd "$(dirname "$0")" && pwd)/common.sh"

require_active

LABEL=""
STDIN_FILE=""
ARGS=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --stdin)
      STDIN_FILE="$2"
      shift 2
      ;;
    --)
      shift
      ARGS+=("$@")
      break
      ;;
    *)
      if [[ -z "$LABEL" ]]; then
        LABEL="$1"
        shift
      else
        echo "usage: evidence.sh <label> [--stdin file] -- <command...>" >&2
        exit 2
      fi
      ;;
  esac
done

if [[ -z "$LABEL" || ${#ARGS[@]} -eq 0 ]]; then
  echo "usage: evidence.sh <label> [--stdin file] -- <command...>" >&2
  exit 2
fi

SAFE="$(printf '%s' "$LABEL" | tr -cs 'A-Za-z0-9._-' '_' | sed 's/^_//;s/_$//')"
DIR="$EVIDENCE_DIR/$SAFE"
mkdir -p "$DIR"
stamp="$(TZ=Asia/Seoul date +%Y-%m-%dT%H:%M:%S+09:00)"

{
  echo "label=$LABEL"
  echo "at=$stamp"
  echo "cwd=$(pwd)"
  echo "run_id=$RUN_ID"
  echo "api_port=$API_PORT"
  echo "db=$DB_NAME"
  printf 'argv='
  printf '%q ' "${ARGS[@]}"
  echo
} >"$DIR/meta.txt"

set +e
if [[ -n "$STDIN_FILE" ]]; then
  cp "$STDIN_FILE" "$DIR/stdin.txt"
  "${ARGS[@]}" <"$STDIN_FILE" >"$DIR/stdout.txt" 2>"$DIR/stderr.txt"
  RC=$?
else
  "${ARGS[@]}" >"$DIR/stdout.txt" 2>"$DIR/stderr.txt"
  RC=$?
fi
set -e
printf '%s\n' "$RC" >"$DIR/exit_code.txt"

echo "verify-engram evidence: wrote $DIR (exit $RC)"
exit 0
