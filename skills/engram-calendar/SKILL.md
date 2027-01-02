---
name: engram-calendar
description: Engram 일정을 캘린더로 보내거나, 외부 달력(구글, 아이클라우드)의 일정을 Engram 화면에 함께 보일 때 쓴다.
disable-model-invocation: true
---

# Engram 일정

> 상태: 읽기(`engram-calendar pull`)는 된다. 외부 달력의 일정을 일정 화면과 대시보드에 함께 보여 준다. DB에는 넣지 않는다. 쓰기는 `engram-calendar preview`뿐이다. 캘린더를 부르지 않고 항목도 쓰지 않는다. 결과는 항상 `held`다.

## 캘린더로 쓰기 (미리보기만)

일정 쓰기는 이 명령 하나다. 이 스킬을 붙인 봇이 그 명령을 호출한다. 특정 봇 이름만 쓰게 하지 않는다. 일정의 제목, 날짜, 시작, 끝을 캘린더에 보내려면 `capture`나 `set`을 쓰지 않는다.

`engram-calendar preview --id <항목 id> --action create|edit|delete [--provider icloud|google] [--family]`

기본 provider는 `icloud`다. `--id`는 여러 번 줄 수 있다. 항목은 `GET /item`으로 읽는다. 일정이 아니면 `refused`다.

이유는 이 순서다. `--family`이거나 항목이 둘 이상이거나 동작이 `edit` 또는 `delete`면 `needs_confirm`이다. `icloud`에 일정 하나를 `create`하면 `unconfirmed`다. 그 밖은 `refused`다. 어느 이유도 캘린더에 넣지 않는다.

항목 원본은 DB다. 화면에서 보는 기준은 고른 캘린더이고 기본은 iCloud다. Google은 고를 수 있다. 둘 다 바뀌었을 때 캘린더 값을 남기는 쓰기는 아직 없다.

## 외부 달력 보이기

`engram-calendar pull [--reader <읽기 도구> [--past N] [--days N] | --file <파일>] [--skip <이름>]...`

맥의 달력 앱에 들어 있는 달력(구글, 아이클라우드 등)을 읽어 `<state_dir>/calendar.json`에 남긴다. 일정 화면(`/events`)과 대시보드가 이 파일을 읽어 Engram 일정과 함께 보여 준다. 달력에도 DB에도 쓰지 않는다. 구글 계정은 맥의 시스템 설정 > 인터넷 계정에 더하고 캘린더를 켜야 읽힌다.

Engram이 달력을 직접 읽지는 않는다. 읽기 도구가 낸 JSON을 받는다. `calendar`는 「계정 이름/달력 이름」이다.

```json
{"timezone": "Asia/Seoul", "events": [
  {"id": "…", "calendar": "iCloud/개인", "title": "치과", "all_day": false, "start": "2026-12-21T15:00:00+09:00", "end": "2026-12-21T16:00:00+09:00"},
  {"id": "…", "calendar": "Google/업무", "title": "출장", "all_day": true, "start": "2026-12-24", "end": "2026-12-26"}]}
```

`--reader`를 주면 `<읽기 도구> read --start <오늘-N> --end <오늘+N> --json`으로 띄운다. `--past`와 `--days`의 기본은 366일이다. 없으면 `--file`, 그것도 없으면 표준 입력을 읽는다. 종일 일정의 `end`는 마지막 날이다. 반복 일정은 회차마다 한 줄로 받는다.

- 읽을 때마다 파일을 통째로 바꾼다. 달력에서 고치거나 지운 일정은 다음 읽기에 그대로 따라온다. 고칠 것은 그 달력에서 고친다.
- 읽기 도구가 실패하거나 JSON이 아니면 앞의 파일을 그대로 둔다. 3시간 넘게 새로 읽지 못하면 일정 화면에 그 사실이 뜬다.
- `--skip`은 「계정 이름/달력 이름」에 그 글자가 든 달력을 뺀다(대소문자를 가리지 않는다). 여러 번 줄 수 있다.
- 이름이 같은 달력이 두 계정에 있으면 계정을 붙여 보인다(「개인 | 구글」). 계정 이름이 메일 주소여도 주소는 파일에 남기지 않는다.
- 제목과 때가 모두 같은 일정이 여러 달력에 있으면 한 번만 보인다. 일정이 많은 달력 것을 남긴다. 구글과 아이클라우드에 같은 일정을 둔 경우다.
- Engram에도 제목, 날짜, 시작 시각이 똑같은 일정이 있으면 화면에는 Engram 것만 보인다. 끝 시각은 보지 않는다. 파일에는 그대로 남는다.
- 장소와 메모는 남기지 않는다.
- Engram의 구독 주소(`/calendar.ics`)를 맥의 달력이 받고 있어도 그 일정(`…engram-<id>-<날짜>@engram`)은 다시 보이지 않는다.
- 화면에서만 보인다. 검색, `engram-cli agenda`, MCP, 구독 주소, DB 백업에는 없다.

답은 한 줄이다: `{"read": 8, "shown": 6, "skipped": 1, "own": 1, "same": 0, "failed": 0, "calendars": {"가족": 1, "개인 | 구글": 5}}`. `own`은 Engram이 낸 일정이라, `same`은 다른 달력과 겹쳐 뺀 수다. 못 읽은 일정이 있으면 나머지는 쓰고 종료 코드 1이며, 까닭은 표준 오류에 한 줄씩이다.

정해진 때에 돌리려면 `launchd/com.example.engram-calendar.plist` 견본을 쓴다. 읽기 도구가 맥의 캘린더 접근 허락을 받아 두어야 한다. 그만 보이게 하려면 작업을 끄고 `calendar.json`을 지운다.
