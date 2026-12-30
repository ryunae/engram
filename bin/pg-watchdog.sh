#!/bin/bash
# pg-watchdog.sh - 이 기기 postgresql@18 감시(1분마다 launchd 가 실행)
# 규칙: 연속 2번 실패하면 재시작, 10분(600초) 안에 3번 재시작했는데 또 필요하면 멈추고 ALERT.
# DB 함수: pg_isready 가 통과하면 API /health 를 5초 한도로 읽는다. 본문에 "functions": false 가 연속 2번이면 ALERT 만 내고
#          재시작하지 않는다(brew 가 Postgres 를 올린 뒤처럼 서버는 답하는데 plpgsql 함수가 모두 실패하는 때. 다시 띄우기는 사람이 정한다).
#          API 에 안 닿거나 본문에 functions 칸이 없으면(옛 API) ALERT 를 내지 않는다.
# 표식(STATE_DIR): pg-maintenance.hold(있으면 아무것도 안 함), halted(자동 재시작 중단), ALERT, NOTICE,
#                  pg-watchdog.failcount, pg-watchdog.funcfail(DB 함수 연속 실패, 2 에서 멈춤), pg-restarts.log(에포크 초 한 줄씩)
# 부팅 직후: 맥이 켜진 지 BOOT_GRACE(120)초 안의 실패는 세지도 기록하지도 않는다. 부팅 때 첫 실행이 Postgres 가
#            뜨는 바로 그 초와 겹쳐 한 번 실패하고, 그것이 "1분 끊김" 사고로 적혔다(2026-11-06~23 의 기록 전부).
# 시험용 환경변수: PG_PORT, PG_RESTART_CMD, STATE_DIR, WATCHDOG_LOG, WATCHDOG_WAIT, WATCHDOG_UPTIME(켜진 지 몇 초인지), BOOT_GRACE,
#                  HEALTH_URL(없으면 설정 파일의 engram_url 에 /health 를 붙인다. 설정도 없으면 DB 함수는 보지 않는다)
# 다른 설치: PGBIN(Postgres 실행 파일 폴더), PG_LAUNCHD_LABEL(Postgres 를 띄우는 launchd 이름표). 없으면 Homebrew postgresql@18
# 장애 기록: STATE_DIR/incidents.tsv 에 fail/ok 한 줄(상태 화면이 읽음). DB 와 무관.
# 본체 판: 설치된 postgres 판과 도는 서버 판이 다르면(brew 가 올림) 알아챈 그 실행에서 백업(engram-dump.sh)을 새로 뜨고 다시 띄운다
#          (사용자 결정 2026-12-10. 옛 서버가 새 판 부품을 읽어 20분쯤 뒤부터 DB 함수가 깨진 일이 있었다, 2026-11-13).
#          다시 띄우기는 pg_ctl stop -m fast 뒤 launchctl kickstart(안 뜨면 한 번 더, 그다음 bootstrap), 뜬 뒤 서버 판과 plpgsql(DO 블록)·API /health 의 DB 함수까지 본다.
#          배포 잠금(~/engram/.deploy.lock)이 있으면 다음 실행으로 미룬다(60분 넘게 남으면 한 번 알림). 이 백업에서는 확장 맞추기를 건너뛴다(ENGRAM_DUMP_NO_EXT).
#          큰 판(첫 숫자)이 다르면, 백업이 실패하면, 다시 띄운 뒤 확인이 안 되면 장애 기록 pg-version fail·ALERT·화면 알림만 내고
#          같은 판 차이로는 다시 시도하지 않는다(표식 pg-watchdog.binver 에 「설치 실행」). 백업이 이미 도는 중(rc 75)이면 다음 실행이 다시 본다.
#          같아지면 표식을 지우고 ok 로 닫는다. $PGBIN 에 postgres·psql 이 없으면 보지 않는다.
#          시험용: ENGRAM_DUMP_CMD(백업 명령, 없으면 이 파일 옆 engram-dump.sh)
# 시작 안내: ENGRAM_BRIEF_FILE·ENGRAM_BRIEF_ACTOR(덤프 plist 와 같은 값)가 있으면 정상일 때마다 engram-dump.sh --brief 를 부른다.
#          바깥 AI 가 읽는 안내 파일이 기억·규칙 변경을 1~2분 안에 따라온다. 없으면 안 부른다(덤프가 하루 1번 쓰는 것만 남는다).
# 할 일 알림: 정상일 때마다 engram-remind.sh 를 부른다(오늘 마감·곧 시작하는 것을 화면 알림으로, 같은 것은 한 번만). ENGRAM_REMIND=0 이면 안 부른다.
#          이 감시의 launchd 이름표를 REMIND_LAUNCHD 로 넘긴다(macOS /bin/bash 는 자식에게 XPC_SERVICE_NAME=0 을 넘긴다).
#          알림이 실패하면(rc 0 아님) 표준 오류 마지막 줄을 장애 기록 remind fail 로 남기고, 다시 되면 ok 로 닫는다.
#          시험용: ENGRAM_REMIND_CMD(없으면 이 파일 옆 engram-remind.sh)
# 비밀 없음. 정상일 땐 파일·로그를 건드리지 않는다.
set -u
umask 077

