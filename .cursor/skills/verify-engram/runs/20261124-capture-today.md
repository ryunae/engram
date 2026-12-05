# verify-engram proof: capture-today

Run id: `20261124-165214-79773` (Asia/Seoul).
Command sequence: `launch` → `doctor` → `prove capture-today` → `cleanup`.
Evidence kept after cleanup under `tmp/verify-engram/evidence/20261124-165214-79773/` (gitignored).

## PROOF.txt
```
feature=capture-today
proven_at=2026-11-24T16:52:16+09:00
day=2026-11-24
title=verify-engram proof task 20261124-165214-79773
item_id=1
version=1
source_key=mybot:verify:20261124-165214-79773:capture1
result=PASS
```

## today-after-capture/stdout.txt
```
## 오늘 할 일 (11/24)

### 인박스
1. [ ] verify-engram proof task 20261124-165214-79773 · id 1 · v1

## 오늘 일정
오늘 일정 없음

날짜 없는 할 일 없음
```

## capture-action/exit_code.txt
```
0
```

## get-after-capture/stdout.txt (first 30 lines)
```
## 할 일 verify-engram proof task 20261124-165214-79773
- id 1 · v1 · 할 일 · 사용자 · mybot이 넣음
- 제목: verify-engram proof task 20261124-165214-79773
- 상태: 할 일
- 날짜: 2026-11-24
- 프로젝트: 없음
- 태그: 없음
- 담당: 없음
- 호출: direct
```

## 99-cleanup.txt
```
cleaned_at=2026-11-24T16:52:17+09:00
kept_evidence=./tmp/verify-engram/evidence/20261124-165214-79773
dropped_db=rt_verify_20261124_165214_79773
killed_pid=79900
```
