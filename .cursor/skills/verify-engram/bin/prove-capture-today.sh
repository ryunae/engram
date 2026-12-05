#!/usr/bin/env bash
# Drive the capture-today feature once against the ACTIVE instance and write proof artifacts.
set -euo pipefail
BIN="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=common.sh
source "$BIN/common.sh"

require_active
"$BIN/doctor.sh"

DAY="$(TZ=Asia/Seoul date +%Y-%m-%d)"
NOW="$(TZ=Asia/Seoul date +%Y-%m-%dT%H:%M:%S+09:00)"
TITLE="verify-engram proof task ${RUN_ID}"
SOURCE_KEY="mybot:verify:${RUN_ID}:capture1"
JSON="$RUN_DIR/capture-today.json"

cat >"$JSON" <<EOF
{"actor": "mybot", "source_key": "${SOURCE_KEY}", "said_by": "user",
 "text": "오늘 ${TITLE} 해야 해",
 "occurred_at": "${NOW}",
 "items": [{"kind": "task", "title": "${TITLE}", "day": "${DAY}"}]}
EOF

export ENGRAM_CONFIG="$CONFIG"

"$BIN/evidence.sh" capture-action --stdin "$JSON" -- \
  "$CLI_BIN" capture --file "$JSON"

CAP_RC="$(cat "$EVIDENCE_DIR/capture-action/exit_code.txt")"
if [[ "$CAP_RC" != "0" ]]; then
  echo "prove-capture-today: capture failed rc=$CAP_RC" >&2
  cat "$EVIDENCE_DIR/capture-action/stderr.txt" >&2 || true
  exit 1
fi

"$BIN/evidence.sh" today-after-capture -- \
  "$CLI_BIN" today

TODAY_RC="$(cat "$EVIDENCE_DIR/today-after-capture/exit_code.txt")"
if [[ "$TODAY_RC" != "0" ]]; then
  echo "prove-capture-today: today failed rc=$TODAY_RC" >&2
  exit 1
fi
if ! grep -Fq "$TITLE" "$EVIDENCE_DIR/today-after-capture/stdout.txt"; then
  echo "prove-capture-today: today output missing title '$TITLE'" >&2
  cat "$EVIDENCE_DIR/today-after-capture/stdout.txt" >&2
  exit 1
fi

# Parse id and version from today line (… · id N · vM)
LINE="$(grep -F "$TITLE" "$EVIDENCE_DIR/today-after-capture/stdout.txt" | head -n1)"
ITEM_ID="$(printf '%s' "$LINE" | sed -n 's/.*· id \([0-9][0-9]*\) ·.*/\1/p')"
ITEM_V="$(printf '%s' "$LINE" | sed -n 's/.*· v\([0-9][0-9]*\).*/\1/p')"
if [[ -z "$ITEM_ID" || -z "$ITEM_V" ]]; then
  echo "prove-capture-today: could not parse id/version from: $LINE" >&2
  exit 1
fi
printf 'item_id=%s\nversion=%s\ntitle=%s\n' "$ITEM_ID" "$ITEM_V" "$TITLE" >"$EVIDENCE_DIR/parsed-item.txt"

"$BIN/evidence.sh" get-after-capture -- \
  "$CLI_BIN" get "$ITEM_ID"

if ! grep -Fq "$TITLE" "$EVIDENCE_DIR/get-after-capture/stdout.txt"; then
  echo "prove-capture-today: get missing title" >&2
  exit 1
fi

{
  echo "feature=capture-today"
  echo "proven_at=$NOW"
  echo "day=$DAY"
  echo "title=$TITLE"
  echo "item_id=$ITEM_ID"
  echo "version=$ITEM_V"
  echo "source_key=$SOURCE_KEY"
  echo "result=PASS"
} | tee "$EVIDENCE_DIR/PROOF.txt"

echo "prove-capture-today: PASS (id=$ITEM_ID v=$ITEM_V)"