PGBIN="${PGBIN:-/opt/homebrew/opt/postgresql@18/bin}"
PG_PORT="${PG_PORT:-5432}"
PG_RESTART_CMD="${PG_RESTART_CMD:-}"
STATE_DIR="${STATE_DIR:-$HOME/engram/state}"
LOG="${WATCHDOG_LOG:-$HOME/engram/logs/pg-watchdog.log}"
WAIT="${WATCHDOG_WAIT:-30}"
LABEL="${PG_LAUNCHD_LABEL:-sh.brew.postgresql@18}"
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
UID_N=$(id -u)
WINDOW=600
MAX_RESTARTS=3

CFG="${ENGRAM_HOME:-$HOME/engram}/config/engram.toml"
FAILF="$STATE_DIR/pg-watchdog.failcount"
FUNCF="$STATE_DIR/pg-watchdog.funcfail"
RESTARTS="$STATE_DIR/pg-restarts.log"
HOLD="$STATE_DIR/pg-maintenance.hold"
HALTED="$STATE_DIR/halted"
ALERT="$STATE_DIR/ALERT"
NOTICE="$STATE_DIR/NOTICE"

STATE="$STATE_DIR"
[ -d "$STATE_DIR" ] || { mkdir -p "$STATE_DIR"; chmod 700 "$STATE_DIR"; }

