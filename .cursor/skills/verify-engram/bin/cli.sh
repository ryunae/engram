#!/usr/bin/env bash
# Run engram-cli against the ACTIVE verification instance. Pass-through args after -- optional.
set -euo pipefail
# shellcheck source=common.sh
source "$(cd "$(dirname "$0")" && pwd)/common.sh"

require_active
assert_not_ops_port "$API_PORT"

# Allow `cli.sh -- today` or `cli.sh today`
if [[ "${1:-}" == "--" ]]; then
  shift
fi
if [[ $# -lt 1 ]]; then
  echo "usage: verify-engram cli -- <engram-cli args...>" >&2
  exit 2
fi

# Global --config must follow the subcommand for this CLI; prefer ENGRAM_CONFIG.
export ENGRAM_CONFIG="$CONFIG"
exec "$CLI_BIN" "$@"
