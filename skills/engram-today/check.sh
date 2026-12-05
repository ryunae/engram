#!/bin/sh
set -u

config=${1:-${ENGRAM_CONFIG:-}}
if [ -z "$config" ] || [ ! -f "$config" ]; then
  echo "사용: [ENGRAM_CLI=<engram-cli 경로>] sh check.sh <시험 engram.toml>" >&2
  exit 2
fi
db=$(awk '/^\[/ {s = $0} s == "[db]" && /^[[:space:]]*name[[:space:]]*=/ {match($0, /"[^"]*"/); print substr($0, RSTART + 1, RLENGTH - 2)}' "$config")
case $db in
  '' | knowledge)
    echo "check.sh: 설정의 [db] name 이 '$db' 라 돌리지 않아요. 시험 DB 설정을 주세요." >&2
    exit 2 ;;
esac
# 예시는 CLI 로 쓰므로 db 이름이 아니라 주소가 지키는 값이다. 이 맥의 시험 포트만 받는다.
url=$(awk -F'"' '/^engram_url[[:space:]]*=/ {print $2; exit}' "$config")
case $url in
  *:8765 | *:8765/*) url= ;;
  http://127.0.0.1:* | http://localhost:*) ;;
  *) url= ;;
esac
if [ -z "$url" ]; then
  echo "check.sh: engram_url 이 시험 API 가 아니라 돌리지 않아요. http://127.0.0.1:<운영이 아닌 포트> 만 받아요." >&2
  exit 2
fi
export ENGRAM_CONFIG="$config"
cli=${ENGRAM_CLI:-$HOME/engram/current/engram-cli}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
awk -v dir="$work" '/^```sh$/ {n++; f = sprintf("%s/%02d.sh", dir, n); next} /^```/ {f = ""} f {print > f}' \
  "$(dirname "$0")/SKILL.md"

ids=
failed=0
for f in "$work"/*.sh; do
  awk -v cli="$cli" -v ids="$ids" -v first_example_id=41 '
    BEGIN {n = split(ids, real, " ")}
    {
      gsub(/~\/engram\/current\/engram-cli/, cli)
      if (match($0, / set [0-9]+ /)) {
        k = substr($0, RSTART + 5, RLENGTH - 6) - first_example_id + 1
        if (k < 1 || k > n) {print "예시 id 에 맞는 capture 항목이 없어요: " $0 > "/dev/stderr"; exit 1}
        $0 = substr($0, 1, RSTART + 4) real[k] substr($0, RSTART + RLENGTH - 1)
      }
      print
    }' "$f" > "$f.run" || { failed=1; continue; }
  sh -e "$f.run" > "$f.out" 2>&1
  code=$?
  head=$(sed -n 's#^.*engram-cli \([a-z]*\).*#\1#p' "$f" | tr '\n' ' ')
  if [ "$code" -eq 0 ]; then
    echo "ok   $(basename "$f" .sh) $head"
  else
    echo "FAIL $(basename "$f" .sh) $head(종료 코드 $code)"
    sed 's/^/     /' "$f.out"
    failed=1
  fi
  if grep -q 'engram-cli capture' "$f"; then
    ids="$ids $(grep -o 'id [0-9]*' "$f.out" | cut -d' ' -f2 | tr '\n' ' ')"
  fi
done
exit $failed