ts() { TZ=Asia/Seoul date '+%Y-%m-%d %H:%M:%S KST'; }
log() { mkdir -p "$(dirname "$LOG")"; echo "$(ts) $*" >> "$LOG"; }
# 장애 기록(상태 화면용). DB 와 무관한 파일이라 Postgres 가 죽어도 남는다. 출처의 직전 줄과 같은 종류·글이면 다시 안 쓴다(매분·매시 실행이 로그를 불리지 않게). 실패해도 본 작업은 안 막는다
incident() { # incident <출처> <fail|ok> <글>
  local f="$STATE/incidents.tsv" last t="${3//[$'\t\n']/ }"
  last=$(awk -F'\t' -v s="$1" '$2==s{l=$3"\t"$4} END{print l}' "$f" 2>/dev/null || true)
  [ "$last" = "$2"$'\t'"$t" ] && return 0
  [ "$2" = ok ] && case "$last" in fail*) ;; *) return 0;; esac
  printf '%s\t%s\t%s\t%s\n' "$(TZ=Asia/Seoul date '+%Y-%m-%dT%H:%M:%S+09:00')" "$1" "$2" "$t" >> "$f" 2>/dev/null || true
}
# 화면 알림. launchd 가 띄운 실행에서만 뜬다(손으로 돌리거나 시험할 때는 안 뜸). 글에 큰따옴표를 넣지 않는다
notify() { case "${XPC_SERVICE_NAME:-}" in *pg-watchdog*) /usr/bin/osascript -e "display notification \"$1\" with title \"Engram 감시\"" >/dev/null 2>&1 || true ;; esac; }
# 본체 판 탐침. Postgres 가 답할 때만 부른다
pgver() { "$PGBIN/psql" -X -At -p "$PG_PORT" -d postgres -c "show server_version" 2>/dev/null | sed -n 's/^\([0-9][0-9.]*\).*/\1/p'; }
binver() {
  local inst run key verf="$STATE_DIR/pg-watchdog.binver" rc data t0 now
  [ -x "$PGBIN/postgres" ] && [ -x "$PGBIN/psql" ] || return 0
  inst=$("$PGBIN/postgres" --version 2>/dev/null | sed -n 's/^postgres (PostgreSQL) \([0-9][0-9.]*\).*/\1/p')
  run=$(pgver)
  [ -n "$inst" ] && [ -n "$run" ] || return 0
  if [ "$inst" = "$run" ]; then
    # 열린 판 바뀜(다시 띄움·큰 판 알림 표식, 또는 배포 잠금 알림 표식)이 있을 때만 닫는다. 손으로 다시 띄워도 닫힌다
    [ -e "$verf" ] || [ -e "$verf.lock" ] || return 0
    # 다시 띄운 뒤 DB 함수가 실패한 채면 닫지 않는다(다시 띄운 뒤 확인과 같은 조건)
    plpgsql_ok && health_ok || return 0
    rm -f "$verf" "$verf.lock"; log "Postgres 판 맞음 $run"; incident pg-version ok "Postgres $run 실행 중(설치본과 같음)"; return 0
  fi
  key="$inst $run"
  [ "$(cat "$verf" 2>/dev/null)" = "$key" ] && return 0
  if [ "${inst%%.*}" != "${run%%.*}" ]; then
    echo "$key" > "$verf"
    binver_alert "Postgres 큰 판이 다름(설치 $inst, 실행 $run). 데이터 옮기기가 필요해 자동으로 다시 띄우지 않음. 사용자 확인 필요"
    return 0
  fi
  # 배포 중이면 미룬다(서버를 멈추면 마이그레이션이 끊기고, 감시 백업이 배포의 백업 확인을 막는다).
  # 잠금이 60분 넘게 남아 있으면(죽은 배포일 수 있다) 이 판 바뀜에 한 번 알린다. 잠금은 사람이 지운다(engram-deploy 와 같음)
  lock="${ENGRAM_HOME:-$HOME/engram}/.deploy.lock"
  if [ -e "$lock" ]; then
    log "Postgres 판 바뀜 설치=$inst 실행=$run: 배포 중이라 다음 실행에서 다시"
    if [ -n "$(find "$lock" -maxdepth 0 -mmin +"${PG_WATCHDOG_LOCK_MIN:-60}" 2>/dev/null)" ] && [ "$(cat "$verf.lock" 2>/dev/null)" != "$key" ]; then
      echo "$key" > "$verf.lock"
      binver_alert "Postgres $inst 설치됨, $run 실행 중. 배포 잠금(~/engram/.deploy.lock)이 ${PG_WATCHDOG_LOCK_MIN:-60}분 넘게 남아 다시 띄우기를 미루는 중. 배포가 죽어 남은 것이면 잠금 폴더를 지워 주세요"
    fi
    return 0
  fi
  rm -f "$verf.lock"
  log "Postgres 판 바뀜 설치=$inst 실행=$run: 백업 뒤 다시 띄움"
  # 확장 맞추기는 건너뛴다(옛 서버에서 ALTER 하지 않고, 매시 백업이 알림과 함께 한다)
  ENGRAM_DUMP_NO_EXT=1 ENGRAM_DUMP_FULL=1 /bin/bash "${ENGRAM_DUMP_CMD:-$(dirname "$0")/engram-dump.sh}" >/dev/null 2>&1; rc=$?
  if [ "$rc" = 75 ]; then log "백업이 이미 도는 중(rc=75). 다음 실행에서 다시"; return 0; fi
  echo "$key" > "$verf"
  incident pg-version fail "Postgres $inst 설치됨, $run 실행 중. 백업 뒤 다시 띄우는 중"
  if [ "$rc" != 0 ]; then
    binver_alert "Postgres $inst 설치됨, $run 실행 중. 백업 실패(rc=$rc)라 다시 띄우지 않음. 개발봇 확인 필요"
    return 0
  fi
  log "백업 끝. 다시 띄움"
  data=$("$PGBIN/psql" -X -At -p "$PG_PORT" -d postgres -c "show data_directory" 2>/dev/null)
  t0=$(date +%s); echo "$t0" >> "$RESTARTS"
  "$PGBIN/pg_ctl" stop -D "$data" -m fast -w -t 60 >/dev/null 2>&1; rc=$?
  # 띄우기: kickstart 두 번, 그래도 안 뜨면 bootstrap 뒤 kickstart. 기다림은 띄운 뒤부터 잰다
  # (launchd 의 KeepAlive 는 Crashed 뿐이라 깨끗이 멈춘 서버를 저절로 다시 띄우지 않는다)
  local how up=0 t1
  for how in kickstart kickstart bootstrap; do
    [ "$how" = bootstrap ] && launchctl bootstrap "gui/$UID_N" "$PLIST" >/dev/null 2>&1
    launchctl kickstart "gui/$UID_N/$LABEL" >/dev/null 2>&1
    t1=$(date +%s)
    until ready; do
      now=$(date +%s); [ $((now - t1)) -ge "$WAIT" ] && break; sleep 2
    done
    if ready; then up=1; break; fi
    log "다시 띄우기($how) 뒤 응답 없음"
  done
  if [ "$up" != 1 ]; then
    binver_alert "Postgres 를 멈췄는데 다시 뜨지 않음(kickstart 두 번·bootstrap 뒤에도 응답 없음, 멈추기 rc=$rc). 개발봇 확인 필요"
    return 0
  fi
  run=$(pgver)
  if [ "$run" != "$inst" ]; then
    binver_alert "Postgres $inst 로 다시 띄웠지만 확인 안 됨(실행 판 ${run:-응답 없음}, 멈추기 rc=$rc). 다시 시도하지 않음. 개발봇 확인 필요"
    return 0
  fi
  if ! plpgsql_ok || ! health_ok; then
    binver_alert "Postgres $inst 로 다시 띄웠지만 DB 함수가 실패함. 다시 시도하지 않음. 개발봇 확인 필요"
    return 0
  fi
  rm -f "$verf"
  echo "[$(ts)] Postgres 판 바뀜으로 자동 재시작 성공 $key→$inst, 걸린 $(( $(date +%s) - t0 ))초" >> "$NOTICE"
  log "Postgres $inst 로 다시 띄움, DB 함수 확인됨"
  incident pg-version ok "Postgres ${key#* }→$inst 다시 띄움(백업 뒤 자동, DB 함수 확인)"
}
# plpgsql 을 부른다(판이 어긋난 서버에서 깨지는 부품, 2026-11-13 의 plpgsql.dylib)
plpgsql_ok() { "$PGBIN/psql" -X -At -p "$PG_PORT" -d postgres -v ON_ERROR_STOP=1 -c 'do $$ begin perform 1; end $$' >/dev/null 2>&1; }
# 판 바뀜 처리가 멈춘 때. 장애 기록·ALERT·화면 알림. 같은 판 차이로는 다시 오지 않는다(표식)
binver_alert() {
  log "ALERT: $1"
  incident pg-version fail "$1"
  { echo "[$(ts)] ALERT Postgres 판 바뀜"; echo "$1"; echo; } >> "$ALERT"
  notify "$1"
}
# API /health 의 DB 함수. 주소가 없거나 API 에 안 닿으면 따지지 않는다(plpgsql 은 DO 블록이 이미 봤다).
# 다시 띄운 직후에는 API 의 옛 연결이 끊겨 있을 수 있어 5번까지(2초 간격) 본다
health_ok() {
  local url="${HEALTH_URL:-}" api body n
  if [ -z "$url" ]; then api=$(url_of engram_url); [ -n "$api" ] || return 0; url="$api/health"; fi
  for n in 1 2 3 4 5; do
    body=$(curl -s -m 5 "$url" 2>/dev/null) || return 0
    case "$body" in *'"functions": false'*) ;; *) return 0 ;; esac
    [ "$n" = 5 ] || { [ "$WAIT" -gt 0 ] && sleep 2; }
  done
  return 1
}
ready() { "$PGBIN/pg_isready" -q -h 127.0.0.1 -p "$PG_PORT" -d postgres -t 5; }
setfail() { local cur; cur=$(cat "$FAILF" 2>/dev/null || echo 0); [ "$cur" = "$1" ] || echo "$1" > "$FAILF"; }
url_of() { sed -n "s/^$1 *= *\"\(.*\)\"/\1/p" "$CFG" 2>/dev/null | head -1; }
# DB 함수 탐침. Postgres 가 답할 때만 부른다. 본문의 "functions": false 는 API 가 쓰는 dumps 의 띄어쓰기 그대로다(시험이 이 모양을 고정)
# API 에 안 닿으면(curl 실패) 한 번 센 것만 지운다(연속이 끊김). 이미 ALERT 를 낸 뒤(2)면 그대로 둔다(API 가 잠깐 내려갔다고 회복으로 적거나 ALERT 를 또 쓰지 않게)
# 답이 왔는데 false 가 아니면(true 거나 칸이 없는 옛 API) 세던 것을 지운다
funcs() {
  local url="${HEALTH_URL:-}" api body cur
  if [ -z "$url" ]; then api=$(url_of engram_url); [ -n "$api" ] || return 0; url="$api/health"; fi
  cur=$(cat "$FUNCF" 2>/dev/null || echo 0)
  body=$(curl -s -m 5 "$url" 2>/dev/null) || { [ "$cur" = 1 ] && rm -f "$FUNCF"; return 0; }
  case "$body" in
    *'"functions": false'*) ;;
    *)
      [ -e "$FUNCF" ] || return 0
      rm -f "$FUNCF"
      if [ "$cur" = 2 ]; then log "DB 함수 회복"; incident pg-watchdog ok "DB 함수 회복"; fi
      return 0 ;;
  esac
  if [ "$cur" != 2 ]; then
    if [ "$cur" != 1 ]; then echo 1 > "$FUNCF"; log "DB 함수 실패(/health functions=false) 연속=1"; return 0; fi
    echo 2 > "$FUNCF"
    {
      echo "[$(ts)] ALERT DB 함수 실패"
      echo "이유: Postgres 는 응답하는데(pg_isready 통과) API /health 가 연속 2번 functions=false"
      echo "영향: DB 함수를 부르는 읽기·쓰기가 db_error. 쓰기 불가."
      echo "할 일: 개발봇이 서버 로그(/opt/homebrew/var/log/postgresql@18.log)에서 plpgsql 줄을 확인 → 사용자 확인 뒤 Postgres 를 다시 띄움. 감시는 이 경우 재시작하지 않음."
      echo
    } >> "$ALERT"
    log "ALERT: DB 함수 실패 연속 2번(재시작 안 함)"
    notify "DB 함수 실패. Postgres 는 응답하지만 쓰기가 안 됩니다. ~/engram/state/ALERT 를 보세요"
  fi
  incident pg-watchdog fail "DB 함수 실패(API /health functions=false, Postgres 는 응답함). 개발봇 확인 필요"
}

