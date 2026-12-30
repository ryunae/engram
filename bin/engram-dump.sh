#!/bin/bash
# engram-dump.sh v2 - knowledge DB 암호화 덤프 + 매니페스트 + Drive 하루 1번 복사 (S0)
# 사용: ENGRAM_DB=knowledge ENGRAM_BACKUP_DIR=~/engram/backups ~/engram/bin/engram-dump.sh
# 접속: 로컬 peer 소켓(비밀번호 안 씀).
# 암호화: age 공개키로만. 결과는 *.age 만 남고, 평문은 암호화 성공 시 지움.
#   암호화 실패 시 평문도 지우고 로그에 ENCRYPT FAIL, rc=4 로 끝냄.
#   강제 종료·전원 끊김으로 남은 평문 임시 파일은 다음 실행이 lock 을 잡은 뒤 치운다.
# 덤프와 질의는 잠금을 60초 넘게 기다리지 않는다. 멈춘 채 안 끝나면 launchd 가 다음 시각에도 띄우지 않아 백업이 말없이 끊긴다.
# Drive: ENGRAM_DRIVE_DIR 이 있을 때만 .age 를 복사한다. 개인 경로는 이 파일에 적지 않는다.
# 개발 문서: ENGRAM_DOCS_DIR(저장소 docs/ 처럼 git 에 없는 폴더)이 있으면 하루 1번 docs-<날짜>.tar.age 로 묶어 같은 길(Drive 복사·정리)에 태운다.
#   비었으면 아무것도 안 한다. 폴더가 없거나 묶기에 실패하면 DOCS SKIP·DOCS ERROR 한 줄과 장애 기록 docs-backup fail 을 남기고 덤프는 그대로다. 묶음이 생기면 ok 로 닫는다.
# 시작 안내: ENGRAM_BRIEF_FILE·ENGRAM_BRIEF_ACTOR(remote 토큰 이름표)가 있으면 하루 1번 engram-cli brief 를 그 파일에 평문으로 덮어쓴다(바깥 AI 가 읽는 한 장). 자세한 것은 c3.
#   `engram-dump.sh --brief` 는 덤프 없이 그 파일만 본다: 글이 바뀌었을 때만 다시 쓴다(감시가 1분마다 부른다).
# 그림 표: 시간별 덤프는 보통 core.images 의 내용을 뺀다(가벼운 덤프). 하루 첫 덤프와 새 그림이 들어온 뒤의 덤프는 다 뜬다. 자세한 것은 a0.
# 로컬 보관 정리는 engram-prune(launchd 따로). Drive 보관 정리는 하루 첫 Drive 복사 성공 뒤 engram-prune --drive --apply 를 한 번 부른다.
#   engram-prune 은 배포한 Rust 실행 파일 ~/engram/current/engram-prune 이다.
#   그 정리가 실패해도 DRIVE PRUNE FAIL 만 남기고 덤프 결과(rc·매니페스트)는 그대로다.
# Drive 복사(ENGRAM_DRIVE_COPY_TIMEOUT, 기본 300초)와 정리(ENGRAM_DRIVE_PRUNE_TIMEOUT, 기본 180초)는 시간 제한이 있다. 먹통 마운트가 lock 을 붙들지 않게 넘으면 끊고 DRIVE FAIL 시간 초과 / DRIVE PRUNE FAIL 시간 초과 를 남긴다.
set -euo pipefail
umask 077

PGBIN="${PGBIN:-/opt/homebrew/opt/postgresql@18/bin}"
AGE=/opt/homebrew/bin/age
DB="${ENGRAM_DB:-knowledge}"
OPS="$HOME/engram"
OUT="${ENGRAM_BACKUP_DIR:-$OPS/backups}"
LOG="$OPS/logs/engram-dump.log"
STATE="$OPS/state"
PUBFILE="${ENGRAM_AGE_PUB:-$OPS/keys/engram-backup-age-public.txt}"
DRIVE_DIR="${ENGRAM_DRIVE_DIR:-}"
DOCS_DIR="${ENGRAM_DOCS_DIR:-}"
PRUNE="$OPS/current/engram-prune"

mkdir -p "$OUT" "$OPS/logs" "$STATE"
chmod 700 "$OUT" "$STATE"

log() { echo "$(TZ=Asia/Seoul date '+%Y-%m-%d %H:%M:%S KST') db=$DB $*" >> "$LOG"; }

