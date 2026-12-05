#!/bin/bash
# 내보내기 + (설정돼 있으면) 암호화 사본을 Drive 폴더에 둔다.
# 사본은 먼저 이 맥의 임시 폴더에서 암호화해 확인한 뒤에만 Drive 로 옮긴다. Drive 폴더에는 완성된 파일만 들어간다.
# Drive 쪽 작업(마운트 확인·폴더 만들기·복사)은 시간 제한이 있다(ENGRAM_DRIVE_COPY_TIMEOUT, 기본 300초). 먹통 마운트에서 멈추지 않고 COPY FAIL 시간 초과 를 남기고 끝낸다.
# launchd 로 돌다 실패하면 화면 알림도 띄운다(손으로 돌릴 때는 안 띄움).
# 종료 코드: 0 / 내보내기 실패 코드 그대로 / 4 암호화 실패 / 5 Drive 복사 실패
set -euo pipefail
umask 077

AGE=/opt/homebrew/bin/age
OPS="$HOME/engram"
LOG="$OPS/logs/engram-export.log"
PUBFILE="${ENGRAM_AGE_PUB:-$OPS/keys/engram-backup-age-public.txt}"
DRIVE_DIR="${ENGRAM_DRIVE_DIR:-}"
COPY=engram-export.tar.age

STATE="$OPS/state"
mkdir -p "$OPS/logs" "$STATE"
log() { echo "$(TZ=Asia/Seoul date '+%Y-%m-%d %H:%M:%S KST') $*" >> "$LOG"; }
run_export() { "$OPS/current/engram-export" "$@"; }
is_age() { [ "$(head -c 22 "$1")" = "age-encryption.org/v1" ]; }

# 장애 기록(상태 화면용). DB 와 무관한 파일이라 Postgres 가 죽어도 남는다. 출처의 직전 줄과 같은 종류·글이면 다시 안 쓴다(매분·매시 실행이 로그를 불리지 않게). 실패해도 본 작업은 안 막는다
incident() { # incident <출처> <fail|ok> <글>
  local f="$STATE/incidents.tsv" last t="${3//[$'\t\n']/ }"
  last=$(awk -F'\t' -v s="$1" '$2==s{l=$3"\t"$4} END{print l}' "$f" 2>/dev/null || true)
  [ "$last" = "$2"$'\t'"$t" ] && return 0
  [ "$2" = ok ] && case "$last" in fail*) ;; *) return 0;; esac
  printf '%s\t%s\t%s\t%s\n' "$(TZ=Asia/Seoul date '+%Y-%m-%dT%H:%M:%S+09:00')" "$1" "$2" "$t" >> "$f" 2>/dev/null || true
}
notify() { case "${XPC_SERVICE_NAME:-}" in *engram-export*) /usr/bin/osascript -e "display notification \"$1\" with title \"Engram 내보내기\"" >/dev/null 2>&1 || true ;; esac; }
LOCAL=""
cleanup() {
  rc=$?
  [ -z "$LOCAL" ] || rm -rf "$LOCAL"
  if [ "$rc" -eq 0 ]; then incident export ok "내보내기 성공"
  else incident export fail "내보내기 실패 rc=$rc(engram-export.log 참고)"; notify "내보내기 실패 rc=$rc. ~/engram/logs/engram-export.log 를 보세요"; fi
  exit "$rc"
}
trap cleanup EXIT

# 시간 제한 감시(macOS 에는 timeout 이 없음): 백그라운드로 돌리고 1초마다 kill -0 로 보다가, 초과하면 TERM 뒤 KILL. 초과는 124.
# KILL 도 안 듣는 먹통 마운트 프로세스를 wait 하면 같이 멈추므로 초과 뒤에는 wait 하지 않고 버려 둔다.
watchdog() {
  _w=$1; shift
  "$@" & _p=$!
  _i=0
  while kill -0 "$_p" 2>/dev/null; do
    if [ "$_i" -ge "$_w" ]; then
      pkill -TERM -P "$_p" 2>/dev/null || true; kill -TERM "$_p" 2>/dev/null || true; sleep 1
      pkill -KILL -P "$_p" 2>/dev/null || true; kill -KILL "$_p" 2>/dev/null || true
      return 124
    fi
    sleep 1; _i=$((_i+1))
  done
  wait "$_p"
}
budget() { case "$1" in ''|*[!0-9]*) echo "$2";; *) echo "$1";; esac; }

rc=0; out=$(run_export 2>&1) || rc=$?
log "EXPORT rc=$rc ${out//$'\n'/ }"
[ "$rc" -eq 0 ] || exit "$rc"
DIR=$(run_export --print-dir)
[ -n "$DIR" ] || exit 0
[ -n "$DRIVE_DIR" ] || { log "COPY SKIP ENGRAM_DRIVE_DIR 없음"; exit 0; }

[ -x "$AGE" ] || { log "ENCRYPT FAIL age 없음"; exit 4; }
[ -s "$PUBFILE" ] || { log "ENCRYPT FAIL 공개키 파일 없음"; exit 4; }
RECIP="$(cat "$PUBFILE")"
case "$RECIP" in age1*) ;; *) log "ENCRYPT FAIL 공개키 형식 이상"; exit 4;; esac

# 1) 이 맥 안에서 암호화하고 확인한다(Drive 는 아직 안 건드림)
mkdir -p "$OPS/tmp"; chmod 700 "$OPS/tmp"
LOCAL=$(mktemp -d "$OPS/tmp/export-copy.XXXXXX")
if tar -c -h --no-mac-metadata -f - -C "$(dirname "$DIR")" "$(basename "$DIR")" | "$AGE" -r "$RECIP" -o "$LOCAL/$COPY" && [ -s "$LOCAL/$COPY" ] && is_age "$LOCAL/$COPY"; then
  :
else
  log "ENCRYPT FAIL 사본"; exit 4
fi
BYTES=$(stat -f %z "$LOCAL/$COPY")

# 2) Drive 로 옮긴다: 임시 이름(.part)으로 복사한 뒤 이름을 바꾼다. 시간 제한 안에서만.
drive_copy() {
  [ -d "$(dirname "$DRIVE_DIR")" ] || { log "COPY FAIL 마운트 없음"; exit 5; }
  mkdir -p "$DRIVE_DIR" || { log "COPY FAIL 사본 폴더"; exit 5; }
  P="$DRIVE_DIR/.$COPY.part"
  if cp "$LOCAL/$COPY" "$P" && mv "$P" "$DRIVE_DIR/$COPY"; then
    log "COPY OK $COPY bytes=$BYTES"
  else
    rm -f "$P"; log "COPY FAIL 옮김"; exit 5
  fi
}
CRC=0
watchdog "$(budget "${ENGRAM_DRIVE_COPY_TIMEOUT:-}" 300)" drive_copy </dev/null 2>/dev/null || CRC=$?   # 2>/dev/null: 셸의 "Terminated" 알림이 launchd 로그에 안 섞이게
if [ "$CRC" -eq 124 ]; then
  log "COPY FAIL 시간 초과"
  watchdog 10 rm -f "$DRIVE_DIR/.$COPY.part" </dev/null >/dev/null 2>&1 || true
  exit 5
fi
[ "$CRC" -eq 0 ] || exit "$CRC"
