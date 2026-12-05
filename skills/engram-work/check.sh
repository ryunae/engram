#!/bin/sh
# SKILL.md 의 sh 예시를 위에서부터 시험 API 에 돌린다. 예시의 id 41 은 work add 가 만든 일로 바꾼다.
set -u

config=${1:-${ENGRAM_CONFIG:-}}
if [ -z "$config" ] || [ ! -f "$config" ]; then
  echo "사용: [ENGRAM_CLI=<engram-cli 경로>] sh check.sh <시험 engram.toml>" >&2
  exit 2
fi
db=$(awk '/^\[/ {s = $0} s == "[db]" && /^[[:space:]]*name[[:space:]]*=/ {match($0, /"[^"]*"/); print substr($0, RSTART + 1, RLENGTH - 2)}' "$config")
url=$(awk -F'"' '/^engram_url[[:space:]]*=/ {print $2; exit}' "$config")
case $db in
  '' | knowledge)
    echo "check.sh: 설정의 [db] name 이 '$db' 라 돌리지 않아요. 시험 DB 설정을 주세요." >&2
    exit 2 ;;
esac
# 예시는 CLI 로 쓰므로 db 이름이 아니라 주소가 지키는 값이다. 이 맥의 시험 포트만 받는다.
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

here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
awk -v dir="$work" '/^```sh$/ {n++; f = sprintf("%s/%02d.sh", dir, n); next} /^```json$/ {f = dir "/plan.json"; next} /^```/ {f = ""} f {print > f}' \
  "$here/SKILL.md"
"$cli" project new 시범 --kind project --actor mybot --source-key "check:$(date +%s)" > /dev/null 2>&1 || true

id=
failed=0
cd "$work" || exit 1
for f in "$work"/*.sh; do
  awk -v cli="$cli" -v id="$id" '{gsub(/~\/engram\/current\/engram-cli/, cli); gsub(/ 41 /, " " id " "); print}' "$f" > "$f.run"
  sh -e "$f.run" > "$f.out" 2>&1
  code=$?
  head=$(sed -n 's#^.*engram-cli work \([a-z]*\).*#\1#p' "$f" | tr '\n' ' ')
  if [ "$code" -eq 0 ]; then
    echo "ok   $(basename "$f" .sh) $head"
  else
    echo "FAIL $(basename "$f" .sh) $head(종료 코드 $code)"
    sed 's/^/     /' "$f.out"
    failed=1
  fi
  if [ -z "$id" ] && grep -q 'engram-cli work add' "$f"; then
    id=$(sed -n 's/^- #\([0-9]*\).*/\1/p' "$f.out" | head -1)
  fi
done
exit $failed