# 장애 기록(상태 화면용). DB 와 무관한 파일이라 Postgres 가 죽어도 남는다. 출처의 직전 줄과 같은 종류·글이면 다시 안 쓴다(매분·매시 실행이 로그를 불리지 않게). 실패해도 본 작업은 안 막는다
incident() { # incident <출처> <fail|ok> <글>
  local f="$STATE/incidents.tsv" last t="${3//[$'\t\n']/ }"
  last=$(awk -F'\t' -v s="$1" '$2==s{l=$3"\t"$4} END{print l}' "$f" 2>/dev/null || true)
  [ "$last" = "$2"$'\t'"$t" ] && return 0
  [ "$2" = ok ] && case "$last" in fail*) ;; *) return 0;; esac
  printf '%s\t%s\t%s\t%s\n' "$(TZ=Asia/Seoul date '+%Y-%m-%dT%H:%M:%S+09:00')" "$1" "$2" "$t" >> "$f" 2>/dev/null || true
}
fsize() { stat -f %z "$1"; }
# 시간 제한 감시(macOS 에는 timeout 이 없음): 백그라운드로 돌리고 1초마다 kill -0 로 보다가, 초과하면 TERM 뒤 KILL. 초과는 124.
# 먹통 마운트에서 KILL 도 안 듣는 프로세스를 wait 하면 같이 멈추므로 초과 뒤에는 wait 하지 않고 버려 둔다.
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
# 예산(초)은 환경변수로, 숫자가 아니면 기본값
budget() { case "$1" in ''|*[!0-9]*) echo "$2";; *) echo "$1";; esac; }

