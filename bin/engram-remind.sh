#!/bin/bash
# engram-remind.sh - 오늘 마감인 할 일과 곧 시작하는 일정을 맥 알림으로 띄운다.
# 감시(pg-watchdog.sh)가 Postgres 가 답할 때 1분마다 부른다. 따로 launchd 잡을 두지 않는다. 끄려면 감시 plist 에 ENGRAM_REMIND=0.
# 읽기: engram-cli today --only open,events --json 한 번(오늘의 열린 할 일 open, 일정 events 만. 변경 기록·저널은 받지 않는다). 쓰기는 없다.
# 규칙:
#   곧 시작: 오늘 것이고 시작 시각(starts_at)이 있으면 그 REMIND_LEAD(10)분 전부터 시작 뒤 REMIND_LEAD 분까지 사이에 한 번
#            (맥이 자다가 조금 늦게 깨도 놓치지 않게 시작 뒤에도 본다).
#   오늘 마감: 시각이 없는 오늘 할 일·일정은 REMIND_MORNING(09:00) 뒤 첫 실행에서 묶어서 한 번. 그 뒤에 생긴 것은 알리지 않는다.
#   같은 알림은 한 번만: STATE_DIR/remind-sent.txt 에 「날짜 id 시각」 한 줄. 시각을 바꾸면 다시 알린다. 쓸 때 어제 줄은 버린다.
#   「민감」 태그가 붙은 것은 제목 대신 「일정 1개」처럼 수만 낸다.
# 알림은 launchd 가 띄운 감시 안에서만 뜬다. 감시가 자기 launchd 이름표를 REMIND_LAUNCHD 로 넘길 때만 움직이고,
#   손으로 돌리면 아무것도 하지 않는다(보냈다고 적지도 않는다). XPC_SERVICE_NAME 은 보지 않는다: macOS /bin/bash 가
#   자식에게는 XPC_SERVICE_NAME=0 을 넘겨서, 감시가 부른 이 스크립트에서는 늘 「손으로 돌림」으로 보인다(2026-12-19, 알림이 한 번도 안 뜬 까닭).
# 알릴 것이 없으면 파일을 건드리지 않는다. API 에 안 닿으면(engram-cli rc 5·6) 조용히 끝낸다(다음 1분이 다시 본다).
# 그 밖에 못 한 것(engram-cli 없음, 읽기 실패, 답을 못 읽음, 보낸 기록을 못 씀, 알림을 못 띄움)은 표준 오류에 까닭 한 줄을 내고 rc 1.
#   감시가 그 줄을 장애 기록(incidents.tsv)의 remind 에 남긴다.
# 시험용 환경변수: REMIND_NOW(HH:MM), REMIND_NOTIFY_CMD(알림 대신 부를 명령: <제목> <글>. 있으면 REMIND_LAUNCHD 없이도 움직인다), STATE_DIR
# ponytail: 일정의 tz 칸은 보지 않고 starts_at 을 이 맥의 시각으로 읽는다. 다른 시간대 일정을 쓰게 되면 API 가 맥 시각으로 바꿔 주게 한다.
# ponytail: 가린 영역(민감 영역·프로젝트)에 든 글은 today 응답에 표시가 없어 제목이 그대로 나온다. 필요하면 API 가 가림 칸을 내게 한다.
# 비밀 없음.
set -u
umask 077

STATE_DIR="${STATE_DIR:-$HOME/engram/state}"
SENT="$STATE_DIR/remind-sent.txt"
CLI="${ENGRAM_HOME:-$HOME/engram}/current/engram-cli"
NOTIFY_CMD="${REMIND_NOTIFY_CMD:-}"

fail() { echo "$1" >&2; exit 1; }

if [ -z "$NOTIFY_CMD" ]; then case "${REMIND_LAUNCHD:-}" in *pg-watchdog*) ;; *) exit 0 ;; esac; fi
[ -x "$CLI" ] || fail "engram-cli 없음"

# 글은 osascript 인자로 넘긴다(제목에 따옴표가 있어도 스크립트로 읽히지 않게)
notify() {
  if [ -n "$NOTIFY_CMD" ]; then "$NOTIFY_CMD" "$1" "$2"
  else /usr/bin/osascript -e 'on run a' -e 'display notification (item 2 of a) with title (item 1 of a)' -e 'end run' -- "$1" "$2"; fi >/dev/null 2>&1
}

now="${REMIND_NOW:-$(date +%H:%M)}"
json=$("$CLI" today --only open,events --json 2>/dev/null); rc=$?
case "$rc" in 0) ;; 5|6) exit 0 ;; *) fail "today 읽기 실패(engram-cli rc=$rc)" ;; esac
day=$(printf '%s' "$json" | /usr/bin/jq -r '.date // empty' 2>/dev/null) && [ -n "$day" ] || fail "today 답에 날짜가 없음"

# 한 줄에 「표식<탭>제목<탭>글」. 이미 보낸 표식은 뺀다
due=$(printf '%s' "$json" | /usr/bin/jq -r \
  --arg now "$now" --arg morning "${REMIND_MORNING:-09:00}" --argjson lead "${REMIND_LEAD:-10}" \
  --arg sent "$(grep "^$day " "$SENT" 2>/dev/null || true)" '
  def mins: (.[0:2] | tonumber) * 60 + (.[3:5] | tonumber);
  def clean: gsub("[\\t\\n\\r]"; " ");
  def hidden: (.tags // []) | index("민감") != null;
  def word: if .kind == "event" then "일정" else "할 일" end;
  def count(w): map(select(word == w)) | length | if . > 0 then ["\(w) \(.)개"] else [] end;
  .date as $d | ($now | mins) as $n | ($sent | split("\n")) as $seen
  | [(.events // [])[], (.open // [])[] | select(.day == $d)] as $all
  | ($all[] | select(.starts_at != null) | (.starts_at | mins) as $s
      | select($n >= $s - $lead and $n < $s + $lead)
      | ["\($d) \(.id) \(.starts_at)", "Engram 곧 시작", "\(.starts_at[0:5]) " + (if hidden then "\(word) 1개" else .title | clean end)]),
    ($all | map(select(.starts_at == null)) | select(length > 0 and $n >= ($morning | mins))
      | ["\($d) morning", "Engram 오늘 마감",
         ((count("할 일") + count("일정")) | join(", "))
         + (map(select(hidden | not) | .title | clean) | if length > 0 then ": " + (.[0:5] | join(", ")) + (if length > 5 then " 외" else "" end) else "" end)])
  | select(.[0] as $k | $seen | index($k) | not) | join("\t")' 2>/dev/null) || fail "today 답을 읽지 못함"
[ -n "$due" ] || exit 0

[ -d "$STATE_DIR" ] || { mkdir -p "$STATE_DIR"; chmod 700 "$STATE_DIR"; }
# 오늘 줄만 남기고 이어 적는다
{ grep "^$day " "$SENT" 2>/dev/null || true; printf '%s\n' "$due" | cut -f1; } > "$SENT.tmp" && mv "$SENT.tmp" "$SENT" || fail "보낸 기록을 쓰지 못함"
# 먼저 적고 띄운다: 못 띄워도 같은 알림을 매분 다시 시도하지 않는다
bad=0
while IFS=$'\t' read -r _ title text; do notify "$title" "$text" || bad=1; done <<< "$due"
[ "$bad" = 0 ] || fail "화면 알림을 띄우지 못함"
exit 0