# 동시 실행 막기(5분 넘은 lock 은 죽은 실행으로 보고 치움)
LOCK="$STATE_DIR/.pg-watchdog.lock"
if ! mkdir "$LOCK" 2>/dev/null; then
  if [ -n "$(find "$LOCK" -maxdepth 0 -mmin +5 2>/dev/null)" ]; then rmdir "$LOCK" 2>/dev/null; mkdir "$LOCK" 2>/dev/null || exit 0; log "오래된 lock 치움"; else exit 0; fi
fi
trap 'rmdir "$LOCK" 2>/dev/null' EXIT

# (a) 정비 표식
if [ -e "$HOLD" ]; then setfail 0; exit 0; fi

# (b) 정상
if ready; then
  cur=$(cat "$FAILF" 2>/dev/null || echo 0)
  if [ "$cur" != "0" ]; then setfail 0; log "정상 회복(직전 연속 실패 $cur)"; fi
  if [ -e "$HALTED" ]; then rm -f "$HALTED"; log "복구됨: halted 표식 지움(자동 재시작 다시 켜짐)"; fi
  funcs
  binver
  # DB 함수가 실패 중이면 회복이라고 적지 않는다(회복은 funcs 가 적는다)
  [ "$(cat "$FUNCF" 2>/dev/null)" != 2 ] && [ -s "$STATE_DIR/incidents.tsv" ] && incident pg-watchdog ok "Postgres 응답 회복"
  # 시작 안내 파일(ENGRAM_BRIEF_FILE 이 있을 때만): 기억·규칙이 바뀌었으면 그 파일만 다시 쓴다. 판단·기록은 engram-dump.sh --brief 가 한다
  [ -z "${ENGRAM_BRIEF_FILE:-}" ] || /bin/bash "${ENGRAM_DUMP_CMD:-$(dirname "$0")/engram-dump.sh}" --brief >/dev/null 2>&1 || true
  # 할 일 알림. 판단·보낸 기록은 engram-remind.sh 가 한다. 실패해도 감시는 그대로고 까닭만 장애 기록에 남긴다
  if [ "${ENGRAM_REMIND:-1}" != 0 ]; then
    if err=$(REMIND_LAUNCHD="${XPC_SERVICE_NAME:-}" /bin/bash "${ENGRAM_REMIND_CMD:-$(dirname "$0")/engram-remind.sh}" 2>&1 >/dev/null); then
      incident remind ok "할 일 알림 회복"
    else
      err=${err##*$'\n'}; incident remind fail "할 일 알림 실패: ${err:-까닭 없음}"
    fi
  fi
  exit 0
fi

# (c) 실패
# 부팅 직후면 Postgres 가 아직 뜨는 중이다. 다음 실행(1분 뒤)이 다시 본다. 켜진 시각을 못 읽으면 예외 없이 평소대로 센다
up="${WATCHDOG_UPTIME:-}"
if [ -z "$up" ]; then
  boot=$(sysctl -n kern.boottime 2>/dev/null | sed -n 's/.*{ sec = \([0-9][0-9]*\).*/\1/p')
  [ -n "$boot" ] && up=$(( $(date +%s) - boot ))
fi
case "$up" in ''|*[!0-9]*) ;; *) [ "$up" -lt "${BOOT_GRACE:-120}" ] && exit 0;; esac
# halted 면 이미 ALERT 를 냈으니 조용히 끝(로그 안 늘림, 재시작 안 함)
if [ -e "$HALTED" ]; then exit 0; fi
cur=$(cat "$FAILF" 2>/dev/null || echo 0); case "$cur" in ''|*[!0-9]*) cur=0;; esac
n=$((cur+1)); setfail "$n"
log "pg_isready 실패 port=$PG_PORT 연속=$n"
incident pg-watchdog fail "Postgres 응답 없음(pg_isready 실패)"
[ "$n" -lt 2 ] && exit 0