# (c3) 바깥에 주는 시작 안내(brief) 한 장을 덮어쓴다. ENGRAM_BRIEF_FILE(쓸 파일, 보통 Drive 안)이 있을 때만.
#   ENGRAM_BRIEF_ACTOR 는 remote 범위 토큰의 이름표다(token_dir/<이름표>). remote 로 읽어야 가린 영역·민감 글이 빠진다.
#   답의 이름표 줄이 「이름표 <그 이름> | 범위 remote」가 아니면(토큰 없음·다른 범위) 쓰지 않는다. 평문이라 백업 폴더(ENGRAM_DRIVE_DIR) 밖에 둔다.
#   덤프를 실패시키지 않는다. 로그 낱말에 FAIL 을 쓰지 않는 까닭은 c2 참고
#   daily: 덤프가 하루 1번 꼭 쓴다(머리 줄의 오늘 날짜가 바뀐다). 쓴 날만 표식(last-brief.txt)을 남겨, 못 쓰면 다음 시각에 다시 한다.
#   changed: `engram-dump.sh --brief`. 감시(pg-watchdog.sh)가 1분마다 부른다. 덤프도 lock 도 없이, 글이 마지막에 쓴 것과 다를 때만 쓴다
#     (기억·규칙 노트를 확인하거나 고치면 몇 분 안에 파일이 따라온다). 견줄 때 날짜가 든 머리 줄은 뺀다(last-brief.sha).
#     못 읽은 것(API 가 잠깐 내려간 때)은 남기지 않는다. 그것은 daily 가 알린다. 같은 실패가 이어지면 로그를 다시 쓰지 않는다.
#     Drive 가 먹통이어도 감시를 오래 붙들지 않게 쓰기는 20초까지.
#     brief 를 받기 전에 싼 표식부터 본다(brief_stamp: core 스키마 표들의 쓰기 횟수 + engram-cli 파일 시각, psql 한 번).
#     마지막으로 끝까지 본 때(last-brief.stamp)와 같으면 brief 를 받지 않는다. brief 재료(영역·규칙·결정·기억)는 모두 core 스키마에 있다.
#     표식을 못 읽거나(빈 값) 직전이 실패였으면 전처럼 매번 받는다. 표식은 받기 전에 읽어, 그 사이에 바뀐 것은 다음 1분이 다시 본다.
# ponytail: 표식은 core 어느 표든 쓰이면 바뀐다(brief 와 무관한 쓰기에도 한 번 더 받는다). 그래도 잦으면 재료 표만 세도록 좁힌다
# ponytail: daily 와 changed 가 같은 초에 쓰면 .brief.part 가 겹쳐 한쪽이 「파일 쓰기 실패」가 될 수 있다. 다음 1분에 다시 써서 그대로 둔다
BRIEF_FILE="${ENGRAM_BRIEF_FILE:-}"; BRIEF_ACTOR="${ENGRAM_BRIEF_ACTOR:-}"; BRIEF_MODE=daily; TMP=""
brief_copy() {
  trap - EXIT
  local d; d=$(dirname "$BRIEF_FILE")
  [ -d "$(dirname "$d")" ] || exit 5
  mkdir -p "$d" && cp "$TMP" "$d/.brief.part" && mv "$d/.brief.part" "$BRIEF_FILE" || { rm -f "$d/.brief.part"; exit 5; }
}
brief_fail() {
  local t="시작 안내 내보내기: $1(engram-dump.log 참고)" last
  if [ "$BRIEF_MODE" = changed ]; then
    last=$(awk -F'\t' '$2=="brief-export"{l=$3"\t"$4} END{print l}' "$STATE/incidents.tsv" 2>/dev/null || true)
    [ "$last" != "fail"$'\t'"$t" ] || return 0
  fi
  log "BRIEF ERROR $1"; incident brief-export fail "$t"
}
brief_stamp() {
  local n
  n=$(PGCONNECT_TIMEOUT=5 PGOPTIONS="-c statement_timeout=5000" "$PGBIN/psql" -X -At -d "$DB" \
    -c "select coalesce(sum(n_tup_ins + n_tup_upd + n_tup_del), 0) from pg_stat_user_tables where schemaname = 'core'" 2>/dev/null) || return 0
  [ -z "$n" ] || echo "$n $(stat -f %m "$OPS/current/engram-cli" 2>/dev/null || true)"
}
brief_run() { # brief_run <daily|changed>
  local h secs=20 stamp=""
  BRIEF_MODE=$1; TMP="$STATE/.brief-$$.txt"
  if [ "$BRIEF_MODE" = changed ]; then
    stamp=$(brief_stamp)
    if [ -n "$stamp" ] && [ "$stamp" = "$(cat "$STATE/last-brief.stamp" 2>/dev/null || true)" ]; then TMP=""; return 0; fi
  fi
  [ "$BRIEF_MODE" = changed ] || secs=$(budget "${ENGRAM_DRIVE_COPY_TIMEOUT:-}" 300)
  if [ -z "$BRIEF_ACTOR" ]; then brief_fail "ENGRAM_BRIEF_ACTOR 없음"
  elif ! env -u ENGRAM_TOKEN -u ENGRAM_TOKEN_FILE "$OPS/current/engram-cli" brief --actor "$BRIEF_ACTOR" > "$TMP" 2>/dev/null; then
    [ "$BRIEF_MODE" = changed ] || brief_fail "읽기 실패"
  elif ! grep -qxF -- "- 이름표 $BRIEF_ACTOR | 범위 remote" "$TMP"; then brief_fail "remote 범위 토큰이 아니라 안 씀"
  else
    h=$(grep -v '^## 시작 안내' "$TMP" | shasum -a 256 | awk '{print $1}')
    if [ "$BRIEF_MODE" = changed ] && [ "$h" = "$(cat "$STATE/last-brief.sha" 2>/dev/null || true)" ]; then
      incident brief-export ok "시작 안내 내보냄"; echo "$stamp" > "$STATE/last-brief.stamp"
    elif watchdog "$secs" brief_copy </dev/null >/dev/null 2>&1; then
      echo "$h" > "$STATE/last-brief.sha"; [ "$BRIEF_MODE" = changed ] || echo "$DAY" > "$STATE/last-brief.txt"
      [ "$BRIEF_MODE" != changed ] || echo "$stamp" > "$STATE/last-brief.stamp"
      log "BRIEF OK bytes=$(fsize "$TMP")"; incident brief-export ok "시작 안내 내보냄"
    else brief_fail "파일 쓰기 실패"
    fi
  fi
  rm -f "$TMP"; TMP=""
}
if [ "${1:-}" = --brief ]; then
  [ -z "$BRIEF_FILE" ] || brief_run changed
  exit 0
fi

LOCK="$OUT/.engram-dump.lock"
# 90분 넘은 lock 은 죽은 실행(강제 종료·전원 끊김)으로 보고 치움. 매시 실행이라 60분보다 커야 도는 덤프를 안 건드림
if [ -n "$(find "$LOCK" -maxdepth 0 -mmin +90 2>/dev/null)" ] && rmdir "$LOCK" 2>/dev/null; then log "오래된 lock 치움"; fi
if ! mkdir "$LOCK" 2>/dev/null; then log "SKIP 이미 실행 중(lock) rc=75"; echo "lock exists: $LOCK" >&2; exit 75; fi
# 실패는 로그와 상태 화면에만 남아 열어 봐야 보였다. launchd 작업으로 돌 때는 화면 알림도 띄운다(시험과 손 실행에서는 안 띄움)
notify() { case "${XPC_SERVICE_NAME:-}" in *engram-dump*) /usr/bin/osascript -e "display notification \"$1\" with title \"Engram 백업\"" >/dev/null 2>&1 || true ;; esac; }
cleanup() {
  rc=$?; [ -n "$TMP" ] && rm -f "$TMP"; rmdir "$LOCK" 2>/dev/null || true
  if [ $rc -ne 0 ]; then log "FAIL rc=$rc"; incident backup fail "백업 실패 rc=$rc(engram-dump.log 참고)"; notify "백업 실패 rc=$rc. ~/engram/logs/engram-dump.log 를 보세요"
  else incident backup ok "백업 성공"; fi
  exit $rc
}
trap cleanup EXIT
# lock 을 쥐었으니 도는 덤프는 이것뿐이다. 남아 있는 임시 파일은 죽은 실행의 평문이다(복원 연습의 .tmp-drill-* 은 건드리지 않음)
for f in "$OUT"/.tmp-"$DB"-*.dump "$OUT"/.tmp-globals-*.sql "$OUT"/.tmp-conf-*.tar "$OUT"/.tmp-docs-*.tar "$OUT"/.tmp-man-*.json; do
  [ -e "$f" ] || continue
  rm -f "$f"; log "남은 임시 파일 치움 $(basename "$f")"
