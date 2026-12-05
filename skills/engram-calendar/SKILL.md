---
name: engram-calendar
description: Engram 일정을 캘린더와 맞출 때 쓴다. 사용자가 약속을 넣거나 고치거나, 캘린더와 DB가 다를 때 적용한다.
disable-model-invocation: true
---

# Engram 일정

> 상태: `engram-calendar preview`가 있다. 캘린더를 부르지 않고 항목도 쓰지 않는다. 결과는 항상 `held`다.

일정 쓰기는 이 명령 하나다. 이 스킬을 붙인 봇이 그 명령을 호출한다. 특정 봇 이름만 쓰게 하지 않는다. 일정의 제목, 날짜, 시작, 끝을 캘린더에 보내려면 `capture`나 `set`을 쓰지 않는다.

`engram-calendar preview --id <항목 id> --action create|edit|delete [--provider icloud|google] [--family]`

기본 provider는 `icloud`다. `--id`는 여러 번 줄 수 있다. 항목은 `GET /item`으로 읽는다. 일정이 아니면 `refused`다.

이유는 이 순서다. `--family`이거나 항목이 둘 이상이거나 동작이 `edit` 또는 `delete`면 `needs_confirm`이다. `icloud`에 일정 하나를 `create`하면 `unconfirmed`다. 그 밖은 `refused`다. 어느 이유도 캘린더에 넣지 않는다.

항목 원본은 DB다. 화면에서 보는 기준은 고른 캘린더이고 기본은 iCloud다. Google은 고를 수 있다. 둘 다 바뀌었을 때 캘린더 값을 남기는 쓰기와, 폰에서 직접 넣은 일정을 가져오는 일은 아직 없다.