now=$(date +%s)
recent=$(awk -v t=$((now-WINDOW)) '$1+0>=t' "$RESTARTS" 2>/dev/null | wc -l | tr -d ' ')
if [ "$recent" -ge "$MAX_RESTARTS" ]; then
  touch "$HALTED"
  {
    echo "[$(ts)] ALERT postgresql@18 자동 재시작 중단"
    echo "이유: 10분 안에 3번 재시작했는데 또 죽음 (최근 ${WINDOW}초 재시작 ${recent}회, 연속 실패 ${n})"
    echo "영향: 127.0.0.1:${PG_PORT} 지식 DB 접속 불가. engram·백업(engram-dump) 실패."
    echo "할 일: 개발봇이 서버 로그(/opt/homebrew/var/log/postgresql@18.log)로 원인 확인 → 고친 뒤 수동 시작. 정상 확인되면 감시가 halted 를 스스로 지움."
    echo
  } >> "$ALERT"
  log "ALERT: 10분 안 재시작 ${recent}회, 자동 재시작 중단(halted)"
  notify "Postgres 자동 재시작 중단. ~/engram/state/ALERT 를 보세요"
  incident pg-watchdog fail "Postgres 자동 재시작 중단(10분 안 ${MAX_RESTARTS}번 재시작했는데 또 죽음). 개발봇 확인 필요"
  setfail 0
  exit 1