done

# ponytail: 잠금 대기와 긴 질의만 끊는다. 서버가 답 없이 멈춘 경우는 못 끊는다. 그런 일이 생기면 Drive 단계의 시간 제한 감시를 덤프에도 건다
WAIT_MS=60000
PSQL() { PGOPTIONS="-c lock_timeout=$WAIT_MS -c statement_timeout=300000" "$PGBIN/psql" -X -v ON_ERROR_STOP=1 -At "$@"; }
sha() { shasum -a 256 "$1" | awk '{print $1}'; }
is_age() { [ "$(head -c 22 "$1")" = "age-encryption.org/v1" ]; }

# 공개키 확인(없으면 평문만 남기지 않도록 시작 전에 실패)
[ -x "$AGE" ] || { log "ENCRYPT FAIL age 없음"; exit 4; }
[ -s "$PUBFILE" ] || { log "ENCRYPT FAIL 공개키 파일 없음"; exit 4; }
RECIP="$(cat "$PUBFILE")"
case "$RECIP" in age1*) ;; *) log "ENCRYPT FAIL 공개키 형식 이상"; exit 4;; esac

# enc_from <평문임시파일> <최종평문이름>: 성공하면 <최종평문이름>.age 생성 + 평문임시 삭제
# 실패하면 평문도 지우고 rc=4. 평문을 남기면 정리 도구가 .age 만 다뤄서 암호화 안 된 사본이 계속 남는다. 앞 시각의 백업이 있다
enc_from() {
  local src="$1" dst="$2" t="$2.age.tmp"
  if "$AGE" -r "$RECIP" -o "$t" "$src" && [ -s "$t" ] && is_age "$t"; then
    chmod 600 "$t"; mv "$t" "$dst.age"; rm -f "$src"
  else
    rm -f "$t" "$src"; TMP=""
    log "ENCRYPT FAIL $(basename "$dst") 평문 지움"; exit 4
  fi
}

DAY=$(TZ=Asia/Seoul date +%Y%m%d)
STAMP=$(TZ=Asia/Seoul date +%Y%m%d-%H%M)
BASE="$OUT/$DB-$STAMP"
n=1; B0="$BASE"
while [ -e "$BASE.dump" ] || [ -e "$BASE.dump.age" ] || [ -e "$BASE.manifest.json.age" ]; do n=$((n+1)); BASE="$B0-$n"; done
DUMP="$BASE.dump"; MAN="$BASE.manifest.json"

log "START"
t0=$(date +%s)

# 행 수를 세는 질의(덤프 전·후 두 번 쓴다)
ROWS_SQL="select coalesce(jsonb_object_agg(n.nspname||'.'||c.relname,
  (xpath('/row/c/text()', query_to_xml(format('select count(*) as c from %I.%I', n.nspname, c.relname), false, true, '')))[1]::text::bigint), '{}'::jsonb)
from pg_class c join pg_namespace n on n.oid=c.relnamespace
where c.relkind in ('r','p') and n.nspname not in ('pg_catalog','information_schema') and n.nspname not like 'pg\\_%'"
# 덤프 직전 행 수. 덤프 중에 행이 늘고 줄 수 있어, 복원 연습은 덤프 전·후 사이에 들어오면 정상으로 본다
ROWS0=$(PSQL -d "$DB" -c "$ROWS_SQL") || ROWS0="{}"   # 못 세도 백업은 계속한다(복원 연습은 이때 정확히 같아야 통과)

