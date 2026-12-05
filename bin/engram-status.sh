#!/bin/bash
# engram-status.sh - knowledge 백업 상태 JSON 한 줄(비밀 없음)
set -u
PGBIN="${PGBIN:-/opt/homebrew/opt/postgresql@18/bin}"
DB="${ENGRAM_DB:-knowledge}"
OPS="$HOME/engram"; OUT="${ENGRAM_BACKUP_DIR:-$OPS/backups}"; STATE="$OPS/state"
now=$(date +%s)
last=$(ls -t "$OUT"/"$DB"-*.dump.age 2>/dev/null | head -1)
if [ -n "$last" ]; then m=$(stat -f %m "$last"); lt=$(TZ=Asia/Seoul date -r "$m" '+%Y-%m-%dT%H:%M:%S+09:00'); age_min=$(( (now-m)/60 )); lf=$(basename "$last"); else lt=""; age_min=""; lf=""; fi
drive=$(cat "$STATE/last-drive-copy-$DB.txt" 2>/dev/null | awk '{print $1}')
prune=$(grep -E " db=$DB DRIVE PRUNE (OK|FAIL)" "$OPS/logs/engram-dump.log" 2>/dev/null | tail -1 | sed "s/ db=$DB DRIVE PRUNE / /")
if r=$("$PGBIN/pg_isready" -h 127.0.0.1 -p 5432 -d postgres 2>&1); then ready=true; else ready=false; fi
sv=$("$PGBIN/psql" -X -At -d "$DB" -c "show server_version" 2>/dev/null </dev/null || true)
man=$(cat "$STATE/last-dump-$DB.json" 2>/dev/null || echo null)
/usr/bin/jq -cn --arg db "$DB" --arg lf "$lf" --arg lt "$lt" --arg am "$age_min" --arg dr "$drive" --arg dp "$prune" --argjson ready $ready --arg pr "$r" --arg sv "$sv" --argjson man "$man" \
  --arg now "$(TZ=Asia/Seoul date '+%Y-%m-%dT%H:%M:%S+09:00')" \
  'def n: if .=="" then null else . end; {checked_at_kst:$now, db:$db, last_local_age_dump:($lf|n), last_local_dump_at_kst:($lt|n), last_local_dump_age_min:($am|n|if .==null then null else tonumber end), last_drive_copy_at_kst:($dr|n), last_drive_prune:($dp|n), pg_isready:$ready, pg_isready_msg:$pr, server_version:($sv|n), last_manifest:$man}'
