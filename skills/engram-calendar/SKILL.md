---
name: engram-calendar
description: Engram 일정을 캘린더와 맞출 때 쓴다. 사용자가 약속을 넣거나 고치거나, 캘린더와 DB가 다를 때, 맥 캘린더의 일정을 Engram으로 읽어 올 때 적용한다.
disable-model-invocation: true
---

# Engram 일정

> 상태: 읽기(`engram-calendar import`)는 된다. 맥 캘린더의 일정을 Engram 일정으로 넣고 고친다. 쓰기는 `engram-calendar preview`뿐이다. 캘린더를 부르지 않고 항목도 쓰지 않는다. 결과는 항상 `held`다.

## 캘린더로 쓰기 (미리보기만)

일정 쓰기는 이 명령 하나다. 이 스킬을 붙인 봇이 그 명령을 호출한다. 특정 봇 이름만 쓰게 하지 않는다. 일정의 제목, 날짜, 시작, 끝을 캘린더에 보내려면 `capture`나 `set`을 쓰지 않는다.

`engram-calendar preview --id <항목 id> --action create|edit|delete [--provider icloud|google] [--family]`

기본 provider는 `icloud`다. `--id`는 여러 번 줄 수 있다. 항목은 `GET /item`으로 읽는다. 일정이 아니면 `refused`다.

이유는 이 순서다. `--family`이거나 항목이 둘 이상이거나 동작이 `edit` 또는 `delete`면 `needs_confirm`이다. `icloud`에 일정 하나를 `create`하면 `unconfirmed`다. 그 밖은 `refused`다. 어느 이유도 캘린더에 넣지 않는다.

항목 원본은 DB다. 화면에서 보는 기준은 고른 캘린더이고 기본은 iCloud다. Google은 고를 수 있다. 둘 다 바뀌었을 때 캘린더 값을 남기는 쓰기는 아직 없다.

## 캘린더에서 읽기

`engram-calendar import --actor <이름표> [--reader <읽기 도구> [--days N] | --file <파일>] [--area <영역>] [--dry-run]`

맥 캘린더(폰에서 넣은 일정 포함)를 읽어 Engram 일정으로 넣는다. 캘린더에는 쓰지 않는다. Engram이 맥 캘린더를 직접 읽지는 않는다. 읽기 도구가 낸 JSON을 받는다.

```json
{"timezone": "Asia/Seoul", "events": [
  {"id": "…", "title": "치과", "all_day": false, "start": "2026-12-21T15:00:00+09:00", "end": "2026-12-21T16:00:00+09:00"},
  {"id": "…", "title": "여행", "all_day": true, "start": "2026-12-24", "end": "2026-12-26"},
  {"id": "…", "title": "운동", "all_day": false, "occurrence": "2026-12-22", "start": "…", "end": "…"}]}
```

`--reader`를 주면 `<읽기 도구> read --days N --json`으로 띄운다(기본 30일). 없으면 `--file`, 그것도 없으면 표준 입력을 읽는다. 어느 캘린더를 읽을지는 읽기 도구가 정한다. 읽기 도구가 실패하거나 JSON이 아니면 아무것도 쓰지 않는다.

- 같은 일정은 한 번만 넣는다. 출처 키는 `calendar:<id>`, 반복 일정은 회차마다 `calendar:<id>:<occurrence>`다. 반복 일정은 읽은 기간 안의 회차가 각각 일정 하나가 된다.
- 다시 읽었을 때 제목, 날짜, 끝 날짜, 시작, 끝이 달라졌으면 그 칸만 고친다. 본문, 태그, 영역, 연결은 건드리지 않는다. 가져온 일정의 이 다섯 칸을 Engram에서 고치면 다음 읽기에 캘린더 값으로 돌아간다. 고칠 것은 캘린더에서 고친다.
- 캘린더에서 지워진 일정은 Engram에서 지우지 않는다. 읽은 기간 밖으로 옮겨진 일정도 그대로 남는다.
- Engram에서 지운 일정이 캘린더에 남아 있으면 다음 읽기에 다시 생긴다.
- 출처 키는 이름표마다 따로다. 늘 같은 `--actor`로 돌린다. 이름표를 바꾸면 같은 일정이 한 번 더 생긴다.
- `--area`는 새로 만드는 일정에만 영역을 붙인다. 없는 영역이면 그 일정은 실패다. 영역을 모르면 주지 않는다.
- Engram의 구독 주소(`/calendar.ics`)를 맥 캘린더가 받고 있어도 그 일정(`…engram-<id>-<날짜>@engram`)은 다시 들이지 않는다.
- 장소와 메모는 가져오지 않는다.

답은 한 줄이다: `{"read": 7, "created": 6, "updated": 0, "same": 0, "own": 1, "failed": 0, "dry_run": false}`. `own`은 Engram이 낸 일정이라 건너뛴 수다. 실패가 있으면 종료 코드 1이고 까닭은 표준 오류에 일정마다 한 줄이다. `--dry-run`은 쓰지 않고 수만 센다. 처음 돌릴 때는 `--dry-run`으로 먼저 본다.

정해진 때에 돌리려면 `launchd/com.example.engram-calendar.plist` 견본을 쓴다(`/bin/sh ~/engram/bin/engram-calendar import …`). 읽기 도구가 맥 캘린더 접근 허락을 받아 두어야 한다.