# (a0) 그림 표 빼기. 그림(core.images)은 쌓이면 덤프 한 벌을 수백 MB 로 키우고, 시간별 48개가 디스크를 채운다.
#   그래서 시간별 덤프는 보통 그 표의 내용만 뺀다(가벼운 덤프). 표의 모양과 번호 차례는 남는다. 매니페스트 excluded_table_data 에 적는다.
#   그림까지 다 뜨는 전체 덤프: 오늘 첫 덤프(정리가 남기는 하루 사본, Drive 사본이 된다), 오늘 Drive 사본을 아직 못 만들었을 때,
#   지난 전체 덤프 뒤 그림이 들어왔을 때(가장 큰 번호가 다름), ENGRAM_DUMP_FULL 이 있을 때(PG 감시), state/dump-full-request 가 있을 때(배포).
#   새 그림이 있으면 다음 덤프가 전체로 뜨므로, 새 그림을 잃을 수 있는 때는 다른 글과 같이 다음 덤프까지(한 시간)다.
#   가벼운 덤프로 되살리면 core.images 가 빈다. 매니페스트 images_from 의 전체 덤프(없으면 그 뒤의 아무 전체 덤프)를 풀어 채운다:
#     pg_restore --data-only -n core -t images -d <DB> <풀어 둔 전체 덤프>
#     psql -d <DB> -c "select setval(pg_get_serial_sequence('core.images', 'id'), (select max(id) from core.images))"
#   core.files 는 다른 표가 외래 키로 가리켜 내용을 빼면 복원이 깨지므로 늘 넣는다. 그림 표가 없는 DB 는 늘 다 뜬다.
FULLF="$STATE/last-full-dump-$DB.txt"; REQF="$STATE/dump-full-request"
LASTF="$STATE/last-drive-copy-$DB.txt"; LASTD=""
[ ! -e "$LASTF" ] || LASTD=$(awk '{print $1}' "$LASTF" | cut -c1-10 | tr -d '-')
IMG=$(PSQL -d "$DB" -c "select case when to_regclass('core.images') is null then '-' else (select coalesce(max(id), 0)::text from core.images) end") || IMG=-
FULL_DAY=""; FULL_IMG=""; FULL_FILE=""
[ ! -e "$FULLF" ] || read -r FULL_DAY FULL_IMG FULL_FILE < "$FULLF" || true
WHY=""
if [ "$IMG" = - ]; then WHY=table
elif [ -n "${ENGRAM_DUMP_FULL:-}" ]; then WHY="ENGRAM_DUMP_FULL"
elif [ -e "$REQF" ]; then WHY="배포 요청"
elif [ "$FULL_DAY" != "$DAY" ]; then WHY="오늘 첫 덤프"
elif [ -n "$DRIVE_DIR" ] && [ "$LASTD" != "$DAY" ]; then WHY="오늘 Drive 사본 전"
elif [ "$FULL_IMG" != "$IMG" ]; then WHY="새 그림 ${FULL_IMG:-?}→$IMG"
fi
EXCL=(); EXCL_JSON='[]'; FROM=""
if [ -z "$WHY" ]; then
  EXCL=(--exclude-table-data=core.images); EXCL_JSON='["core.images"]'; FROM=$FULL_FILE
  log "LIGHT 그림 표 내용 뺌(core.images), 채울 전체 덤프 ${FULL_FILE:-?}"
elif [ "$WHY" != table ]; then
  log "FULL 그림 포함($WHY)"
fi

# (a) 덤프 -> 임시 -> 암호화
TMP="$OUT/.tmp-$DB-$$.dump"
"$PGBIN/pg_dump" --lock-wait-timeout=$WAIT_MS -Fc ${EXCL[@]+"${EXCL[@]}"} -d "$DB" -f "$TMP"
chmod 600 "$TMP"
t1=$(date +%s)
PSHA=$(sha "$TMP"); PSIZE=$(fsize "$TMP")
enc_from "$TMP" "$DUMP"; TMP=""
ESHA=$(sha "$DUMP.age"); ESIZE=$(fsize "$DUMP.age")

# (b) 하루 1번 globals + conf (암호화본 기준)
G="$OUT/globals-$DAY.sql"; C="$OUT/conf-$DAY.tar"
if [ ! -e "$G.age" ]; then
  TMP="$OUT/.tmp-globals-$$.sql"
  "$PGBIN/pg_dumpall" --lock-wait-timeout=$WAIT_MS -g -f "$TMP"; chmod 600 "$TMP"
  enc_from "$TMP" "$G"; TMP=""
  log "globals 생성 $(basename "$G").age"
fi
if [ ! -e "$C.age" ]; then
  CONF=$(PSQL -d "$DB" -c "show config_file"); HBA=$(PSQL -d "$DB" -c "show hba_file")
  TMP="$OUT/.tmp-conf-$$.tar"
  tar -cf "$TMP" -C "$(dirname "$CONF")" "$(basename "$CONF")" -C "$(dirname "$HBA")" "$(basename "$HBA")"; chmod 600 "$TMP"
  enc_from "$TMP" "$C"; TMP=""
  log "conf 사본 생성 $(basename "$C").age"