fi

# 재시작
t0=$(date +%s)
echo "$t0" >> "$RESTARTS"
setfail 0
how=""
if [ -n "$PG_RESTART_CMD" ]; then
  $PG_RESTART_CMD; rc=$?; how="PG_RESTART_CMD rc=$rc"
else
  launchctl kickstart "gui/$UID_N/$LABEL" >/dev/null 2>&1; rc=$?; how="kickstart rc=$rc"
  if [ $rc -ne 0 ]; then
    launchctl bootstrap "gui/$UID_N" "$PLIST" >/dev/null 2>&1; brc=$?
    launchctl kickstart "gui/$UID_N/$LABEL" >/dev/null 2>&1; rc=$?
    how="$how, bootstrap rc=$brc, kickstart2 rc=$rc"
  fi
fi
log "재시작 시도($how)"
if [ $rc -ne 0 ]; then
  { echo "[$(ts)] ALERT postgresql@18 재시작 명령 실패"; echo "이유: $how"; echo "영향: 지식 DB 접속 불가."; echo "할 일: 개발봇이 launchctl print gui/$UID_N/$LABEL 로 확인 후 수동 복구."; echo; } >> "$ALERT"
  log "ALERT: 재시작 명령 실패($how)"
  notify "Postgres 재시작 명령 실패. ~/engram/state/ALERT 를 보세요"
  incident pg-watchdog fail "Postgres 재시작 명령 실패. 개발봇 확인 필요"
  exit 1
fi
ok=0
while [ $(( $(date +%s) - t0 )) -lt "$WAIT" ]; do
  if ready; then ok=1; break; fi
  sleep 2
done
secs=$(( $(date +%s) - t0 ))
if [ $ok -eq 1 ]; then
  echo "[$(ts)] 자동 재시작 성공, 걸린 ${secs}초 ($how)" >> "$NOTICE"; log "재시작 성공 ${secs}초"
else
  echo "[$(ts)] 자동 재시작 실패, ${secs}초 안에 응답 없음 ($how)" >> "$NOTICE"; log "재시작 후 ${secs}초 안에 응답 없음"
fi
exit 0