fi
# (b2) 하루 1번 개발 문서 묶음. 덤프를 실패시키지 않는다(로그 낱말에 FAIL 을 안 쓰는 까닭은 아래 c2 참고)
D="$OUT/docs-$DAY.tar"
if [ -n "$DOCS_DIR" ] && [ ! -e "$D.age" ]; then
  if [ ! -d "$DOCS_DIR" ]; then
    log "DOCS SKIP 폴더 없음"; incident docs-backup fail "문서 폴더 없음(ENGRAM_DOCS_DIR)"
  else
    TMP="$OUT/.tmp-docs-$$.tar"
    if tar -cf "$TMP" -C "$(dirname "$DOCS_DIR")" "$(basename "$DOCS_DIR")" 2>/dev/null; then
      chmod 600 "$TMP"; enc_from "$TMP" "$D"; TMP=""
      log "docs 묶음 생성 $(basename "$D").age bytes=$(fsize "$D.age")"; incident docs-backup ok "문서 묶음 생성"
    else
      rm -f "$TMP"; TMP=""; log "DOCS ERROR 묶기 실패"; incident docs-backup fail "문서 묶기 실패(폴더 읽기 권한 확인, engram-dump.log 참고)"
    fi
  fi
fi

# (c) 매니페스트(평문 sha + 암호화본 sha) -> 암호화
BINV=$("$PGBIN/pg_dump" --version)
NOW=$(TZ=Asia/Seoul date '+%Y-%m-%dT%H:%M:%S+09:00')
TMP="$OUT/.tmp-man-$$.json"
PSQL -d "$DB" -v psha="$PSHA" -v psize="$PSIZE" -v esha="$ESHA" -v esize="$ESIZE" -v binv="$BINV" -v now="$NOW" \
  -v dumpf="$(basename "$DUMP").age" -v secs="$((t1-t0))" -v rows0="$ROWS0" \
  -v excl="$EXCL_JSON" -v from="$FROM" > "$TMP" <<'SQL'
select jsonb_pretty(jsonb_build_object(
  'db', current_database(),
  'created_at_kst', :'now',
  'dump_file', :'dumpf',
  'dump_plain_sha256', :'psha',
  'dump_plain_bytes', (:'psize')::bigint,
  'dump_age_sha256', :'esha',
  'dump_age_bytes', (:'esize')::bigint,
  'dump_seconds', (:'secs')::int,
  'encryption', 'age (X25519 recipient)',
  'server_version', version(),
  'server_version_num', current_setting('server_version_num')::int,
  'binary_version', :'binv',
  'encoding', pg_encoding_to_char(d.encoding),
  'locale_provider', d.datlocprovider,
  'lc_collate', d.datcollate,
  'lc_ctype', d.datctype,
  'extensions', (select coalesce(jsonb_object_agg(extname, extversion), '{}'::jsonb) from pg_extension),
  'schema_migration', (select case when to_regclass('public.schema_migrations') is null then null
       else (xpath('/row/v/text()', query_to_xml('select max(version)::text as v from public.schema_migrations', false, true, '')))[1]::text end),
  'row_counts_before', (:'rows0')::jsonb,
  'excluded_table_data', (:'excl')::jsonb,
  'images_from', nullif(:'from', ''),
  'row_counts', (select coalesce(jsonb_object_agg(n.nspname||'.'||c.relname,
       (xpath('/row/c/text()', query_to_xml(format('select count(*) as c from %I.%I', n.nspname, c.relname), false, true, '')))[1]::text::bigint), '{}'::jsonb)
     from pg_class c join pg_namespace n on n.oid=c.relnamespace
     where c.relkind in ('r','p') and n.nspname not in ('pg_catalog','information_schema') and n.nspname not like 'pg\_%')
)) from pg_database d where d.datname = current_database();
SQL
chmod 600 "$TMP"
# 상태 화면용 요약(비밀 없음: 표 이름·행 수 합계·버전·sha)
/usr/bin/jq -c '{db, created_at_kst, dump_file, dump_age_bytes, dump_age_sha256, dump_plain_sha256, server_version_num, extensions, schema_migration, tables: (.row_counts|length), total_rows: ([.row_counts[]]|add // 0)}' "$TMP" > "$STATE/last-dump-$DB.json.tmp"
mv "$STATE/last-dump-$DB.json.tmp" "$STATE/last-dump-$DB.json"
enc_from "$TMP" "$MAN"; TMP=""
if [ -n "$WHY" ]; then echo "$DAY $IMG $(basename "$DUMP").age" > "$FULLF"; rm -f "$REQF"; fi

log "OK dump=$(basename "$DUMP").age plain_bytes=$PSIZE age_bytes=$ESIZE secs=$((t1-t0)) plain_sha=${PSHA:0:12} age_sha=${ESHA:0:12}"
echo "$DUMP.age"

# (c2) 확장 판 맞추기. brew 는 확장 파일만 올리고 DB 의 확장 판(pg_extension)은 그대로 둔다. 그러면 복원본(기본 판)과
#   실DB 판이 어긋나 복원 점검이 실패한다. 방금 만든 덤프가 되돌릴 자리라서 여기서 한다(매시, 늦어도 1시간 안에 맞춤).
#   큰 판(첫 숫자가 바뀜)이고 그 확장의 접근 방식·연산자 클래스를 쓰는 인덱스가 있으면 올리지 않고 알린다(REINDEX 가 필요할 수 있다).
#   올림은 로그 EXT UPDATE 와 장애 기록 ok 줄, 멈춤·실패는 EXT HOLD·EXT ERROR 와, 한 실행의 문제를 모은 장애 기록 fail 한 줄·화면 알림.
#   로그 낱말에 FAIL 을 쓰지 않는다: 백업 정리(engram-prune)와 배포가 마지막 실행의 FAIL 줄을 백업 실패로 읽는다.
#   여기서 실패해도 덤프 결과(rc)는 그대로다. ENGRAM_DUMP_NO_EXT 가 있으면(감시가 다시 띄우기 전에 부른 백업) 건너뛴다.
EXT_SRC=extensions
# 장애 기록 줄을 그대로 덧붙인다(같은 일은 한 번만 일어나므로 incident 의 중복 거름을 안 거친다)
ext_record() { printf '%s\t%s\tok\t%s\n' "$(TZ=Asia/Seoul date '+%Y-%m-%dT%H:%M:%S+09:00')" "$EXT_SRC" "${1//[$'\t\n']/ }" >> "$STATE/incidents.tsv" 2>/dev/null || true; }
# 한 실행의 문제를 모은 글을 한 줄로. 같은 글이 이어지면 매시 알림을 다시 띄우지 않는다
ext_fail() {
  local last
  last=$(awk -F'\t' -v s="$EXT_SRC" '$2==s{l=$3"\t"$4} END{print l}' "$STATE/incidents.tsv" 2>/dev/null || true)
  [ "$last" = "fail"$'\t'"$1" ] && return 0
  incident "$EXT_SRC" fail "$1"; notify "$1"
}
ext_sync() {
  local rows name from to hold err bad=""
  rows=$(PSQL -d "$DB" -F '|' <<'SQL'
select e.extname, e.extversion, a.default_version,
  split_part(e.extversion, '.', 1) <> split_part(a.default_version, '.', 1) and exists (
    select 1 from pg_index i join pg_class c on c.oid = i.indexrelid join pg_depend d
      on d.refclassid = 'pg_extension'::regclass and d.refobjid = e.oid and d.deptype = 'e'
    where (d.classid = 'pg_am'::regclass and d.objid = c.relam)
       or (d.classid = 'pg_opclass'::regclass and d.objid = any(i.indclass::oid[])))
from pg_extension e join pg_available_extensions a on a.name = e.extname
where a.default_version is not null and e.extversion <> a.default_version
order by 1
SQL
  ) || { log "EXT ERROR 판 조회"; ext_fail "확장 판 조회 실패(engram-dump.log 참고)"; return 0; }
  while IFS='|' read -r name from to hold; do
    [ -n "$name" ] || continue
    if [ "$hold" = t ]; then
      log "EXT HOLD $name $from→$to 큰 판이고 인덱스가 있어 멈춤"
      bad="${bad:+$bad; }$name $from→$to: 인덱스가 있는 큰 판이라 자동으로 안 올림. REINDEX 필요 여부 확인 뒤 ALTER EXTENSION 필요"; continue
    fi
    if err=$(printf '%s\n' 'ALTER EXTENSION :"ext" UPDATE;' | PSQL -d "$DB" -v ext="$name" 2>&1); then
      log "EXT UPDATE $name $from→$to"; ext_record "$name $from→$to 올림"
    else
      log "EXT ERROR $name $from→$to ${err%%$'\n'*}"; bad="${bad:+$bad; }$name $from→$to 올리기 실패(engram-dump.log 참고)"
    fi
  done <<< "$rows"
  if [ -n "$bad" ]; then ext_fail "$bad"; else incident "$EXT_SRC" ok "확장 판 맞음"; fi
  return 0
}
[ -n "${ENGRAM_DUMP_NO_EXT:-}" ] || ext_sync || true

# (d) Drive 하루 1번 복사(.age 만)

# 복사 블록. 백그라운드 서브셸로 돌아서 exit 는 이 블록만 끝냄(rc 는 그대로 위로 전달)
drive_copy() {
  trap - EXIT
  [ -d "$(dirname "$DRIVE_DIR")" ] || { log "DRIVE FAIL 마운트 없음"; exit 5; }
  mkdir -p "$DRIVE_DIR"
  for f in "$DUMP.age" "$MAN.age" "$G.age" "$C.age" "$D.age"; do
    [ -e "$f" ] || continue
    case "$f" in *.age) ;; *) log "DRIVE FAIL .age 아님 $(basename "$f")"; exit 5;; esac
    is_age "$f" || { log "DRIVE FAIL 헤더 이상 $(basename "$f")"; exit 5; }
    b=$(basename "$f")
    if [ -e "$DRIVE_DIR/$b" ]; then log "DRIVE KEEP 이미 있음 $b"; continue; fi
    cp "$f" "$DRIVE_DIR/.$b.part" && mv "$DRIVE_DIR/.$b.part" "$DRIVE_DIR/$b" || { rm -f "$DRIVE_DIR/.$b.part"; log "DRIVE FAIL 복사 $b"; exit 5; }
    log "DRIVE COPY $b bytes=$(fsize "$DRIVE_DIR/$b")"
  done
  echo "$NOW $(basename "$DUMP").age" > "$STATE/last-drive-copy-$DB.txt"
  log "DRIVE OK"
}

# (c3) 하루 1번 시작 안내 한 장(위 brief_run)
if [ -n "$BRIEF_FILE" ] && [ "$(cat "$STATE/last-brief.txt" 2>/dev/null || true)" != "$DAY" ]; then brief_run daily; fi

if [ -z "$DRIVE_DIR" ]; then
  # 말없이 건너뛰면 Drive 사본이 안 만들어지는 걸 모른다. 하루 한 번만 남긴다(매시 실행이라 매번 남기면 로그가 찬다)
  SKIPF="$STATE/drive-skip-noted-$DB.txt"
  if [ "$(cat "$SKIPF" 2>/dev/null || true)" != "$DAY" ]; then
    log "DRIVE SKIP ENGRAM_DRIVE_DIR 없음 — Drive 사본을 안 만듦"
    echo "$DAY" > "$SKIPF"
  fi
fi
if [ -n "$DRIVE_DIR" ]; then
  # 하루 1번 표식은 로컬 상태 파일로 판단(launchd 에서는 Drive 폴더 목록 읽기가 막힐 수 있음). LASTD 는 a0 에서 읽었다
  if [ "$LASTD" = "$DAY" ]; then
    log "DRIVE SKIP 오늘 복사본 있음"
  else
    watchdog "$(budget "${ENGRAM_DRIVE_COPY_TIMEOUT:-}" 300)" drive_copy </dev/null >/dev/null 2>&1 && CRC=0 || CRC=$?
    if [ "$CRC" -ne 0 ]; then
      if [ "$CRC" -eq 124 ]; then
        log "DRIVE FAIL 시간 초과"
        watchdog 10 rm -f "$DRIVE_DIR/.$(basename "$DUMP").age.part" "$DRIVE_DIR/.$(basename "$MAN").age.part" "$DRIVE_DIR/.$(basename "$G").age.part" "$DRIVE_DIR/.$(basename "$C").age.part" "$DRIVE_DIR/.$(basename "$D").age.part" </dev/null >/dev/null 2>&1 || true
        CRC=5
      fi
      exit "$CRC"
    fi
    # 정리는 덤프를 실패시키지 않는다. 출력은 임시 파일로 받아(TMP 는 종료 때 지워짐) 멈춘 정리가 파이프를 붙들지 못하게 함
    TMP="$STATE/.prune-$DB-$$.out"
    prune_run() { "$PRUNE" --drive "$DRIVE_DIR" --apply </dev/null >"$TMP" 2>&1; }
    watchdog "$(budget "${ENGRAM_DRIVE_PRUNE_TIMEOUT:-}" 180)" prune_run 2>/dev/null && PRC=0 || PRC=$?   # 2>/dev/null: 셸의 "Terminated" 알림이 로그에 안 섞이게
    while IFS= read -r l; do [ -z "$l" ] || log "$l"; done < "$TMP"
    if [ "$PRC" -eq 124 ]; then log "DRIVE PRUNE FAIL 시간 초과"; elif [ "$PRC" -ne 0 ]; then log "DRIVE PRUNE FAIL rc=$PRC"; fi
  fi
fi
