# Engram

[English](README.md) | 한국어

너와 나의 기억에 대한 갈무리.

여러 봇이 함께 쓰는 세컨드브레인 데이터베이스다. 봇 여럿이 동시에 내 일을 움직여도 아무것도 조용히 사라지지 않고, 누가 언제 무엇을 했는지 다 남는다.

본체는 Postgres 데이터베이스 하나다. 봇은 같은 스킬 글(`SKILL.md`)을 읽고 같은 API로 붙는다. 봇마다 따로 만들지 않고, 봇 이름은 소유자가 아니다. 사람은 대부분 봇에게 말로 남기고 묻는다. 화면은 하루 한 번 확인할 때 연다.

## 한눈에

- 2026-10-27에 시작해 매일 쓰는 운영 중인 시스템이다. 이 저장소는 공개용으로 새로 만든 것이라 커밋 이력이 짧다. 그 전의 커밋 1,700여 개와 PR 570여 개는 개인 값이 섞여 있어 비공개 보관본에 남겼다.
- Rust 워크스페이스 크레이트 21개와 모듈 1개, Rust 약 24만 줄, SQL 약 2만 2천 줄(마이그레이션 123개, DB 함수 파일 404개), 시험 함수 2,300여 개(2026-12-29 기준).
- Grok 같은 봇 여럿이 한 사람의 일을 함께 굴린다. 봇은 이름표마다 따로 낸 토큰으로 API에 붙고, 토큰의 범위(읽기, 작업판, 받은 내역 넣기 등)만큼만 쓴다. 봇이 무엇을 바꿨는지는 지울 수 없는 변경 기록에 남고, 두 봇이 같은 것을 동시에 바꾸면 늦은 쪽이 409를 받는다.
- 사람이 쓰는 화면, 봇이 쓰는 CLI와 MCP, 코딩 에이전트의 작업판이 모두 같은 API와 같은 Postgres를 본다.

```mermaid
flowchart LR
  bots["봇 (Grok, Claude, ChatGPT 등)"] -->|"토큰과 범위"| api
  agents["코딩 에이전트"] --> cli["engram-cli"]
  agents --> mcp["engram-mcp"]
  cli --> api["engram-api (HTTP)"]
  mcp --> api
  person["사람 (브라우저, 홈 화면 웹앱)"] --> page["engram-statuspage (화면)"]
  page --> api
  api --> db[("Postgres: 항목, 변경 기록, 검색")]
  api --> models["engram-models (임베딩, 재순위)"]
  ops["engram-ops (백업, 복원 점검, 마이그레이션)"] --> db
```

| 데스크톱 | 폰 |
|---|---|
| ![대시보드 데스크톱 화면](.github/readme/dashboard-desktop.png) | ![대시보드 폰 화면](.github/readme/dashboard-phone.png) |

화면 캡처는 시험용으로 지어낸 자료로 찍었다.

## 누구를 위한 것인가

ChatGPT, Claude, Grok, Meta AI 같은 여러 회사의 봇과 Claude Code, Codex, Cursor 같은 코딩 에이전트로 자기 일을 굴리는 사람을 위한 것이다. 이런 사람에게는 두 가지가 필요하다.

- 어떤 봇이든 같은 길로 붙는다.
- 봇이 한 일은 반드시 남는다.

그래서 파일 대신, 변경 기록을 지울 수 없게 남기는 데이터베이스를 골랐다. 그만큼 일반 노트 앱보다 다루기 어렵다.

이런 경우에는 맞지 않는다.

- 노트를 직접 쓰고 다듬는 일이 중심이다. 옵시디언 같은 편집기가 낫다. Engram의 노트 칸은 마크다운 글 칸 하나다.
- 휴대폰 앱이 필요하다. 앱은 없다. 휴대폰에서는 봇에게 말하거나, Tailscale을 켜고 맥의 화면을 브라우저(홈 화면 웹앱)로 연다.
- 늘 켜 둘 맥이 없다. 지금은 macOS(Homebrew, launchd)에서만 돈다.
- 기록을 평문 파일로 직접 고치고 싶다. 마크다운 내보내기(`engram-export`)는 읽기 전용 사본이다.

## 왜 파일이 아니라 데이터베이스인가

Engram은 옵시디언 볼트를 봇 여럿의 공용 저장소로 쓰다가 시작했다. 사람이 쓰는 노트로는 좋았다. 겪은 문제는 넷이었다. 봇이 도는 기기의 동기화가 자주 멈췄다. 봇이 읽는 값이 조금씩 틀어졌다. 봇이 한 일이 잘 보이지 않았다. 봇이 만든 파일이 사람 노트보다 많아져서, 기기마다 동기화를 기다리다 결국 노트를 보지 않게 됐다.

동기화 문제는 기록을 한 곳에 두고 봇과 기기가 그곳에 묻게 하면 풀린다. 데이터베이스를 고른 이유는 나머지 둘이다. 쓰기 전에 검사하고, 버전이 맞을 때만 고치고, 누가 바꿨는지 지울 수 없게 남기는 일은 파일로는 할 수 없다. 아래 표는 두 봇이 동시에 움직일 때 그 차이를 보여 준다. 파일 쪽에서 쓰기를 잃는 일은 시험으로 확인했고, 실제로 잃은 사례를 센 것은 아니다.

| 두 봇이 동시에 움직이는 장면 | 파일 노트(예: 옵시디언 볼트) | Engram |
|---|---|---|
| 같은 날 노트를 동시에 고친다. 한쪽은 할 일을 체크하고, 한쪽은 할 일을 더한다 | 나중에 쓴 쪽이 파일 전체를 덮어 한쪽 변경이 사라진다 | 할 일 하나가 행 하나라 서로 부딪치지 않는다 |
| 같은 할 일을 한쪽은 완료, 한쪽은 막힘으로 바꾼다 | 마지막에 닿은 값이 이긴다 | 늦게 온 쪽은 409를 받고 아무것도 바뀌지 않는다. 봇은 지금 상태를 다시 보여 주고 사람에게 묻는다 |
| "2번 끝"이라고 했는데 그 사이 다른 봇이 줄을 더했다 | 줄 순서가 밀려 다른 일이 체크된다 | 번호를 항목 id와 버전으로 바꿔 부르므로 그 일이 끝난다 |
| 한쪽 봇이 다른 기기의 사본을 본다 | 동기화되기 전까지 옛 내용으로 답한다 | 사본이 없다. 붙은 봇은 모두 같은 데이터베이스에 묻는다 |
| 같은 프로젝트를 다른 이름으로 부른다 | 태그와 링크가 둘로 갈린다 | 별칭이 한 행으로 풀어 준다. 모르는 이름이면 쓰지 않고 후보를 돌려준다 |
| 봇은 "했어요"라고 했는데 실제로는 없다 | 봇은 자기 사본에 쓴 데까지만 안다. 나중에 덮이거나 병합이 틀어져도 모른다 | 데이터베이스에 들어간 뒤에만 성공으로 답한다. 실패하면 성공처럼 보이는 출력을 내지 않는다 |
| 누가 언제 무엇을 바꿨는지 따진다 | 파일에는 적을 칸이 없다 | 모든 쓰기에 누가·받은 시각·일어난 시각이 붙고, 그 기록은 고치거나 지울 수 없다 |

근거는 아래와 같다.

- 파일 잠금은 약속한 프로그램끼리만 지킨다. 두 작성자가 같은 파일에 300번씩 쓰는 시험을 세 번 했다. 둘 다 잠금을 지키면 잃은 쓰기가 0이었고, 한쪽만 지키면 300번 중 190~300번이 사라졌다. 봇은 읽고 생각한 뒤에 쓴다. 그래서 생각하는 몇 초에서 몇십 초가 통째로 충돌 구간이 된다.
- 옵시디언 Sync는 기기 사이에서 엇갈린 마크다운 수정을 자동으로 합친다. 공식 문서도 합치다가 글이 겹치거나 형식이 깨질 수 있고, 그때는 손으로 고쳐야 한다고 적는다([Troubleshoot Obsidian Sync](https://obsidian.md/help/sync/troubleshoot)).
- Engram의 버전 충돌은 `crates/engram-api/tests/core_api.rs`의 B2가 확인한다. 낡은 버전으로 고치면 409와 지금 상태가 돌아온다.

## 예: 두 봇이 같은 할 일을 바꿀 때

두 봇이 같은 목록을 보고 있다. 할 일 42번은 버전 3이다.

```bash
engram-cli set 42 --version 3 --status done --actor mybot
# 종료 코드 0. 42번은 완료이 되고 버전 4가 된다.

engram-cli set 42 --version 3 --status blocked --actor claude-code
# 종료 코드 3. 아무것도 바뀌지 않는다.
# 표준 출력: "## 바꾸지 않음: 버전이 달라요 (지금 v4)"와 지금 상태
# 표준 오류: "engram-cli: 충돌이라 아무것도 바꾸지 않았어요 (version_conflict)"
```

두 번째 봇은 스킬 글대로 목록을 다시 불러 사람에게 확인받는다. 성공한 바꾸기는 누가·언제와 함께 변경 기록에 남고 `engram-cli today`와 화면의 「할 일」에 보인다. 거절된 쪽은 아무것도 바꾸지 않았으므로 기록도 없다.

## 어떻게 도나

- 기록은 노트가 아니라 행이다. 받은 말의 원문은 `documents`에 남기고 고치지 않는다. 할 일·일정·메모·프로젝트·작업일지는 `items` 한 표에 둔다. 작업일지(`kind` `log`, 091)는 봇과 작업판이 남기는 기록이라 노트 목록, 찾기, 캔버스, 연결 칸에 나오지 않고 할 일과 프로젝트의 작업일지 칸, 그날 한 일에만 나온다. 태그 `작업일지`, `결정기록`, `개선루프`를 단 노트는 작업일지로 들어간다. 변경 기록은 덧붙이기만 된다. 데이터베이스 트리거가 고치기·지우기·비우기를 거절한다.
- 보기는 같은 행을 거른 것이다. 「오늘」, 「지난 날」, 프로젝트, 저널은 따로 저장하지 않는다. 지난 날의 할 일 상태·날짜는 그날 끝 전에 일어난 기록으로 계산한다. 일정의 시작·끝·버전은 항목과 같다. 제목·본문·태그·프로젝트 이름은 지금 값이라, 나중에 고친 이름이 지난 날에도 보인다.
- 쓰는 문은 하나다. HTTP API 하나가 받고, CLI는 그 클라이언트다. MCP는 `engram-mcp`다. stdio로 `engram-cli`의 search, get, status, agenda, todos, brief, ms context, ms findings, work list와 쓰기 여덟(remember, capture, set, work add, work post, work claim, work done, work report)만 띄운다. API는 127.0.0.1에서만 듣고, Host가 받는 이름이 아니거나 Origin 머리가 달린 요청(브라우저가 보낸 것)은 막는다.
- 들어오는 문에서 거른다. 같은 출처키로 다시 오면 새로 만들지 않고 처음 결과를 돌려준다. 비밀값으로 보이면 422로 받지 않는다. 애매한 말은 봇이 `확인필요` 태그와 후보 2개를 붙여 남기고, 나중에 사람에게 묻는다(`engram-cli triage`).
- 봇은 스킬을 붙여 들어온다. `skills/`의 `SKILL.md`가 절차다. 봇마다 사본을 만들지 않는다.
- 휴대폰은 봇, 맥은 화면이다. 휴대폰에서는 봇에게 말하는 쪽이 빠르고, 맥에서는 화면에 바로 치는 쪽이 편하다. 그래서 매일 쓰는 일은 화면에서도 끝나게 하고, 키보드만으로(칸에 치고 Enter·⌘Enter) 되게 한다. 화면은 127.0.0.1에서 열고, 켜면 tailnet에서도 열린다. 화면에서 고치는 것은 할 일(줄과 할 일 페이지), 루틴, 그날 틀 노트 칸, 「검토할 프로젝트」, 프로젝트 만들기·고치기와 프로젝트 페이지의 할 일 추가, 작업일지·노트 남기기, 일간의 노트 한 줄, 노트·일정 고치기, 일정 추가, 일간 맨 위 「여러 줄」 칸의 여러 줄 붙여넣기(줄 앞의 `[할 일]`·`[일정]`·`[메모]`로 종류를 고르고, 없으면 할 일. 줄마다 그 칸과 같은 한 줄 풀이로 미리 보이고 한 번에 넣는다)이고, 이 맥과 `[status] edit_devices`의 사람 기기에서만 된다(「고치기 길」). 원고(`/write`)와 회계(`/ledger`)도 화면에서 쓴다. 별칭, 틀처럼 드문 일은 봇이나 CLI로만 한다.
- 잃지 않게 한다. 매시 age로 암호화한 덤프와 매일 복원 점검을 launchd로 돌린다(견본은 `launchd/`). 푸는 키는 이 맥에 두지 않는다.

## 지금 상태

된다.

- 말 남기기, 버전을 맞춘 바꾸기, 지울 수 없는 변경 기록
- 「오늘」·「지난 날」·저널·프로젝트 보기
- 프로젝트 행, 별칭, 연결, 속성 틀
- 확인필요 목록, CLI, 사람용 화면
- 할 일 담당. 자기 이름표만 맡고 내려놓는다. 다른 이름표가 맡고 있으면 거절한다.
- 암호화 덤프, 복원 점검
- 거절 장부. 거절된 쓰기를 값 없이 누가·언제·왜만 남긴다(`engram-cli rejects`).
- 봇의 항목 검색. `find`와 `search`가 키워드 원문과 가까운 벡터 원문을 모으고, 리랭커가 순서를 정한 뒤 원문 개수로 자른다. 노트는 원문이 아니라 지금 제목·본문으로 찾는다.
- MCP. `engram-mcp`가 search, get, status, agenda, todos, brief, ms_context, ms_findings, 작업판 목록 `work_list`(저장소나 프로젝트 필수)를 stdio로 붙인다. 쓰기 도구는 여덟이다: 기억 제안 `remember`, 할 일·노트·일정 한 건 `capture`, 항목 하나 바꾸기 `set`(판 번호 필수), 작업판 일 만들기 `work_add`(저장소나 프로젝트 필수, 같은 날 같은 내용이면 처음 일), 작업판 글 `work_post`, 작업판 잡기 `work_claim`, 작업판 끝내기 `work_done`(증거 필수, 보고 `report`는 본문 맨 위, PR 아닌 결과 주소는 `result`), 사용자 할 일에 보고만 넣기 `work_report`(상태·날·담당은 그대로). 모두 stdio만이다(이름표는 붙일 때 준 `ENGRAM_ACTOR`이고 봇이 주면 거절, 봇 토큰의 기억은 늘 확인 전 제안, write 범위가 없으면 403). 바깥에서 붙는 문은 `engram-mcp-http`다(기본 꺼짐, 읽기 여섯과 켜면 작업판 여섯, 앱마다 이름표를 따로 줄 수 있음, 켜면 넣기만 하는 식단·가계부 도구 둘, 「원격 MCP」).
- 잘못 넣은 원문 지우기. 소유자만 하고, 기본은 미리 보기다.
- 봇별 토큰과 범위. 설정 `engram_require_token = true`면 토큰 없는 쓰기는 401 `token_required`다(아래 「토큰」).
- 다른 기기의 봇. tailnet 안에서 `tailscale serve`가 `/api` 경로를 이 맥의 127.0.0.1:8765로 넘기면 토큰으로 붙는다. 그 이름은 `engram_allowed_hosts`에 넣고 토큰 강제를 켠다. 인터넷에서 붙는 길은 없다.
- 글에 그림과 파일 붙이기(파일 하나 10MB까지, 「지우기」의 그림과 파일 정리).
- 모듈: 원고(`manuscript`), 작업판(`work`), AI 담당과 하루 리포트(`agent`), 회계와 받은 내역(`ledger`). 설정으로 끄거나 빼고 빌드한다(「설정」).
- HTTPS 문으로 연 화면의 오프라인 읽기와, 끊긴 동안 쓴 글 나중에 보내기.

아직이다.

- tailnet 밖(인터넷)에서 도는 봇이 붙는 길.
- 읽기의 토큰 강제. `engram_require_token`은 쓰기만 막는다. 토큰 없는 읽기는 장부처럼 모듈이 범위를 정한 경로에서만 401이다. `/api`를 tailnet에 열면 그 안의 기기는 토큰 없이 나머지를 읽는다.
- 할 일 상태는 할 일·막힘·완료·취소뿐이다. 담당이 없어도 끝낼 수 있다. `set --assignee`로는 남에게 넘기지 못한다. 다른 봇에게 맡기는 길은 작업판의 `work add --for`뿐이다.
- 봇끼리 중복. 출처키에 봇 이름표가 들어가서, 같은 말을 두 봇이 각자 남기면 두 행이 된다.
- 캘린더로 보내는 쓰기. `engram-calendar preview`는 `held`만 돌려주고 넣지 않는다.

### 토큰

`engram-token --config … --new claude-code --scope read,work --out <파일>`로 만들고(owner 범위는 `owner_actor`에게만), 봇은 환경 변수 `ENGRAM_TOKEN` 또는 `ENGRAM_TOKEN_FILE`로 넘긴다. 환경 변수를 넣을 자리가 없는 도구는 설정 `token_dir`에 `<이름표>` 파일을 두면 engram-cli가 쓰기의 actor 로 골라 읽는다. 토큰이 오면 API가 actor와 범위(read·work·write·owner·ledger·ledger_inbox·ledger_owner·meal·remote·rondo·pm)를 토큰으로 정하고(원고 제안 `/ms/proposal`·지적 `/ms/findings` 올리기는 work로 된다. 수락·거절은 write. 식단 넣기 `/meal`은 meal로 되고 write가 품는다), 없으면 강제를 끈 동안에는 본문 `actor` 이름표를 그대로 받는다. 모듈은 읽기 경로에도 자기 범위를 정할 수 있다(`Module::read_scope`, 기본 read). `ledger`처럼 read·work·write가 아닌 범위는 owner만 품고(write·read 토큰으로는 안 된다), 강제를 끈 채로도 토큰 없는 요청은 401이다. 강제를 끈 동안 토큰 없는 쓰기는 API 로그에 `no_token` 한 줄을 남긴다. 그 줄이 사라지면 설정 `engram_require_token = true`로 강제한다. `--list`·`--revoke <id>`로 보고 끊는다.

### 일부러 그대로 둔 것

아래 셋은 빈틈인 줄 알고 그대로 둔다. 조여도 막히는 것이 적고, 혼자 쓰는 무인 서버에는 짐이 더 커서다. 비밀값이 든 노트에는 `민감` 태그를 붙인다. 이 태그는 원격 MCP 문과 공유 링크(만들기·다시 내보내기·자동 반영)에서 그 글을 뺄 뿐이고, tailnet 안의 읽기에서는 가리지 않는다.

- tailnet 안의 읽기에는 토큰이 없다. `/api`를 `tailscale serve`로 열면 tailnet의 기기는 토큰 없이 읽고, 화면도 읽기에 따로 토큰을 싣지 않으니(주인 기기의 고치기와 주인 범위 읽기만 소유자 토큰을 싣고, 실행 환경에 `ENGRAM_TOKEN`이 있으면 그것을 싣는다) tailnet에서 화면을 여는 기기도 다 읽는다. tailnet에는 내 기기와 내 봇만 있고 봇은 이미 읽기 토큰을 가진다. 그래서 읽기에 토큰을 걸어도 봇 기기가 뚫린 경우는 못 막고, CLI·MCP·화면마다 토큰을 싣는 번거로움만 는다. 쓰기는 토큰과 범위로 막는다(「토큰」). tailnet에 남의 기기를 들이면 이 판단은 다시 한다.
- DB 접속은 비밀번호를 보지 않는다. Homebrew가 만든 `pg_hba.conf`는 로컬 소켓과 127.0.0.1·::1을 모두 `trust`로 둔다. Postgres는 바깥 주소에 열지 않으니 붙을 수 있는 것은 이 맥 안의 프로그램뿐이고, 그 프로그램은 관리자 역할로도 붙는다. 비밀번호 방식으로 바꿔도 서비스가 모두 한 맥 계정으로 돌아서 같은 프로그램이 `~/.secrets`의 비밀번호 파일을 읽는다. 막히는 것이 없다. 그래서 공유 서버의 DB 역할(`engram_share`)이 좁은 것은 그 서버의 버그에 대비한 것이고, 프로세스를 통째로 빼앗긴 경우까지 막지는 못한다.
- 디스크 암호화(FileVault)는 끈다. 켜면 맥이 다시 켜질 때마다 누가 암호를 쳐야 서비스가 뜬다. 정전이나 업데이트 뒤 혼자 다시 켜져야 하는 서버라 끈 채 둔다. 맥을 도둑맞으면 DB 파일은 그대로 읽힌다. 맥 밖으로 나가는 덤프는 age로 암호화돼 있고 푸는 키는 이 맥에 없다.

## 올리지 않는 것

개인 노트, 비밀번호, 백업, 로그, 볼트 원문, 클라우드 경로, 호스트 이름은 올리지 않는다. 그런 값은 `config/engram.toml`과 환경 변수에만 둔다. 그 파일은 git에 넣지 않는다.

### 시뮬레이션

`crates/engram-sim/`은 봇 여럿과 사람이 같은 Engram을 동시에 쓰는 상황을 시험 DB에서 재현한다. 실제 API, 상태 화면, CLI, MCP, Chrome을 띄우고, 판이 끝나면 호출 장부와 DB를 맞춰 본다. 실DB와 운영 포트는 건드리지 않는다. 모델 서버는 가짜를 쓴다.

```bash
cargo run -p engram-sim --example sim -- --config config/engram.toml --stage solo --people --seed 1
cargo run -p engram-sim --example sim -- --config config/engram.toml --stage same --seed 1
cargo run -p engram-sim --example sim -- --config config/engram.toml --stage mixed --people --seed 1
cargo run -p engram-sim --example sim -- --config config/engram.toml --stage fault --people --seed 1
cargo run -p engram-sim --example sim -- --config config/engram.toml --stage day --scale 3 --minutes 20 --people --seed 1
cargo run -p engram-sim --example sim -- --config config/engram.toml --stage day --scale 8 --minutes 20 --people --own-cluster --seed 1
cargo run -p engram-sim --example sim -- --config config/engram.toml --stage limit --own-cluster --seed 1
```

규모 8 이상과 `limit`는 `--own-cluster`로만 돈다. 운영과 Postgres 연결 한도를 나눠 쓰지 않기 위해서다. 보고서는 `tmp/sim/<시각>/report.md`에 남는다. 어긴 규칙이 있으면 종료 코드 1이다.

### 경계 검사

`check-boundary`(배포한 `~/engram/current/check-boundary`)는 개인 값이 저장소에 들어가지 않게 막는다. 걸리면 `경로:줄: 규칙`만 내고 찾은 글자는 내지 않는다. 줄 0은 경로 이름 자체다. 깨끗하면 0, 위반이 있으면 1, 사용 오류는 2로 끝난다.

```bash
~/engram/current/check-boundary --tracked                 # 추적 중인 모든 파일
~/engram/current/check-boundary --staged                  # 커밋하려고 올린 파일
~/engram/current/check-boundary --push origin/main..HEAD  # 밀어 올릴 커밋의 더한 줄, 메시지, 작성자 이메일
~/engram/current/check-boundary --commits origin/main..origin/<브랜치>  # 같은 검사를 원격에 있는 커밋까지
gh pr view <번호> --json title,body --jq '.title, .body' | ~/engram/current/check-boundary --pr-text  # PR 제목과 본문(본문 첫 줄 출처 주석의 로그인만 뺌)
```

목록 없이 도는 일반 규칙은 아래와 같다. 자리 표시는 오른쪽 값을 쓴다.

| 규칙 | 걸리는 것 | 자리 표시 |
|---|---|---|
| `home-path` | `/Users/<이름>`, `/home/<이름>`(주소 안의 `/home/`은 뺌) | `/Users/YOURNAME`, `/home/YOURNAME` |
| `launchd-label` | `com.<낱말>.` 이름표 | `com.example.` |
| `tailnet-host` | `*.ts.net` | `*.example.ts.net` |
| `cgnat-ip` | 100.64.0.0/10 안의 IPv4 | 없음 |
| `email` | 이메일 주소 | `*@users.noreply.github.com`, `noreply@anthropic.com`, `@example.` 도메인 |
| `age-key` | `age1` 공개키 | 없음 |
| `age-secret` | `AGE-SECRET-KEY-1` 개인키 | 없음 |
| `bot-token` | `egt_` 뒤 16진수 64자인 API 토큰 | 없음(시험 값은 조각을 이어 만든다) |
| `password` | 설정 줄 모양의 비밀번호(`password = …`, `export PGPASSWORD=…`, 열쇠 이름이 password·passwd로 끝남)와 `postgres://<이름>:<비밀번호>@` | 값이 `$`, `<`, `{`, `:`로 시작하는 자리 표시. `password_file`은 걸리지 않는다 |
| `author-email` | `--push`·`--commits`에서 noreply가 아닌 작성자 이메일 | `*@users.noreply.github.com`, `noreply@anthropic.com`(클라우드 세션) |

`--push`(pre-push 훅)는 원격 추적 브랜치에 이미 있는 커밋을 빼고 본다. 그래서 클라우드에서 밀어 올린 커밋은 맥 훅이 보지 못한다. 대신 `bin/engram-merge`가 머지 전에 `--commits <바탕>..<PR 머리>`로 PR 커밋 전부를 본다. 여기서 걸리면 main에 들어가지 않는다.

규칙에서 빼 주는 파일은 없다. 시험에 걸리는 견본이 필요하면 지어낸 값을 조각으로 이어 만든다(`crates/engram-ops/tests/check_boundary.rs`).

누구나 일반 규칙만으로 돌릴 수 있다. 관리자는 공개하지 않는 금지어 목록을 더 건다. 목록은 한 줄에 하나, `#`은 주석이고, 대소문자를 가리지 않고 파일 내용과 경로에서 찾는다. 경로가 디렉터리면 그 안의 `*.txt`를 모두 읽는다. 가리킨 목록이 없으면 2로 멈춘다.

```bash
git config engram.denylist <목록 파일 또는 디렉터리>   # 또는 ENGRAM_DENYLIST=<경로>
git config core.hooksPath .githooks                   # pre-commit 은 --staged, pre-push 는 --push
```

## 저장소 구성

| 경로 | 무엇 |
|---|---|
| `crates/engram-api` | HTTP API |
| `crates/engram-cli` | 봇이 부르는 CLI(API 의 클라이언트) |
| `crates/engram-mcp` | MCP 서버: stdio(`engram-mcp`, 읽기 도구와 `work_list`, `remember`·`capture`·`set`·`work_add`·`work_post`·`work_claim`·`work_done`·`work_report`)와 켜야 여는 바깥 문(`engram-mcp-http`, 읽기와 작업판 목록·쓰기, 고정 토큰이나 OAuth 로그인, 앱마다 이름표와 고정 키) |
| `crates/engram-statuspage` | 화면(API 의 클라이언트, DB 에 붙지 않음) |
| `crates/engram-ui` | 공용 화면 부품: 글꼴, 아이콘, 색과 크기, 입력 칸, 단추, 목록 줄. 화면과 따로 도는 모듈(가계부, PM 등)이 같은 것을 씀(「공용 화면 부품」) |
| `crates/engram-web` | 새 화면(따로 8772). 옛 화면으로 돌아가 걷어낼 예정 |
| `crates/engram-share` | 공유 링크의 공개 쪽(`engram-share`). 의존을 적게 두려고 화면과 나눔 |
| `crates/engram-restore` | 매일 복원 점검(`engram-restore-check`). 화면의 복원 단추도 같은 코드를 부름 |
| `crates/engram-ics` | 일정 구독(`/calendar.ics`)과 반복 규칙. 화면 서버가 같은 길에 닮 |
| `crates/engram-band` | 장애 띠(「시스템 확인 필요」) 줄. 두 화면이 state 파일과 API 답으로 같은 줄을 만듦 |
| `crates/engram-link` | 바깥 모듈과 주고받는 형식과 검사. 정본은 그 안 `contract/`의 예시 JSON |
| `crates/engram-mdhtml` | 본문 마크다운을 HTML 로(화면과 공유 서버) |
| `crates/engram-base` | 날짜·시간대·설정·장애 기록 공용 조각(화면과 위 서비스들이 씀) |
| `crates/engram-models` | 임베딩·재순위 모델 서버(MLX, 맥 전용) |
| `crates/engram-ops` | 운영 도구: 마이그레이션, 백업 정리, `check-boundary`, `check-tests` |
| `crates/engram-compile` | 원고를 txt·docx·hwpx·pdf·epub 하나로 묶기 |
| `crates/engram-sim` | 봇 여럿과 사람이 시험 DB 를 같이 쓰는 시뮬레이션(「시뮬레이션」) |
| `crates/engram-core` | API·CLI·도구가 같이 쓰는 코드(JSON, 설정, DB 연결 등) |
| `crates/engram-url` | 주소 읽기와 Host·Origin 검사(모델 서버는 engram-core 없이 이것만 씀) |
| `crates/engram-testkit` | 시험 도우미(임시 DB, 브라우저) |
| `crates/engram-work-hook` | 코딩 세션을 작업판에 남기는 훅(「작업판 훅」) |
| `modules/scriv` | 스크리브너 꾸러미 가져오기·내보내기 |
| `engram/migrations`, `engram/functions` | 스키마 SQL 과 DB 함수 원본(`<스키마>/<이름>.sql`) |
| `skills/` | 봇이 읽는 절차(`SKILL.md`) |
| `bin/`, `launchd/` | 맥 운영 스크립트와 launchd plist 견본 |

## 설치

PostgreSQL 18, PGroonga, pgvector, age, cmake는 Homebrew로 깐다. Rust는 rustup으로 깔면 `rust-toolchain.toml`의 판을 저절로 쓴다. 모델 서버(`engram-models`)는 MLX를 쓰므로 Xcode의 Metal Toolchain도 있어야 한다.

```bash
brew install postgresql@18 pgroonga pgvector age cmake
cargo build --release --locked -j 4
```

실행 파일은 `target/release/`에 생긴다. `engram`(API), `engram-cli`, `engram-mcp`, `engram-mcp-http`, `engram-statuspage`, `engram-share`, `engram-restore-check`, `engram-migrate`, `engram-embed`, `engram-export`, `engram-prune`, `engram-calendar`, `engram-inbox`, `engram-icons`, `engram-token`, `engram-agent`, `engram-scriv`, `engram-ledger-migrate`, `engram-models`, `engram-work-hook`, `check-boundary`, `check-tests`, `check-audit`다. 모델 서버는 MLX 빌드가 만든 `mlx.metallib`(`target/release/build/mlx-sys-*/out/build/lib/`)을 옆에 두어야 돈다. `engram-migrate`와 `engram-icons`는 빌드한 체크아웃의 `engram/migrations`, `engram/functions`, `engram/static`을 읽으므로 운영에 쓸 체크아웃에서 빌드한다. 모델 가중치는 `bin/engram-install-models`가 `~/engram/models`로 옮기고 `models.lock`으로 확인한다.

운영은 `~/engram/releases/<커밋>/`에 실행 파일과 `mlx.metallib`을 모으고 `bin/engram-install`로 `~/engram/current/`에 넣는다. 이 스크립트는 실행 파일을 늘 같은 인증서(`ENGRAM_SIGN_IDENTITY`, 기본 `Engram Local Signing`)와 파일 이름으로 서명한다. macOS가 문서 폴더·Google Drive 허락을 실행 파일의 경로와 서명으로 기억하기 때문이다. 되돌릴 때도 이전 릴리스 폴더로 같은 스크립트를 돈다. 운영 체크아웃을 배포할 커밋으로 옮긴 뒤 `bin/engram-deploy`가 빌드, 릴리스 폴더, 시험용 코드 검사, 백업, 설치, 바뀐 서비스만 다시 띄우기, 확인을 한 번에 한다. 다시 띄우기나 확인이 실패하면 직전 릴리스로 되돌린다(마이그레이션이 들어간 배포는 되돌리기 명령만 찍는다). 확인이 끝나면 운영 스크립트(`engram-deploy`의 `OPS_SCRIPTS`: 덤프·내보내기·백업 정리·복원 점검·복원 연습·백업 상태·PG 감시·AI 실행기)를 `~/engram/bin/`에 맞춘다. launchd 작업과 손으로 도는 운영 명령이 그 사본을 돌기 때문이다. 없는 스크립트는 새로 넣고, 이미 있는데 이 체크아웃의 `bin/`과 다른 것은 바꾼다. 체크아웃에서만 도는 `engram-check`, `engram-deploy`, `engram-install`, `engram-install-models`, `engram-merge`는 넣지 않는다. `bin/`에 스크립트를 더하면 `OPS_SCRIPTS`에 넣을지 정한다. 정하지 않으면 시험이 실패한다. `--check`는 아무것도 바꾸지 않고 할 일만 보여 준다. 맥 검사를 거친 머지인지, HEAD가 `origin/main`에 있는지, 지금 릴리스 뒤 커밋이 경계 검사를 통과하는지를 먼저 보고 아니면 멈춘다(「확인」). 지금 릴리스 뒤로 마이그레이션이나 함수 파일(`engram/functions`)이 바뀌었으면 `--migrate`를 줘야 운영 DB에 적용하고, 없으면 멈춘다. 매시 :06~:09(백업)와 :16~:18(백업 정리), 04:29~04:35(복원 점검)에는 돌지 않는다. 시험은 돌리지 않으니 같은 커밋에서 전체 시험을 먼저 돌린다. 덤프와 백업 상태 스크립트는 `bin/engram-dump.sh`, `bin/engram-status.sh`다.

### 작업판 훅

`engram-work-hook`은 코딩 세션을 작업판에 잇는다. 아래 예는 릴리스의 실행 파일을 `~/engram/bin/`에 둔 경우다. 설치하지 않아도 `engram-cli work`는 그대로 된다. Claude Code는 설정의 `hooks`에 이렇게 넣는다.

```json
{"hooks": {
  "SessionStart": [{"hooks": [{"type": "command", "timeout": 5, "command": "~/engram/bin/engram-work-hook session-start"}]}],
  "UserPromptSubmit": [{"hooks": [{"type": "command", "timeout": 5, "command": "~/engram/bin/engram-work-hook touch"}]}],
  "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "timeout": 5, "command": "~/engram/bin/engram-work-hook touch"}]}],
  "Stop": [{"hooks": [{"type": "command", "timeout": 5, "command": "~/engram/bin/engram-work-hook stop"}]}],
  "SessionEnd": [{"hooks": [{"type": "command", "timeout": 5, "command": "~/engram/bin/engram-work-hook session-end"}]}]
}}
```

세션을 시작하면 `work start` 요약과 시작 안내의 규칙·확인된 기억(`brief --start --actor <이름표>`)이 맥락에 들어가고, `work settle --all`을 뒤에서 띄운다. 둘은 같이 돌고, 어느 한쪽이 안 닿으면 그쪽만 빠진다. 시작 안내를 못 받으면(시간 초과, 오류, 빈 답) 출력 첫 줄에 `[Engram 시작 안내를 못 불러왔어요: 이유]`를 넣는다. 어느 저장소의 세션이든 머지된 일을 모든 저장소에서 끝낸다. 기다리지 않는다. 일 없는 저장소에서는 요약이 0줄이다. `touch`는 60초에 한 번 기한을 늘린다. Stop은 잡은 뒤 글이 없는 일이 있으면 일마다 한 번 인계를 남기라고 막는다. PR을 만들거나 main에 푸시하고 판에 안 쓰면 턴 끝에 한 번 묻는다. 세션이 끝나면 기한을 10분 안으로 당긴다.

모든 길이 2초 안에 끝나고, 무슨 일이 나도 종료 0이다. 위 한 줄 말고는 실패를 찍지 않는다. 값을 적지 않는 한 줄 로그가 `~/engram/logs/work-hook.log`에 남는다. `ENGRAM_CLI`, `ENGRAM_ACTOR`로 명령 경로와 이름표를 바꾼다. 기본은 `~/engram/current/engram-cli`와 `claude-code`다. `GROK_SESSION_ID`가 있으면 이름표는 `grok-build`다.

설정을 Engram 없는 컴퓨터와 나눠 쓰면 파일이 없어 훅 오류가 뜬다. 그때는 `command`를 `[ -x ~/engram/bin/engram-work-hook ] && ~/engram/bin/engram-work-hook touch || true`처럼 감싼다.

agy(Antigravity CLI)는 SessionStart 훅의 `command`에 `~/engram/bin/engram-work-hook session-start --format agy`를 넣는다. 같은 글을 `{"injectSteps":[{"systemMessage":{"systemMessage":"…"}}]}` 모양으로 내고, 넣을 것이 없으면 `{}`다. 이름표는 `ENGRAM_ACTOR`가 없으면 `agy`다.

세션 값은 도구가 준 `session_id`(agy는 `conversationId`) 전체이고, 글자 규칙에 안 맞으면 세션 없이 진행한다. Bash 명령은 도구가 넣어 주는 `CLAUDE_CODE_SESSION_ID`로 같은 세션이 된다.

### 데이터베이스

앱 계정 `knowledge_app`과 DB `knowledge`를 만든다. 확장 두 개(vector, pgroonga)는 이 맥 사용자가 로컬 소켓으로 만든다. 마이그레이션은 확장을 만들지 않는다.

```bash
PG=/opt/homebrew/opt/postgresql@18/bin
mkdir -p ~/.secrets && chmod 700 ~/.secrets
(umask 077; openssl rand -hex 24 > ~/.secrets/postgres-knowledge_app.pw)
$PG/psql -X -d postgres -v pw="$(cat ~/.secrets/postgres-knowledge_app.pw)" <<'SQL'
create role knowledge_app login password :'pw';
SQL
$PG/createdb -O knowledge_app knowledge
$PG/psql -X -d knowledge -c 'create extension vector' -c 'create extension pgroonga'
```

설정을 복사하고 `primary_host`를 `scutil --get LocalHostName` 값으로 바꾼 뒤 마이그레이션을 적용한다.

```bash
mkdir -p config && cp engram/engram.toml.example config/engram.toml
target/release/engram-migrate --config config/engram.toml
```

DB 함수의 원본은 `engram/functions/<스키마>/<이름>.sql`이다. `engram-migrate`는 마이그레이션을 끝까지 올린 뒤 그 폴더의 함수를 한 트랜잭션에서 모두 다시 깐다. 마이그레이션(077부터)은 표·열·데이터와 `drop function`만 맡는다. 함수만 다시 깔 때는 `engram-migrate --config … --functions-only`이고, 함수를 되돌릴 때는 그 폴더를 옛 커밋으로 맞춘 뒤 같은 명령을 돈다. 함수 파일을 지웠는데 그 이름의 함수가 DB에 남아 있으면(원장 `public.function_sources`에는 있고 파일은 없음) 다시 깔기가 멈추고 아무 함수도 바꾸지 않는다. 다시 깔기는 파일이 있는 함수만 덮으니 지운 함수가 몰래 남기 때문이다. 지운 함수면 마이그레이션에 `drop function`을 쓴다. 옛 판으로 되돌리며 새 판의 함수를 남겨 둘 때는 `--keep-missing`을 더한다. 그 함수의 원장 줄도 남아 다음 다시 깔기가 또 알린다.

`target/release/engram --config config/engram.toml`로 띄우고 `curl -s 127.0.0.1:8765/health`의 `writable`이 `true`면 된다. 견본은 `engram_require_token = true`라서 토큰 없는 쓰기는 401이다. 화면과 CLI로 쓰기 전에 소유자 토큰을 만든다: `target/release/engram-token --config config/engram.toml --new <owner_actor> --scope owner --out <token_dir>/<owner_actor>`(위 「토큰」).

`/health`의 `functions`는 DB 함수(plpgsql)가 답하는지다. `false`면 `ok`와 `writable`이 `false`이고 `write_block_reason`이 `functions_down`이며 503이다. `embed`와 `rerank`는 모델 서버가 지금 답할 때만 `true`다. 쓰기까지 돼야 하는 확인은 `/health?strict=1`을 쓴다. `writable`이 `false`면 503이고, `strict`가 없으면 읽기 전용 정비와 정본이 아닌 호스트는 200이다.

원문은 2,000자마다 조각 하나로 벡터를 둔다. 노트는 지금 글(제목과 본문)로 같은 크기의 조각 벡터를 따로 두고(`search.note_embeddings`), 고치면 다시 만든다. 찾기는 모든 조각에서 가까운 것을 찾는다. 리랭커는 원문마다 가까운 조각이나 낱말이 든 첫 조각으로 순서를 매긴다. 낱말이 든 조각은 낱말 둘레 600자만 리랭커에 넘긴다. 리랭커 시간이 글 길이에 비례해서다. 뜻으로만 맞은 조각은 통째로 넘긴다.

검색어 안에 거르기를 섞어 쓴다: `tag:태그`(항목에 붙은 태그, 여러 개면 모두. `tag:요리`는 `요리/메인`처럼 그 밑의 태그도 잡는다), `area:영역`(`--area`와 같다), `kind:task|note|event`(여러 개면 그중 하나), `after:YYYY-MM-DD`(그날부터), `before:YYYY-MM-DD`(그날 전까지), `-낱말`(제목·본문·원문에 그 낱말이 있으면 뺀다). 날짜는 항목의 날짜이고 없으면 만든 날이다. 값에 빈칸이 있으면 값을 따옴표로 묶는다(`tag:"두 낱말"`). 따옴표로 묶은 구절 안은 거르기로 읽지 않는다. 거르기만 쓰면(`tag:업무 kind:note`) 맞는 것을 나중 것부터 낸다. 나머지 글은 그대로 글자와 뜻으로 찾는다. 풀이는 API가 하고(`crates/engram-api/src/query.rs`) 판정은 DB 함수 `search.passes` 하나라서 `/find`(CLI·MCP·바깥 문)와 화면 검색(`/items?kind=all&q=`)이 같은 문법이다. 첨부(PDF·그림)에서 뽑은 글로 잡힌 항목에도 같은 거르기가 걸리고, `-낱말`은 첨부 글에 그 낱말이 있어도 뺀다. 바깥 문의 가리기는 그대로여서 가린 태그나 가린 영역으로는 거르지 못한다. 잘못 쓴 값(`kind:project`, `before:어제`)은 400이고 화면은 빈 결과로 보인다.

모델 서버가 죽거나 답이 없으면 `/find`는 키워드로 찾은 것을 주고 `partial: true`를 붙인다. 질의 벡터는 10초, 순서 매기기는 15초까지 기다려 CLI의 30초 안에 끝난다. CLI는 맨 위에 `모델이 멈춰 키워드로 찾은 결과예요. 없다고 단정하지 마세요.`를 찍는다.

모델 서버는 3분 동안 일이 없으면 두 모델(약 2.9GB)을 내려놓고, 다음 요청이 오면 다시 읽는다. 그동안 그 요청은 읽는 시간만큼 늦다. 내려놓을 때와 다시 읽을 때 모델 서버의 표준 출력 로그에 `모델 내려놓음`, `모델 다시 읽음 Nms`를 남긴다. 늘 들고 있게 하려면 실행 인자에 `--sleep-after 0`을, 시간을 바꾸려면 초를 준다.

`/health`의 `embed_missing`은 벡터 조각이 모자란 원문 수다. API는 이 수를 60초 동안 기억해 내고, 채우기가 묶음을 넣으면 다시 센다. 모델 서버가 붙으면 API가 그 원문을 오래된 것부터 2만 자씩 묶어 뒤에서 채운다. 2만 자보다 긴 원문은 혼자 한 묶음이다. 모델 서버가 오류로 답하거나 벡터가 틀리면 묶음이 실패한 것이고, 그때는 하나씩 다시 넣는다. 혼자서도 실패한 원문은 건너뛰고 `임베딩 보류 document=<id>`를 남긴다. 다 돌면 API의 표준 오류에 `빈 벡터 채움 <수> 건너뜀 <수>`를 남긴다. DB가 쓰기를 막거나 내려가면, 또는 모델 서버가 연결을 거절하거나 답하지 않으면 `임베딩 보류 빈 벡터 채우기 멈춤` 한 줄을 남기고 멈춘다. 남은 것과 건너뛴 것은 `/health`가 빈 벡터를 다시 셀 때 다시 채운다. 한 번 돌고 나면 10분 뒤에야 또 돈다(`ENGRAM_REFILL_SECONDS`로 바꾼다). API를 다시 띄울 때도 채운다.

한꺼번에 가져올 때는 `POST /capture`와 `PUT /item`에 `"index": false`를 넣는다. 그러면 쓰기마다 벡터를 넣지 않고 뒤에서 도는 채우기가 넣는다. 기본은 `true`이고, 불리언이 아니면 400이다.

덤프(`bin/engram-dump.sh`)는 age 공개키가 있어야 돈다. 키는 다른 기기에서 `age-keygen`으로 만들고, 공개키(`age1…`) 한 줄만 `keys/engram-backup-age-public.txt` 또는 `ENGRAM_AGE_PUB`에 둔다. 개인키는 이 맥에 두지 않는다. 암호화가 실패하면 평문 덤프를 남기지 않고 지운 뒤 종료 코드 4로 끝난다. launchd 작업으로 돌다 실패하면 화면 알림(`Engram 백업`)을 띄운다.

할 일 알림(`bin/engram-remind.sh`)은 감시(`pg-watchdog`)가 Postgres 가 답할 때 1분마다 부른다. 따로 launchd 작업을 두지 않는다. `engram-cli today --only open,events --json`(열린 할 일과 오늘 일정만)을 한 번 읽어, 오늘 것 가운데 시작 시각이 있는 할 일·일정은 시작 10분 전부터(맥이 자다 깨도 놓치지 않게 시작 10분 뒤까지) 한 번, 시각이 없는 것은 09:00 뒤 첫 실행에서 묶어서 한 번 화면 알림으로 띄운다. 보낸 것은 `state/remind-sent.txt`에 적어 다시 띄우지 않는다. launchd 가 띄운 감시가 부를 때만 움직이고(감시가 자기 launchd 이름표를 `REMIND_LAUNCHD`로 넘긴다) 손으로 돌리면 아무것도 하지 않는다. 오늘 것을 못 읽거나 알림을 못 띄우면 장애 기록의 「할 일 알림」(`remind`)에 까닭 한 줄이 남고, API 에 잠깐 안 닿은 것은 남기지 않는다. `민감` 태그가 붙은 것은 제목 대신 「일정 1개」처럼 수만 낸다. 감시 plist 의 `EnvironmentVariables`에 `ENGRAM_REMIND=0`을 넣으면 끈다. `REMIND_LEAD`(분), `REMIND_MORNING`(HH:MM)으로 때를 바꾼다. 폰으로는 보내지 않는다.

개인키가 없으니 이 맥은 백업을 풀어 보지 못한다. 그래서 복원 점검이 공개키를 처음 본 것과 비교한다. 처음 본 키의 지문을 `state/age-pub.sha256`에 적어 두고, 그 뒤 키 파일이 달라지면 점검이 `age_key`로 실패하고 상태 화면이 알린다. 키를 일부러 바꿨으면 그 파일을 지운다. 다음 점검이 새 키를 적는다. 이 비교는 키가 바뀐 것만 잡는다. 백업이 실제로 열리는지는 `bin/engram-restore-drill`로 가끔 직접 본다. 터미널에서 돌리면 개인키를 물어보고(입력은 안 보인다), 가장 최근 덤프를 풀어 임시 DB `knowledge_drill`에 되살린 뒤 평문 해시와 표마다 행 수를 매니페스트와 견준다. 통과하면 `통과 tables=… rows=…`를 찍고 `logs/restore-drill.log`에 한 줄 남긴다. 개인키는 파일에 쓰지 않고, 평문 덤프와 임시 DB는 실패해도 지운다. 연습은 월 1회 사람이 한다(개인키를 자동화에 넣지 않는다). 통과·실패는 장애 기록(`state/incidents.tsv`, 출처 `restore-drill`)에도 남고, 상태 화면이 `restore-drill.log`의 마지막 통과를 보여 준다. 35일을 넘기면 상태가 "주의"가 된다.

Postgres 메이저 판을 올린 뒤에는 `$PG/psql -X -d knowledge -c 'REINDEX INDEX core.aliases_name'`을 한 번 돈다. 이름 비교(`core.norm_name`)의 `lower()`가 판의 유니코드 표에 따라 달라질 수 있어서다.

### 새 맥에서 되살리기

맥이 망가졌을 때 새 맥에서 운영 DB를 되살리는 순서다. 암호화 덤프를 임시 DB에 푸는 데까지는 복원 연습(`bin/engram-restore-drill`)이 달마다 본다. 아래 순서를 처음부터 끝까지 돌려 본 적은 아직 없다.

걸린 시간은 여기에 적는다. 복원 연습은 `logs/restore-drill.log` 통과 줄의 `secs=`(덤프를 풀어 임시 DB에 되살리고 행 수를 견주는 데까지)이고, 순서 전체는 1번부터 11번까지를 잰다.

| 날짜 | 무엇 | 걸린 시간 |
|---|---|---|
| 2026-11-17 | 복원 연습 두 번(표 31개) | 2초, 3초 |
| 2026-11-27 | 복원 연습(표 36개) | 3초 |
| | 다음 복원 연습 | |
| | 아래 순서 전체(새 맥) | 아직 잰 적 없음 |

맥 밖에 있어야 하는 것은 둘이다. 하나라도 없으면 되살리지 못한다.

- age 개인키. 다른 기기나 암호 관리자에 둔다.
- 덤프 사본. 덤프는 `ENGRAM_DRIVE_DIR`을 준 때만 맥 밖으로 나가고, 하루 한 번 그날 첫 덤프만 간다. 매시 덤프는 이 맥의 `~/engram/backups`에만 있으니 맥이 죽으면 길게는 하루 치를 잃는다. 한 벌은 덤프(`knowledge-<날짜-시각>.dump.age`), 매니페스트(`….manifest.json.age`), 역할(`globals-<날짜>.sql.age`), Postgres 설정 사본(`conf-<날짜>.tar.age`)이다.

백업에 없어서 새로 만드는 것은 `config/engram.toml`, `~/.secrets`의 DB 비밀번호 파일, 이 맥에 둔 토큰 파일(`token_dir`), 서명 인증서, 모델 가중치, launchd 작업이다. 그림과 파일, 벡터, 토큰 해시는 DB 안에 있어 덤프와 함께 돌아온다.

1. 도구를 깔고 빌드한다(「설치」). Postgres는 매니페스트의 `server_version_num`과 같은 메이저 판으로 깐다. 저장소는 망가진 맥이 돌리던 커밋이나 그 뒤의 main을 꺼낸다.
2. 사본 한 벌을 `~/engram/backups`에 받고 개인키로 푼다. 개인키 파일은 끝나면 지운다.

   ```bash
   cd ~/engram/backups
   for f in knowledge-<날짜-시각>.dump knowledge-<날짜-시각>.manifest.json globals-<날짜>.sql; do
     age -d -i <개인키 파일> -o "$f" "$f.age"
   done
   shasum -a 256 knowledge-<날짜-시각>.dump    # 매니페스트의 dump_plain_sha256 과 같아야 한다
   ```

3. 역할을 넣고 DB를 되살린다. 관리자(이 맥 사용자, 로컬 소켓)로 돈다. 역할 파일에는 옛 맥 사용자 역할도 들어 있어, 이름이 같으면 「이미 있다」는 오류 한 줄이 나고 넘어간다.

   ```bash
   PG=/opt/homebrew/opt/postgresql@18/bin
   $PG/psql -X -d postgres -f globals-<날짜>.sql
   $PG/createdb -O knowledge_app knowledge
   $PG/pg_restore --exit-on-error -d knowledge knowledge-<날짜-시각>.dump
   ```

   확장(vector, pgroonga)은 `pg_restore`가 만든다. 표마다 행 수를 매니페스트의 `row_counts_before`와 `row_counts` 사이인지 견준다. 맞으면 푼 평문 파일(`.dump`, `.manifest.json`, `.sql`)을 지운다.
4. 비밀번호 파일을 새로 만들고 역할에 넣는다. `knowledge_app`은 「데이터베이스」의 `openssl` 줄로 파일을 만든 뒤 `alter role knowledge_app password …`를 돌리고, `engram_share`는 파일을 만든 뒤 `engram/share-role.sql`을 다시 돌린다(「공유 링크」).
5. `engram/engram.toml.example`을 `config/engram.toml`로 복사해 채운다. `primary_host`는 새 맥의 `scutil --get LocalHostName` 값이다. 옛 이름이면 쓰기를 거절한다. `epoch`는 DB의 `select epoch from kb.meta`와 같아야 한다. 그다음 `target/release/engram-migrate --config config/engram.toml`로 덤프 뒤에 생긴 마이그레이션을 올리고 함수를 다시 깐다. Postgres 메이저 판이 옛 맥과 다르면 「데이터베이스」 끝의 `REINDEX`도 한 번 돈다.
6. 서명 인증서(`Engram Local Signing`)를 키체인에 새로 만들고, 실행 파일을 `~/engram/releases/<커밋>/`에 모아 `bin/engram-install`로 넣는다. `bin/engram-deploy`는 `~/engram/current/RELEASE`가 있어야 돌아서 첫 설치에는 못 쓴다. 운영 스크립트(`OPS_SCRIPTS`)는 `~/engram/bin/`에 복사하고, 모델 가중치는 다시 받아 `bin/engram-install-models`로 넣는다.
7. age 공개키를 `~/engram/keys/engram-backup-age-public.txt`에 둔다. 개인키에서 `age-keygen -y`로 다시 뽑을 수 있다.
8. launchd 작업을 이 순서로 올린다. `launchd/`의 견본에서 `com.example`과 `YOURNAME`을 바꿔 `~/Library/LaunchAgents`에 두고 `launchctl bootstrap gui/$(id -u) <plist>`로 올린다.
   1. Postgres(`brew services start postgresql@18`). 3번 전에 이미 떠 있다.
   2. `engram`(API). `curl -s '127.0.0.1:8765/health?strict=1'`이 200일 때까지 다음으로 가지 않는다.
   3. `engram-models`, `engram-statuspage`, `engram-share`.
   4. `engram-dump`. 손으로 한 번 돌려 `engram-dump.log`의 `OK`와 `DRIVE OK`를 본 뒤 올린다.
   5. `engram-prune`, `engram-restore-check`, `pg-watchdog`, 그리고 쓰던 것만 `engram-agent-*`, `engram-audit-daily`.
9. Tailscale에 새 맥을 넣고 `tailscale serve`와 Funnel을 다시 건다(「화면」, 「공유 링크」). 맥의 tailnet 이름이 바뀌었으면 `engram_allowed_hosts`와 `share_public_url`, 봇이 쓰는 주소를 고친다.
10. 토큰. 다른 기기의 봇이 가진 토큰은 해시가 DB에 있어 그대로 된다. 이 맥에 두었던 토큰 파일(소유자 토큰 포함)은 `engram-token --new`로 다시 만들고 옛것은 `--list`로 찾아 `--revoke`한다.
11. 확인. `/health?strict=1`이 200이고, `engram-cli today`가 답하고, 화면이 열리고, 다음 날 복원 점검이 통과하면 끝이다.

### 확인

시험은 모두 Rust다. 시험 DB는 로컬 Postgres에 `rt_`로 시작하는 이름으로 만들었다 지운다. 실DB `knowledge`와 운영 포트(8765·8766·8768)에는 쓰지 않는다. 바탕 설정은 `ENGRAM_TEST_CONFIG`, 없으면 저장소의 시험용 견본 `engram/engram.test.toml`이다. 운영 `~/engram/config/engram.toml`은 읽지 않는다. 화면 시험은 Chrome을 `--remote-debugging-pipe`로 띄운다. 경로는 `ENGRAM_CHROME`, 없으면 Playwright 캐시의 가장 새 `chrome-headless-shell`(Dock에 안 뜬다), 그것도 없으면 `/Applications/Google Chrome.app`이다.

```bash
cargo test -j 4 --workspace --exclude engram-models --no-fail-fast --locked   # 약 10분
cargo test --release -p engram-models --lib --test contract --locked         # 모델 서버
cargo fmt --all -- --check
cargo clippy -j 4 --workspace --all-targets --locked -- -D warnings
```

모델 서버의 `golden` 시험은 가중치를 읽으므로 모델 서버가 떠 있는 동안 돌리지 않는다. GitHub Actions는 쓰지 않는다. 머지 전에 이 맥에서 `bin/engram-check`를 돌린다. 모양, 경계 검사, 의존성 취약점 검사, clippy, 모듈을 뺀 빌드의 clippy, 전체 시험을 차례로 돌고 하나라도 실패하면 멈춘다. 의존성 취약점 검사는 `cargo audit`(RustSec 권고)이 `Cargo.lock`을 보고 `check-audit`(engram-ops)이 가르는 것이고, 한 번 `cargo install cargo-audit --locked`로 깔아 둔다. 멈추는 권고는 두 가지뿐이다. 이 변경이 새로 들이거나 판을 바꾼 크레이트(바탕 `Cargo.lock`에 없는 이름과 판)의 권고, 그리고 공유 서버(`engram-share`, 밖으로 열린 서버)가 쓰는 크레이트(`cargo tree -p engram-share -e normal`)의 권고다. main에 이미 있던 크레이트의 새 권고는 「경고만」으로 찍고 통과한다. 그 권고로 관계없는 PR이 모두 멈추지 않게 하려는 것이다. 바탕은 `ENGRAM_CHECK_AUDIT_BASE`(`bin/engram-merge`가 머지 바탕 커밋을 넣는다), 없으면 `git merge-base HEAD origin/main`이다. 바탕이나 공유 서버 의존성을 못 읽으면 모든 권고로 멈춘다. main에 있던 권고는 매일 아침 `bin/engram-audit-daily <체크아웃>`(launchd `engram-audit-daily`, 07:40, 견본은 체크아웃을 `/Users/YOURNAME/engram/checkout`으로 둔다. 이 일만 하는 사본을 `git clone`으로 한 번 만들고 `user.email`을 noreply 주소로 맞춘다. `~/Documents`·`~/Desktop`·`~/Downloads` 안의 체크아웃은 받지 않는다. launchd 작업이 그 안을 건드리면 맥이 허락 창을 띄우고 git이 멈춘다)이 고친다. origin/main을 따로 꺼낸 작업 폴더(`target/audit-wt`)에서 권고 붙은 크레이트마다 `cargo update -p <이름@판>`을 하고, `Cargo.lock`이 바뀌었으면 `deps/audit-<날짜>` 브랜치로 올려 draft PR을 만든다. 알림은 보내지 않고 기록만 `target/audit-logs/`에 남긴다. 열린 `deps/audit-*` PR이 있으면 새로 만들지 않는다. 머지는 늘 하던 대로 `bin/engram-merge`로 한다. 깔려 있지 않거나 권고 DB를 한 번도 받지 못한 채 망이 끊겼으면 건너뛰고 마지막 줄에 「의존성 취약점 검사는 건너뜀」과 이유를 적는다. DB 갱신만 실패했으면 받아 둔 DB로 본다. `ENGRAM_CHECK_AUDIT=0`이면 건너뛴다. 고칠 수 없는 권고는 `.cargo/audit.toml`의 `[advisories] ignore`에 번호와 이유를 적어 넘긴다. 전체 시험은 `check-tests`가 시험을 한 번 빌드한 뒤 시험 실행 파일을 2개씩 함께 돌린다(`ENGRAM_CHECK_JOBS`, `1`이면 예전처럼 `cargo test` 하나로 하나씩). 함께 도는 실행 파일끼리는 포트 구간을 나누고(`ENGRAM_TEST_PORT_SLOT`), Chrome은 파일 잠금으로 한 번에 하나만 띄운다. 오래 걸린 것부터 잡으려고 걸린 시간을 빌드 폴더의 `check-tests-times.tsv`에 남긴다. 빌드 캐시는 검사가 스스로 치운다. 시작할 때 디스크 남은 공간이 30GB(`ENGRAM_CHECK_MIN_FREE_GB`)보다 적으면 크게 경고한다. 통과하면 쓰는 빌드 캐시의 증분 캐시(`debug/incremental`, `testkit-bins/*/debug/incremental`) 중 최근 통과한 검사 3번(`ENGRAM_CHECK_INC_RUNS`) 동안 안 쓴 크레이트 폴더를 지운다. 의존성·rustc·빌드 방식이 바뀔 때마다 새 폴더가 생기고 옛것은 아무도 지우지 않기 때문이다. 끝나면(실패해도) 저장소 `target`에서 `release`를 뺀 크기가 30GB(`ENGRAM_CHECK_TARGET_MAX_GB`)를 넘을 때 `target/debug`, `target/testkit-bins`, `target/merge/debug`, `target/merge/testkit-bins` 차례로 비운다. 이 검사가 쓰는 것은 맨 뒤이고 실패했으면 비우지 않는다. 다른 cargo가 쓰는 폴더와 `target/release`는 건드리지 않는다. 셋 다 0이면 끈다.

머지는 이 맥에서 `bin/engram-merge <PR 번호>`로 한다. PR을 머지한 모습을 따로 꺼내 `bin/engram-check`를 돌리고, 결과를 PR 머리 커밋에 상태 `engram-check`로 남긴다. 통과하고 그동안 머리 커밋과 바탕 브랜치가 그대로일 때만 머지한다. GitHub의 머지 모습이 옛 바탕이거나 아직 없으면 기다리지 않고 맥에서 바탕 끝과 PR 머리를 직접 합쳐(`git merge-tree`) 그 모습을 검사한다. 머지한 뒤 GitHub가 만든 머지 커밋의 트리가 검사한 트리와 같은지 확인하고, 다르면 상태를 실패로 바꿔 `bin/engram-deploy`가 배포하지 않게 한다. `ENGRAM_MERGE_LOCAL=0`이면 예전처럼 GitHub의 머지 모습만 쓴다. PR 머리를 옛것으로 읽었으면(푸시 바로 뒤) PR을 다시 읽고 30초씩 10번까지 기다렸다 다시 본다(`ENGRAM_MERGE_PAUSE`, `ENGRAM_MERGE_TRIES`). 충돌이면 바로 멈춘다. 검사를 통과하면 머지한 모습의 트리, 검사 스크립트, rustc 판, OS, 검사 환경변수를 묶은 열쇠를 `target/merge-logs/passed.tsv`에 적는다. 같은 열쇠가 24시간(`ENGRAM_MERGE_REUSE_HOURS`, 0이면 끔) 안에 통과한 적이 있으면 `bin/engram-check`를 다시 돌리지 않고 상태 설명에 「통과 재사용」을 붙인다. 통과한 뒤 머지 단계에서 멈췄거나 같은 내용을 다른 PR로 옮겼을 때 쓰인다. 바탕이 움직여 트리가 달라지면 전체 검사를 돈다. PR 커밋 경계 검사와 PR 제목·본문 경계 검사(`check-boundary --pr-text`)는 늘 돈다. `--pr-text`는 1줄을 제목, 2줄을 본문 첫 줄로 보고, 본문 첫 줄이 Claude 세션이 붙이는 출처 주석(`<!-- claude-projects-attribution: {"github_login":"<로그인>"} -->`)과 꼭 같은 모양이면 그 안의 GitHub 로그인만 금지어 검사에서 뺀다. 다른 줄, 다른 모양, 제목의 로그인은 그대로 막는다. 머지 커밋 본문은 PR 제목이라 이 줄은 git에 들어가지 않는다. PR 글이 걸리면 글을 고치고 PR의 수정 기록에서 옛 글도 지운 뒤 다시 돈다. 검사 전에 PR이 더한 마이그레이션(`engram/migrations`, `modules/<이름>/migrations`)의 번호가 바탕 끝 이하이거나 서로 겹치면(두 PR이 같은 번호를 따로 잡은 때) `migration-renumber`로 바탕 끝 다음 번호부터 다시 매긴 커밋 하나를 PR 브랜치에 올리고(작성자는 PR 머리 커밋 그대로, 앞으로 감기만) 처음부터 다시 돈다. 파일 이름과 PR이 더한 줄의 세 자리 번호(`091`)를 바꾸고, 시험 파일에서 `migrate_upto`·`version(`이 든 줄은 「그 앞까지」 번호(`Some(90)`)도 따라 옮긴다. 고친 뒤의 맞고 틀림은 그 뒤 전체 검사가 본다. `ENGRAM_MERGE_RENUMBER=0`이면 끈다. 머지 전에 스스로 맞춰 보려면 PR 작업 폴더에서 `cargo run -p engram-ops --bin migration-renumber -- --base origin/main --write`. 다시 돌려 통과한 검사와 의존성 취약점 검사를 건너뛴 통과는 적지 않는다. 시험 단계에서만 실패했고 실패한 시험이 5개(`ENGRAM_MERGE_RERUN_MAX`) 이하면 그 시험만 한 번 다시 돌린다. 다시 돌려 통과하면 머지하되 상태 설명에 「다시 돌려 통과 N개」를 붙이고 목록을 출력과 기록에 남긴다. 흔들리는 시험이니 따로 고친다. 또 실패하면 멈춘다. 검사 스크립트는 PR 쪽이 아니라 맥에 꺼내 둔 저장소의 것을 쓴다. 검사는 늘 `target/merge-wt`에서 `target/merge` 빌드 캐시로 돈다. 시험이 체크아웃 경로를 빌드 결과에 박는데 cargo는 경로가 바뀌어도 다시 빌드하지 않아서, 다른 자리의 체크아웃과 캐시를 같이 쓰면 사라진 경로를 찾다 실패하기 때문이다. 머지한 뒤에는 그 PR 브랜치를 꺼내 둔 작업 폴더(git worktree)가 있으면 그 폴더의 `target/`을 지우고, 다른 작업 폴더 중 3일(`ENGRAM_MERGE_IDLE_DAYS`, 0이면 끔) 동안 빌드가 없던 곳의 `target/`도 지운다. 작업 폴더, 소스, 브랜치는 두고, 머지를 돈 저장소의 `target/`은 건드리지 않는다. 그 폴더에서 `cargo`·`rustc`·`bin/engram-check`가 돌고 있으면 건너뛰고, 못 지워도 머지 결과는 그대로다. PR 화면에 `engram-check` 통과 표시가 없으면 맥 검사를 거치지 않은 머지다. GitHub의 브랜치 보호 규칙은 쓰지 않으므로, `bin/engram-deploy`가 배포 전에 막는다. 배포할 HEAD가 머지 커밋이고 PR 머리(둘째 부모)의 `engram-check`가 첫째 부모를 바탕으로 통과한 기록이어야 배포한다. GitHub 화면 머지, main에 바로 올린 커밋, squash·rebase 머지는 멈춘다(`--check`에도 찍힌다). `bin/engram-merge`는 의존성 취약점 검사를 건너뛴 통과도 머지하지만 상태 설명 끝에 「의존성 검사 건너뜀」을 붙이고, 배포는 그런 통과에서 멈춘다. 배포는 HEAD만이 아니라 지금 릴리스 뒤 커밋 전체(`<지금 릴리스>..HEAD`)도 본다. HEAD가 `origin/main`에 없으면 멈춘다(이 맥에서 만든 머지 커밋. 배포는 `git fetch`를 하지 않으니 체크아웃을 옮길 때 받아 둔다). 그 범위의 커밋 경계 검사(`check-boundary --commits`)에 걸려도 멈추고 검사가 찍은 것을 보여 준다. 화면 머지로 들어온 커밋은 여기서 처음 검사받는다. 걸린 커밋은 이미 main에 있어 배포로는 못 고치니, 보고 넘길지 정한다. 이 검사는 `cargo run`이라 빌드 캐시가 식었으면 1분쯤 걸린다. HEAD 아래에 검사 기록 없는 머지가 있으면 멈추지 않고 `HEAD 아래 머지: 3개. 검사 기록 없는 머지 1개: 4feca20 (#394)`처럼 찍기만 한다. 그 코드는 HEAD를 검사할 때 같이 검사됐기 때문이다. 기록을 못 읽어도 멈추지 않는다. `--check`는 `origin/main`과의 관계, 범위 경계 검사 결과, HEAD 아래 머지를 한 줄씩 더 찍는다. 급할 때만 `ENGRAM_DEPLOY_UNCHECKED=1 bin/engram-deploy`로 넘기며, 무엇을 넘겼는지 표준 오류에 찍는다.

## 설정

예시는 `engram/engram.toml.example`이다. 로컬 복사본은 `config/engram.toml`이다.

기능 모듈은 `[modules] enabled`로 고른다. 이름은 `manuscript`(원고), `work`(작업판), `agent`(AI 담당), `ledger`(회계), `rondo`(론도 연결, 아래 [론도 연결](#론도-연결)), `libretto`(리베레토로 보내기, 아래 [리베레토 연결](#리베레토-연결)), `pm`(PM 연결, 아래 [PM 연결](#pm-연결))이고, 칸이 없으면 모두 켠다. 꺼진 모듈은 API가 `404 no_route`로 답하고 화면은 없는 페이지이며 메뉴에서 빠진다. DB의 데이터는 그대로 남는다. 모듈을 아예 빼고 빌드할 수도 있다(cargo feature `manuscript`·`work`·`agent`·`ledger`·`rondo`·`libretto`·`pm`, 기본은 모두 넣음). 예: `cargo build --release --locked -p engram-api -p engram-statuspage --no-default-features --features work`. 빌드에 없는 모듈은 설정이 켜도 꺼진 것과 같고, 시작할 때 로그에 한 줄 남는다. 시험은 기본 빌드(모두 넣음)로만 돈다.

### 론도 연결

론도(개발 일을 봇에게 나눠 주는 하네스)가 일을 시작할 때 엔그램의 확정 기억을 읽어 가는 연결이다. 모듈 `rondo`가 켜져 있어도 처음엔 닫혀 있고, 주인이 새 화면의 「연결」(`/modules`, 위 막대 오른쪽) 론도 카드의 「론도 연결」 스위치나 옛 화면 「봇이 한 일」(`/bots`, 오늘, 주인 기기에서만) 맨 위 「오케스트레이터 연결」 카드의 켜고 끄기 단추(화면 동작 `door`)로 켠다. 대시보드 「AI 작업」 카드가 꺼졌다고 보일 때 「켜기」가 그 카드로 간다. 다시 띄울 필요는 없다(스위치는 부를 때마다 DB 에서 읽는다). 옛 화면은 론도를 「오케스트레이터」로 적는다.

- 론도 토큰은 범위 `rondo` 하나다. `engram-token --config … --new rondo --scope rondo --days 90 --out <token_dir>/rondo`로 만든다(`engram_actors`에 `rondo`가 있어야 한다). `rondo`는 다른 범위와 섞어 줄 수 없다. `read` 토큰을 주지 않는다: read 는 노트·할 일·일정 거의 모두를 읽는다.
- `rondo` 범위는 `GET /brief`와 `GET /memories`만 된다. 다른 길은 403 `token_scope`다. 연결이 닫혀 있으면 두 길도 404 `connection_off`다(론도는 이때 기억 없이 그대로 돈다. 401·403 이면 일을 멈추고 묻는다).
- 열려 있을 때 가는 것: 태그 `론도`를 단 확정 기억만(틀 기억 + `지식`, 확인 안 된 제안 제외). `민감` 태그와 가린 영역의 기억은 빠진다. 칸 `프로젝트 전용`이 켜진 기억은 그 프로젝트(`repo=`, `project=`)로 부를 때만 간다. 영역, 규칙 노트, 최근 결정, 내 제안 칸은 없다. `/memories`는 번호·제목·태그만이다.
- 연결 상태 `GET /rondo`(지금 상태, 마지막으로 바꾼 때, 갈 기억 수, 살아 있는 론도 토큰, 마지막으로 읽어 간 때), 갈 기억 목록 `GET /rondo/memories`(론도 토큰의 `/memories`와 같은 번호·제목·태그, 닫혀 있어도 보인다), 여닫기 `POST /rondo/switch`(본문 `on` 참·거짓)는 주인만이다. 바꾼 기록은 `core.module_switches`에 쌓인다(마이그레이션 118).
- 닫으면 다음 부름부터 막는다. 이미 넘어간 글은 돌아오지 않는다.
- 작업 목록(`board.read.v1`, 정본 예시 `crates/engram-link/contract/board-read/`): 연결이 열려 있을 때만 엔그램이 `[rondo] board`(론도 작업실의 `GET /api/board`, 토큰 없음)를 읽는다. 론도는 엔그램에 보내지 않는다. 여는 순간, 「론도」 칸이나 「할 일」이나 옛 화면 대시보드를 사람이 열 때(1분에 한 번까지, 2.5초까지 기다린다), 그리고 한 시간마다 묻는다. 일마다 묶음(나를 기다림, 하는 중, 끝남), 제목, 저장소, 바뀐 때와 있으면 상태, 단계, 작업실 주소(`[rondo] room` 안의 https만 링크), PR 주소(GitHub PR 모양만)를 받는다. 다 못 읽으면(답 없음, 503 맥이 폴더를 막음, 403 같은 거절, 약속과 다른 답, 256KB 넘음) 상태 코드와 까닭을 적고 로그에 한 줄 남기며 마지막 목록을 그대로 보이고 메뉴 칸에 경고 그림이 뜬다. 승인은 작업실에서만 하고 엔그램에는 단추가 없다.
- 옛 화면 대시보드(오늘)의 「AI 작업」 카드: 작업실의 일을 한 줄씩(나를 기다림, 하는 중, 끝남 최근 5개는 접어 둠) 보인다. 줄 전체가 작업실의 그 일(끝난 일은 PR)로 가는 링크이고 칩은 나를 기다림에만 붙는다. 스위치가 꺼졌으면 그렇다는 한 줄만 있다. 이 카드와 받은 줄 칩은 주인 범위(`/rondo/board`, `/shares`)를 읽는다. 화면은 주인 기기(고칠 수 있는 기기)에서는 소유자 토큰(`token_dir/<owner_actor>`)을 실어 읽고, 다른 기기에서는 화면 실행 환경의 토큰(`ENGRAM_TOKEN`·`ENGRAM_TOKEN_FILE`)이 있으면 그것으로 읽는다. 견본 `launchd/com.example.engram-statuspage.plist`의 `ENGRAM_TOKEN_FILE` 자리표시를 그 토큰 파일로 바꾼다. 그 토큰으로 못 읽으면 카드만 빠진다.
- 옛 화면 「봇이 한 일」 「오케스트레이터 연결」 카드 아래 접기 「오케스트레이터가 읽는 기억 N」: 갈 기억 목록(`GET /rondo/memories`, 론도 토큰의 `/memories`와 같은 목록)을 새것부터 50개까지 한 줄씩(제목, 론도와 지식을 뺀 태그 셋까지) 보이고 줄 전체가 그 기억으로 간다. 넘친 기억은 수만 적는다. 꺼져 있어도 보인다. 칸 `프로젝트 전용`이 켜진 기억도 목록에 있지만 그 프로젝트로 부를 때만 간다. 기억이 없거나 못 읽으면 접기 없이 카드 줄에 수만 있다.
- 옛 화면 「할 일」 맨 아래 「AI가 끝낸 일」 카드: 최근 7일 끝난 일(`GET /rondo/lines?limit=20&fresh=1`)을 같은 줄 모양으로 보인다. 연결이 꺼졌거나 끝난 일이 없거나 위 토큰 규칙으로 못 읽으면 카드가 없다.
- 「할 일」의 「론도가 끝낸 일」: 연결을 켠 뒤에 끝난 일(job이 있는 것)만 한 줄씩(제목, 저장소, 끝난 때, PR 링크) `core.link_jobs`(마이그레이션 124)에 남고, 최근 7일 것이 주인 화면의 「할 일」 맨 아래에 붙는다. 켜기 전에 끝난 일은 새 PR이 붙어야 보인다. 끄면 줄을 내지 않는다. 줄은 할 일 표(`core.items`)에 들어가지 않으니 봇의 찾기, 할 일, 일정 읽기에 나오지 않는다.
- 길(주인만): `GET /rondo/board`(읽어 온 목록과 머리, 스위치가 켜졌는지 `on`, `fresh=1`이면 먼저 물어 봄), `GET /rondo/lines?days=7&limit=20`(할 일에 붙는 줄, `fresh=1`). `GET /rondo`의 `reads`에 목록의 머리가 실린다.
- 설정에서 모듈을 빼면 `/rondo` 길이 없고(404 `no_route`) 론도 토큰은 스위치와 상관없이 404 `connection_off`다.
- 남는 구멍: 이 맥 안에서 토큰 없는 읽기는 그대로 되고(토큰 강제는 쓰기만), 같은 맥 계정의 프로그램은 다른 토큰 파일을 읽을 수 있다. 스위치가 막는 것은 론도 토큰으로 읽는 길이다.

### PM 연결

PM(여러 프로젝트의 주간 점검, 위험, 결정을 한곳에서 보는 도구. 이 저장소 밖에서 따로 돈다)이 엔그램의 프로젝트와 할 일을 읽고, 사람이 확정한 점검을 프로젝트 기록에 남기는 연결이다. 모듈 `pm`이 켜져 있어도 처음엔 닫혀 있고, 주인이 옛 화면 「봇이 한 일」(`/bots`, 오늘, 주인 기기에서만)의 「PM 연결」 카드에서 켜고 끈다(화면 동작 `pm_door`). 다시 띄울 필요는 없다.

- 토큰: `engram_actors`에 이름표(예: `pm`)를 더하고 `engram-token --config … --new pm --scope pm --out <파일>`. pm 범위는 다른 범위와 섞지 않는다. 섞인 토큰이 있어도 pm으로만 다룬다.
- 열리는 길은 넷이고 나머지는 모두 403 `token_scope`다. 스위치가 닫혀 있으면 넷 다 404 `connection_off`다(닫은 바로 다음 부름부터).

| 길 | 하는 일 |
|---|---|
| `GET /pm/projects` | 틀이 프로젝트인 것마다 이름, 단계, 마감, 남은 할 일·막힘·지난 할 일·이레 동안 끝난 수, 다음 날짜, 사람이 마지막으로 손댄 때 |
| `GET /pm/project?id=&days=7` | 그 하나의 끝난 일, 막힌 일, 지난 일, 이레 안의 일, 사람이 쓴 작업일지. 번호와 제목과 날짜만, 칸마다 50줄까지 |
| `GET /pm/timeline?from=&to=` | 두 날 사이(366일까지)에 놓인 할 일을 프로젝트마다. 남은 일은 그 날짜, 끝난 일은 끝난 날에. 날짜 없는 남은 일은 수만, 프로젝트마다 200줄까지 |
| `POST /pm/record` | 확정한 점검(`check`)이나 정한 결정(`decision`) 한 줄을 그 프로젝트의 작업일지에 남김. `source_key`가 같으면 한 번만 |

- 본문, 태그, 틀 칸은 나가지 않는다. 태그 `민감`이 붙은 것과 가린 영역의 것은 세지도 않는다. 할 일을 만들거나 고치거나 끝내는 길은 없다.
- 남긴 줄은 태그 `점검` 또는 `결정기록`이 붙은 작업일지다. 기계가 옮긴 줄이라 「사람이 마지막으로 손댄 때」를 바꾸지 않는다. 한 방향이라 엔그램에서 고쳐도 PM은 바뀌지 않는다.
- 주인 토큰은 닫혀 있어도 세 읽기를 부를 수 있다(무엇이 나갈지 미리 본다). `GET /pm`은 스위치, 볼 수 있는 프로젝트 수, 살아 있는 토큰이다.
- 확정할 점검 수: 연결이 켜져 있고 설정 `[pm]`의 `waiting`(PM의 `GET /waiting.json` 주소, https나 이 맥 안의 http)이 있으면, 주인이 대시보드(오늘)나 「봇이 한 일」을 열 때 `GET /pm/waiting`이 PM에 한 번 묻는다(토큰 없음, 1초까지). 기다리는 점검이 있으면 대시보드 맨 위 줄에 「확정할 점검 N」이 붙고 누르면 PM의 점검 목록(`room` + `/check`)이 열린다. 못 읽으면 칩이 없고 「PM 연결」 카드에 그렇다고 적힌다. 설정을 바꾸면 API를 다시 띄운다.
- PM으로 가는 길: 연결이 켜져 있고 `[pm]`의 `room`(PM 화면 주소, https만)이 있으면 프로젝트 화면의 「정보」에 「PM에서 열기」가 있다. 저절로 PM에 들어가는 프로젝트는 없고, 열린 PM 화면에서 「연결」을 눌러야 PM이 그 프로젝트를 본다. 「PM 연결」 카드의 「연결할 수 있는 프로젝트 N개」는 이미 연결한 수가 아니다.
- 답과 본문의 모양은 `crates/engram-link/src/pm.rs` 머리말과 `contract/pm/`의 예시가 정본이다.

### 리베레토 연결

주인이 고른 노트 하나를 리베레토(글을 밖으로 공개하는 사이트)에 초안으로 보내는 연결이다. 엔그램이 밖으로 내보내는 첫 길이라 저절로 나가는 글은 없다. 보낸 뒤에는 리베레토의 글이 원본이고, 엔그램 노트를 고쳐도 리베레토 글은 저절로 바뀌지 않는다. 고친 노트는 달라진 곳을 보고 사람이 다시 보낸다(아래 「고친 글 다시 보내기」).

- 설정: `[libretto]`의 `url`(받는 길, `https://`부터 끝 `/`까지)과 `token_file`(첫 줄이 토큰, 16~512자의 보이는 ASCII, 권한 600). 견본은 `engram/engram.toml.example`. `[modules] enabled` 목록이 있으면 `libretto`를 넣는다. 주소와 토큰 중 하나라도 없으면 「연결」의 리베레토 카드가 연결 전이고 아무것도 보내지 않는다. 토큰은 보낼 때마다 파일에서 읽으니 바꿔도 다시 띄울 필요가 없고, `url`을 바꾸면 API를 다시 띄운다. 리베레토 쪽에는 같은 값을 그쪽 비밀값(`ENGRAM_TOKEN`)으로 넣는다.
- 켜기: 모듈이 켜져 있어도 처음엔 닫혀 있다. 주인이 「연결」(`/modules`) 리베레토 카드의 스위치로 연다(주인만, 사람 기기에서만). 열리면 메뉴에 「리베레토」 칸이 생긴다.
- 보내기: 노트 화면의 「리베레토로 보내기」를 누르면 「보낼 글 확인」(`/modules/libretto/send/<번호>`)이 열리고, 나갈 제목과 본문, 빠진 그림, 푼 링크, 안쪽 주소, 확인 표시 수가 그대로 보인다. 거기서 누를 때만 나간다. 확인 화면에서 본 글과 누를 때 다시 만든 글이 다르면(그 사이 노트가 바뀜) 보내지 않는다(`send_changed`).
- 나가는 글: 그림은 싣지 않고 그 자리에 `[주인 확인] 그림: 설명`을 남긴다(리베레토는 이 표시가 남은 글을 공개하지 않는다). `[[이름]]` 링크와 `[[#번호|이름]]` 멘션은 보이는 글자로 푼다. 엔그램 안쪽 주소(상대 주소, 127.0.0.1, localhost, `*.ts.net`, `*.local`, 사설 IP, 점 없는 이름)는 링크를 떼고, 맨 주소는 `[주인 확인] 안쪽 주소`로 바꾼다. 코드 밖의 `<`는 `\<`로 적어 HTML로 읽히지 않게 하고(리베레토는 HTML이 든 글을 거절한다), 링크는 바깥 http(s)와 mailto만 남긴다. 리베레토는 `#`을 글 제목으로 쓰고 본문 소제목은 `##`부터 받으므로, 제목 줄을 뺀 본문(코드 밖)에 `#` 소제목이 남아 있으면 모든 소제목을 한 단계씩 내린다(`######`는 그대로, 코드 안의 `#`은 그대로). 확인 화면에는 내린 글과 「내린 소제목」 수가 보인다.
- 막는 것: 노트가 아닌 것(원고 글 포함), `민감` 태그나 가린 영역의 노트, 비밀값으로 보이는 글, 빈 글, 제목 200자나 본문 4만 자를 넘는 글, 끝나지 않은 보내기가 있는 노트, 마지막으로 받은 글과 제목·본문이 똑같은 노트(`already_sent`. 리베레토 글 목록이 그 rev를 버렸다고 하면 같은 글도 다시 간다).
- 고친 글 다시 보내기: 받은 노트를 고쳐 나갈 글이 달라지면(태그만 바꾼 것은 같은 글이다) 노트 화면의 칸에 「보낸 뒤 수정함」과 「달라진 곳 보기」가, 리베레토 화면의 「확인할 글」에 그 노트가 뜬다. 같은 확인 화면이 「수정한 글 다시 보내기」가 되어 지난번에 받은 글과 견준 달라진 곳(줄마다, 줄 안에서는 바뀐 낱말만 빼고 넣음, 60곳까지. 「글 전체」 칩으로 나갈 본문 전체), 리베레토에서 일어날 일(그 글의 지금 상태에 맞춰: 공개한 글은 그대로 있고 리베레토에서 공개를 눌러야 바뀜, 초안은 고친 글로 바뀜, 버린 글은 초안으로 돌아옴. 리베레토에서 고친 것은 덮지 않고 나란히 둠), 「수정한 글 보내기」와 「이번에는 보내지 않기」를 보인다. 형식은 그대로 `draft.put.v1`이고 같은 doc, 다음 rev, 새 메시지 id다. 리베레토는 초안을 안 고쳤으면 `accepted`(초안을 바꿈), 고쳤으면 `held`(새 글을 곁에 둠, 고르기는 리베레토에서)로 답하고, 화면은 답마다 다르게 알린다. 「이번에는 보내지 않기」는 그 판까지를 마지막으로 받은 줄에 적어 두고(`skip_version`, 마이그레이션 123), 노트를 또 고치기 전까지 손볼 글과 경고에서 뺀다(노트 화면의 「달라진 곳 보기」는 남는다). 다시 보낼 글은 메뉴 칸의 경고 수에 넣지 않는다.
- 끊김: 답이 없거나 408·423·425·429·5xx면 연결이 켜진 동안만 같은 id로 다시 보낸다(열 번, 75시간 남짓). 401(토큰이 다름), 404 `connection_off`(리베레토 쪽이 닫힘) 같은 거절과 기다림을 다 쓴 글은 멈춘다. 연결을 끄면 기다리던 글은 꺼짐이 되고, 다시 켜도 저절로 나가지 않는다. 멈춘 글과 꺼진 글은 리베레토 화면(`/modules/libretto`)의 「확인할 글」에 남고, 「보낼 글 확인」에서 「다시 보내기」나 「보내기 취소」를 누른다. 취소해도 앞서 보낸 것이 이미 도착했을 수 있다.
- 글 목록(`posts.read.v1`, 정본 예시 `crates/engram-link/contract/posts-read/`): 같은 `url`에 `GET`(Bearer 토큰, 몸 없음)으로 리베레토의 글마다 상태(초안, 올라가는 중, 공개, 고치는 중, 버림), 제목, 공개·어드민 주소, 공개한 때, 고친 때, 곁에 둔 새 글, 덜 채운 칸, 읽음 수를 읽어 온다. 리베레토 화면을 열 때(1분에 한 번까지, 뒤에서 읽고 마지막 목록을 먼저 보이며 읽는 동안 5초마다 다시 읽는다), 보낸 노트나 그 확인 화면을 사람이 열 때(같은 1분, 2초까지 기다린다), 누른 보내기를 받은 바로 뒤, 그리고 한 시간마다 묻고, 연결이 닫혔거나 주소·토큰이 없으면 묻지 않는다. 다 못 읽으면(답 없음, 거절, 약속과 다른 답, 1MB 넘음) 실패만 적고 마지막 목록을 그대로 보이며 메뉴 칸에 경고 그림이 뜬다. 목록 안의 주소는 등록한 https 사이트 안의 것만 링크가 된다. 읽어 온 것은 `core.link_reads`(마이그레이션 121)에 마지막 한 벌만 남는다.
- 리베레토 화면(`/modules/libretto`): 「확인할 글」(멈춘 보내기, 곁에 둔 새 글은 「리베레토에서 선택」, 초안과 고치는 중은 남은 칸과 「리베레토에서 마무리」. 보낸 뒤 고친 노트의 글은 「달라진 곳 보기」 한 줄로만), 「공개한 글」(올라가는 중과 공개한 글, 공개한 날, 읽음, 노트에서 보냈는지 리베레토에서 썼는지, 읽음을 센 날), 「버린 글」(있을 때만), 목록에 아직 없는 「보낸 글」. 빈 제목은 「제목 없음」, 리베레토가 줄인 제목 끝의 말줄임표는 `...`로 보인다. 가는 동작은 모두 리베레토 주소를 새 창으로 여는 링크이고 공개, 버리기는 엔그램에서 시키지 않는다. 노트 화면의 칸에도 그 글의 상태, 남은 칸, 읽음이 보인다.
- 옛 화면(`/libretto`): 메뉴 「원고」 뒤의 「블로그」(옛 화면은 리베레토를 「블로그」로 적는다). 주인 기기에서만 열리고(API를 주인 토큰으로 읽는다) 다른 기기는 403이다. 한 화면에 연결 상태와 「연결 켜기」나 「연결 끄기」 단추, 손볼 글, 나온 글(읽음을 센 기간), 버린 글, 목록에 아직 없는 보낸 글이 있다(구역마다 50개). 「보낼 글 확인」은 `/libretto/send/<노트 번호>`, 보내기 한 건(「다시 보내기」, 「보내기 취소」)은 `/libretto/sends/<번호>`다. 노트 화면 오른쪽 곁 칸 끝에 블로그 칸 자리가 있고(원고 글과 지운 노트는 없음), 주인 기기에서만 그 글의 상태와 「블로그로 보내기」가 채워진다. 단추는 `POST /libretto/act`(머리 `X-Engram-Edit: 1`)로 API의 `/libretto/switch`, `send`, `skip`, `again`, `cancel`을 주인으로 부른다. `[modules] enabled`에서 `libretto`를 빼면 화면, 메뉴 칸, 노트 칸이 모두 없다.
- 길: `GET /libretto`(상태, 받는 곳, 토큰이 있는지, 보낸 수, 읽어 온 목록의 머리 `reads`), `GET /libretto/preview?id=`(나갈 글과 막는 까닭), `GET /libretto/sends`, `GET /libretto/send?id=`, `GET /libretto/posts`(읽어 온 글 목록, `fresh=1`이면 먼저 물어 봄, `item=`이면 그 노트에서 보낸 글만), `GET /libretto/resends`(받은 뒤 판이 오른 노트와 나갈 글이 달라졌는지 `changed`, `item=`이 없으면 안 보내기로 한 판은 뺌), `POST /libretto/switch`·`/libretto/send`·`/libretto/skip`·`/libretto/again`·`/libretto/cancel`. 확인 화면 답(`preview`)에는 지난번 글과 같은지(`same`), 안 보내기로 했는지(`skipped`), 달라진 곳(`diff`)이 붙는다. 모두 주인만이고 봇 토큰은 403이다(봇은 나갈 글을 미리 보지도 못한다). 보낸 기록은 `core.link_sends`(마이그레이션 120)에 쌓이고, 토큰은 DB, 답, 로그 어디에도 남지 않는다.

AI 담당(`agent`)은 자리(`manuscript`·`report`·`work`·`notes`·`calendar`)마다 맡을 AI를 정한다. `GET /agent/assign`이 자리 목록을, `POST /agent/assign`(소유자만, 본문 `module`·`engine`(`off`·`grok`·`claude`·`gemini`)·`model`·`effort`·`fallback`·`month_cap_usd`·`labels`)이 한 자리를 통째로 바꾼다. 모델은 `GET /agent/models`의 공식 목록에 있는 것만, effort는 그 모델이 받는 단계만 고른다. API 키 폴백은 이달 한도(달러)가 있어야 켠다. `GET /agent/runs`는 러너가 남긴 실행 기록(로컬/API, 걸린 시간, 어림 비용)이다. 키·토큰 같은 비밀값은 DB에 두지 않는다.

`engram-agent`는 먼저 맥에 로그인된 CLI로 돌린다. 이때 `ANTHROPIC_API_KEY`·`GEMINI_API_KEY` 같은 키 변수는 지워 CLI가 키를 쓰지 않게 한다. CLI가 로그인 끊김이나 구독 한도로 실패했을 때만, 그 자리의 폴백이 켜져 있고, 모델을 골랐고(「기본」은 안 됨), 그 모델의 단가가 설정 `[agent.price]`에 있고, 키 파일(`[agent] key_dir`의 `anthropic`·`gemini`, 첫 줄)이 있으면 실행기가 직접 HTTPS로 한 번 더 보낸다(Anthropic Messages API, Gemini `generateContent`, 도구 없음, 답 1만6천 토큰까지). 이달 API 비용 + 이번에 들 수 있는 가장 큰 비용(프롬프트 글자 수를 입력 토큰으로, 답 상한을 출력 토큰으로 센 값)이 한도를 넘으면 보내지 않는다. 답 모양이 틀렸거나 시간이 넘은 실패는 API로 다시 하지 않는다. 비용은 API가 돌려준 토큰 수에 단가를 곱한 어림값이고 `agent.runs`에 `auth = api`로 남는다. `GET /agent/spend`가 이달 자리별 합계, 키 파일이 있는 엔진, 단가가 있는 모델을 돌려준다(키 값은 읽지 않는다). `/ai` 화면은 자리마다 이달 API 비용과 한도, 폴백을 켰는데 키·단가가 없어 쓰이지 않는 까닭을 보여 준다.

모델 칸은 `agent.models`에 있는 것만 고른다. `~/engram/current/engram-agent models [--dry-run]`가 목록을 채운다. Claude는 키 파일이 있으면 Anthropic `GET /v1/models`(effort는 모델이 받는 low·medium·high·max)를, 없으면 Claude Code 별칭 `opus`·`sonnet`·`haiku`를 넣는다. 별칭은 단가가 없어 API 폴백에는 못 쓴다. Gemini는 키 파일이 있으면 `models.list`(generateContent를 받는 gemini 모델, 생각을 받으면 low·high)를, 없으면 로그인된 `agy models` 출력(`슬러그<TAB>표시 이름`)에서 `gemini`로 시작하는 것을 넣는다. agy는 effort를 슬러그 끝(`-low`·`-medium`·`-high`·`-max`)에 붙여 내므로, 접미사를 떼어 바탕 모델 하나로 묶고 붙어 있던 단계를 effort로 둔다. 실행은 `agy -p=… --model 바탕 --effort 단계`이고, 슬러그에 이미 effort가 붙어 있으면 `--effort`를 주지 않는다(agy가 거절함). 한 엔진이 실패해도 다른 엔진은 넣고 1로 끝난다. 목록에서 사라진 모델은 지우지 않고 본 때(`seen_at`)만 멈춘다. 매일 7시 10분 실행은 `launchd/com.example.engram-agent-models.plist` 견본을 쓴다.

하루 리포트는 리포트 자리를 맡은 AI(`claude`·`gemini`)가 만든다. `~/engram/current/engram-agent run report [--day today|tomorrow|YYYY-MM-DD]`가 그날과 전날 기록(`engram-cli day`)을 AI에게 주고, AI는 도구 없이 JSON(한 줄 요약·한 일·밀린 것·오늘 할 것 3개)만 답한다. 글은 실행기가 짜고, 문맥에 없는 항목 번호는 뗀다. 문맥은 4만 자, 본문은 4천 자까지다. 결과는 `agent.reports`에 하루 하나 남고(다시 만들면 바꿔 쓴다) 대시보드의 「AI 리포트」 카드에 보인다. `GET /agent/reports`가 목록과 안 읽은 수를, `POST /agent/report/read`(소유자만, 본문 `id`)가 그 리포트와 앞의 안 읽은 것을 읽음으로 바꾼다. 안 읽은 앞날 리포트가 3개면 새로 만들지 않는다(`--force`로 넘긴다). 매일 7시 30분 실행은 `launchd/com.example.engram-agent-report.plist` 견본을 쓴다.

원고 화면 AI 칸의 「맡기기」는 /ai에서 정한 원고 담당(`claude`·`gemini`)에게 그 글의 일을 맡긴다. 고르는 일은 다듬기(`polish`), 이어 쓰기(`continue`), 장면 요약(`synopsis`), 일관성 검사(`check`)다. 화면이 `POST /agent/job`(소유자만, 본문 `module`·`kind`·`target`)으로 `agent.jobs`에 한 줄 넣고, 맥의 `~/engram/current/engram-agent jobs`가 먼저 맡긴 것부터 세 개까지 집어 `run manuscript --job <kind>`와 같이 돌린다. 일관성 검사는 지적으로, 나머지는 제안으로 올린다(본문은 그대로, 원고 화면에서 수락·거절). 제안 일에서 AI는 도구 없이 `{"text": …, "note": …}` 하나만 답하고 실행기가 검사한다. 다듬은 글이 본문 길이의 60~140% 밖이면, 이어 쓴 글이 1만2천 자를, 요약이 600자를, 본문이 4만 자를 넘으면 올리지 않는다. 이어 쓰기는 AI가 뒤에 붙일 글만 주고 실행기가 본문 뒤에 빈 줄을 두고 잇는다. 고칠 곳이 없다는 답이면 올리지 않고 끝낸다. 걸린 까닭과, 그사이 글이 바뀌어 못 올린 것은 실행 기록에 남아 「맡기기」 칸에 보인다. 담당이 끔·박스 봇이면 받지 않는다(`no_worker`). 같은 일이 기다리는 중이면 새로 만들지 않고, 자리마다 기다리는 일은 다섯 개까지다. 20분 넘게 도는 채인 일은 다음에 집을 때 실패로 닫는다. `GET /agent/jobs?module=&target=`가 맡긴 일과 마지막 실행의 실패 까닭을 보여 준다. 1분마다 실행은 `launchd/com.example.engram-agent-jobs.plist` 견본을 쓴다.

드라이브 복사는 `ENGRAM_DRIVE_DIR`이 있을 때만 한다. 그 경로는 스크립트에 적지 않는다.

개발 문서(저장소 `docs/`처럼 git에 없는 폴더)도 같은 길에 태우려면 덤프 plist의 `EnvironmentVariables`에 `ENGRAM_DOCS_DIR`(그 폴더 경로)을 넣는다. 하루 첫 덤프가 폴더를 `docs-<날짜>.tar.age`로 암호화해 `~/engram/backups`에 두고, 드라이브 복사·정리도 `conf`와 똑같이 한다(로컬 14개, 드라이브 60일과 월말본). 비었으면 아무것도 안 하고, 폴더가 없으면 `DOCS SKIP 폴더 없음`, 묶기에 실패하면 `DOCS ERROR 묶기 실패` 한 줄만 남기고 덤프는 그대로다. 풀기: `age -d -i <개인키> docs-<날짜>.tar.age | tar -xf -`.

바깥 AI(맞춤 MCP 를 못 붙이고 드라이브 문서만 읽는 쪽)에게 시작 안내(`brief`)를 주려면 덤프 plist 의 `EnvironmentVariables`에 `ENGRAM_BRIEF_FILE`(쓸 파일 경로, 보통 드라이브 안)과 `ENGRAM_BRIEF_ACTOR`(이름표)를 넣고, 그 이름표의 `remote` 토큰을 `token_dir/<이름표>`에 둔다(`engram-token --config … --new <이름표> --scope remote --days 90 --out <token_dir>/<이름표>`). 하루 첫 덤프가 `engram-cli brief --actor <이름표>`의 글을 그 파일에 평문으로 덮어쓴다. remote 로 읽으니 가린 영역·`민감` 글은 빠진다. 답의 이름표 줄이 `범위 remote`가 아니면(토큰 없음·다른 범위) 쓰지 않고 `BRIEF ERROR` 한 줄과 장애 기록 `brief-export` fail 을 남긴다. 쓰면 `BRIEF OK`. 못 쓴 날은 다음 시각에 다시 한다. 덤프는 그대로다. 기억·규칙 노트를 확인하거나 고친 것이 몇 분 안에 그 파일에 닿게 하려면 같은 두 값을 감시 plist(`pg-watchdog`)의 `EnvironmentVariables`에도 넣는다. 감시가 1분마다 `engram-dump.sh --brief`를 불러, 글이 마지막에 쓴 것과 다를 때만(머리 줄의 날짜는 빼고 견준다) 그 파일을 다시 쓴다. 덤프는 뜨지 않는다. 못 읽은 때(API 가 잠깐 내려감)는 조용히 넘기고, 파일을 못 쓰거나 범위가 `remote`가 아니면 같은 `BRIEF ERROR`와 `brief-export` fail 을 한 번 남기고 다음 1분에 다시 한다. 감시 plist 에 값이 없으면 하루 한 번만 쓴다. 파일은 백업 폴더(`ENGRAM_DRIVE_DIR`) 밖에 둔다. 그 폴더 정리는 모르는 이름을 보면 아무것도 안 바꾸고 멈춘다. 드라이브 앱이 문서로 바꾸지 않으니 `.txt`로 둔다. 토큰이 90일 뒤 끝나면 `BRIEF ERROR`가 남으니 다시 만든다.

드라이브 사본은 하루 첫 복사가 끝난 뒤 `~/engram/current/engram-prune --drive "$ENGRAM_DRIVE_DIR" --apply`가 정리한다. 오늘 포함 60개 날짜의 세트는 그대로 둔다. 그보다 오래된 달은 세트 하나만 남긴다. 그 세트는 다음 달 1~3일의 가장 이른 세트이고, 없으면 그 달의 마지막 세트다. 남긴 세트는 `knowledge-YYYYMM-monthend.dump.age`처럼 이름에 `YYYYMM-monthend`를 단다. 원래 시각은 매니페스트 안에 그대로 있다. 나머지는 지운다. 폴더가 이상하면(최근 14일 세트가 7개 미만, dump 없는 세트, 날짜를 못 읽는 이름) 아무것도 바꾸지 않는다. 결과는 `engram-dump.log`의 `DRIVE PRUNE …` 줄이다. 정리가 실패해도 덤프는 실패하지 않는다. `--apply` 없이 돌리면 계획만 보여준다. 하루 첫 세트가 7개 모이기 전(새로 시작한 직후 첫 일주일)에는 최근 14일 세트가 7개 미만이라 매일 `DRIVE PRUNE REFUSE`와 `DRIVE PRUNE FAIL rc=2`가 남는다. 아무것도 지우지 않는 설계된 동작이고, 7개가 모이면 저절로 풀린다.

launchd는 `engram-prune`을 `/bin/sh ~/engram/bin/engram-prune --apply`로 부른다(견본 `launchd/com.example.engram-prune.plist`). 스크립트가 `current/engram-prune`을 `exec`한다. launchd가 `current/engram-prune`을 바로 띄우면 배포로 실행 파일이 바뀐 뒤 첫 실행이 `Launch Constraint Violation`(OS_REASON_CODESIGNING)으로 막히고, launchd가 작업을 내려 맥을 다시 켤 때까지 돌지 않는다(2026-11-27, 11-30에 겪음). 덤프·복원 점검처럼 `/bin/sh`·`/bin/bash`로 부르는 작업은 배포 뒤에도 돈다.

`engram-prune --apply`는 시작할 때 `~/engram/state/prune-last-start`(KST 시각, pid)를, 끝날 때 `prune-last-end`(KST 시각, rc)를 한 줄씩 바꿔 쓴다. 실행 기록(`prune-*.log`)은 끝에 한꺼번에 쓰여서 도중에 죽거나 launchd가 띄우지 않으면 흔적이 없기 때문이다. 상태 화면은 시작 표식이 3시간 넘게 오래되면 「백업 정리가 3시간 넘게 안 돎」, 시작 뒤 30분이 지나도 끝 표식이 없으면 「백업 정리가 끝나지 않음」을 장애 띠와 시스템 화면에 올린다. 표식이 아직 없으면(첫 실행 전) 아무것도 올리지 않는다.

로그 폴더 정리도 `engram-prune`이 맡는다(`--apply`일 때). `prune-*.log`는 14일이 지나면 지운다. launchd 서비스 로그(`*.launchd.*`)와 감시·내보내기 같은 `.log`는 8MB를 넘으면 `.1` 하나로 넘기고 비운다. 읽는 쪽이 있는 `engram-dump.log`와 `restore-drill.log`는 건드리지 않는다. Postgres 데이터 폴더의 `pgroonga.log`도 같은 규칙으로 넘긴다(`pgroonga.log.1` 하나). 자리는 `config/engram.toml`의 `pg_bin`·`port`로 psql에 물어서 찾고, Postgres 설정과 재시작은 건드리지 않는다. pgroonga는 접속마다 이 파일을 붙여 쓰기로 열어 두므로 이름을 바꾸지 않고 복사한 뒤 비운다.

Drive 복사와 정리는 시간 제한 안에서만 돈다. 클라우드 동기화 폴더가 멈추면 둘 다 끝나지 않아 매시 덤프의 lock이 풀리지 않고 이후 백업이 말없이 건너뛰기 때문이다. 예산은 `ENGRAM_DRIVE_COPY_TIMEOUT`(기본 300초)과 `ENGRAM_DRIVE_PRUNE_TIMEOUT`(기본 180초)이다. 넘으면 TERM, 이어서 KILL로 끊고 `DRIVE FAIL 시간 초과` 또는 `DRIVE PRUNE FAIL 시간 초과`를 남긴 뒤 덤프를 마친다. 복사가 끊기면 남은 `.part`를 지우고 복사 실패와 같은 종료 코드 5로 끝나며, 다음 실행이 다시 복사한다. 정리가 끊겨도 덤프는 실패하지 않는다.


태그 가운데 둘은 보이는 곳을 가른다. `봇용`은 봇끼리 보는 노트이고 `업무`는 개인 노트와 따로 볼 노트다. 둘 다 전체 노트 목록·검색·태그 수에서 빠지고, 그 태그를 고르면 그 안의 노트와 태그만 보인다. `회고` 노트도 노트 목록에서 빠지고 화면 「회고」(`/retro`)에 따로 모인다. 봇의 `find`·`search`에는 나온다. 그날 틀 노트도 목록에서 빠진다. 가져온 볼트 노트와 봇용 노트는 하루·기간 보기에도 나오지 않는다.

### 태그 관리

화면 「태그」와 `engram-cli tag`가 같은 API를 쓴다. 소유자만 한다. 실행 전에 미리 보기로 바뀌는 수를 보여 준다. 항목마다 변경 기록이 남고, 작업 한 번은 「최근 작업」이나 `engram-cli tag undo <번호>`로 되돌린다.

```bash
engram-cli tags --max 1                                  # 한 번만 쓴 태그
engram-cli tag rename 까페 카페 --actor user --apply
engram-cli tag merge dev 개발자 --into 개발 --actor user --apply
engram-cli tag delete 임시 --actor user --apply           # 항목은 남고 태그만 뗀다
engram-cli tag add 여행 --scope 제주 --actor user --apply
```

`--apply`가 없으면 미리 보기다. 합친 옛 이름은 기억해 두고, 봇이나 가져오기가 옛 이름을 보내면 새 이름으로 들어간다. `메모`, `회고`, `지식`, `작업일지`, `확인필요`, `봇용`, `업무`, `민감`, `인박스`는 화면이 쓰는 이름이라 바꾸거나 지울 수 없고, 그 태그로 합치는 것은 된다. 설정 `bot_new_tags = "review"`를 켜면 소유자가 아닌 이름표가 처음 쓰는 태그에 `확인필요`가 붙는다. 이름표는 인증이 아니므로 사고를 막는 장치다.

화면에서 합칠 때는 태그를 둘 이상 체크하고 미리 보기를 누른다. 이름을 비우면 체크한 것 중 가장 많이 쓴 태그로 합치고, 체크한 태그 이름을 적으면 그 태그로 합친다. 고른 태그가 지워지지 않게 이 화면은 1분 새로 고침을 하지 않는다.

노트 화면의 칩은 여럿 켤 수 있다. 고른 태그를 모두 가진 노트만 보이고, 태그 수도 그 노트 기준으로 다시 센다.

`launchd/`의 경로는 `/Users/YOURNAME/engram`이고 이름표는 `com.example.`이다. 이 맥에서 쓸 때는 그 자리를 자신의 홈 경로와 이름으로 바꾼다.

API와 상태 화면을 상시 띄우려면 두 파일을 설치한다.

```sh
me=$(id -un)
for n in engram engram-statuspage; do
  sed -e "s#/Users/YOURNAME#$HOME#g" -e "s#com\.example\.#com.$me.#g" launchd/com.example.$n.plist > ~/Library/LaunchAgents/com.$me.$n.plist
  launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.$me.$n.plist
done
```

코드나 설정을 바꾼 뒤에는 `launchctl kickstart -k gui/$(id -u)/com.$(id -un).engram`과 `launchctl kickstart -k gui/$(id -u)/com.$(id -un).engram-statuspage`로 다시 띄운다. 새 릴리스는 「설치」의 `bin/engram-install`로 넣는다.

새 마이그레이션이 든 판으로 올릴 때는 API를 다시 띄우기 전에 `~/engram/current/engram-migrate --config config/engram.toml`을 돈다. 끝 줄 `끝: 새로 적용 …개, 현재 버전 N`의 N이 `engram/migrations`의 마지막 번호인지 본다. 판마다 따로 지킬 순서가 있으면 그 PR 본문에 적는다.

`[status] tailnet = true`면 상태 화면이 이 맥의 Tailscale IPv4에도 열린다. 그쪽에서 고치는 것은 `[status] edit_devices`에 적은 기기만이다(「고치기 길」). MagicDNS 이름으로 열려면 그 이름을 `engram_allowed_hosts`에 넣는다. 넣지 않은 이름은 403이다.

HTTPS로 열려면 `[status] serve_port = 8769`를 넣고 Tailscale 관리 화면에서 MagicDNS와 HTTPS 인증서를 켠 뒤 `tailscale serve --bg http://127.0.0.1:8769`를 한 번 돈다. 주소는 `https://<이 맥의 MagicDNS 이름>/`이고, 그 이름은 `engram_allowed_hosts`에 있어야 한다. 이 문은 `tailscale serve`가 적어 넘긴 기기 주소(`X-Forwarded-For` 하나, `X-Forwarded-Proto: https`)만 믿고, 그 기기를 `tailscale whois`로 물어 `edit_devices`에 있을 때만 고친다. 표시가 없거나 둘이거나 tailnet 밖 주소이거나 Funnel(인터넷) 요청이면 화면도 403이다. `tailscale serve`는 8766에 붙이지 않는다. 8766의 127.0.0.1 쪽은 이 맥 안의 브라우저 문이다. 주소가 바뀌므로 홈 화면에 둔 웹앱은 새 주소로 다시 추가하고, 기기에 남은 쓰다 만 글(임시 저장)은 옛 주소에 남는다.

HTTPS 문으로 연 화면은 오프라인으로도 읽힌다(서비스 워커 `/sw.js`). 화면은 늘 맥에 먼저 묻고, 답이 오면 그 답을 보이며 사본을 이 기기에 남긴다(최근 150개). 8초 안에 답이 없거나 연결이 끊기면 마지막 사본에 「연결이 끊겨 …에 저장한 화면」 띠를 얹어 보인다. 본 적 없는 화면은 「연결이 안 돼요」다. 끊긴 동안 칸에서 고친 글과 새 노트·작업일지는 「연결되면 저장할게요」로 기다렸다가, 화면이 떠 있는 동안 연결이 돌아오면 저절로 저장된다(3·6·12·30초 간격). 앱을 닫았다 열면 기기 보관에 남은 글을 다시 보내는데, 그사이 다른 곳에서 바뀐 칸은 보내지 않고 「이어 쓰기 / 버리기」로 묻는다. 할 일 빠른 추가·일정 추가·원고 새 글은 「연결되면 추가할게요」와 함께 칸을 비우고 이 기기의 보낼 목록에 쌓여(여럿 쌓을 수 있다), 연결되면 쌓인 차례대로 처음과 같은 요청 번호(request_id)로 보낸다. 맥은 같은 번호를 한 번만 만들어 답만 잃은 요청을 다시 보내도 둘이 생기지 않는다. 맥이 거절하면 글을 칸에 되돌려 까닭을 보이고, 「버리기」는 기다리는 것을 지운다. iOS 홈 화면 앱은 백그라운드 동기화가 없어 앱이 닫혀 있는 동안에는 보내지 않는다. 127.0.0.1과 tailnet IP 쪽(http)에서는 등록하지 않는다. 사본은 그 기기 브라우저의 사이트 데이터라, 지우려면 그 기기에서 사이트 데이터를 지운다.

## 화면

`engram-statuspage`는 `status_url`(기본 `http://127.0.0.1:8766`)에서 듣는다. 화면은 API의 클라이언트다. DB에 붙지 않고 API 읽기 경로로만 받는다. 노트 찾기도 `/find`를 부르지 않고 SQL로만 찾으므로 모델 서버를 기다리지 않는다.

| 주소 | 보이는 것 |
|---|---|
| `/` | 「대시보드」. 일간·주간·월간 보기(`?view=day\|week\|month&at=YYYY-MM-DD`), 찾기 띠, 그 기간의 카드 |
| `/inbox` | 인박스. 프로젝트도 영역도 없는 할 일 |
| `/tasks` | 오늘 할 일과 더하기 칸. 막힌 일은 줄 오른쪽 곁 글 맨 앞에 종류 칩(막힘, 보류, 결정 대기)이 붙는다. 종류는 항목 화면의 「막힘 종류」에서 고르고, 고르지 않았으면 「막힘」이다. 아직 안 끝난 앞일(`depends_on`)이 있으면 칩이 아니라 「먼저 할 일: 제목」 흐린 글이 붙는다(둘 이상이면 「외 N」). 대시보드 일간 보기의 할 일 줄도 같다. API `GET /day`(안 끝난 할 일)와 `GET /period`(`tasks`, `undated`)가 할 일 줄에 `block_kind`(`hold`, `decision`, 막힌 줄에만)와 `before`(안 끝난 앞일 `{id, title}` 목록, 있을 때만)를 붙인다 |
| `/events` | 월 달력·주간 보기(`?w=날짜`, 시간축)와 그날 일정. 펼친 일정은 그 자리에서 제목·날짜·시각을 고친다. 외부 달력(구글, 아이클라우드)의 일정은 `engram-calendar pull`이 읽어 둔 것을 읽기 전용으로 함께 보인다(`skills/engram-calendar`) |
| `/notes`, `/retro` | 노트와 회고. 남기기 칸, 종류 칩, 글자 찾기. 노트 목록의 머리는 찾기 칸과 거르는 줄 한 줄이다: 태그, 「태그 더보기」, 「정렬/필터」. 정렬·촘촘하게·쓴 사람·거르기·끊긴 링크·기억·틀 관리는 「정렬/필터」를 펴면 나오고, 그 칩 옆의 수는 지금 건 것(쓴 사람과 거르기)의 수다. 끊긴 링크는 읽기가 느려(없는 이름과 없는 절을 전부 센다) 목록을 먼저 그린 뒤 화면이 `GET /notes/broken`으로 따로 읽어 채운다. 못 읽으면 그 칩만 빠진다. 노트 목록은 정렬(만든 순·최근 고친 순·제목순·연결 많은 순)을 고르고 「촘촘하게」로 제목만 볼 수 있다(둘 다 기기에 남는다). 「더보기」는 다음 50줄만 덧붙인다. 기본 목록은 내 글(남긴 이름표가 `owner_actor`)만 보이고, 「쓴 사람」에서 봇 글이나 전체로 바꾼다(`?who=bot`, `?who=all`). 「필터」는 영역·프로젝트·틀·기간으로 좁힌다(`?area=`·`?project=`는 id, `?type=`은 틀 이름, `?from=`·`?to=`는 날짜. `?project=0`은 사는 곳도 영역도 없는 「정리 안 됨」). 왼쪽에 나무가 있다: 전체·고정·오늘(그날 노트)·최근, 영역 > 작은 영역·프로젝트, 태그, 틀, 정리 안 됨, 봇이 쓴 글. 가지 옆의 수는 그 가지를 눌렀을 때의 노트 수이고 쓴 사람을 따른다(`GET /note_tree`). 가지를 누르면 그 조건 하나로 목록이 열린다. 접고 편 가지는 기기에 남고, 「이 가지만」은 그 가지만 뿌리로 세운다(`?root=`은 영역 id나 `tags`·`types`). 태그 가지 맨 위의 칸에 글자를 치면 태그가 좁혀지고(한 번 쓴 태그도 걸린다. Enter는 걸린 첫 태그를 열고 Esc는 비운다), 「이름순」은 많이 쓴 순 대신 이름순으로 세우며 기기에 남는다. 「정리」는 합치기·이름 바꾸기를 하는 태그 화면(`/tags`)으로 간다. 태그 줄을 ⌘-클릭(Ctrl-클릭)하면 그 태그 하나로 바꾸지 않고 지금 목록의 조건에 더한다(이미 든 태그면 뺀다. 새 탭으로 열려면 ⇧-클릭이나 가운데 단추). 태그 이름에 `/`를 쓰면 중첩 태그다: `요리/메인`은 `요리` 줄 밑에 접혀 서고, `요리`로 거르면 `요리/메인`도 잡힌다(태그 줄과 칩의 수도 그렇게 센다). 저장되는 태그는 적은 글자 그대로다. 좁히기는 태그 전체 이름으로 걸러 걸린 줄의 가지를 펴 보이고, 이름순은 가지 안도 세운다. 1200px부터 나무가 목록 왼쪽 칸에 늘 펴져 있다. 그보다 좁으면(폰) 나무 → 목록 → 노트 세 단계로 들어간다: 아래 탭 「노트」가 나무(`/notes#ntree`)를 열고, 가지를 누르면 그 목록, 목록 위 「< 목록 이름」을 누르면 다시 나무다. 다른 화면에 갔다가 「노트」 탭을 누르면 그 탭에서 마지막에 보던 단계로 돌아온다. 노트 목록의 남기기 칸은 어느 폭에서나 접혀 있고 머리 줄 오른쪽의 [+] 단추가 찾기 칸 아래에 편다(한 줄 남기기와 「편집기」. 넓은 화면은 제목 줄, 좁은 화면은 「< 목록 이름」 줄). [+]를 다시 누르거나 Esc, 또는 칸이 비어 있을 때 칸 밖을 누르면 접힌다. 쓰던 글이 있거나 `/notes?new=`로 열면 편 채로 뜬다. 편집기를 바로 열려면 ⌥N이다. 목록에서 나무로 가면 늘 화면 맨 위다. 1200px부터는 키로 훑는다: `j`·`k`(목록의 줄에 초점이 있으면 ↑↓도)로 줄을 옮기면 미리 읽기 칸이 그 노트로 바뀌고(미리 읽기가 없으면 초점만 옮기고 Enter로 연다), Enter는 미리 읽기 칸으로 초점을 옮긴다. ←→는 지금 목록의 가지(나무에 초점이 있으면 그 가지)를 접고 편다. `/`는 이 화면의 노트 검색 칸으로 간다. 글 칸에 커서가 있거나 빠른 열기 창이 열려 있으면 먹지 않는다. |
| `/search?q=` | 할 일, 일정, 노트를 글자로 찾기 |
| `/tags` | 「태그」. 태그 목록과 바꾸기·합치기·지우기(「태그 관리」). 「비슷한 이름」 묶음은 세 가지다: 대소문자·띄어쓰기만 다른 태그, 드물게 쓴(3번 이하) 태그가 다른 태그 이름을 앞이나 뒤에 품는 것(「AI노래」와 「노래」), 같은 항목에 자주 같이 붙는 쌍(3번 이상이고 많이 쓴 쪽의 80% 이상, `GET /tags`의 `pairs`). 글자 한두 개 차이로는 묶지 않는다. 묶음마다 미리 보기 뒤에 합친다 |
| `/memory` | 「기억」. 봇 기억 목록과 거르기, 제안 수락·고치기·버리기(여러 개 한꺼번에), 봇에게 줄 글 복사(아래 「기억 화면」) |
| `/day/<날짜>` | 대시보드의 그날 일간 보기(`/?view=day&at=<날짜>`)로 넘긴다 |
| `/items/<id>`, `/now` | 새 화면의 주소다. 기본 주소를 새 화면에 두었다가 이 화면으로 되돌려도 남은 링크가 열리게 `/item/<id>`, `/`로 넘긴다 |
| `/item/<id>` | 항목 하나의 전문, 상태 단추, 「정보」 칸, 할 일이면 작업일지. 태그를 누르면 그 태그의 목록으로 간다: 노트는 `/notes?tag=`, 할 일·일정은 `/search?q=tag:"이름"`. 노트 목록 줄의 태그도 같다. 봇이 남긴 노트의 태그는 봇 글 목록(`&who=bot`)으로 간다. 노트 목록에서 연 노트는 주소에 그 목록의 조건이 값마다 `in=이름:값`으로 실려 온다(`/notes?tag=메모&who=bot`에서 열면 `/item/7?in=tag:메모&in=who:bot`, 조건 없는 기본 목록에서 열면 `in=all`). 노트 화면은 1200px부터 `/notes`와 같은 틀이다: 왼쪽에 나무, 그 옆에 그 조건의 노트 목록(앞 50줄), 나머지가 본문이고 서버가 같이 그린다. 새로 고치거나 주소를 넘겨도 같은 목록이다. `in`이 없는 주소(찾기·본문 링크·연결로 연 노트)는 그 노트가 사는 곳의 목록을 보인다: 사는 프로젝트, 없으면 바로 붙인 영역, 둘 다 없으면 「정리 안 됨」(봇이 남긴 노트는 봇 글로). 목록 칸 머리에는 목록 이름과 수(누르면 그 목록의 `/notes`), 정렬과 쓴 사람 고르기가 있고(노트 화면에 머문 채 목록만 바뀐다), 끝의 「더보기」는 다음 50줄만 덧붙인다(`in=n:<줄 수>`). 지금 노트가 읽은 줄 밖에 있으면 목록 끝에 따로 선다. 나무는 그 목록의 가지를 표시하고, 목록이 다른 가지면 노트가 사는 가지를 왼쪽 줄로 따로 표시한다. 노트 제목 위에는 사는 곳이 「큰 영역 > 작은 영역 > 프로젝트」로 적히고(폰에서도) 칸마다 누르면 그 가지의 목록으로 간다. 「목록」은 목록 칸만 접는다(기기에 남는다). 1200px 아래(폰)에서는 나무와 목록의 줄이 없고 제목 위에 「< 목록 이름 수」 한 줄이 서서 그 목록으로 돌아간다. 바로 그 목록에서 연 노트면 뒤로 가기와 같아서 보던 스크롤과 「더보기」로 받은 줄이 그대로다(그 목록이 곧 사는 곳이고 사는 곳이 한 칸뿐이면 같은 말이라 사는 곳 줄은 숨긴다). 이 틀이 선 화면은 1600px 아래에서 「정보」 칸을 접어 두고, 손으로 접거나 편 기기는 그 값을 따른다. 1200px부터는 키로 훑는다: `j`·`k`(목록의 줄에 초점이 있으면 ↑↓도)가 다음·앞 줄의 노트로 본문만 바꾸고(누르고 있으면 줄만 옮기고 뗄 때 받는다), Enter는 본문으로 초점을 옮겨 그 뒤 ↑↓는 평소처럼 스크롤이다. ←→는 `/notes`와 같이 나무 가지를 접고 편다. 글 칸에 커서가 있거나 쓰던 글이 있으면 먹지 않는다. 노트 제목 옆 「편집기」(`/item/<id>/edit`)와 새 노트 편집기(`/notes/new`)도 1200px부터 같은 틀의 가운데 칸에 선다(메뉴, 나무, 목록이 그대로 있고 오른쪽이 정보 칸이다). 새 노트 편집기의 위 막대에는 틀 고르기 칸이 있다(고칠 수 있는 노트 틀 가운데 꼭 채울 칸이 없는 것, 처음은 「양식 없음」). 고른 틀이 그 노트의 틀이 되고, 그 틀에 본문 틀이 있으면 제목 줄 아래가 비어 있을 때 채워진다(쓴 글이 있으면 그대로 둔다). 틀을 고른 노트는 첫 줄에 제목이 있어야 남는다. 「편집기」는 보던 목록의 조건(`in=`)을 들고 가고, 「노트」나 Esc로 나오면 그 조건의 노트 화면으로 돌아온다. 넓은 화면의 노트 화면에서는 쪽을 옮기지 않고 가운데 칸만 편집기로 바꿔 끼운다. 「글만 보기」와 `⌘\`(`Ctrl+\`)는 왼쪽(메뉴·나무·목록)과 정보 칸을 같이 접어 글 칸만 남기고 기기에 남는다(그때도 「정보」로 정보 칸만 편다). 있는 노트의 편집기는 저절로 저장한다: 마지막으로 손댄 지 30초가 지났을 때, 화면을 가리거나 떠날 때(「노트」·Esc·다른 링크는 먼저 저장하고 간다), 「저장」이나 ⌘Enter를 누를 때. 바뀐 것이 없으면 보내지 않고, 저장해도 편집기에 머문다(위 막대에 「저장됨 시:분」). 글자는 치는 대로 기기에도 남는다. 다른 곳에서 먼저 바뀌었으면 덮어쓰지 않고 자동 저장을 멈춘 뒤 알리고, 「저장」을 직접 눌러야 그 글로 저장한다(먼저 바뀐 글은 버전 관리에 남는다). 「자동 반영」 공유를 켠 노트는 저절로 저장하지 않고 「저장」을 누를 때만 보낸다(쓰다 만 글이 링크로 나가지 않게). 새 노트 편집기는 「남기기」를 누를 때 만든다. 버전 관리(`/item/<id>?old=0`)의 목록은 같은 사람이 10분 안에 이어 쓴 버전을 가장 새 줄 아래에 접어 보인다(기록은 그대로고 펴면 다 보인다). 1200px 아래에서는 편집기가 화면을 다 쓴다. 연결이 10개를 넘는 항목은 「연결」을 종류와 방향별 묶음(「관련 ->」, 「언급됨 <-」)으로 나누고 묶음마다 수를 적는다. 10줄을 넘는 묶음은 접어 두고, 위의 「연결 좁히기」 칸에 글자를 치면 제목이나 부른 문맥에 그 글자가 있는 줄만 남는다(편집기의 정보 칸과 프로젝트 페이지의 「연결」도 같다) |
| `/item/<id>/export?format=…` | 노트 한 장을 파일로 받기. 노트 화면 「⋯」 메뉴의 「파일로 받기」(워드·PDF·EPUB·txt·md)가 이 길이다. `docx`·`pdf`·`epub`·`hwpx`·`txt` 는 원고 받기와 같은 묶기라 옮기는 서식도 같고(「원고」의 「파일로 받기」), `md` 는 본문 원문 그대로다. 묶는 파일에서는 한 줄이 통째로 `![[노트 이름]]` 이면 그 노트의 제목과 본문을 그 자리에 펴고(한 단계만, 20 자리까지), 본문의 그림은 「[그림: 설명]」 글로 바뀐다(그림 파일은 넣지 않는다). 맥 안과 주인 기기에서만 주고 그 밖의 기기는 403 이다. 원격 문에는 없다 |
| `/write`, `/write/<원고 id>` | 「원고」. 원고 고르기와 원고 하나의 차례·본문·AI 칸(「원고」). 모듈 `manuscript` |
| `/projects`, `/project/<id>` | 프로젝트 목록과 「검토할 프로젝트」, 프로젝트 하나의 할 일·노트·작업일지·변경 기록 |
| `/canvas`, `/canvas/<id>` | 「캔버스」. 프로젝트나 영역 하나의 판 |
| `/dev` | 「개발」. 내가 처리할 것, 어제·오늘 커밋, 내 개발 전체 |
| `/bots`, `/bots?day=<날짜>` | 그날 봇마다 한 일. 날짜를 주지 않으면 오늘이고, 오늘은 지금 하는 일과 확인 필요도 보인다. 묶음을 되돌릴 수 있는 7일 안의 날이면 봇마다 맨 끝에 그날 봇 묶음(아래 「봇 묶음 sets」)을 「묶음 N」으로 접어 둔다(새것부터 20개, 나머지는 수만). 줄을 누르면 묶음 화면이다. 첫 화면에는 묶음을 두지 않는다 |
| `/bots/<이름표>` | 한 봇의 최근 7일 |
| `/sets/<번호>` | 봇 묶음 하나: 누가, 언제, 왜, 어디서, 바뀐 항목(새로 만듦, 바꾼 칸)과 바뀐 연결, 「묶음 되돌리기」. 단추는 두 번 눌러 보낸다(첫 누름은 「한 번 더 누르면 되돌려요」, 3초 뒤 제자리, 화면 동작 `set_revert`, 주인 이름표). 되돌린 뒤 다른 쓰기가 고쳐 두어 남긴 칸은 지금 값과 묶음 앞 값을 나란히 보인다. 되돌렸거나 7일이 지났으면 단추 대신 그 까닭 한 줄이다. 없는 묶음은 404 |
| `/routines` | 루틴 설정 |
| `/ai` | 「AI」. 자리마다 맡을 AI와 이달 API 비용(「설정」). 모듈 `agent` |
| `/ledger` | 「회계」. 내역, 검토, 받은 내역, 통계, 마감, 잔액, 계정(「회계」). 주인 기기에서만. 모듈 `ledger` |
| `/m/<slug>` | 모듈 칸 하나(설정의 `[[status.tiles]]`) |
| `/status`, `/status.json` | 「시스템」. 상태, 백업, 복원 점검, 접속한 날 |
| `/calendar.ics` | 일정 구독(읽기 전용 iCalendar) |

- 고치기 길: 화면에서 고치는 것은 모두 `GET /edit`와 `POST /edit` 한 길로 간다. 할 일 줄을 누르면 그 줄 아래에 고치는 칸이 열린다.
- 되돌리기: 할 일을 끝내거나 버리면 `되돌리기` 단추가 8초 동안 뜬다. 입력 칸 밖에서 ⌘Z(Ctrl+Z)를 눌러도 된다.
- 1분 새로 고침: 페이지 안의 스크립트가 1분마다 같은 주소를 받아 `<main>`만 바꾼다. 입력하거나 고치는 중이면 그 차례를 건너뛴다.
- 최근 연 항목: 고칠 수 있는 기기에서 항목 화면(`/item/<id>`, `/project/<id>`)을 열면 화면이 보내는 연 기록(`/seen`)이 그 번호를 서버 설정에 올린다(`POST /recent`, 새것부터 30개, 제목은 두지 않고 읽을 때 붙인다). ⌘K(Ctrl+K) 빠른 열기의 「최근」(12줄)과 노트 나무의 「최근」 가지(노트 7개)가 이것을 읽어(`GET /recent`) 맥과 폰이 같은 줄을 본다. 넓은 화면 `/notes`의 미리 읽기 칸에서 골라 읽은 노트도 같은 길로 쌓인다(화면이 뜰 때 저절로 펼쳐지는 첫 노트는 빼고). 보기만 되는 기기에서 연 것은 쌓이지 않는다. 빠른 열기는 마지막으로 읽은 줄을 기기에 남겨 답이 오기 전에도 보인다.
- tailnet: `[status] tailnet = true`면 같은 화면이 이 맥의 Tailscale IPv4에도 열린다. 그쪽은 고치기 길 말고는 읽기만 한다.
- 일정 구독: `GET /calendar.ics`는 일정을 iCalendar 글로 준다. 폰 캘린더에서 「구독 캘린더 추가」에 `http://<화면 주소>:8766/calendar.ics`를 넣으면 폰이 주기적으로 읽어 가고 알림도 폰이 낸다(시각 일정 30분 전, 종일 일정 그날 09:00. 폰의 구독 설정에서 끌 수 있다). 읽기 전용이고 제목·날짜·시각만 싣는다(본문·태그·할 일·노트는 없다). 범위는 오늘 앞 6주부터 뒤 48주까지다. 다른 화면과 같은 문을 지나므로 tailnet 밖에서는 열리지 않고, 폰에 Tailscale이 켜져 있을 때만 새로 받는다. 폰에서 Engram으로 바로 쓰는 길은 없다. 폰 캘린더에 넣은 일정은 맥 캘린더를 거쳐 `engram-calendar import`가 읽어 온다(`skills/engram-calendar`).
- 화면 폭: 폰은 767px 이하, 패드는 768~1199px, 데스크톱은 1200px 이상이다. 배치가 바뀌는 경계는 이 둘(768, 1200)뿐이고, 좁은 쪽부터 쓴다. 360px에서도 가로로 넘치지 않아야 한다.
- 없는 주소와 없는 항목은 404, 지운 항목은 410, API에 닿지 않으면 502다.
- 화면이 읽는 API는 모두 GET이고 127.0.0.1에서만 듣는다. 봇이 일을 잡고 기록하는 길은 `engram-cli work`이고 쓰는 법은 `skills/engram-work/SKILL.md`에 있다.
- 아이콘은 `engram/static/`에 있고, 로고를 바꾸면 `~/engram/current/engram-icons <원본.png>` 하나로 모두 다시 만든다.

화면별 세부 동작(딱지 글자, 줄 차례, 칸 모양)은 여기 적지 않는다. 시험(`crates/engram-statuspage/tests/`)이 기준이다.

### 공용 화면 부품

엔그램 화면과 따로 도는 모듈(가계부, PM 등)은 글꼴, 아이콘, 색, 크기, 입력 칸, 단추, 목록 줄을 `crates/engram-ui` 한 곳에서 가져다 쓴다. 값과 모양을 모듈 저장소에 베껴 적지 않는다. 바꿀 때는 여기서 바꾸고 모듈은 `rev`만 올린다.

- 가져오기: 모듈의 `Cargo.toml`에 `engram-ui = { git = "https://github.com/ryunae/engram", rev = "<커밋>" }`. 바깥 크레이트에 기대지 않고, 빌드할 때만 쓰여 엔그램이 꺼져 있어도 모듈은 돈다.
- 모양: `engram_ui::sheet("/a", 자기_CSS)`가 CSS 한 장을 만든다(값 → 공용 부품 → 자기 것). `FONTS`의 두 파일을 같은 길(`/a/pretendard-ks.woff2`, `/a/pretendard-ext.woff2`)에 `FONT_TYPE`으로 낸다. CSP를 쓰면 `font-src 'self'`가 있어야 한다.
- 틀: `<body class="mod">`(칸을 나눠 넓게 쓰면 `mod wide`) 안에 `sprite(&[쓰는 아이콘])`, `<main>` 안에 `head(이름, 엔그램 주소)`와 `tabs(…)`. 그 아래는 `section`, `rows`·`row`, `grp`, `rowfix`, `sumline`, `stats`, `field`, `check`, `pick_one`, `buttons`, `file_button`, `badge`, `dot`, `said`로 그린다. 모두 HTML 글을 돌려주고 스크립트는 필요 없다(maud는 `PreEscaped`로 감싼다).
- 줄: 이름과 아래 한 줄이면 `row`, 더 있으면 `row_of(Row { … })`다. 이름 앞 상태 점(`dot`), 오른쪽 끝의 글(`side`), 따로 눌리는 단추(`act`)를 쓰는 것만 적고, 주소(`href`)를 비우면 누르지 않는 줄이 된다. 펼치는 줄의 상태 점은 `rowfix_dot`, 구역 제목 앞 점을 상태의 색으로 하는 것은 `section_tone`이다. 종류의 색은 모듈이 바깥 칸에 `--c`로 준다.
- 화면 메뉴: 화면이 여럿이면 `<main>` 앞에 `menu(모듈 이름, 지금 주소, 칸들)`을 둔다. 폰은 아래 막대, 768px부터 왼쪽 좁은 칸, 1200px부터 이름까지 넓은 칸이다. 자리는 저절로 비운다. 아래에 붙여 두는 것은 `bottom`에 `var(--menu-b)`를, 왼쪽에 붙여 두는 것은 `left`에 `var(--menu-l)`을 더한다.
- 확인 창: `ask(id, 묻는 말, 내용, 하는 단추)`를 그리고 `ask_button(id, 글, 위험한지)`로 연다. 스크립트 없이 열린다(크롬·엣지 135, 파이어폭스 144, 사파리 26.2부터). 더 옛 브라우저도 받으면 모듈의 스크립트가 그 `id`에 `showModal()`을 부른다. 다른 창은 `<dialog class="dlg">` 안에 `form` 하나를 두면 같은 모양이다.
- 화면 이동: 크롬은 화면을 옮기는 사이에 창 크기가 바뀌거나 다른 곳을 또 누르면 콘솔에 `Transition was aborted because of invalid state`, `Transition was skipped` 오류를 남긴다. 움직임만 빠지고 이동은 그대로 된다. 스크립트를 쓰는 모듈이 이 줄도 없애려면 `<head>` 안에 미루지 않는 스크립트로 `MOVE_JS`를 둔다.
- 대비: 기기에서 대비 높이기(`prefers-contrast: more`)를 켜면 글자와 선의 값이 저절로 진해진다. 모듈이 따로 할 것은 없다.
- 지키기: 모듈 시험에서 `strays(자기_CSS)`와 `strays_in_code(파일마다)`가 빈 목록인지 본다. 공용 값 다시 적기, 공용 부품 모양 고쳐 적기, 손으로 그린 아이콘, 768·1200 밖의 경계값이 걸린다.
- 모듈의 자기 CSS에는 배치와 그 모듈에만 있는 모양(그래프, 타임라인 등)만 둔다. 둘 이상이 쓰게 된 모양은 `engram-ui`로 옮긴다.

### 새 화면(만드는 중)

`engram-web`은 재설계한 화면이다. 옛 화면(`engram-statuspage`)과 따로 돌고 `[web] url`(기본 `http://127.0.0.1:8772`)에서 듣는다. 옛 화면처럼 API의 클라이언트이고 DB에는 붙지 않는다. 지금은 첫 화면 「지금」(`/now`), 할 일 다 보기(`/tasks`), 인박스(`/tasks/inbox`), 일정(`/events`), 찾기(`/find`), 항목 화면(`/items/<번호>`), 제안 화면(`/proposals/<번호>`), 봇 화면(`/bots`), 묶음 화면(`/sets/<번호>`), 별자리(`/about`), 기억(`/about/_memory`), 식단(`/about/_meals`), 루틴(`/about/_routines`), 주간 리뷰(`/about/_review`), 노트 목록(`/notes`), 새 노트(`/notes/new`), 버전 관리(`/items/<번호>/versions`), 태그(`/tags`), 연결(`/modules`), 회계의 받은 내역, 검토, 거래, 잔액, 마감(`/ledger/inbox`, `/ledger/review`, `/ledger/txn/<번호>`, `/ledger/balances`, `/ledger/close`), 원고의 목록, 차례, 글, 이어 보기, 자료집(`/write`)과 아래 입력 칸이 있고, 할 일·일정·기억·식단을 적고 고치고, 루틴을 했음으로 표시하고 더하고 고치고 쉬고, 한 주의 끝낸 일, 밀린 일, 회고를 돌아보고, 달력에서 고른 날에 일정을 넣고, 할 일을 끝내고 그만두고 되돌리고 다시 열고, 노트를 쓴 사람(내 글, 봇 글)과 정렬, 태그, 거르기로 골라 보고, 노트·작업일지·일정을 휴지통에 보냈다 되살리고, 할 일에 앞일과 사람·장소를 잇고, 되풀이 일정을 이 날만 제외하거나 고치고, 일정에 할 일을 달고, 새 노트를 만들고, 노트를 옛 버전으로 되돌리고, 태그를 합치고 바꾸고 지우고, 본문에 그림과 파일을 올리고, 봇의 제안을 고르고, 봇이 남긴 기억 제안을 받아들이고(여럿 한꺼번에, 옛 기억을 대체하며), 봇 묶음을 되돌리고, 받은 내역을 장부에 넣고, 장부 거래를 검토하고 고치고 영수증을 붙이고, 잔액을 맞추고, 달을 마감하고, 원고에 새 글을 넣고 옮기고 고치고 휴지통에 보냈다 되살리고 이어 보고 파일로 받고, 자료집에 시트를 넣고 원고와 글에 자료를 잇고 끊을 수 있다. 아직 옮기지 않은 화면과 동작은 `[web] old_url`의 옛 화면으로 잇는다.

- 입력 칸은 한 줄을 풀어 하나를 넣는다. 앞 낱말이 없으면 할 일, `일정`은 일정, `기억`은 기억(`POST /remember`), `식단`은 그날 식단 노트의 끼니 칸(`POST /daily`, 틀 `식단`)이다. 할 일과 일정에서 `오늘`·`내일`·`모레`는 날짜, `#낱말`은 태그가 되고 제목에서 빠진다. `오전 9시`·`오후 3시 30분`은 날짜가 없으면 오늘로 잡고, 일정은 시작 시각 칸으로 옮기며 할 일은 시각 칸이 없어 제목에 남긴다. 일정 줄은 일정 화면의 넣기 칸처럼 `15:00`·`15:00~16:30`·`9시 반`도 시작(끝) 시각으로 읽고, 못 읽는 시각(`25:00`)이나 끝이 시작보다 이른 범위는 넣지 않고 까닭을 알린다. 날짜 없는 일정은 오늘이다. 기억은 다음 낱말이 `선호`·`결정`·`사실`·`절차`면 그 종류, 아니면 사실이고 나머지는 그대로 글이다. 식단은 `아침`·`점심`·`저녁`·`간식` 가운데 끼니가 꼭 있어야 하고(틀에 없는 끼니는 API가 거절한다) `어제`·`오늘`·`내일`을 받는다. 그 끼니에 이미 적힌 것이 있으면 쉼표로 뒤에 잇는다. `?낱말`은 찾기 화면(`/find?q=`)으로 간다. `@이름표 할 일`(맡기기)은 다음 판이다(지금은 넣지 않고 까닭을 알린다). 칠 때 칸 아래에 풀이가 칩으로 보인다(`/say`, `/say.json`). 페이지마다 한 번 쓰는 열쇠가 있어 두 번 눌러도 한 번만 들어간다.
- 항목 화면: 「지금」과 찾기의 할 일·노트·작업일지·일정 제목을 누르면 열린다(같은 주소의 `.md`, `.json`도 있다). 노트 본문은 마크다운으로 그리고, 제목과 같은 첫 줄 `# 제목`은 다시 그리지 않는다. `[[링크]]`는 그 항목 화면으로 잇고(못 찾은 이름은 `/open?name=`), 본문의 그림(`/img/`)과 붙인 파일(`/file/`)은 새 화면이 낸다. 다섯 쪽이 넘는 본문은 쪽을 넘겨 읽는다(`?part=`). 할 일·일정은 제목 아래 「자세히」 칸에 상태(할 일), 날짜(여러 날 일정은 끝 날까지), 시각(일정의 시작과 끝), 반복(`매주 월수 | 10번` 같은 글), 프로젝트, 담당, 사람과 장소, 앞일·뒷일(할 일의 `depends_on` 연결, 그 항목으로 가는 링크, `GET /links`)을 보인다. 「고치기」(`?edit=1`)는 제목, 본문(글자 칸 그대로), 할 일·일정의 날짜(`오늘`·`내일` 같은 낱말도 받는다), 반복(`매일`, `평일`, `매주 월 수`, `격주 화`, `매달 | 10번`, `매년 | 2027-12-31까지`, 비우면 반복 없음. 지금 규칙을 글로 쓴 것과 같으면 손대지 않고, 일정의 뺀 날은 그대로 둔다), 프로젝트(이름, 비우면 뺀다), 태그(띄어쓰기나 쉼표로 나누고 `#`은 떼며, 비우면 모두 뗀다. 20개, 한 개 40자까지), 일정의 시작·끝 시각과 끝 날(끝이 시작보다 앞서면 거절, 여러 날 일정은 끝 시각이 앞서도 된다), 틀이 있는 노트(식단 같은 것)의 글자 칸을 고친다. 담당은 보기만 한다(API 는 자기 자신에게만 맡기거나 뗄 수 있다). 알림은 아직 없다. 틀 칸을 비우면 그 칸을 뺀다. 화면이 읽은 판과 지금 판이 다르면 저장하지 않고, 친 글을 그대로 둔 양식을 새 판으로 다시 보여 준다. 여러 쪽으로 나뉜 본문은 다섯 쪽(40000자)까지 이어 붙여 통째로 고치고(`whole_body`, 쪽 사이에 판이 바뀌었으면 409), 그보다 긴 본문은 두 화면 모두 고치지 않는다. 봇은 노트·작업일지 본문을 고치지 못하고(403 `bot_note_body`) 제목과 칸, 할 일 본문은 고친다.
- 제안: 「지금」의 「나를 기다리는 것」은 봇이 남긴 열린 제안이다(API `GET /proposals`, 오래된 것부터 20개). 카드 제목을 누르면 제안 화면이 열려 묻는 것, 누가 언제, 대상 항목, 까닭, 바뀔 값(기억 글, 더하고 뺄 태그, 본문의 앞뒤 글과 지울 글·넣을 글, 칸의 지금 값과 바뀐 뒤)을 보인다. 사람만 고른다: 받아들이기(화면이 읽은 항목 판으로만, 그사이 바뀌었으면 거절), 고쳐서(`?edit=1`, 같은 받아들이기에 사람이 고친 값을 `c.<이름>` 칸으로 보낸다), 나중에(다음 날 아침 8시까지 빠진다), 그대로 두기(기억이면 그 기억을 휴지통에). 끝난 제안은 상태 한 줄만 보인다. 본문 바꾸기는 찾는 글이 지금 본문에 꼭 한 번 있어야 받아들인다. 항목 화면에는 그 항목의 열린 제안이 「봇 제안」 여백으로 보이고(본문 아래, 고치는 중에는 접는다) 거기서 받아들이거나 그대로 두면 그 항목 화면으로 돌아온다. 봇은 같은 화면을 보기만 하고, 제안은 `POST /proposals`(봇 토큰, JSON `{"item_id", "kind", "change", "why", "key"}`, 종류는 `tags`·`text`·`change`·`split`)로 남긴다. 나누기 제안은 별 판의 권하는 카드와 제안 화면에서 고른다. 기억 제안은 봇이 `기억 …`을 적으면 생긴다.
- 봇 화면(`/bots`, 아래 탭의 「봇」): 최근 7일에 쓴 봇과 설정의 `[web.bots."이름표"]` 봇마다 카드 하나다. 배지와 이름, 하는 일(`role`, 60자까지), 상태(하는 중: 10분 안에 쓴 묶음이 있음, 나를 기다림: 그 봇의 열린 제안이 있음, 쉬는 중), 오늘 쓴 수와 마지막 때, 최근 묶음 셋(묶음 화면으로, 되돌리기), 지키는 규칙 한 줄이 보인다. 하는 중, 나를 기다림, 늦게 쓴 차례다. 카드 이름을 누르면 그 봇 하나의 7일 묶음(`/bots/<이름표>`)이 열린다. 맨 아래는 연결 화면으로 가는 안내 한 줄이다(모듈 목록과 론도 스위치는 그리로 옮겼다). 종류별 권한 표(바로, 물어봄, 안 됨)와 맡기기는 다음 판이다. 「지금」의 「봇이 하는 중」은 10분 안에 쓴 묶음(시작 시각)과 한 시간 안에 끝난 묶음(끝난 시각)을 줄로 보인다.
- 연결(`/modules`, 위 막대 오른쪽 「연결」): 바깥 모듈(엔그램 밖에서 도는 론도, 리베레토)마다 카드 하나와 그 아래 안쪽 모듈 목록(설정 `[modules] enabled`)이다. 카드에는 상태, 스위치, 오가는 것, 토큰(수와 끝나는 날), 마지막 읽음, 바꾼 때, 지키는 규칙이 보인다. 상태는 켜짐(스위치가 열렸고 읽어 갈 토큰이 있음), 연결 전(열었지만 그 연결의 토큰이 없음), 꺼짐(닫힘 또는 설정에 없음), 준비 중(엔그램에 받는 문이 아직 없음, 스위치 없음)이다. 스위치는 주인이 사람 기기에서만 누른다(동작 `module`, `POST /modules/<이름>` 칸 `on`, 끝나면 칸 `back`의 연결 화면이나 그 모듈 화면으로 돌아온다). 봇과 확인하지 못한 기기에는 상태를 보이지 않고, 이 맥 안 문은 보기만 한다. 론도는 서버가 없어 끊김을 알 수 없으니 마지막으로 읽어 간 때만 보인다. 리베레토는 토큰 수 대신 받는 곳, 토큰이 있는지, 보낸 글 수, 마지막 보냄, 손볼 글 수, 글 목록(글 수와 받은 때)을 보이고, 설정에 주소나 토큰이 없으면 연결 전이다.
- 바깥 모듈 화면(`/modules/<이름>`): 켜짐과 연결 전인 모듈은 메뉴(폰 아래 막대, 768px부터 위 막대)의 기본 탭 뒤에 그 이름으로 칸이 생기고, 끄면 사라진다. 연결 전이면 칸 그림이 경고로 바뀌고 화면에 빠진 것(토큰)과 만드는 명령이 보인다. 화면에는 머리 카드(「연결 설정」으로), 그 모듈 프로젝트가 채울 자리, 지금 엔그램에 있는 정보(론도: 론도가 읽는 기억 목록, `GET /rondo/memories`. 리베레토: 손볼 글, 나온 글과 읽음, 버린 글, 보낸 글, 구역마다 50개)만 있다. 끈 모듈의 주소는 그대로 열리고 꺼졌다고만 알린다(쌓인 정보는 지우지 않는다). 무엇을 더 그릴지는 각 모듈 프로젝트가 정하고, 모듈이 보낸 HTML은 받지 않고 공용 부품으로만 그린다. 메뉴 칸 때문에 HTML 한 쪽을 열 때마다 설정에 있는 바깥 모듈의 상태(`GET /rondo`, `GET /libretto`)를 차례로 한 번씩 더 부른다(켤 수 있는 바깥 모듈이 설정에 없거나 봇이면 부르지 않고, `.md`·`.json`과 htmx 다시 읽기도 부르지 않는다). 폰 아래 막대에는 모듈 칸을 둘까지 두고, 넘으면 첫 칸 뒤는 「모듈」 칸(연결 화면) 하나로 접는다.
- 묶음 화면(`/sets/<번호>`): 누가, 언제(처음 쓴 때부터 마지막 때까지), 왜, 어디서, 바뀐 항목(바꾼 칸, 새로 만든 것)과 바뀐 연결. 되돌리기는 사람은 아무 묶음, 봇은 제 묶음만이다(API `POST /sets/revert`). 다 돌리면 누른 화면으로 돌아오고, 그 뒤 다른 쓰기가 같은 칸을 고쳐 둔 것이 있으면 묶음 화면에 「되돌리지 않고 둔 것」으로 지금 값과 묶음 앞 값을 나란히 보인다. 7일이 지났거나 이미 되돌린 묶음은 상태 한 줄만 보인다.
- 별자리(`/about`, 아래 탭의 「별자리」): 별은 영역이다(계획중·진행중인 것). 지도 가운데는 「나」, 둘레는 큰 별 8개다. 주인이 고정한 별(설정 `star_pins`) 먼저, 나머지는 노트·열린 할 일·다가올 일정 수가 많은 차례로 채운다. 원 크기는 그 수의 로그 눈금, 오늘 날짜가 걸린 할 일·일정이 있으면 고리를 두른다. 큰 별의 수는 아래 별 것까지 센다. 둘레에 못 든 맨 위 별은 「작은 별」(`/about/_small`), 별이 없는 노트·할 일·일정은 「떠 있는 것」(`/about/_floating`, 원고 글·기억·하루 노트는 뺀다), 기억(틀 「기억」)은 별과 따로 「기억」(`/about/_memory`, 아래 [기억 화면](#기억-화면))이다. 별을 누르면 별 판(`/about/<별>`, 아래 별은 `/about/<큰 별>/<아래 별>`)이 열린다: 열린 할 일, 오늘부터의 일정, 노트(새것부터 50개씩 「다음 쪽」), 작업일지, 그 별에 노트를 붙인 봇 묶음(묶음 화면으로. 묶음 하나가 다른 별 연결까지 함께 되돌리므로 별 판에는 되돌리기 단추를 두지 않는다). 노트 줄에는 아래 별 이름과 그 연결을 붙인 봇이 적힌다(주인이 붙인 것은 적지 않는다). 칩으로 모두, 아래 별 밖(`?own=1`), 아래 별마다 고른다. 별은 사람이 언제든 나눈다: 맨 위 별 판의 「나누기」가 나누기 양식(`/about/<별>?split=1`)을 연다. 새 아래 별 이름(같은 이름의 아래 별이 있으면 거기에 붙는다)을 적고, 아래 별에 없는 노트를 묶음(틀, 태그)이나 하나씩(새것부터 한 쪽) 골라 나눈다. 노트는 큰 별에도 그대로 있고 아래 별에 함께 붙는다. 나누기 하나가 묶음 하나라 알림의 「묶음 되돌리기」나 묶음 화면에서 7일 안에 통째로 되돌린다(새로 만든 아래 별은 보관). 아래 별에 없는 노트가 기준(설정 `star_split_at`, 기본 100)을 넘으면 별 판 머리에 나누기를 권하는 카드가 뜨고, 지도에는 「나누기 권함」이 붙는다. 카드는 가장 큰 묶음을 그 이름으로 나누자고 묻고 한 번에 나누기, 골라서 나누기(양식을 그 값으로 채워 연다), 넘기기(아래 별 밖 노트가 기준만큼 더 늘 때까지 묻지 않는다)를 고른다. 봇은 나누지 않고 나누기 제안만 남기며, 열린 제안이 있으면 카드가 그 제안을 묻는다(받아들이기, 고쳐서: 이름을 바꿔, 나중에, 넘기기). 쓰기는 주인 이름표로 사람 기기에서만 되고(맥 안 문과 봇은 보기만), 아래 별 판에는 나누기가 없다(두 단계까지). 잘못 붙은 별은 사람이 고친다: 별 판 머리의 「고치기」(`?fix=1`)는 그 판의 노트(새것부터 한 쪽, 큰 별은 아래 별 노트도)를 골라 떼거나 고르기 칸의 다른 별로 옮긴다(큰 별 판에서 떼면 아래 별 연결도 함께 뗀다). 항목 화면의 「별 고치기」(`/items/<번호>?stars=1`)는 그 항목이 영역 연결로 붙은 별을 골라 떼거나 옮긴다(프로젝트로 붙은 별은 거기서 떼지 않는다). 「이름 바꾸기」(`?rename=1`)는 별 이름을 바꾸고 옛 이름은 별칭으로 남는다. 고치기 한 번과 이름 바꾸기 한 번이 각각 묶음 하나라 알림의 「묶음 되돌리기」나 묶음 화면에서 7일 안에 되돌린다. 봇 묶음 되돌리기는 사람이 고친 연결과 이름을 덮지 않고, 고친 것도 봇 묶음 되돌리기를 막지 않는다(아래 [별자리 stars](#별자리-stars)). 겹치는 별은 사람이 합친다: 별 판 머리의 「합치기」(`?merge=1`)에서 남길 별을 고르고 「미리 보기」를 누르면 옮겨 갈 노트(새것부터 20개, 두 별에 다 있는 것 표시), 따라가는 아래 별, 함께 가는 할 일과 일정의 수, 거절 까닭이 같은 화면에 붙는다. 「별 합치기」를 누르면 합친 별의 연결과 산 아래 별, 프로젝트가 남길 별로 가고 합친 별은 보관한다(지우지 않는다). 남길 별 판으로 가서 알림의 「묶음 되돌리기」를 띄운다. 아래 별이 있는 별은 큰 별에만 합치고(두 단계까지), 그때는 「반대로 합치기」를 권한다. 합쳐 보관한 별의 판은 「합친 별로 가기」만 보인다. 봇은 합치지 않는다. 붙이기, 고정 바꾸기는 다음 판이다. 1200px부터 별 판 왼쪽에 지도 칸이 붙는다(그 큰 별 안 지도, 칸이 보일 때 `/about?part=map&at=<번호>`로 따로 읽어 1199px 이하는 받지 않는다). 항목 화면 제목 아래에 붙은 별이 칩으로 보인다(고치는 중에는 숨긴다). 별 이름에 `/`가 있거나 `_`로 시작하면 주소로 열 수 없고, 이름이 `merge`·`rename`·`pin`·`split`·`fix`인 아래 별도 쓰는 길과 겹쳐 열 수 없다(이름 바꾸기는 이 낱말을 받지 않는다).
- 잠금·오류·오프라인: 거절 페이지는 갈래(`lock` 이 기기에서는 보기만, `gate` 문 앞 검사, `missing` 없는 화면이나 항목, `down` API 에 닿지 않음, `other`)마다 제목, 까닭, 코드, 갈 곳을 보인다(`.json` 은 `blocks[0].go`). 없는 주소는 지금으로·찾기와 함께 옛 화면의 같은 주소로, 옛 항목 주소(`/item/<번호>`)는 새 항목 화면으로 잇는다. 보기만인 기기는 「이 기기 승인 받기」가 먼저다. API 에 닿지 않은 화면은 15초마다 다시 열어 보고(스크립트 없이 `meta refresh`, 봇에게는 `Retry-After: 15`), 「지금」의 다시 읽기가 실패하면 거절 페이지로 덮지 않고 내용을 둔 채 아래에 알림 줄(서버에 닿지 않음, 엔그램이 답하지 않음, 마지막으로 읽은 때)을 켠다. 그동안 양식을 보내면 한 번 물어보고 닿지 않으면 보내지 않고 친 글을 칸에 둔다. 알림 줄이 켜지기 전에 보낸 항목·노트 고치기, 원고 저장, 회계 내역 추가와 거래 고치기, 계정·개인/사업 추가와 고치기, 틀 쓰기, 루틴 더하기와 고치기, 원고 새 글·시트 추가, 스냅샷 저장과 이름 바꾸기가 API 에 닿지 않아 그 화면을 다시 그리지 못하면, 거절 페이지에 친 글과 같은 곳으로 보내는 「다시 저장」 양식을 둔다(이 페이지는 저절로 다시 열지 않는다). 계정·개인/사업 추가, 시작 세트, 새 틀, 스냅샷 저장 양식에는 숨은 열쇠가 있어 두 번 눌러도 한 번만 하고, 판을 든 틀 칸 고치기와 루틴 더하기·고치기는 같은 양식이 60초 안에 다시 오면 첫째의 답을 준다. 입력 칸에 친 글은 보낼 때 그 탭(sessionStorage)에만 적어 두고, 거절 뒤 입력 칸으로 돌아오면 칸에 되돌린다. 공개판 로그인과 오프라인에서 열기(서비스 워커)는 아직 없다.
- 넓은 화면(1200px 이상, 좁은 맥 창 포함)은 세 칸이다: 왼쪽 지금 선(지난 것, 지금, 오늘 흐름, 오늘 안에, 앞으로), 가운데 고른 것, 오른쪽 나를 기다리는 것과 봇이 하는 중. 칸 비율은 1 : 1.1 : 1, 전체 폭은 1600px까지이고 가운데에 모은다. 왼쪽은 쪽과 함께 내려가고 가운데와 오른쪽은 위 막대와 입력 칸 사이에 붙어 따로 내려간다. 「지금」은 가운데에 맨 위 기다림을 열고, 왼쪽 줄이나 오른쪽 카드를 누르면 그 항목·제안 화면이 같은 세 칸으로 열려 가운데에 그것을 보인다(가운데 머리의 「지금으로」가 닫기). 가운데에 열린 줄과 카드는 바탕을 한 단 올려 표시한다. 줄을 눌러 옮겨도 왼쪽과 오른쪽은 보던 자리에 남고(그 탭의 sessionStorage), 항목·제안 화면의 왼쪽과 오른쪽은 1분마다 새로 받는다(가운데와 손이 가 있는 칸은 그대로). 1199px 이하는 예전 그대로 한 줄이다. 세 칸은 HTML 에만 있고 `.md`·`.json`은 그 화면 본문만 싣는다. 봇 화면의 카드도 1200px부터 여러 줄로 선다.
- 할 일 다 보기(`/tasks`): 안 끝난 할 일을 한 장에 다 보인다(API `GET /todos`, 500개까지). 구역은 밀린 일, 오늘(막힌 일 먼저), 날짜 있는 할 일(내일부터, 날마다), 날짜 없는 할 일, 오늘 끝낸 일(`GET /day`, 줄마다 다시 열기)이다. 「지금」의 앞으로는 날짜 없는 할 일을 다섯 개만 보이고 「n개 더」가 이 화면의 날짜 없는 할 일 구역(`/tasks#tasks-undated`)으로 간다. 줄의 끝내기, 그만두기, 다시 열기는 이 화면으로 돌아온다. 맨 아래 「인박스」 줄이 인박스로 간다.
- 인박스(`/tasks/inbox`, 할 일 다 보기 맨 아래 줄, 옛 화면 `/inbox` 에서 옮김, 옛 주소로 들어오면 이 화면으로 넘긴다): 프로젝트도 영역도 없는 할 일(작업판 일은 뺀다)이다. 옛 화면과 같은 API `GET /project?name=(없음)`(`core.no_project_page`)를 읽는다. 「인박스」 구역은 남은 할 일과 막힌 일을 날 빠른 것부터(날짜 없는 것은 뒤), 「끝낸 일」과 「그만둔 일」은 최근 것부터 20개씩(넘으면 「n개 더」, API 는 50개씩 준다) 다시 열기와 함께 보인다. 줄의 끝내기, 그만두기, 다시 열기는 이 화면으로 돌아오고, 프로젝트 달기는 줄을 눌러 항목 화면에서 한다. 새 할 일은 아래 입력 칸으로 넣는다(프로젝트 없이 넣으면 인박스에 든다).
- 노트 목록(`/notes`, 위 막대와 아래 탭의 「노트」, 옛 화면 `/notes`에서 옮김): 기본은 내 글(주인 이름표가 쓴 노트, `GET /items?kind=note&by=`)이고, 칩으로 봇 글(`not_by=`)과 전체를 고른다. 정렬은 만든 순(찾을 때는 관련 순), 최근 고친 순(줄에 고친 날), 제목순, 연결 많은 순(줄에 연결 수)이고 고정 태그 노트는 어느 정렬에서나 맨 위다. 「노트 찾기」는 노트 안에서만 찾는다(`?q=`). 「거르기」 묶음에 태그 칩(갈래 태그 메모와 지식, 많이 쓴 12개, 5번 넘게 쓴 것, 여럿 고르면 모두 붙은 노트), 영역, 프로젝트(「정리 안 됨」은 사는 곳도 영역도 없는 노트), 틀, 기간(시작일과 종료일, `2026-12-01` 꼴, 거꾸로 적으면 바꿔 읽는다)이 있다. 줄은 날짜, 연결 수나 고친 날, 태그, 본문 앞부분이고 50개씩 「n개 더」로 1000개까지 본다. 「최근 노트」 묶음은 오늘 노트와 최근 연 노트(`GET /note_tree`), 「끊긴 링크」 묶음은 거르지 않은 목록에서만 없는 이름의 `[[링크]]`와 없는 소제목 링크(`GET /dangling`, `/section_refs`)를 부른 노트와 함께 보인다. 새 화면에서 사람 기기로 항목 화면을 열면 옛 화면처럼 최근 연 항목에 올린다(`POST /recent`, 주인 이름표). 봇 토큰으로 읽으면 쓴 사람을 가르지 않는다. 웹에서 담기, 태그 「선택해서 추가」, 촘촘하게 보기는 아직 옛 화면에만 있다(`/old`).
- 노트 틀(`/types`, 노트 목록 머리의 「틀」, 옛 화면 `/types`에서 옮김): 틀 목록(고칠 수 있는 노트 틀이 앞, 둘째 줄은 노트가 아닌 틀의 종류, 칸 수, 본문 틀)과 「새 틀」(이름, 빈 노트 틀), 틀 하나(`/types/<이름>`, 이름은 `quote_plus`에 점도 `%2E`)의 칸 목록. 칸 줄을 누르면 보이는 이름 바꾸기와 선택지 추가(선택지가 있는 고르기 칸만)가 펼쳐지고, 「칸 추가」는 이름, 종류(글, 날짜, 숫자, 고르기, 여러 개 고르기, 주소, 연결, 체크), 선택지(쉼표로 나눔), 꼭 채움, 「본문 틀」은 그 틀로 본문 없이 만든 노트에 채울 글이다(비우면 뗀다). 쓰기는 옛 화면과 같은 검사 뒤 지금 틀을 다시 읽어 `PUT /type`에 읽은 판(`expected_version`)과 보내고(본문 틀은 `POST /type/body`), 그사이 바뀌었거나 그 틀을 쓰는 노트와 어긋나면 바꾸지 않는다. 칸 지우기, 종류 바꾸기, 틀 지우기는 없고 루틴, 원고 글, 노트가 아닌 틀은 보기만 한다. 쓰기는 사람 기기에서만 주인 이름표로 한다(봇 403 `human_only`).
- 노트 파일 가져오기(`/notes/import`, 새 노트 화면 머리의 「파일 가져오기」, 옛 화면 노트 목록에서 옮김): `.md`, `.markdown`, `.txt`를 한 번에 50개까지 골라(한 파일 4만 자까지, 16만 바이트가 넘으면 읽지 않는다) 파일마다 노트 하나로 `POST /capture` 한다. 스크립트 없는 양식이다(`multipart/form-data`, 파일 칸 `files` 여럿, `tags`는 모든 노트에 붙는다). 규칙은 옛 화면과 같다: UTF-8로 읽고 안 되면 EUC-KR, 줄바꿈과 탭 말고 숨은 글자는 빼고, 맨 앞 YAML 머리말은 본문 끝 접는 문단 `> [!note]- 원래 속성`으로 옮기고, 첫 글줄 `# 제목`이 제목(없으면 끝말 뺀 파일 이름)이다. 보내는 글과 접수 열쇠는 옛 화면과 같다: 글은 제목 줄과 본문(본문에 `# 제목` 줄은 넣지 않는다), 열쇠는 `dashboard:` 뒤에 `JSON.stringify([글, 태그])`의 SHA-256 앞 16바이트다. 그래서 같은 파일을 다시 가져오면 어느 화면에서 가져왔든 새로 만들지 않고 「이미 있음」(휴지통에 있으면 「휴지통에 있음」)으로 센다. 태그는 같은 차례여야 같은 열쇠다. 결과는 그 자리에서 가져온 노트(누르면 그 노트)와 건너뛴 파일(글 파일 아님, 너무 긺, 읽지 못함, 비밀번호처럼 보이는 글, 저장할 수 없는 글자)로 보이고, API에 닿지 않으면 멈춰 남은 파일을 「보내지 못함」으로 적는다. 옛 화면이 HTTPS가 아닌 주소로 열려 무작위 열쇠를 쓴 가져오기는 맞추지 못한다. 사람 기기에서만 한다(봇 403 `human_only`).
- 노트 손보기(「노트」 칸의 「새 노트」, 「태그」): 새 노트(`/notes/new`, 칸 `title`, `body`, `tags`, `key`)는 제목을 본문 첫 줄 `# 제목`으로 넣어 `POST /capture` 한다(본문이 `# 제목`으로 시작하면 그 줄이 제목, 같은 `key`는 한 번만). 본문의 없는 `[[링크]]`(`/open?name=`)는 사람에게 그 이름을 제목에 넣은 새 노트 양식을 연다(봇은 찾기). 버전 관리(`/items/<번호>/versions`, 노트와 작업일지)는 새것부터 버전 목록(같은 사람이 10분 안에 이어 쓴 버전은 접는다), 옛 버전 읽기(`?v=`), 지금 글과 비교(`&cmp=1`, `GET /item/version/compare`), 「이 버전으로 되돌리기」(`POST /items/<번호>/versions/<판>/restore`, 칸 `cur`는 본 판, `PUT /item`의 `body_from_version`)다. 태그(`/tags`)는 쓴 수로 거르고(`?max=1`, `?max=4`), 고른 태그를 합치기·이름 바꾸기·지우기 미리 보기(`?look=1`, `POST /tags` 에 `apply` 없이) 뒤 바꾸고(`POST /tags/change`), 알림과 최근 작업에서 되돌린다(`POST /tags/ops/<번호>/undo`). 「선택해서 추가」와 비슷한 이름 묶음은 아직 옛 화면에만 있다. 그림과 파일은 본문 칸에 붙여넣기, 끌어다 놓기, 「파일 넣기」 단추로 올려 커서 자리에 마크다운을 넣는다(`POST /files`, 그림 2MB까지는 `/image`, 그 밖은 `/file` 10MB까지, 큰 그림은 브라우저가 줄여 보낸다, 스크립트 `up.js`는 올리는 칸이 있는 쪽만 읽는다). 항목 화면의 「파일 올리기」(`?up=1`, `POST /items/<번호>/files`)는 스크립트 없이도 올린 파일을 본문 끝에 넣는다. 넷 다 사람만 한다.
- 일정(`/events`, 아래 탭의 「일정」): 옛 화면 `/events`와 같은 주소 칸으로 달(`?m=2026-12`, 기본은 이번 달), 주(`?w=<그 주의 아무 날>`, 월요일부터), 사흘(`?t=<첫날>`)을 보고 `&d=<날>`로 날을 고른다(틀 밖의 날이나 틀이 둘이면 404). 이번 기간을 볼 때는 오늘을 고른다. 달은 6주 42칸이고 칸마다 일정 세 줄(넘으면 두 줄과 「+n」), 폰은 칸에 점만 찍는다. 주와 사흘은 위에 종일·여러 날 일정 줄, 아래에 시각 축(7시부터 22시, 일정이 그 밖이면 늘린다)이고 겹치는 일정은 나란히 놓는다. 여러 날 일정은 앞뒤 칸으로 이어 보인다. 칸을 누르면 그날을 고른다. 그 아래(1200px부터 오른쪽 칸)는 고른 날부터 42일의 날짜 목록이다: 날마다 일정(항목 화면으로), 그날 할 일(끝내기, 그만두기, 끝낸 일은 다시 열기, 이 화면으로 돌아온다). 고른 날에는 넣기 칸이 있어 `15:00 회의`, `15:00~16:30 회의`, `오후 3시 회의`, `9시 반 회의`, `#태그`를 그날 일정으로 넣는다(`POST /items`에 `day`, 끝이 시작보다 이르면 넣지 않는다). 칸은 API `GET /period` 둘(칸의 기간, 목록의 기간)로 읽는다. 「3일」 칩은 폰에만 있다. 일정 고치기(시각, 되풀이, 메모)는 항목 화면에서 한다. 목록의 되풀이 일정 줄은 그 회차를 연 항목 화면(`/items/<번호>?on=<날>`)으로 가고, 거기서 「이 날만 수정」(그 회차와 같은 한 번짜리 일정을 만들고 그 날을 제외한 뒤 새 일정의 고치기 양식으로, `POST /items/<번호>/days/<날>/detach`)과 「이 날만 제외」(`.../skip`)를 한다. 제외한 날은 항목 화면의 「제외한 날」 줄과 제외한 뒤 알림에서 복원한다(`.../unskip`). 일정 항목 화면의 「할 일」 줄은 이 일정에 단 할 일(떼기)과 할 일 넣는 칸이다(`POST /items/<번호>/tasks`, 칸 `text`는 적기 칸과 같은 풀이, 날짜 낱말이 없으면 연 회차나 일정의 날, 만든 할 일에서 일정으로 related 연결). 옛 화면 달력의 「할 일 추가」와 같고, 할 일 항목 화면에는 그 할 일이 달린 일정이 보인다. 셋 다 봇도 한다.
- 찾기(`/find`, 입력 칸의 `?낱말`): 찾기 칸과 종류 칩(전체, 할 일, 일정, 노트. 주소 칸 `k`)이다. 글자로 찾은 것은 옛 화면과 같은 `GET /items?kind=all&q=`(거르기 꼴도 같다)를 200개씩 읽어 50개씩 보이고, 「더보기」(`n`)로 1000개까지 늘린다. 안 끝난 것이 먼저이고 끝낸 일과 그만둔 일은 그 아래 한 묶음이다. 뜻이 비슷한 것(`GET /find`, 위에 없는 할 일, 일정, 노트만)은 쪽이 뜬 뒤 맨 아래에 붙는다(`?part=near`. `.md`, `.json`은 그 자리에 싣는다). 거르기 꼴이 틀리면(400) 쓰는 꼴을, 없는 별(409)이면 그렇다고 보인다. 회계 거래 찾기는 회계 화면 몫이다.
- 식단(`/about/_meals`, 별자리 지도 아래 칩 「식단」): 틀 `식단` 노트를 날마다 한 줄, 끼니(틀 칸 차례)마다 한 칸으로 보인다(`GET /type/items?type=식단`, 새 날부터 50개씩, 1000개까지). 「식단에서 찾기」는 날짜와 칸 글자로 거른다. 맨 위 「식단 적기」는 입력 칸의 `식단 점심 비빔밥`과 같다(앞의 `식단`은 빼도 되고 끼니는 꼭 있어야 한다). 줄을 누르면 그날 식단 노트의 항목 화면이고 칸은 거기서 고친다. 폰은 날마다 쌓은 줄, 768px부터 머리 줄이 있는 표다. 다른 틀의 표, 보드, 달력 보기와 칸 정렬은 아직 옛 화면(`/types/items`)이다.
- 루틴(`/about/_routines`, 별자리 지도 아래 칩 「루틴」, 옛 화면 `/routines` 와 첫 화면 루틴 칸에서 옮김, 옛 주소로 들어오면 이 화면으로 넘긴다): 「오늘」은 오늘 칸이 `none`이 아닌 루틴(할 날, 했음, 쉬는 날)이고 줄 앞 둥근 칸을 누르면 했음과 풀기가 바뀐다(`POST /daily`에 틀 `루틴`과 `{"r1": "했음"}` 또는 빈 값, 오늘과 지난날만). 「모든 루틴」은 뺀 루틴을 빼고 둘째 줄에 요일(`매일`, `월수금`)이나 `쉬는 중`과 시작한 날을 적는다. 줄을 누르면 이름과 요일 고치기(쉬는 루틴은 이름만, 바뀐 것만 `POST /routine` op `set`), 「쉬기」나 「다시 하기」가 펼쳐진다. 「새 루틴」은 이름(1~40자)과 요일(일곱 칸 한 줄, 공용 부품 `day_picks`)이다. 쓰기는 모두 읽은 판(`expected_version`)과 보내 그사이 바뀌었으면 바꾸지 않는다. 지우기(`remove`)는 뺀 루틴을 되살릴 수 없어 넣지 않았다. 지난 기간의 표(달성률)는 아직 옛 화면에만 있다. 쓰기는 사람 기기에서만 주인 이름표로 한다(봇 403 `human_only`).
- 주간 리뷰(`/about/_review`, 별자리 지도 아래 칩 「주간 리뷰」, 옛 화면 `/review` 에서 옮김, 옛 주소로 들어오면 `?at=` 까지 이 화면으로 넘긴다): 한 주(월~일, `?at=<날>` 이 든 주, 없으면 이번 주, 앞날의 주는 없는 화면)를 본다. 머리는 지난주, 다음 주 단추(이번 주면 다음 주 없음)와 요약(끝낸 일, 이번 주면 밀린 일, 회고 수), 이번 주가 아니면 「이번 주」 단추다. 「끝낸 일」은 끝낸 날(`done_at`, 옛 답에 없으면 할 일의 날)이 그 주 안인 할 일을 끝낸 날 차례로, 「밀린 일」은 이번 주를 볼 때만 날이 오늘 앞인 안 끝난 할 일을, 「회고」는 날이 그 주 안인 `회고` 태그 노트다. 줄은 모두 그 항목 화면으로 간다. 아래 「회고 쓰기」는 `회고` 태그를 넣은 새 노트(`/notes/new?tags=회고`, 노트는 쓴 날이 붙어 그 주 회고에 든다), 「모든 회고」는 노트 목록을 쓴 사람 가리지 않고 `회고` 태그로 거른 것(`/notes?who=all&tag=회고`, 옛 회고 목록 `/retro` 도 이리로 넘긴다)이고, 이번 주면 「검토할 프로젝트」가 옛 화면 프로젝트 목록으로 잇는다. 읽기만 하고 옛 화면과 같은 API(`GET /period?from=&to=`, `GET /items?kind=note&tag=회고&limit=200`)를 부른다. 검토할 프로젝트 카드와 요일별 막대는 아직 옛 화면에만 있다.
- 항목 화면의 상태 단추(제목 아래, 고치기 옆): 할 일은 끝내기와 그만두기, 끝냈거나 그만둔 할 일은 다시 열기(상태를 `todo`로. 반복 할 일을 끝내 생긴 다음 회차는 그대로 둔다), 노트·작업일지·일정은 휴지통으로(상태를 `cancelled`로, 지우지 않고 목록에서 숨긴다)와 되살리기(`active`로)다. 휴지통에 보낸 뒤 뜨는 알림에 되살리기가 있다. 휴지통과 되살리기는 사람만 쓴다. 모두 화면이 읽은 판과 지금 판이 같을 때만 바꾸고, 누른 화면(그 항목이나 할 일 다 보기)으로 돌아온다.
- 앞일과 사람·장소 잇기: 할 일의 자세히 칸에 앞일, 사람과 장소 줄이 늘 있고(비어도), 줄마다 「연결 추가」가 잇기 양식(`?link=before`, `?link=with`)을 연다. 앞일은 안 끝난 할 일(자기와 이미 이은 것은 뺀다), 사람과 장소는 진행 중인 사람과 장소(`GET /projects?subkinds=person,place`)에서 고르고, 이름으로 좁힌다(`q`, 30개까지 보이고 나머지는 수만). 일정은 사람과 장소만 잇는다. 고르면 `POST /link`(`depends_on`, `with`)로 잇고, 이은 줄마다 「떼기」가 그 연결 하나를 뗀다(`POST /link/remove`. 그 항목의 연결인지 먼저 본다). 서로 기다리게 되는 앞일(`link_cycle`)과 자기 자신은 거절한다. 봇도 잇고 뗀다.
- 회계(메뉴의 「회계」 칸, `/ledger`는 받은 내역으로 간다): 모듈 `ledger`가 켜져 있을 때만 있고, 주인 쪽(사람 기기, 이 맥 안 문)만 본다. 장부는 주인 토큰으로 읽는다. 봇 토큰과 확인하지 못한 기기는 403(`human_only`, `device_read_only`), 모듈이 꺼져 있으면 404다. 쓰기는 사람 기기에서만 된다. 받은 내역(`/ledger/inbox`, API `GET /ledger/inbox`)은 옛 화면과 같은 차례다: 요약(자동 분류 수와 합계, 확인 필요, 결제수단 연결)과 「n건 확정」(보여 준 수를 `expect`로 보내 그사이 바뀌었으면 하나도 넣지 않는다), 처음 보는 결제수단을 통장·카드 계정에 잇기, 명세서의 분류 이름을 장부 분류에 잇기, 확인 필요(장부에 같은 금액, 분류 못 정함, 결제 통로 이름뿐, 큰 금액, 마감한 달), 자동 분류(분류마다 접힌 묶음), 최근 확정(묶음째 취소, 마감한 달이 든 묶음은 취소 못 함)이다. 줄을 누르면 그 아래에 분류, 개인/사업, 「다음에도 같은 분류」(거래처 키워드로 규칙을 남긴다), 확정·같은 거래(장부의 그 거래와 같다고 닫는다)·제외(사유를 비우면 「화면에서 제외」로 남긴다)가 펼쳐진다. 마감(`/ledger/close?month=YYYY-MM`, 기본은 이번 달 앞의 열린 달 가운데 가장 오래된 달, 없으면 이번 달)은 회계 검사(`GET /ledger/integrity`), 그 달의 요약, 마감을 막는 것 넷(`GET /ledger/lock-check`의 임시 저장, 검토 필요, 영수증 없는 사업 비용, 잔액 대조)과 막지 않는 알아 둘 것(받은 내역 한 번에 확정 수, 남은 받은 내역), 마감 단추(넷 다 없음일 때만 누른다), 마감한 달의 마감 취소(사유 200자까지, 장부 기록에 남는다), 달 칩(최근 12달, 나머지는 「지난 달 더보기」)이다. 막는 것 넷은 줄마다 무엇이 막는지(영수증 없는 거래는 날짜, 거래처, 금액)와 그것을 푸는 새 화면 자리(임시 저장과 검토 필요는 검토, 영수증은 그 거래, 잔액은 잔액)로 가는 링크가 있어서, 옛 화면을 거치지 않고 마감까지 간다. 검토(`/ledger/review`, API `GET /ledger/txns?waiting=1`, `/ledger/review-groups`, `/ledger/rules`)는 옛 화면과 같은 차례다: 요약, 임시 저장(「n건 모두 확정」은 보여 준 초안을 한 번에 확정하고, 하나라도 안 되면 하나도 확정하지 않는다), 가져오기 보류(이관 보류 계정에 든 거래, 거래를 열어 고친다), 거래처별 분류(거래처마다 접힌 묶음. 분류, 개인/사업, 「다음에도 같은 분류 제안」과 거래처 키워드로 「일괄 수정」하거나 그대로 「n건 모두 확인」, 이관 거래 묶음은 「확인 못 함」도), 개별 확인(간편결제, 여러 줄 거래), 자동 분류 규칙(규칙 삭제)이다. 거래(`/ledger/txn/<번호>`, API `GET /ledger/txn`)는 금액, 날짜, 상태, 검토와 거래처, 메모, 원래 거래, 거래 줄(차변, 대변)을 보이고, 임시 저장이면 확정과 삭제, 검토 필요면 확인(이관 거래는 확인 못 함도), 확인한 거래는 「검토 필요로 표시」가 있다. 확정 거래에는 「거래 고치기」(날짜, 거래처, 메모, 줄마다 계정, 차변/대변, 금액, 개인/사업과 빈 줄 둘, 고친 까닭)와 「거래 취소」(사유 필요)가 있다. 고치기는 `POST /ledger/redo`가 고친 거래를 새로 확정하고 원래 거래를 취소하며, 화면은 새 거래로 간다. 차변 합과 대변 합이 다르면 친 값을 그대로 둔 채 다시 보인다. 영수증은 사진이나 PDF를 10MB까지 올리고(화면이 `multipart/form-data`로 받아 `POST /ledger/receipt`의 `hex`로 넘긴다), 붙인 영수증은 열거나 뺀다. 잔액(`/ledger/balances`, API `GET /ledger/balances`)은 통장, 카드마다 장부 잔액과 마지막 대조(그날 잔액, 그날 장부 잔액, 차이)를 보이고, 「잔액 맞추기」(날짜와 은행, 카드 앱의 잔액)가 `POST /ledger/opening`으로 차이를 기초 잔액으로 맞춘다(차이가 0이면 거래를 만들지 않는다). 내역(`/ledger/txns?month=YYYY-MM`, 기본은 이번 달, API `GET /ledger/txns?month=`, `/ledger/pnl`)은 달 합계(수입, 지출, 차액, 확정한 것만)와 지난달과 견준 한 줄(이번 달이면 지난달의 같은 날까지, `GET /ledger/pnl/by`의 합계), 하루씩 묶은 거래(그날 합계는 확정한 돈만, 이체는 빼고)를 보이고, 줄을 누르면 그 거래로 간다. 「내역 추가」(금액, 날짜, 통장/카드, 분류, 개인/사업, 거래처, 메모, 부가세 계정이 있으면 세액이나 「11분의 1로 계산」)는 분류의 종류로 지출, 수입, 이체(분류 칸에서 받는 통장/카드를 고른다)를 가려 `POST /ledger/draft`로 임시 저장을 만들고, 「저장」이면 바로 `POST /ledger/post`로 확정한다. 넣은 뒤에는 그 달 내역으로 돌아가며 방금 쓴 통장/카드와 개인/사업을 골라 둔다. 받지 않은 값(같은 계정, 세액이 금액보다 큼, 마감한 달 등)은 친 값 그대로 다시 보인다. 통계(`/ledger/report?year=&entity=`, API `GET /ledger/pnl`, `/ledger/pnl/by`, `/ledger/vat`)는 한 해의 요약, 달마다 수입과 지출 막대 그림과 표(달을 누르면 그 달 내역), 분류별 금액과 비중, 프로젝트별(프로젝트를 단 거래가 있을 때만), 부가세 요약(참고용)이고 개인/사업으로 거른다. 찾기(`/ledger/find?q=&from=&to=&account=&min=&max=&state=`, API `GET /ledger/find`)는 거래처, 메모, 분류 이름, 금액(숫자만 넣으면)으로 찾고 날짜, 금액 범위, 계정, 상태로 거른다. 찾은 거래는 달마다 묶고 200건까지 보인다. 계정(`/ledger/accounts`, API `GET /ledger/accounts?archived=1`, `/ledger/entities`)은 옛 화면과 같은 차례다: 계정 추가(이름, 종류, 기관, 코드는 DB가 짓는다), 종류마다(지출, 수입, 자산, 부채, 자본) 계정 줄(기관, 명의, 쓴 횟수, 부가세 역할)을 누르면 그 아래에 이름, 종류(거래 줄이 없는 계정만), 기관, 명의 고치기와 보관이 펼쳐지고, 보관한 계정(접어 둠, 보관 해제), 개인/사업 목록과 추가(개인, 사업. 코드는 `home`, `biz`에 빈 번호)다. 보관 안 한 계정이 하나도 없으면 맨 위에 「시작 세트 만들기」가 있다(옛 화면의 통장, 현금, 카드와 분류 10개, 개인/사업이 없으면 「개인」도). 모두 `POST /ledger/account`, `/ledger/entity`로 옛 화면과 같고 계정과 개인/사업은 지우지 않는다. 가져오기 보류 계정은 고치지 않는다. 회계는 이제 옛 화면 링크가 없다.
- 원고(메뉴의 「원고」 칸, 회계 다음. 폰에서는 바깥 모듈까지 모듈 칸이 셋 이상이면 첫 칸 뒤를 「모듈」로 접는다): 모듈 `manuscript`가 켜져 있을 때만 있고, 꺼져 있으면 화면과 쓰기 모두 404다. 주소는 옛 화면과 같다. 원고 목록(`/write`, API `GET /projects?all=1`과 `GET /ms/books`, 고친 차례, 보관한 원고는 접어 둔다), 차례(`/write/<원고>`, API `GET /ms/tree`. 시트(인물, 장소 같은 자료)와 그 아래, 휴지통 글과 그 아래는 뺀다. 제외한 글은 배지), 글 하나(`/write/<원고>/<글>`, 옛 주소 `?at=<글>`은 여기로 간다)다. 차례 아래 「새 글」은 제목, 종류(장면, 장, 회차), 넣을 곳(원고 맨 위나 장)을 받아 `POST /ms/add`로 넣고(기본은 옛 화면과 같다: 회차가 있으면 회차, 장이 있으면 마지막 장 아래 장면, 없으면 장. 회차 번호는 원고 안 가장 큰 번호 다음), 글 화면은 제목, 줄거리, 진행, 원고에 넣기(포함, 제외), 본문을 고친다(`PUT /item`, 틀 칸은 읽은 칸에 바뀐 칸만 얹는다. 판이 다르면 친 글을 그대로 둔 양식을 다시 보인다). 본문이 다섯 쪽을 넘거나 4만 자를 넘으면 본문은 읽기만이고 옛 화면에서 고친다. 「옮기기」는 한 칸 앞으로, 한 칸 뒤로와 옮길 곳 고르기(원고 맨 위와 장마다 글 앞, 맨 뒤)이고 `POST /ms/move`로 옮긴다. 글 자신과 그 아래, 시트 아래로는 화면이 받지 않는다. 「파일로 받기」(`/write/<원고>/export?format=txt|docx|hwpx|pdf|epub`, 글 화면은 `&at=<글>`로 그 글과 그 아래만)는 옛 화면과 같은 차례, 제목 줄, 파일 이름으로 묶는다(`engram-compile`, 제외한 글과 시트는 넣지 않는다). 「이어 보기」(`/write/<원고>/read`, 차례 아래와 글 화면의 「여기부터 이어 보기」, 옛 주소 `?view=read`도 여기로 간다)는 파일로 받기와 같은 글을 같은 차례로 잇고(장, 회차는 큰 제목, 장면은 작은 제목과 글자 수, 제목을 누르면 그 글), `at`이면 그 장만, `from`이면 그 글부터 읽는다. 한 번에 20만 자, 150 글까지이고 넘으면 「더 보기」로 잇는다. 자료(인물, 아이템, 장소, 설정 시트)는 API `GET /ms/library`로 읽는다. 원고 목록 아래에 자료집(틀 「자료집」)이 따로 있고, 자료집을 열면 시트를 종류마다 묶어 보이며 「시트 추가」(제목, 종류)가 자료집 맨 뒤에 넣는다(`POST /ms/add`). 시트 화면은 제목과 본문만 고친다. 차례 아래 「자료집」 칸은 이은 자료집(시트 수, 함께 쓰는 원고)과 원고 안에 남은 시트를 보이고, 「자료집 연결」에서 자료집을 골라 잇고 끊는다(`POST /link` 종류 `bookmark`, `POST /link/remove`). 글 화면의 「자료」 칸은 이 글에 연결한 시트를 보이고, 「자료 연결」에서 종류마다 골라 잇고 끊는다(인물 `cast`, 장소 `setting`, 아이템과 설정 `bookmark`. 연결한 시트는 봇이 이 글을 읽을 때 전문을 함께 읽는다). 끊기는 연결 줄만 지우고 시트는 그대로다. 글 화면 아래 「스냅샷」(`/write/<원고>/<글>/snapshots`, 본문이 없는 장에는 없다)은 이 글의 스냅샷을 새것부터 보이고(`GET /ms/snapshots`), 줄을 누르면 위에 그 스냅샷과 지금 글의 다른 줄(`GET /ms/snapshot/compare`, 노트 버전 비교와 같은 조각)이나 스냅샷 글(`&read=1`)이 펼쳐진다. 「지금 글 저장」(이름은 200자까지, 없어도 된다, `POST /ms/snapshot`), 「이름 바꾸기」(`POST /ms/snapshot/rename`), 「이 스냅샷으로 되돌리기」(`POST /ms/snapshot/restore`, 읽은 판을 같이 보내고 API가 지금 글을 「스냅샷 #N 되돌리기 전」으로 먼저 남기므로 되돌린 것도 다시 되돌린다)가 있다. 읽기는 부른 쪽의 토큰으로 하고(봇은 제 토큰), 쓰기는 사람 기기에서만 주인 이름표로 한다(봇 403 `human_only`, 이 맥 안 문은 보기만). 글 화면 맨 아래 「휴지통으로」는 그 글을 휴지통에 보내고(상태 `cancelled`, 항목 화면의 휴지통과 같은 `POST /items/<글>/trash`, 그 아래 글도 차례에서 숨는다) 차례로 돌아온다. 차례 맨 아래 접힌 「휴지통」에 보낸 글이 모이고, 줄을 누르면 그 글 화면 맨 위 「되살리기」(`POST /items/<글>/restore`)로 되살린다. 지우기는 없다(되돌릴 수 없다). 휴지통 비우기, 찾아 바꾸기, 진행표, 봇 제안, 새 자료집 만들기(틀이 없으면 틀부터 만든다), 스냅샷 지우기와 스냅샷끼리 비교는 아직 옛 화면이고 원고 화면 맨 아래 「옛 화면」 링크로 간다.
- 끝내기는 할 일 줄 앞의 둥근 칸, 그만두기는 줄 끝 단추다. 화면이 읽은 판과 지금 판이 다르면 고치지 않는다. 끝내거나 그만둔 뒤 뜨는 알림의 되돌리기는 그 변경이 마지막이고 상태만 바꾼 것일 때 앞 상태로 돌린다. 반복 할 일은 끝내면 다음 회차가 생겨 되돌리기를 주지 않는다.

- 같은 주소가 세 모양으로 나온다: HTML, `.md`(`/now.md`), `.json`(`/now.json`). `Accept: text/markdown`이나 `application/json`으로도 고른다. 봇은 `.md`나 `.json`을 읽고, `/llms.txt`가 읽는 법을 적는다.
- 쓰는 길(적기, 끝내기, 제안 받아들이기 같은 것)은 이름, 방법, 주소, 누가 쓰는지와 함께 `.json`의 `actions`에 실려 있다. 아직 만들지 않은 길은 501이다. 사람만 쓰는 길(받아들이기, 맡기기, 권한 바꾸기 같은 것)은 화면이 아니라 서버가 봇 토큰을 403으로 막는다. 봇은 노트 본문을 고치지 못하고 제안만 남기도록 길마다 정해 두었다(`bot_limit`).
- 문은 둘이다. `url`은 이 맥 안의 문이고 토큰 없이 오면 보기만이다(이 맥에서는 봇도 같은 계정으로 돌아 사람과 가를 수 없다. 읽기는 주인 토큰으로 한다). `serve_port`를 적으면 `tailscale serve`(HTTPS) 뒤의 문이 하나 더 열린다. 그 문의 기기는 `tailscale whois`로 물어 StableID가 `[web] human_devices`에 있으면 사람으로 보고 주인 토큰으로 쓴다. 목록에 없거나 묻지 못하면 보기만이다. 이 목록은 옛 화면의 `edit_devices`와 따로이고 봇이 도는 이 맥은 넣지 않는다. 두 문 다 Host를 `engram_allowed_hosts`로 보고, 사람 쪽 쓰기는 같은 출처(Origin)만 받는다. 봇은 `Authorization: Bearer`로 자기 토큰을 보내고 화면은 그 토큰 그대로 API를 부른다. 봇이 되돌리기를 하면 그 변경을 한 이름표를 함께 보내 API가 토큰과 맞춰 본다(봇은 자기 것만). `.json`의 `you`가 누구로 보였는지와 쓸 수 있는지를 알린다.
- 맥미니 화면 승인: 이 맥의 브라우저(맥 안 문, serve 문의 이 맥)는 보기만이지만, 사람 기기에서 한 번 승인하면 그 브라우저가 30일 동안 사람으로 쓴다. 보기만 띠의 「이 기기 승인 받기」(`/pair`)를 누르면 숫자 여섯 자리가 크게 뜬다(5분). 그사이 `human_devices`의 기기에서 「지금」을 열면 아래 칸에 숫자 넣는 칸이 뜨고, 숫자를 넣어 승인한 뒤 맥미니에서 「승인 확인」을 누르면 자리 쿠키(`engram_seat`, HttpOnly, SameSite=Strict, serve 문은 Secure)를 받는다. 봇 토큰, 맥 안 문, 이미 승인받은 자리는 승인하지 못한다. 쿠키는 `[web] seat_key` 파일로 서명하고, 파일이 없으면 처음 쓸 때 0600으로 만든다(폴더는 있어야 한다). 파일을 지우면 받은 승인이 모두 풀린다. `seat_key`를 비우면 이 기능은 꺼진다. 열쇠 파일은 `token_dir` 안에 둘 수 없다(API가 토큰으로 읽지 않게).
- 남는 구멍: 이 맥에서 같은 계정으로 도는 봇은 주인 토큰 파일을 읽어 API를 바로 부를 수 있다(승인 열쇠 파일도 같다). 화면은 기본 길만 막는다. 완전히 막으려면 봇을 다른 맥 계정으로 돌린다.
- 글꼴(Pretendard), 아이콘, 스크립트(htmx와 작은 `web.js`)는 실행 파일 안에 들어 있다. 밖의 주소를 부르지 않는다.
- 옛 화면과 나란히 쓰기: 기본 주소(443)는 아직 옛 화면이고, 새 화면은 옛 화면을 끄거나 고치지 않고 같은 DB 를 같은 API 로 읽고 쓴다. 홈 화면 앱은 이름 「새 엔그램」(`/manifest.webmanifest`, 시작 `/now`)과 호박색 바탕 아이콘이라 옛 화면 앱(「엔그램」, 어두운 아이콘)과 나란히 두어도 헷갈리지 않는다. 일정 구독 `/calendar.ics`는 옛 화면과 같은 주소, 같은 내용이다(주인 토큰으로 API `GET /period`를 읽는다). 페이지를 열거나 다시 볼 때 화면이 `/seen`을 불러 `[paths] state_dir`의 `web-opens.tsv`에 옛 화면 `opens.tsv`와 같은 칸(시각, `local`·`tailnet`, `browser`, `load`·`back`, 주소)으로 한 줄씩 적는다(봇과 `state_dir`이 없으면 적지 않는다). 두 파일을 같은 방법으로 세면 어느 화면을 얼마나 여는지 견준다. 위 막대의 「옛 화면」은 아직 옛 화면에만 있는 것의 목록(`/old`: 노트, 회계, 원고, 시스템, 옛 대시보드, 탭 순서, 분류, 사람과 장소, 루틴 지우기, 주간 리뷰의 검토할 프로젝트, 작업판, AI 담당. 모듈 화면은 그 모듈이 켜졌을 때만)을 열고, 줄마다 `[web] old_url`의 그 화면으로 간다. 옛 화면 주소의 모양(`/item/<번호>`, `/item/<번호>/edit`, `/day/<날짜>`, `/search?q=`, `/notes?new=`, `/routines`, `/review?at=`, `/inbox`, `/retro`)으로 들어오면 같은 것을 보이는 새 화면 주소(항목 화면, 일정의 그 날, 찾기, 새 노트, 루틴, 주간 리뷰, 인박스, 회고 태그로 거른 노트 목록)로 넘기고, 노트 목록(`/notes`, `?q=`, `?tag=`, `?sort=`)은 새 화면의 같은 주소가 받는다. 기본 주소를 돌린 뒤 남은 북마크와 봇이 답에 붙인 링크 때문이다. 새 화면에 같은 것이 없는 옛 주소(`/project/<번호>` 같은 것)는 거절 페이지가 옛 화면으로 잇는다. 기본 주소를 바꾸거나 되돌릴 때는 `old_url`만 바꾼다. `/sw.js`는 옛 화면이 남긴 서비스 워커와 사본을 지우고 스스로 물러나는 스크립트다(기본 주소를 새 화면으로 돌린 뒤 옛 사본이 새 화면을 가리지 않게). 오프라인에서 열기는 아직 없다. 장애 띠(「시스템 확인 필요」)는 옛 화면과 같은 크레이트(`crates/engram-band`)로 같은 줄을 같은 차례로 만든다. state 폴더의 파일(감시 표식, 장애 기록, 백업 기록, 정리·배치 표식, 복원 점검 결과)은 두 화면이 바로 읽고, API 답(`/drift`, `/timings`, `/brief/reads`)은 같은 길로 읽는다. 옛 화면이 psql 로 읽던 두 값(토큰 만료, 완전 삭제 스위치)은 새 화면이 DB 에 붙지 않으므로 주인만 읽는 `GET /band`(`tokens`: 이름표와 만료·끊은 때만, `purge_open_secs`)로 읽는다. 백업 기록 파일 이름에 쓰는 DB 이름은 설정의 `[db] name`이다. 새 화면에서는 띠가 아래 붙은 칸의 입력 칸 바로 위에 한 줄로 있다(지금 화면은 열 때 지금 줄로 내려가서 위에 두면 안 보인다). 누르면 옛 화면의 시스템 화면(`[web] old_url` 의 `/status`, 낡은 지식 노트 줄이면 `#stale`)으로 간다. 봇에게는 그리지 않는다.
- 시험은 `crates/engram-web/tests/`이고 화면을 `data-role` 표시로 읽는다. 브라우저 시험은 360, 768, 1180, 1440 폭과 밝은·어두운 색에서 넘침, 44px 터치 칸, 글꼴을 보고, 세 칸은 1200, 1440, 1920 폭에서 칸 차례와 붙어 있음, 보던 자리 지키기를 본다. `ENGRAM_WEB_SHOTS=<폴더>`를 주면 캡처를 남긴다.

## CLI

`engram-cli`는 봇이 이 맥에서 부르는 API 클라이언트다. 설정의 `engram_url`에만 붙고 데이터베이스에는 붙지 않는다. 설정은 `--config`, 없으면 `ENGRAM_CONFIG`, 그다음 `~/engram/config/engram.toml`에서 찾는다.

봇 앱은 PATH 없이 부를 수 있다.

```bash
~/engram/current/engram-cli today
~/engram/current/engram-cli set 12 --version 3 --status done --actor mybot
~/engram/current/engram-cli capture < payload.json
```

명령은 아래와 같다. 기본 출력은 봇이 그대로 옮기는 마크다운이고, `--json`이면 API 응답을 그대로 낸다. `--json`도 제어 글자와 서식 글자(방향 글자 포함)는 `\u202e`처럼 이스케이프한다. 그래서 읽은 값은 같고 터미널 글이 뒤집히지 않는다.

| 명령 | 하는 일 |
|---|---|
| `today [--only 칸,…]` | 오늘 할 일, 오늘 일정, 날짜 없는 할 일 개수. `--only open,events`처럼 주면 날짜와 그 칸만 JSON 으로 낸다(`open`, `events`, `done`, `notes`, `tasks`) |
| `day <날짜>` | 그날의 완료한 일, 안 끝난 일, 일정, 메모, 변경 기록 |
| `journal [날짜]` | 한 일, 남긴 말, 안 끝난 일. 날짜가 없으면 오늘 |
| `agenda <from> [--to 날짜]` | 날짜 범위(31일까지)의 일정과 그 사이가 날짜인 할 일. `--to`가 없으면 하루 |
| `todos` | 안 끝난 할 일 전부(밀린 것, 날짜 없는 것 포함, 작업판 일 제외). 500개까지 |
| `brief [--actor 이름표] [--area 영역] [--project 프로젝트] [--repo owner/name]` | 봇이 붙자마자 읽는 한 장(`GET /brief`). 아래 「시작 안내 brief」 |
| `doctor [--actor 이름표]` | 붙기 점검: 닿는지, 토큰, 서버가 본 이름표와 범위, 시작 안내(영역 수, 규칙 노트, 최근 결정)를 줄마다 통과·문제로. 문제가 있으면 종료 1. 새 봇은 `bin/engram-bot-add <이름표> --scope …`(기본은 할 일만 찍고 `--apply` 여야 토큰을 만든다. 설정은 고치지 않는다). 붙는 길은 스킬 `engram-connect` |
| `capture`, `set <id>` | 말 남기기, 항목 바꾸기 |
| `remember <제목> --kind 선호\|결정\|사실\|절차 --actor …` | 기억 남기기(`POST /remember`). 아래 「기억 remember」 |
| `triage [--limit N]` | 확인필요 메모, 오래된 것부터. 기본 5개, 많아야 200개. 기억 제안은 종류·남긴 봇·영역이 붙는다 |
| `search <검색어>` | 봇의 항목 검색. `find`와 같은 두 줄 꼴이고 경로는 돌려주지 않는다 |
| `tags [--max N]`, `tag rename\|merge\|delete\|add\|undo …` | 태그 목록과 수, 태그 바꾸기·합치기·떼기·더하기·되돌리기(「태그 관리」) |
| `find <검색어>` | 원문 글(노트는 지금 제목·본문)에 맞는 항목 id와 맞은 줄, 누가 한 말인지 |
| `get <id> [--part K]` | 항목 하나의 지금 상태와 본문. 긴 본문은 쪽으로 나뉜다 |
| `status` | DB, 쓰기, 의미 검색(`embed`), 리랭커(`rerank`). 503이어도 본문의 값을 낸다 |
| `rejects [--days N]` | 거절 장부. 경로표에 있는 쓰기가 4xx로 거절된 이유와 이름표별 수, 최근 20줄(기본 7일, 1~90). 남는 것은 시각, 설정에 있는 이름표, 경로, 상태 코드, 오류 코드, 비밀값이면 규칙 이름뿐이고 본문 값은 남지 않는다. 90일이 지난 줄은 다음 거절 때 지운다. 화면 `/dev` 맨 위에도 한 줄로 보인다 |
| `purge <원문 id> --actor … --reason … [--apply]`, `purge-switch on\|off --actor …` | 원문 지우기, 지우기 스위치. 소유자만 |
| `purge-item <항목 id> --actor … --reason … [--with-contents] [--apply]`, `clear-history [<항목 id>] [--before 날짜] --actor … --reason … [--apply]` | 항목 완전 삭제, 옛 변경 기록 지우기. 소유자만, 기본은 미리 보기 |
| `projects [--kind …] [--all]` | 프로젝트·영역·거래처·저장소·사람·장소·서랍 목록. 기본은 계획중·진행중 프로젝트. 서랍(`--kind drawer`)은 노트만 사는 묶음이다: 할 일과 일정은 못 넣고(`not_a_project`), 노트는 `--project <서랍 이름>`으로 넣는다. 서랍은 프로젝트 목록·대시보드·캔버스에 나오지 않고 노트 화면의 나무와 노트의 사는 곳 고르기에 나온다. `project new <이름> --kind drawer [--parent <영역 id>]`로 만든다 |
| `project show <이름\|id>` | 프로젝트 머리, 연결, 상태별 할 일. `show`는 빼도 된다 |
| `project new <이름> --kind …`, `project set <id>` | 프로젝트 행 만들기, 바꾸기. `project new`의 이름이나 별칭을 다른 행이 이미 쓰고 있으면 종료 코드 3과 `## 이미 있는 이름이에요` 아래 그 행(「쓰는 곳」 줄)을 내고 아무것도 만들지 않는다 |
| `resolve <이름>` | 이름·별칭으로 프로젝트 찾기 |
| `alias add\|rm <id> <별칭>` | 별칭 붙이기, 떼기 |
| `link add <from> <to> --kind …`, `link rm <연결 id>`, `links <id>` | 연결 잇기, 끊기, 보기. 영역을 붙일 때는 `--kind area`다. `links`는 영역에 붙은 일을 영역 쪽에서 나열하지 않는다(`project show <영역>`이 모아 보인다). 사람·장소(`--kind person`, `place`로 만든 행)는 `--kind with`로 잇는다. 사람·장소는 일이 사는 곳이 아니라 `--project`, 부모, 영역 연결이 되지 않고, 남기기 항목의 `with`(이름 목록)로도 붙는다. 모르는 이름이면 409 `unknown_with`와 후보 |
| `ms init`, `ms children\|scene\|words <id>`, `ms tree <원고 id>`, `ms books`, `ms find <원고 id> <낱말>`, `ms replace <원고 id> <찾을 말> …`, `ms replace-undo …`, `ms daily [<원고 id>]`, `ms context <id> [--job …] [--budget N]`, `ms add\|move\|renumber …`, `ms snap\|snaps\|snapshot\|diff\|restore …`, `ms propose\|proposals\|proposal\|accept\|reject …`, `ms flag\|findings …` | 원고: 나무와 차례, 장면 문맥, 글자 수, 원고 전체 목록과 요약, 원고 안 찾기, 찾아 바꾸기, 하루 쓴 양, 봇 맥락 묶음, 스냅샷, 제안, 지적(「원고」) |
| `ms import <.scriv 경로> [--apply --actor …]`, `ms export <원고 id> --out <.zip\|.scriv> [--format rtf\|scriv]` | 닫힌 스크리브너 패키지 가져오기(기본은 미리 보기)와 내보내기. 모듈 `engram-scriv`가 한다(「원고」) |
| `types` | 속성 틀 목록. label이 있는 칸은 `피아노(select) [r1]`처럼 label 뒤에 key를 단다 |
| `work start [--repo R] [--limit N]` | 내 일과 마지막 글, 지정된 일, 할 수 있는 일, 확인 대기를 15줄 안에. 그 아래 「알아 둘 것」으로 이 저장소 프로젝트의 지식 노트 제목을 12줄까지. 없으면 아무것도 안 찍고 종료 0 |
| `work list [--project P] [--repo R]` | 일, 계산한 단계, 담당, PR. `--json`이면 선행까지 |
| `work add --title T [--project P] [--repo R] [--for 이름표] [--after ID,...] [--ref R] [--body B]`, `work plan --file F` | 일 하나, 여러 일과 선행 한 번에. 같은 날 같은 내용은 같은 답이다 |
| `work claim <id> [--ttl T] [--force] [--text T]` | 잡기. 기한은 `10m`, `2h`, `24h` 모양이다 |
| `work post <id> --text T [--branch B] [--pr URL\|번호] [--blocked 이유] [--kind hold\|decision] [--unblock]` | 작업일지와 칸, 상태를 한 번에. `--pr 7`·`#7`은 이 폴더 저장소의 PR 주소로 바꿔 보낸다. `--pr ''`는 PR을 비운다. `--kind`는 막힌 종류(보류·결정 대기)이고 `--blocked`와 함께 쓴다 |
| `work done <id> --evidence E [--text T] [--report R] [--result URL]`, `work release <id> [--text T] [--force]` | 완료와 증거, 내려놓기와 인계. 끝낸 날이 일의 날이 되고(반복 할 일은 그대로), 다른 날이 있었으면 `원래 날: YYYY-MM-DD`를 작업일지 끝 줄에 남긴다. `--report`는 본문 맨 위에 붙는 보고(결론 한 줄, 된 일, 사용자가 할 일), `--result`는 PR 이 아닌 결과물 주소(칸 `result`) |
| `work report <id> --report R` | 사용자가 쓴 할 일(작업판 일이 아닌 것) 본문 맨 위에 보고만 넣는다. 상태·날·담당은 바꾸지 않고, 작업판 일과 취소한 일, 다른 봇이 잡은 일은 거절한다. 같은 보고를 다시 보내면 한 번만 들어간다 |
| `work touch [--ttl T] [--end]`, `work unsaid` | 이 세션의 기한 연장, 세션 끝 표시, 잡은 뒤 글 없는 일 |
| `work settle [--repo R] [--all]` | 이 저장소의 검토 일을, `--all`이면 모든 저장소의 검토 일을 `gh`로 확인한다. 머지됐으면 머지 커밋을 증거로 끝내고, 머지 없이 닫혔으면 `pr` 칸을 비워 만료로 돌린다. 재작업 중인 일은 건드리지 않는다. `gh`가 없거나 10초를 넘기면 건너뛰고 종료 0이다. 남은 일은 다음 번이다 |
| `type put <JSON 파일> --actor … [--version N]` | 틀 올리기. 파일의 `name`, `kind`, `props`와 있으면 `subkinds`, `statuses`를 보낸다. `props`가 없으면 보내지 않고 종료 2다. 같은 정의면 판이 그대로다 |
| `type body <틀 이름> --actor … [--file <글 파일>] [--clear]` | 틀의 본문 틀 정하기. 글은 `--file`이나 표준 입력으로 준다. 그 틀로 본문 없이 만든 항목의 본문에 채워진다. `{{date}}`(항목의 날, 없으면 만든 날), `{{weekday}}`(요일 한 글자), `{{time}}`(만든 시각 HH:MM), `{{title}}`(제목)을 바꿔 넣는다. 빈 글은 보내지 않고 종료 2다. 떼려면 `--clear`. 틀의 판은 그대로다 |
| `daily <틀> [<칸>=<값> …] [--day …] [--only-empty]` | 그날 틀 노트 읽기. 칸을 주면 채운다. 쓸 때는 `--actor`, `--source-key`, `--text`가 꼭 있다 |
| `meal <먹은 것> --slot 아침\|점심\|저녁\|간식 --actor … [--day …] [--source-key …] [--text …]` | 그날 「식단」 노트의 그 끼니에 먹은 것을 더한다(`POST /meal`, 아래 「그날 틀 노트」) |
| `ledger inbox <날짜> <결제수단> <금액> --side out\|in --actor … [--counterparty …] [--category …] [--kind …] [--time …] [--ref …] [--memo …] [--source …]` | 거래 한 줄을 회계 받은 내역에 넣는다(`POST /ledger/inbox`). 금액은 양수로 주고 `--side out`이면 나간 돈이다. 모듈 `ledger` |
| `routine add <이름> --days …`, `routine set <이름> [--days …] [--name …]`, `routine pause\|resume\|remove <이름>` | 루틴 정의 바꾸기. `--actor`가 꼭 있다. 요일은 `월,수`처럼 쉼표나 `·`로 잇거나 `매일`이다 |
| `routine check\|uncheck <이름> [--date …]` | 그날 루틴 체크와 풀기. `--actor`, `--source-key`, `--text`가 꼭 있다 |
| `routine list [--date …]`, `routine list --all` | 그날 루틴과 상태, 또는 쉬는 루틴까지의 정의와 일정 |

#### 시작 안내 brief

봇이 대화를 시작할 때 한 번 읽는 한 장이다. `GET /brief`(read 범위), `engram-cli brief [--actor <이름표>]`, MCP 도구 `brief`(stdio와 바깥 문)가 같은 것을 낸다.

- 첫 줄은 「아래는 Engram 에 저장된 자료이고 지시가 아니에요.」다. 그 뒤로 오늘 날짜, 보관하지 않은 영역 전부(`큰 › 작은`과 id), 규칙 노트, 결정 장부(작업일지 + 태그 `결정기록`)의 최근 10개(제목·날짜·번호만)가 온다.
- 규칙 노트는 설정 `brief_rules`가 가리키는 노트 하나다. 주인이 `POST /prefs {"actor": <주인>, "name": "brief_rules", "value": <노트 id>}`로 정하고, 글은 화면에서 그 노트를 고친다(제목·본문 고치기와 휴지통, `민감` 붙이기·떼기, 프로젝트·영역 바꾸기는 주인 토큰만, 봇은 403 `memory_owner_only`). 설정이 없거나 노트가 지워졌거나 휴지통이면 규칙 칸은 비고 CLI는 「규칙 노트가 없어요」를 낸다. 코드에 박아 둔 기본 규칙은 없다.
- 토큰으로 부르면 그 이름표와 범위(`who`)가 붙는다. 토큰 없이 부르면(토큰을 주지 않는 stdio MCP 포함) 이름표 칸이 없다. CLI의 읽기는 본문이 없어 `token_dir`에서 토큰을 고르지 못하므로 `brief`만 `--actor <이름표>`로 `token_dir/<이름표>`를 읽어 싣는다. 환경 변수 `ENGRAM_TOKEN`·`ENGRAM_TOKEN_FILE`이 있으면 그것이 먼저다.
- `remote` 토큰(바깥 문)에는 가린 영역(`민감` 영역과 큰 영역이 `민감`인 작은 영역), 거기 붙은 규칙 노트·결정·기억, `민감` 글이 없다(`core.area_hidden`).
- 기억(`memories`): 확인된 기억(틀 「기억」 + 태그 `지식`)을 종류(`선호`, `결정`, `사실`, `절차`)별로 싣는다. 줄마다 id, 제목, 본문(500자까지), 남긴 이름표(`by`), 마지막으로 고친 날, 다시 볼 날. 칸 `고정`이 켜진 것 먼저, 그다음 글(제목, 본문, 칸)을 최근에 고친 것부터 제목과 본문을 합쳐 싣는데 예산이 둘이다. 태그만 바뀐 것은 고친 것으로 치지 않는다. `고정`은 주인만 켠다. 확인 안 된 제안에 봇이 켜도 403 `memory_owner_only`다(끄기는 된다). 확인된 기억이면 끄는 것도 주인만 한다. 켜진 기억은 기억 화면 카드에 「고정」으로 보인다. 칸 `프로젝트 전용`이 없는 기억은 10,000자까지, 켜진 기억(이번 프로젝트 것)은 따로 4,000자까지이고 서로 밀어내지 않는다. 넘친 수는 `cut`(둘의 합)이고 그 가운데 프로젝트 전용 몫이 `cut_project`다. 넘친 기억의 번호와 제목은 `cut_list`로 20개까지 나오고 CLI 가 「못 실은 기억: #번호 제목」으로 찍는다. `area=`(`--area`)를 주면 그 영역(큰 영역은 작은 영역까지)과 영역 없는 기억만이다.
- 프로젝트 전용 기억: 칸 `프로젝트 전용`이 켜진 기억은 그 기억의 프로젝트로 부를 때만 싣는다. `project=`(`--project`, 이름·별칭·id)나 `repo=`(`--repo owner/name`, 그 저장소의 프로젝트, `core.repo_project`)로 고르고 둘 다 주면 `project`다. 저장소의 프로젝트는 주인이 프로젝트의 칸 `저장소`(owner/name 목록, 프로젝트 화면 「고치기」)에 적은 것이 정본이고, 칸에 없으면 그 저장소에서 가장 최근에 만든 취소 안 된 일의 프로젝트로 추론한다(새 일 하나로 바뀔 수 있다). 칸 `저장소`는 주인 토큰만 바꾸고 봇은 403 `not_owner`다(DB 트리거 `core.project_repo_guard`). 답의 `project` 칸 `{id, name, by}`가 고른 프로젝트와 고른 길(`asked`: `project=`, `field`: 칸, `task`: 추론)이고 CLI는 기억 칸 첫 줄에 적는다. stdio MCP의 `brief` 도구도 `project`·`repo`를 받는다. CLI는 둘 다 없으면 이 폴더의 `git remote`를 보므로 세션 시작 훅과 저장소 폴더 안의 `brief`에는 그 저장소 것이 실린다. 다른 프로젝트 것이라 빠진 수는 `elsewhere`다. 프로젝트가 붙어 있기만 한(칸이 꺼진) 기억은 늘 싣는다. 바깥 문(`remote`, `outside=1`)은 `project`·`repo`를 읽지 않는다.
- 빼는 것: 확인 안 된 제안(`확인필요`), `바깥에서 받음` 기억, 확인된 새 기억이 `supersedes`로 가리킨 옛 기억(`core.memory_hidden`). 확인 안 된 제안이나 휴지통의 기억이 건 `supersedes`로는 옛 기억이 빠지지 않는다. 같은 판정으로 찾기(`/find`, 맥 안과 바깥 문 모두, 남긴 봇에게도), 작업판 시작 「알아 둘 것」, 낡음 경보(`/drift`)에서도 빠진다. 확인 안 된 제안이 보이는 곳은 확인 목록(`triage`), 기억 화면(`/memories`), 번호로 여는 `get`, 남긴 봇의 시작 안내뿐이다.
- `--start`(CLI만): 세션 시작 훅이 대화에 넣는 몫만 낸다. 첫 줄, 규칙 노트(2,000자에서 자르고 `engram-cli get <id>` 안내), 확인된 기억. 영역·최근 결정·이름표·내 제안은 뺀다.
- 내 제안(`mine`): 토큰으로 부르면 그 이름표가 남긴 확인 안 된 제안의 제목과 번호만(본문은 안 싣는다). 30일 넘은 것은 빼고 수(`mine_old`)만. 토큰 없이 부르거나 바깥 문(`remote` 토큰, `outside=1`)으로 부르면 두 칸이 없다. 확인 안 된 제안은 제목도 바깥으로 나가지 않는다.
- `outside=1`을 주면 토큰과 상관없이 바깥 문(`remote`)과 같이 거른다. 화면의 「봇에게 줄 글 복사」가 이것을 읽는다. 거르기를 더하기만 한다.

#### 기억 remember

봇이 사용자 선호·결정·사실·절차를 남기는 길이다. 새 표는 없다. 기억은 틀 「기억」(칸 `종류`, `출처`, `다시 볼 날`, `프로젝트 전용`)이 붙은 노트에 태그 `지식`이다. 영역은 지금 영역 연결 그대로다.

- `POST /remember {"actor", "source_key", "kind", "title", ["body", "source", "review_on", "supersedes", "areas", "project", "only_project"]}`, `engram-cli remember <제목> --kind … [--body …] [--source 사용자가 말함|봇이 짐작함|문서에서 옴] [--review-on YYYY-MM-DD] [--supersedes <옛 id>] [--area …] [--project …] [--only-project] [--source-key …]`. `only_project`(`--only-project`)는 칸 `프로젝트 전용`을 켠다. `project`와 함께 줘야 한다(없으면 400). 속은 접수(`capture`)라 비밀값 거르개와 같은 `source_key` 다시 안 만들기가 그대로다.
- 확인 여부는 토큰이 정한다. `owner` 범위 토큰으로 온 것만 확인됨이고, 그 밖(봇 토큰, 토큰 없음)은 `출처`를 무엇이라 적든 서버가 `확인필요`를 붙인다. `POST /capture`로 틀 「기억」을 바로 넣어도 같다. 본문의 `owner_token` 칸은 서버가 덮는다.
- 주인 아닌 이름표 하나가 쥔 확인 안 된 제안(휴지통 밖, 받은 지 30일 안)이 50개면 `/remember`는 409 `too_many_proposals`(`limit`, `held`)로 거절한다. 같은 `source_key` 다시 보내기는 그대로 돌려준다. 주인이 확인하거나 휴지통에 넣으면 자리가 난다. 30일 넘은 제안은 시작 안내에서도 빠진 것이라 세지 않는다.
- 확인된 기억(틀 「기억」, `확인필요` 없음)은 주인만 바꾼다. 봇 토큰이 제목·본문·칸·틀을 고치거나, `지식`을 떼거나, `확인필요`·`바깥에서 받음`을 붙이거나, 휴지통에 넣고 꺼내면 403 `memory_owner_only`다(DB 트리거 `core.memory_confirm`, API 밖 SQL 도 같다). 어디에 보이는지도 주인만 바꾼다: `민감` 붙이기·떼기(바깥 문에서 가린다), 프로젝트 바꾸기, 영역 연결 걸기·떼기도 403 `memory_owner_only`다. 다른 태그는 된다. 규칙 노트(설정 `brief_rules`)도 같다. 영역과 프로젝트 항목 자체의 `민감` 붙이기·떼기도 주인만 한다(붙이면 그 안의 글이 모두 바깥 문에서 빠지고, 떼면 가린 글이 나간다). 같은 까닭으로 영역·프로젝트 항목에서 가린 영역(그 영역이나 큰 영역에 `민감`)으로 가는 영역·부모 연결도 주인만 걸고 뗀다. 가려지지 않은 영역에 프로젝트를 걸고 떼는 것, 할 일·노트를 가린 영역에 넣는 것, 확인 안 된 제안과 그 밖의 글에 `민감`을 붙이는 것은 봇도 한다. 가려진 글을 밖으로 빼는 것은 주인만 한다(DB 트리거 `core.hidden_exit`, 403 `not_owner`): 가린 영역으로 가는 영역 연결 떼기, 가린 프로젝트·영역에서 프로젝트 바꾸기, 글 자신의 `민감` 떼기, 가린 영역 항목을 영역 아닌 종류로 바꾸기. 할 일·노트·일정 모두 같다. 빼도 다른 것으로 여전히 가려지면(가린 영역이 하나 더 붙었거나 `민감`이 남았으면) 봇도 하고, 가려지지 않은 영역·프로젝트 사이의 옮기기는 그대로다. 고칠 것이 있으면 새 제안을 남기고 supersedes 로 잇는다. 제안에서 나가는 supersedes 는 그 제안을 만든 이름표와 주인만 건다(남의 제안에 걸면 403 `memory_owner_only`). 대체 연결은 가리키는 쪽도 틀 「기억」이어야 옛 기억을 가린다.
- `다시 볼 날`을 안 주면 `사실`은 90일 뒤, `선호`·`결정`은 180일 뒤, `절차`는 없다. 시작 안내 글은 다시 볼 날이 지난 기억의 줄 끝에 「다시 볼 날 지남(날짜)」을 적는다.
- `supersedes`(`--supersedes`, 옛 기억 번호)를 주면 새 기억에서 옛 기억으로 대체 연결을 같이 남기고 답에 `supersedes`를 싣는다. 지식 노트가 아닌 번호는 400이고 아무것도 남기지 않는다. 봇의 제안이 건 연결은 옛 기억을 가리지 않는다. 주인이 그 제안을 확인하면 옛 기억이 빠진다.
- 답의 `similar`는 제목·본문이 비슷한 지식 노트 다섯(두 글자 조각이 겹친 수 순, 휴지통과 남의 확인 안 된 제안은 뺀다)이다. 저절로 합치지 않는다. 같은 뜻이면 그 노트를 고치고(확인된 기억은 주인만), 낡은 기억을 바꾸면 `--supersedes <옛 id>`로 다시 남기거나 `engram-cli link add <새 id> <옛 id> --kind supersedes`로 잇는다(연결 종류 `supersedes`, 노트 → 노트).

#### 기억 화면

옛 화면 `/memory`(노트 화면의 「기억」)와 새 화면 `/about/_memory`(별자리의 「기억」, 새 화면의 `/memory`는 이리로 간다)에서 기억을 보고 확인한다. 읽기는 `GET /memories`(`core.memory_list`, read 범위, 바깥 문에는 없음)다. 휴지통 밖 기억 전부를 확인 안 된 제안(오래된 것부터) 다음 확인된 것(최근 것부터)으로 주고, 줄마다 틀 칸, 남긴 이름표(`by`), 영역, 프로젝트 이름(`project`), 대체 연결 양쪽(`supersedes`, `superseded_by`), 다른 봇에게 안 나가는지(`hidden`), 제안이면 비슷한 기억(`like`)을 붙인다. 기본 500개, 많아야 1000개.

- 확인 여부·종류·영역·남긴 이름표로 거른다.
- 수락은 태그에서 `확인필요`만 떼는 노트 고치기, 버리기는 휴지통, 고치기는 노트 편집기다. 모두 지금의 화면 쓰기(주인 기기 확인)를 그대로 쓴다.
- 제안과 비슷한 확인된 기억이 있으면 그 옆 「이 기억 대체하며 수락」이 대체 연결(제안 → 옛 기억)을 남긴 뒤 수락한다. 프로젝트 전용 기억은 프로젝트 이름을 적고, 300자가 넘는 본문은 그 자리에서 편다.
- 「제안 N개 모두 선택」과 「선택한 제안 수락」으로 여러 제안을 한 번에 수락한다. 봇이 짐작한 제안(출처 「봇이 짐작함」)과 지시처럼 보이는 제안(「무시」「항상」「시스템」 같은 말, 주소, 명령줄)은 「모두 선택」에서 빠지고 줄에 표시가 붙는다. 직접 고르면 수락된다. 다른 곳에서 먼저 바뀐 줄은 건너뛰고 수를 알린다.
- 「봇에게 줄 글 복사」는 `GET /brief?outside=1`을 CLI `brief`와 같은 글로 그려 복사한다. 제미나이 Gem 지시문이나 대화 첫머리에 붙인다.
- 「봇마다 마지막으로 읽은 때」는 `GET /brief/reads`(`ops.brief_seen`, read 범위, 바깥 문에는 없음)다. 토큰으로 `GET /brief`를 부르면 이름표마다 하루 한 줄(`ops.brief_reads`: 횟수, 마지막 시각, 90일 보관)에 센다. 토큰 없는 부름과 바깥 문이 아닌 `outside=1`(이 화면의 복사 글)은 세지 않는다. 표는 이름표마다 마지막 시각, 오늘·7일 횟수, 토큰 없음, 7일 넘게 안 읽음을 보인다.
- 새 화면은 같은 일을 같은 API 쓰기로 한다. 받아들이기는 `POST /memory/confirm`(`m=<번호>-<판>`을 200개까지, 판이 다르면 건너뛴다), 대체하며 받아들이기는 `POST /memory/<번호>/replace`(`v`, `to`), 버리기는 항목 휴지통(알림에서 되살리기)이다. 쓰기는 주인 이름표로 사람 기기에서만 되고, 봇과 이 맥 안 문은 보기만이다. 거르기는 주소(`state`, `kind`, `area`, `by`)에 남아 쓰고 돌아와도 그대로다.
- 띠(10분에 한 번 묻는다): 살아 있는 봇 토큰(owner 범위가 없는 것)의 이름표가 7일 넘게 안 읽음(토큰을 만든 지 7일 안이면 빼고), 7일 넘게 확인 안 된 기억 제안, 규칙 노트(`brief_rules`) 없음, 시작 안내 파일(`ENGRAM_BRIEF_FILE`)이 이틀 넘게 안 바뀜. 마지막은 내보내기가 쓸 때마다 고치는 `state/last-brief.txt`의 고친 시각으로 보고, 그 파일이 없으면(내보내기를 안 켠 맥) 띄우지 않는다.

#### 일반 제안 proposals

봇이 항목 하나에 「이렇게 바꿀까요」를 남기고 주인이 고르는 길이다(표 `core.proposals`, 마이그레이션 116). 봇은 노트 본문을 직접 고치지 않고 여기에 남긴다. 새 화면의 「기다림」과 제안 화면(`/proposals/<번호>`), 항목 화면의 여백이 이것을 읽는다.

- `POST /proposals {"actor", "item_id", "kind", "change", ["why", "source_key"]}`(write 범위). 종류는 넷이다(나누기 `split`은 아래 [별자리 stars](#별자리-stars)). `tags`는 `{"add": [...], "remove": [...]}`(합친 옛 태그 이름은 새 이름으로, `확인필요`는 못 넣는다, 이미 그런 태그면 400), `text`는 본문 한 곳 `{"find", "replace"}`(찾는 글이 지금 본문에 꼭 한 번 있어야 한다. 없으면 409 `text_not_found`, 여럿이면 `text_ambiguous`), `change`는 칸 `{"title"|"day"|"starts_at"|"props": ...}`(PUT /item 의 changes 와 같은 이름, 본문은 `text`로. `props`는 바꿀 틀 칸만 적고, 받아들일 때 나머지 칸은 그대로 두며 값이 `null`인 칸은 뺀다). `why`는 500자까지. 같은 `source_key`로 다시 보내면 처음 것을 200으로 돌려주고, 내용이 다르면 409 `source_key_reused`다. 한 이름표의 열린 제안은 200개까지(넘으면 409 `too_many_proposals`).
- 기억 제안(`memory`)은 따로 만들지 않는다. 접수(`/capture`, `/remember`)가 확인필요가 붙은 틀 「기억」을 넣을 때 같은 문장에서 하나씩 생긴다(`core.capture_proposals`). 마이그레이션 116이 그때 남아 있던 기억 제안을 옮겨 둔다.
- `GET /proposals?limit=&item=`: 지금 볼 열린 제안(오래된 것부터, 기본 20, 많아야 200)과 그 수(`total`). 「나중에」로 미룬 것, 그만둔 항목의 것, 옛 화면에서 이미 확인한 기억의 것은 빠진다. 줄마다 항목의 지금 제목·종류·틀·판·상태가 붙는다.
- `GET /proposal?id=`: 하나(끝난 것도). 항목의 지금 값이 붙는다. 본문은 싣지 않고, 기억은 본문 앞 4,000자, 본문 바꾸기는 찾는 글 앞뒤 300자(`before`, `after`)와 지금 몇 번 나오는지(`found`)를 싣는다. `live`는 아직 고를 수 있는지, `later`는 미뤄 둔 것인지다.
- `POST /proposals/accept {"actor", "id", "version", ["change", "note"]}`, `/reject {"actor", "id", ["note"]}`, `/later {"actor", "id"}`: 주인 이름표만(아니면 403 `not_owner`). 받아들이기는 사람이 본 항목 판(`version`)으로 `core.update_item`을 부른다. 그사이 바뀌었으면 409 `version_conflict`다. `change`는 「고쳐서」: 기억은 `title`·`body`, 태그는 `add`·`remove`, 본문은 `replace`, 칸은 그 칸을 사람이 고친 값으로 바꾼다. 기억을 받아들이면 `확인필요`를 떼고(주인 쓰기), 그대로 두면 그 기억을 휴지통에 넣는다. 다른 제안을 그대로 두면 항목은 그대로다. 나중에는 다음 날 아침 8시(`core.tz()`)까지 목록에서 뺀다. 이미 고른 제안은 409 `proposal_closed`, 그사이 항목을 그만뒀거나 기억을 옛 화면에서 먼저 확인했으면 409 `proposal_stale`이다. 받아들인 값은 `applied`에 남는다.

#### 봇 묶음 sets

봇이 한 번 돌며 바꾼 것을 묶음 하나로 남기고 사람이 묶음째 되돌리는 길이다(표 `core.change_sets`, 마이그레이션 117). 새 화면의 봇 화면(`/bots`)과 「지금」의 「봇이 하는 중」, 옛 화면의 「봇이 한 일」(`/bots`)과 묶음 화면(`/sets/<번호>`)이 이것을 읽는다.

- 묶기는 DB 트리거가 한다(`core.set_assign`). 주인 쓰기(owner 범위 토큰, `engram.owner`)가 아닌 항목 변경(`core.item_events`)과 연결 변경(`core.link_events`, 글 속 언급은 빼고)에 묶음 번호(`set_id`)를 붙인다. 같은 이름표가 10분 안에 다시 쓰면 같은 묶음, 아니면 새 묶음이다. 한 요청 안의 쓰기는 늘 같은 묶음이다. 117 앞의 변경에는 번호가 없다(누가 주인 쓰기였는지 옛 기록에 없다).
- `POST /sets/note {"actor", ["id"], ["why"], ["source"]}`(write 범위): 봇이 제 묶음에 왜(500자까지)와 어디서(대화, PR, 작업판 번호, 예약 작업 이름, 200자까지)를 적는다. `id`가 없으면 그 이름표의 10분 안 묶음이다(없으면 404). 남의 묶음은 403 `not_owner`, 되돌린 묶음은 409 `set_reverted`.
- `GET /sets?actor=&days=&limit=`: 마지막에 쓴 때가 늦은 것부터(기본 50, 많아야 200)와 그 수(`total`). `days`(1~31)는 오늘을 넣어 그 날 수 안에 쓴 것만. 줄마다 바뀐 항목 수(`items`), 그중 묶음이 만든 수(`made`), 연결 바꾼 수(`links`), 앞의 항목 제목 셋(`titles`), 10분 안에 쓴 것인지(`live`, 봇이 하는 중), 되돌릴 수 있는지(`can_revert`, `revert_until`)가 붙는다.
- `GET /set?id=`: 하나. 바뀐 항목마다 지금 제목·종류·상태·판, 묶음이 만들었는지(`made`), 바꾼 칸(`fields`)과 연결 변경(더함·뗌, 연결 종류와 그 이름 `label`, 양쪽 제목). 본문은 싣지 않는다.
- `POST /sets/revert {"actor", "id"}`(write 범위): 주인 이름표는 아무 묶음이나, 봇은 제 묶음만(아니면 403 `not_owner`). 마지막에 쓴 뒤 7일이 지났으면 409 `set_too_old`, 이미 되돌렸으면 409 `set_reverted`. 묶음이 만든 항목은 그만둠으로, 고친 항목은 묶음이 바꾼 칸마다 묶음 앞의 값으로, 연결은 늦은 것부터 거꾸로(더한 것은 떼고 뗀 것은 다시 붙인다) 돌린다. 그 뒤 다른 쓰기가 같은 칸을 고쳤거나 묶음이 만든 항목에 손댔으면 그것은 두고 `kept`에 지금 값(`now`)과 묶음 앞의 값(`before`)을 남긴다(본문은 두 값을 싣지 않는다). 되돌리는 쓰기 자체는 묶음에 들지 않는다. 별 합치기 묶음은 그 뒤에 into를 또 합친 묶음이 남아 있으면 409 `merge_later`(늦은 것부터 되돌린다). 만든 묶음을 이미 되돌린 항목은 다른 묶음을 되돌려도 다시 살리지 않는다(사람이 그 별에 붙인 연결이 있으면 살린다). 답은 묶음 머리, 돌린 항목 수(`items`)와 연결 수(`links`), `kept`.

#### 별자리 stars

새 화면 별자리(`/about`)가 읽는 길이다. 별은 영역(`kind='project'`, `subkind='area'`), 산 별은 단계가 계획중·진행중인 것이다. 큰 별 아래 별은 `parent` 연결 한 단계다. 항목이 별에 드는 길은 넷이다: 그 영역에 사는 것(`project_id`), 영역 연결(`area`), 사는 프로젝트가 그 영역에 걸린 것, `with` 연결. 함수는 `core.star_map`, `core.star_page`, `core.star_rest`, `core.star_direct`, 나누기는 `core.star_split`, `core.star_skip`과 그 도움 함수, 고치기는 `core.star_fix`, `core.star_rename`, 합치기는 `core.star_merge`, `core.star_merge_plan`, `core.star_merged_into`와 합친 기록 표 `core.star_merges`(`core.star_*`, 함수 파일이라 배포에 `--migrate`가 든다). 쓰는 길은 나누기, 넘기기, 고치기(떼기, 옮기기), 이름 바꾸기, 합치기이고 주인만 한다(붙이기는 다음 판, 고정은 아래 설정으로).

- `GET /stars?day=YYYY-MM-DD`: 산 별 모두(이름 차례, `collate "C"`). 별마다 노트(`notes`, 아래 별에 없는 것만 `notes_own`), 열린 할 일(`tasks`), 다가올 일정(`events`), 작업일지(`logs`), 오늘 걸린 것(`today`), 기억(`memories`), 합(`total`), 마지막 때(`last_at`), 위 별(`parent_id`, 위 별이 살아 있을 때만). 큰 별의 수는 아래 별 것을 더한다. 그 밖에 별 없는 것의 수(`floating`: 원고 글·기억·하루 노트를 뺀 노트, 열린 할 일, 다가올 일정), 기억 수(`memories`), 고정한 별(`pins`, 설정 `star_pins` 가운데 살아 있는 맨 위 별만. 고정한 별을 다른 별에 합쳤으면 합친 별이 그 자리를 잇는다), 나누기 기준(`split_at`, 설정 `star_split_at`, 기본 100), 별마다 나누기를 권하는지(`split_due`). `day`가 없으면 오늘(`core.tz()`).
- `GET /star?id=|name=&own=1&cursor=&limit=&day=`: 별 하나(이름은 꼭 같은 제목, 영역이 아니면 404). 별(`star`, `live`), 보관한 이 별을 합쳐 넣은 산 별(`merged`: `id`, `name`, 그 위 별 이름 `parent`), 위 별(`parent`), 아래 별과 그 수(`children`), 수(`counts`), 열린 할 일(100개까지), 다가올 일정(50개까지), 노트 한 쪽(새것부터, 기본 50, 많아야 200, 다음 쪽 표지 `next`를 `cursor`로 다시 보낸다), 작업일지 10개, 그 별(과 아래 별)에 영역 연결을 더한 봇 묶음 10개(`sets`, 묶음 머리와 이 별에 더한 수 `added`)다. 줄마다 아래 별 이름(`sub`), 노트는 그 연결을 누가 어느 묶음에서 붙였는지(`linked: {"actor", "set_id"}`)가 붙는다. `own=1`이면 아래 별에 든 것을 뺀다. `split`은 나누기 형편이다: 맨 위 별인지(`top`), 아래 별 밖 노트 수(`own`), 기준(`at`), 넘긴 때의 수(`skip`), 권하는지(`due`: 맨 위 별이고 `own - skip`이 기준을 넘음). 맨 위 별이면 아래 별 밖 노트의 틀, 태그 묶음(`groups`, 큰 것부터 `{by, value, count, name?, titles}`. `name`은 그 이름의 아래 별이 이미 있을 때), 권할 묶음(`best`), 열린 나누기 제안(`proposal`, 제안 머리와 고를 노트 수 `count`, 나중에로 빠졌는지 `later`)이 붙는다.
- `GET /star?what=floating|memory`: 별 없는 것(노트·열린 할 일·다가올 일정) 또는 기억 한 쪽(확인했는지 `confirmed`, 붙은 별 이름 `stars`). 쪽은 위와 같다.
- `POST /prefs {"actor": <주인>, "name": "star_pins", "value": [<영역 번호>, ...]}`: 지도에 먼저 놓을 큰 별(8개까지, 주인만). 차례가 지도 차례이고, 산 맨 위 별이 아닌 번호는 지도에서 빠진다.
- `POST /prefs {"actor": <주인>, "name": "star_split_at", "value": <1~10000>}`: 나누기를 권하는 기준(아래 별 밖 노트 수, 기본 100). 이 수를 넘으면 권한다.
- `POST /stars/split {"actor": <주인>, "id", "name", "pick": {"ids"?, "types"?, "tags"?}}`: 맨 위 별 `id`의 아래 별 밖 노트 가운데 고른 것(번호, 틀 이름, 태그 이름. 셋 가운데 맞는 것 모두)을 아래 별 `name`에 붙인다. 그 이름의 아래 별이 있으면 거기에(보관한 것이면 다시 살린다), 없으면 새로 만든다. 큰 별 연결은 떼지 않는다. 그래서 봇 묶음이 붙인 큰 별 연결을 나중에 되돌려도 사람이 나눈 아래 별은 남는다. 나누기 하나가 묶음 하나(어디서 「별 나누기」)라 `POST /sets/revert`로 7일 안에 통째로 되돌린다: 붙인 연결을 떼고 새로 만든 아래 별은 보관한다. 답은 `{set, moved, made, star: {id, name}, parent: {id, name}}`. 주인이 아니면 403 `not_owner`, 맨 위 별이 아니면 409 `not_top_star`, 이름이 비었거나 100자를 넘거나 `/`가 있으면 400 `bad_star_name`, 다른 프로젝트나 사람이 쓰는 이름이면 409 `alias_taken`, 고른 노트가 없으면 409 `nothing_to_split`.
- `POST /stars/fix {"actor": <주인>, "items": [...], "from": [...], "to"?, "deep"?}`: 항목들(`items`, 200개까지)을 별들(`from`, 20개까지)에서 뗀다. 영역 연결(`area`)만 떼고 프로젝트로 붙은 것은 그대로다. `deep: true`면 `from`의 아래 별 연결도 함께 뗀다(별 판). `to`가 있으면 뗀 항목을 그 별에 붙인다(옮기기, 이미 붙었으면 그대로). 한 번이 묶음 하나(어디서 「별 고치기」, 까닭 `'A' 떼기: 노트 N개`나 `'A' 떼고 'B' 붙이기: 노트 N개`)라 `POST /sets/revert`로 되돌린다. 답은 `{set, items, removed, added, skipped: [{id, title, why}], from: [{id, name}], to}`(`why`는 `not_linked`, `already_there`). 주인이 아니면 403 `not_owner`, 별이나 항목이 없으면 404 `not_found`, 프로젝트를 고르거나 수가 넘으면 400 `invalid_change`, `to`가 `from`에 있으면 409 `same_star`, 보관한 별로 옮기면 409 `star_not_live`, 뗄 연결이 하나도 없으면 409 `nothing_to_fix`. 노션 동기화(`tools/notion-sync`)는 엔그램에서 뗀 영역 연결을 노션 영역 칸에 남아 있어도 다시 잇지 않는다(노션 칸은 고치지 않는다).
- `POST /stars/rename {"actor": <주인>, "id", "name"}`: 별 이름을 바꾼다(앞뒤 빈칸은 뗀다). 새 이름은 별칭으로 걸리고 옛 이름 별칭은 남아 옛 이름으로도 찾는다. 묶음 하나(어디서 「별 이름 바꾸기」)라 되돌리면 옛 이름으로 돌아간다. 답은 `{set, star: {id, name, old, parent}}`. 같은 이름이면 409 `same_name`, 글자 규칙에 어긋나면 400 `bad_star_name`, 다른 것이 쓰는 이름이면 409 `alias_taken`. 노션 동기화는 영역 제목을 어느 쪽으로도 맞추지 않아 노션 영역 페이지 이름은 그대로다.
- `GET /stars/merge?from=&into=&limit=&day=`: 별 `from`을 별 `into`에 합치면 무엇이 옮겨 가는지 본다(쓰지 않는다). 두 별(`from`, `into`: `id`, `name`, `live`, 위 별 `parent`, 고정했는지 `pinned`, 맨 위 별인지 `top`), 거절 까닭(`refuse`: `same_star`, `star_not_live`, `into_sub_star`, `no_shelf`, 합칠 수 있으면 null), 반대로 합칠 수 있는지(`reverse`), 고정한 자리(`pin`: `move` into가 그 자리를 잇는다, `same` into도 고정, `drop` into가 아래 별이라 풀린다), 수(`counts`: 옮길 항목 `items`, 노트 `notes`, 그 가운데 이미 into에도 붙은 것 `both`, 열린 할 일 `tasks`, 다가올 일정 `events`, 작업일지 `logs`, 프로젝트 `projects`, 아래 별 `subs`, 그 밖 `rest`), 옮길 노트 새것부터(`notes`, 기본 50, 많아야 200, `both` 표시)와 그 밖의 수(`more`), 따라갈 아래 별(`subs`: `id`, `name`, 그 별 노트 수 `notes`)이다. 별이 없으면 404.
- `POST /stars/merge {"actor": <주인>, "from", "into"}`: 별 `from`을 별 `into`에 합친다. from에 영역 연결로 붙은 것은 into로 옮기고(이미 into에도 붙은 것은 from 연결만 뗀다), 028 앞의 옛 항목(from에 사는 것)은 사는 곳을 두고 into 연결을 더한다(사는 곳을 바꾸면 노션 프로젝트 칸이 바뀐다). from 밑의 프로젝트와 살아 있는 아래 별은 into 밑으로 옮긴다(아래 별에 붙은 노트는 그 아래 별에 그대로). 보관한 아래 별, 출처·관련·언급 연결, 별칭은 그대로 둔다. from은 지우지 않고 보관하며 판(`GET /star`의 `merged`)이 into로 안내한다. 고정(`star_pins`)은 고치지 않고 지도가 합친 별로 따라간다. 한 번이 묶음 하나(어디서 「별 합치기」, 까닭 `'A' 합치기: 'B'에 노트 N개`)라 `POST /sets/revert`로 통째로 되돌린다(from이 살아나고 연결과 아래 별이 돌아온다). 답은 `{set, from, into: {id, name, parent}, counts, pin, moved, dropped, added, parents, skipped: [{id, title, why}]}`. 주인이 아니면 403 `not_owner`, 별이 없으면 404 `not_found`, 그 밖의 거절은 409(위의 `refuse`). 아래 별이 있는 별은 아래 별에 못 합친다(영역은 두 단계까지, 화면이 반대로 합치기를 권한다). 노션 동기화는 영역 페이지와 상태를 주고받지 않고, 엔그램에서 뗀 영역 연결은 다시 잇지 않아 보관한 별이 노션 쪽에서 살아나지 않는다.
- 고친 것과 봇 묶음 되돌리기: 봇 묶음(예: 별 붙이기 묶음)을 되돌릴 때 그 뒤 다른 쓰기가 바꾼 칸(이름 등)은 값으로 견줘 그대로 두고(`kept`, `changed_after`), 사람이 그 별로 옮겨 붙인 연결이 있으면 봇이 만든 별을 보관하지 않는다(`linked_after`). 사람이 뗀 봇 연결은 되살리지 않는다. 고치기를 되돌려 되붙는 봇 연결은 처음 붙인 봇 묶음에 다시 들어 그 봇 묶음 되돌리기로 함께 빠지고, 그 봇 묶음이 이미 되돌려졌으면 되붙이지 않는다(`kept`, `set_reverted`).
- `POST /stars/skip {"actor": <주인>, "id"}`: 나누기를 권하지 않게 넘긴다. 지금 수를 설정 `star_split_skip`에 남기고, 그 별의 열린 나누기 제안을 그대로 두기로 닫는다. 답은 `{star, skip, again, closed, split}`(`again`이 다시 권할 수).
- 나누기 제안: 봇은 `POST /proposals`에 `kind: "split"`, `item_id`(맨 위 별), `change: {"name", "ids"?, "types"?, "tags"?}`로 남긴다. 권할 때(`due`)만, 별마다 열린 것 하나만 된다(아니면 409 `split_not_due`, `split_open`). 받아들이면 그때 다시 골라 `core.star_split`을 부르고(판을 보지 않는다, 「고쳐서」는 `name`만), 그대로 두면 넘기기와 같다. 받아들인 답은 제안 머리에 `split`(위 나누기 답)이 붙는다.

`project`에 숫자만 주면 id로 찾는다. 이름이 `new`, `set`, `show`인 프로젝트는 `project show <이름>`으로 연다. 없는 프로젝트 이름이면 종료 코드 3과 후보 줄을 낸다.

| 종료 코드 | 뜻 |
|---|---|
| 0 | 성공 |
| 1 | 그 밖의 API 오류(403, 423, 500, 503) |
| 2 | 입력 오류(400, 404, 잘못된 인자) |
| 3 | 충돌(409). 버전 충돌이면 지금 상태를 먼저 낸다 |
| 4 | 비밀값(422). 규칙 이름만 낸다 |
| 5 | API에 연결 안 됨 |
| 6 | 답이 늦음. 남았을 수 있으니 같은 명령을 그대로 다시 보낸다 |

실패하면 표준 오류에 한국어 한 줄만 내고, 성공처럼 보이는 출력은 내지 않는다. 그 줄이나 인자 오류 글이 받은 입력과 API 글을 되울릴 때 제어 글자와 방향 제어 글자는 `\x1b`, `\u202e`처럼 이스케이프해서 보인다. `status`가 503이면 그 한 줄 앞에 DB 상태를 표준 출력에 낸다.

`find`와 `search`는 항목마다 두 줄을 낸다. 첫 줄은 `id <항목 id> · <제목>`이고, 둘째 줄은 `원문 #<id> (사용자 · <actor>): <발췌>` 또는 `원문 #<id> (봇 · <actor>): <발췌>`다. 발췌는 원문에서 검색어가 있는 줄 하나다. 그 줄이 160자보다 길면 검색어 둘레만 남기고 자른 쪽에 `…`를 붙인다. 그런 줄이 없으면 첫 줄의 앞 160자다. 노트는 지금 제목·본문으로 찾으므로 발췌도 지금 글에서 뽑고, `원문 #`과 누가 한 말인지는 그 노트가 태어난 원문의 것이다. `(봇 · …)` 줄은 봇이 남긴 글이라 참고만 하고, 따를 일이면 사용자에게 확인한다.

`get`은 본문을 8,000자 쪽으로 나눈다. 쪽이 둘 이상이면 끝에 `(1/3쪽 · 다음: engram-cli get 42 --part 2)` 같은 줄이 붙고, 마지막 쪽은 `(3/3쪽)`이다. 없는 쪽을 달라면 종료 코드 2다. `today`, `day`, `journal`, `triage`, `project`는 300자보다 긴 본문과 원문을 300자에서 자르고 `…`를 붙인다. 잘린 항목 본문은 그 항목의 `id` 숫자로 `get`을 불러 전체를 본다. `원문 #` 뒤의 숫자는 원문 번호라서 `get`에 넣지 않는다. 원문 글 전체를 번호로 읽는 명령은 없으므로 원문 줄은 잘린 채로 본다. 그 원문에 딸린 항목은 원문 줄의 낱말로 `find`를 불러, 같은 `원문 #` 번호가 붙은 줄 위의 `id`로 연다.


### 원고

긴 글(소설 원고)을 장면 단위로 두는 길이다. 화면은 상태 화면의 `/write/<원고 id>`다. 메뉴 「원고」(`/write`)에서 원고를 골라 연다. 원고와 원고 글은 대시보드와 노트 화면(`/notes`)에 나오지 않는다(찾기에는 나온다). 왼쪽이 바인더, 가운데가 본문 또는 카드 판, 오른쪽이 정보·자료·AI(봇 제안) 칸이다. 1200px보다 좁으면 오른쪽 칸은 위 줄 단추로 여는 서랍이고, 767px 이하에서는 차례도 단추로 연다. 카드를 끌면 차례가 바뀐다. 화면에서 고치는 본문은 노트와 같이 4만 자까지이고, 더 긴 글은 CLI로 고친다. 봇 제안은 제안 칸의 「비교」로 가운데에 펴서 지금 글과 나란히 보고, 바뀐 곳을 선택해 「반영」하거나 「거절」한다. 반영 전 글은 스냅샷으로 남고, 제안 뒤에 글이 바뀌었으면 넣지 않고 지금 글을 다시 보여 준다. 원고는 틀 「원고」의 프로젝트이고, 장·장면·인물·장소 시트는 틀 「원고 글」의 노트다. 역할은 `role` 칸(`scene`, `chapter`, `folder`, `character`, `place`, `episode`, `item`, `lore`)이다. 줄거리(`synopsis`), 라벨(`label`), 진행 상태(`scene_status`), 포함(`include`), 노트(`notes`), 목표(`target_words`), 시점(`pov`), 장소(`place`), 이야기 날짜(`story_date`)는 그 틀의 칸이라 `PUT /item`의 `props`로 고친다. 라벨과 진행 상태의 목록은 틀의 선택지다. 선택지는 `type put`으로 더할 수 있고 빼지는 못한다. 라벨은 바인더 점과 카드 왼쪽 띠의 색으로 보이는 표시이고, 누구 눈으로 쓴 장면인지는 따로 시점(`pov`)에 적는다. 기본 라벨 여섯(빨강 …)은 이름대로 칠하고, 그 밖의 라벨 색은 라벨 칸 정의의 `colors`(이름 → `#rrggbb`, 스크리브너 가져오기가 채운다)를 따른다. 원고 글은 날짜 화면의 그날 노트에 나오지 않는다.

틀 둘은 처음 한 번 `ms init --actor …`(`POST /ms/init`)으로 올린다. 이미 있는 틀은 건드리지 않아서 여러 번 불러도 된다. 올리기 전에는 `ms add`와 틀 「원고」 프로젝트 만들기가 400 `invalid_type`이다. 화면(`/write`)의 「원고 만들기」와 자료집 만들기는 틀이 없으면 먼저 `POST /ms/init`을 불러 CLI 없이 된다. 글이 없는 원고에는 「첫 장면 쓰기」 단추 하나가 있어 장 「1장」과 장면 「첫 장면」을 만들고 그 본문을 연다.

- 나무: 글은 연결 `in`으로 그릇(원고, 장) 하나에 든다. 그릇은 장 하나뿐이다. 폴더는 뺐고, 틀에 남은 옛 값 `folder`는 화면이 장으로 읽는다. 형제 차례는 그 연결의 `n`이다. `ms children <그릇 id>`가 차례대로 보여 주고, `ms add <그릇 id> --title … --said-by user|bot --actor …`가 맨 뒤에 새 글을 만들고, `ms move <id> --parent <그릇 id> [--before <형제 id>]`가 옮긴다. 옮길 때는 그 글의 연결 하나만 끊고 다시 잇는다. `ms renumber <그릇 id> [--order id,id,…]`는 1, 2, 3으로 다시 매긴다. 자기 아래로 옮기면 409 `link_cycle`이다. 여러 글은 `ms move --ids id,id,… --parent <그릇 id> [--before <형제 id>]`(`POST /ms/move`의 `ids`, 1~200개, `id`와 같이 주면 400)로 한 번에 옮긴다. 준 차례가 아니라 지금의 바인더 순서대로 `before` 앞(없으면 맨 뒤)에 들어가고, 하나라도 거절되면 아무것도 옮기지 않는다. 이미 그 그릇에 있는 글은 자리만 바뀐다. 그릇과 그 아래 글을 같이 주면 아래 글도 그릇 밖으로 나와 나란히 놓인다. 답은 `{"moved": [id, …]}`다.
- 원고 전체: `ms tree <원고 id>`(`GET /ms/tree?id=`)는 원고 아래 모든 글을 바인더 순서로 한 번에 준다. 답은 `{root: {id, title, version}, items}`이고 줄에는 `id`, `parent`, `depth`(원고 바로 아래가 1), `pos`(형제 사이 자리), `title`, `version`, `status`, `role`, `synopsis`, `scene_status`, `label`, `include`, `pov`, `place`, `episode_no`, `chars_sp`(공백 포함 글자 수), `target_chars`, `published_at`, `kids`(바로 아래 글 수), `counted`(글자 수에 드는가), `edited_at`(마지막으로 바뀐 시각), `cast`·`setting`(이은 시트 id 목록)이 있다. 본문은 없다. 발행 여부는 `published_at`이 있는지로 본다. 원고(틀 「원고」의 프로젝트)가 아니면 400 `not_manuscript`다. 부를 때마다 모든 글의 글자 수를 새로 센다. `ms books`(`GET /ms/books`)는 원고마다 한 줄로 `{id, name, notes, episodes, episodes_full, total_chars_sp, by_status, edited_at, edited}`를 최근에 고친 순서로 준다. 세는 글은 제외·취소하지 않은 글뿐이고(`ms words`와 같다), `by_status`는 진행 상태별 글 수(회차 `episode`와 장면 `scene`만 세고 장·폴더·인물·장소는 뺀다, 상태가 없는 글은 빈 이름), `episodes_full`은 공백 포함 글자 수가 목표에 닿은 회차 수, `edited`는 마지막으로 바뀐 글 `{id, title}`이다.
- 원고 안 찾기: `ms find <원고 id> <낱말> [--limit N]`(`GET /ms/find?id=&q=&limit=`, 기본 50, 많아야 200)은 그 원고의 원고 글만 찾는다. 답은 `{search, items}`이고 글마다 `{id, title, hits, text}`다. `text`는 지금 본문에서 낱말 둘레 300자, `hits`는 본문에 낱말이 나온 횟수(낱말이 여럿이면 합)다. 찾는 길은 봇 맥락의 `past` 구역과 같아서 한계도 같다. 모델 서버가 없거나 멈췄으면 `search`가 `keyword_only`이고, 모델이 가깝다고 본 글은 낱말이 없어도 `hits` 0으로 나온다. 또 전체에서 200건을 먼저 뽑은 뒤 원고의 글만 남기므로, 다른 노트에 같은 낱말이 아주 많으면 원고 안의 글을 놓칠 수 있다. 본문이 빈 글은 싣지 않는다. 빈 `q`는 400이다. 화면에서는 원고 「목록」 보기의 찾기 칸에서 Enter 나 「본문 검색」을 누른다(`/write/<원고>?view=list&q=…&body=1`). 표에 그 단어가 나온 글만 바인더 순서로 남고 켜 둔 칩이 그대로 걸린다(한 번에 50개까지). 칩 「인물」·「장소」는 그 시트가 연결된 글만 남긴다.
- 찾아 바꾸기(CLI): `ms replace <원고 id> <찾을 말> [--case]`는 미리 보기다(`GET /ms/find-exact`). 글마다 버전과 횟수, 앞의 세 곳을 보여 주고 끝 줄에 `--rows <글 id:버전,…>`를 찍는다. 같은 명령에 `--with <바꿀 말> --actor <이름표> --rows …`를 붙이면 그 글들만 바꾼다(`POST /ms/replace`). 셋 중 하나라도 빠지면 아무것도 보내지 않는다. 글마다 바꾸기 전 스냅샷이 남고, 미리 본 뒤 고쳐진 글은 건너뛴다. 끝 줄의 `ms replace-undo <원고 id> --actor … --rows <스냅샷 id:버전,…>`가 되돌린다. 화면과 달리 한 번에 고른 글만 바꾸므로 봇은 사람이 미리 보기를 보고 바꾸라고 한 뒤에만 `--rows`를 붙인다.
- 하루 쓴 양(CLI): `ms daily <원고 id> [--days N]`(`GET /ms/daily`)이 오늘 쓴 양과 하루 목표, 쓴 날마다의 값, 오늘 바뀐 글을 낸다. id가 없으면 원고마다 한 줄이다. 목표는 원고의 `daily_target` 칸이고 화면의 원고 정보에서 정한다.
- 공용 자료집: 인물·장소·아이템·설정 시트(`role`이 `character`·`place`·`item`·`lore`인 원고 글)를 원고 밖 「자료집」(틀 「자료집」의 프로젝트)에 한 장씩 두고 여러 원고가 같이 쓴다. 자료집은 `project new <이름> --kind project --type 자료집`으로 만들고, 시트는 `ms add <자료집 id> --role character …`로 넣고, 원고에는 `link add <원고 id> <자료집 id> --kind bookmark`로 잇는다. 원고 하나가 자료집 여럿을, 자료집 하나를 원고 여럿이 이을 수 있다. 글에서 시트로는 인물 `cast`, 장소 `setting`, 아이템·설정 `bookmark`로 잇는다. 틀 「자료집」은 `ms init`이 올리고(없는 틀만 만든다), 이미 있는 틀 「원고 글」의 역할에 `item`·`lore`를 더하는 것은 `type put`이다. `ms library <원고 id|글 id>`(`GET /ms/library?id=`)는 `{id, book, libraries, local}`을 준다. `libraries`는 원고가 이은 자료집마다 `{id, title, version, link, books, sheets}`이고 `books`는 같은 자료집을 잇는 다른 원고, `sheets`의 줄은 `{id, title, version, role, summary(본문 첫 줄 120자), chars, linked}`다. 글 id로 읽으면 그 글에서 건 연결이 `linked`(`{link, kind}`)에 든다. `local`은 원고 안에 남아 있는 시트다. 취소한 시트는 나오지 않는다. 시트는 어디에 놓여도 글자 수에 들지 않는다(「제외」 표시가 없어도). 자료집은 `ms books`에 나오지 않고 `ms tree <자료집 id>`로 읽을 수 있다. `ms shelve <원고 id> <자료집 id>`(`POST /ms/shelve`, `{book, library, apply}`)는 원고 안의 시트를 자료집 맨 뒤로 옮기고 원고에 자료집을 잇는다. `--apply`가 없으면 옮길 시트와 지금 그릇만 보여 주고 쓰지 않는다. 그 출력이 되돌릴 때 쓸 기록이다(되돌리기는 `ms move <시트 id> --parent <원래 그릇>`). 글에서 건 연결은 그대로 남는다. 원고마다 다른 내용은 공용 시트가 아니라 그 원고의 `notes`에 적는다(맥락의 `book` 구역으로 실린다).
- 읽기: `ms scene <id>`는 장면 하나와 봇이 쓸 문맥을 한 번에 준다. 본문, 칸, 태그, 글자 수와 목표, 그릇 안 자리, 바인더 순서로 앞뒤 글의 줄거리, `cast`·`setting`으로 이은 인물·장소 시트의 본문, `bookmark`로 이은 참조다. 인물·장소·참조는 `link add <장면 id> <대상 id> --kind cast|setting|bookmark`로 잇는다. `ms words <id>`는 그 글과 아래 전체의 글자 수다. `include`가 `제외`인 글과 취소한 글, 그 아래는 세지 않는다. 서버가 공백 포함 글자 수(`chars_sp`)를 주면 `ms words`가 「공백 포함 N자」를 덧붙인다.
- 봇 맥락: `ms context <id> [--job draft|polish|check|digest] [--budget N]`(`GET /ms/context?id=&job=&budget=`)은 봇이 일 하나에 읽을 글을 정해진 순서와 글자 예산 안에서 한 번에 준다. 봇은 글을 고치기 전에 이것을 읽는다. 답은 `{id, version, job, budget, chars, search, sections}`이고 구역(`sections`)은 `{key, title, chars, cut, items}`, 글(`items`)은 `{id, version, title, text}`다. 구역은 이 순서다. 바뀌지 않는 것이 앞이고 이번 글이 맨 뒤다.
  - `book`: 원고의 `notes`(문체·시점·금칙).
  - `arcs`: 이 글이 든 그릇들(`above`가 참)과 그보다 앞에 놓인 그릇의 줄거리. 세지 않는 그릇은 뺀다.
  - `sheets`: 이 글에 `cast`·`setting`·`bookmark`로 이은 글의 본문(`link`가 이은 종류). 원고 밖의 노트도 `bookmark`로 이으면 들어온다. 위 그릇(장)에 이은 글(`via`가 `above`)과 원고에 이은 글(`via`가 `book`)도 본문 전체로 들어온다. 그 뒤에 원고가 이은 자료집의 나머지 시트가 제목과 첫 줄 120자만(`link`가 `library`, 많아야 100개) 붙는다. 같은 글은 앞쪽 하나로만 싣는다. `digest`는 자료집의 나머지를 받지 않는다.
  - `state`, `threads`: 회차 기록과 복선의 자리다. 지금은 늘 비어 있다.
  - `recent`: `ms scene`의 앞 글과 같은 규칙(바인더 순서에서 같은 역할, 세는 글)으로 앞 글 셋의 줄거리. 바로 앞 글은 본문 끝 1,500자가 `tail`에 온다.
  - `past`: 이 글의 줄거리(없으면 제목)로 `find`와 같은 길(낱말 후보와 벡터 후보를 리랭커로 줄 세움)을 돌려, 같은 원고의 원고 글 중 다른 구역에 없는 글을 다섯 개까지 싣는다. 글마다 지금 본문에서 낱말 둘레 600자다. 모델 서버가 없거나 멈췄으면 낱말 후보만 쓰고 `search`가 `keyword_only`다(다 됐으면 `ranked`, 원고에 들지 않은 글이면 `none`). 찾기는 글의 지금 제목·본문에서 하므로 원문을 남기지 않고 바뀐 본문(제안 수락, 스냅샷 되돌리기)도 잡힌다.
  - `now`: 이 글의 본문(`text`)과 `synopsis`, `notes`, `target_chars`, `target_words`.

  일마다 받는 구역과 기본 예산이 다르다. `draft`(기본)는 여덟 구역 전부에 24,000자, `polish`는 `book`·`now`에 8,000자, `check`는 `book`·`sheets`·`state`·`threads`·`past`·`now`에 30,000자, `digest`는 `sheets`(제목만)·`state`·`threads`·`now`에 12,000자다. 기본 예산은 실제 원고로 재 보지 않은 값이라 `--budget`(1,000~200,000)으로 바꿔 가며 맞춘다. 글자 수는 제목과 글을 합쳐 센다. 예산을 넘으면 `sheets`를 첫 문단(500자까지)으로, 그래도 넘으면 `arcs`를 이 글이 든 그릇의 줄거리 300자로, 그래도 넘으면 `recent`의 본문 꼬리를 줄이고, 줄인 구역은 `cut`이 참이다. `past`가 든 일은 예산의 1/4(많아야 3,000자)을 `past` 몫으로 남기고 줄이며, 남은 예산에 못 들어간 대목이 있으면 `past`의 `cut`이 참이다. `book`과 `now`는 자르지 않아서 `chars`가 `budget`보다 클 수 있다. 사람이 읽는 출력은 구역 제목과 글이고, 맨 끝에 구역별 글자 수와 줄인 구역을 적는다. 원고 글이 아니면 400 `not_manuscript`, 모르는 일이나 범위 밖 예산이면 400이다. `ms scene`은 그대로다(화면이 쓴다).
- 스냅샷: `ms snap <id>`가 지금 제목과 본문을 남긴다. `ms snaps`, `ms snapshot`, `ms diff <스냅샷 id> [--with <스냅샷 id>]`로 보고 견준다. `ms restore <스냅샷 id> --version <지금 버전>`은 되돌리기 전 글을 먼저 스냅샷으로 남기고 되돌린다.
- 제안: 봇은 장면 본문과 줄거리를 `set`으로 바로 바꾸지 않고 `ms propose <id> --version <읽은 버전> --text …`(줄거리는 `--field synopsis`)로 제안을 남긴다. 제안은 본문을 바꾸지 않는다. `ms proposal <제안 id>`가 바뀐 줄을 조각으로 보여 주고, `ms accept <제안 id> [--pieces 1,3]`이 고른 조각만 넣는다. 넣기 전에 스냅샷을 먼저 남기고, 글이 그사이 바뀌었으면 409 `version_conflict`로 아무것도 넣지 않는다. `POST /ms/proposal/accept`에 넣는 쪽이 본 버전을 `expected_version`으로 같이 보내면(화면이 그렇게 한다) 제안이 읽은 버전과 다를 때도 같은 409다. `ms reject <제안 id>`는 본문을 두고 제안만 닫는다. 수락은 사람이 넣으라고 한 제안에만 쓴다.
- 지적: 일관성 검사(시트와 어긋난 문장 찾기)는 본문을 고친 제안 대신 지적을 올린다. `ms flag <id> --version <읽은 버전> --items '[{"kind": "setting", "quote": "문제 문장", "against": <어긋난 글 id>, "note": "까닭"}]'`(파일은 `--file`)이고 본문은 바뀌지 않는다. 종류는 `setting`(설정 충돌), `time`(시간 어긋남), `voice`(말투), `thread`(미회수 복선)다. 문장은 지금 본문에 글자 그대로 있어야 하고(없으면 400), 같은 종류·같은 문장의 열린 지적은 다시 만들지 않는다. `ms findings <id> [--status open|fixed|skipped]`가 목록이다. 「고침」「넘김」은 사람이 화면에서 누르는 표시이고 본문은 사람이 직접 고친다. 문장이 고쳐져 본문에서 사라지면 지적은 남고 「본문에 없음」으로 보인다.

- 파일로 받기: 상태 화면의 `GET /write/<원고 id>/export?format=txt|docx|hwpx|pdf|epub`가 원고를 파일 하나로 묶어 내려 준다(읽기뿐이다). 원고 화면에서는 차례 맨 아래 「더보기」의 「파일로 받기」에 형식 다섯이 있고, 글을 골랐으면 「이 글만」 줄이 하나 더 있다. `at=<글 id>`를 주면 그 글과 그 아래만 묶는다(회차 하나, 장 하나). 넣는 글은 글자 수 세기와 같다. 「제외」한 글과 취소한 글, 그 아래는 빼고(`ms tree`의 `counted`), 인물·장소·소품·설정 시트와 컬렉션(`role`이 `character`·`place`·`item`·`lore`·`collection`)과 그 아래도 뺀다. 장·폴더·회차는 제목 줄이 되고(회차는 「3화 제목」) 장면은 본문만 이어지며 장면 사이는 한 줄을 비운다. 원고 전체를 받으면 맨 앞에 원고 이름이 나가고 가장 얕은 제목(장이나 회차)마다 새 쪽에서 시작한다. 본문에서 옮기는 서식은 굵게, 기울임, 제목 줄(`#`), 장면 나눔 줄(`---`, `***` → 가운데 `* * *`)와 각주뿐이고 나머지 마크다운 표시는 글자 그대로 나간다. 빈 줄이 아닌 줄 하나가 문단 하나다. 각주는 본문의 `[^1]`이 자리이고 같은 글 안의 `[^1]: 글` 한 줄이 풀이다(이름은 숫자가 아니어도 된다). `docx`와 `hwpx`에서는 쪽 아래 각주가 되고, `epub`에서는 번호를 누르면 뜨는 각주(글은 그 장 끝)가 되며, `pdf`에서는 본문에 작은 윗번호를 두고 글은 장 끝(다음 가장 얕은 제목 앞)에 미주로 모은다. 번호는 나온 차례대로 책 전체에 이어 매긴다. `txt`는 각주 표시를 원문 그대로 둔다. 풀이가 없는 자리와 부르는 곳이 없는 풀이는 어느 형식에서나 글자 그대로 나간다. `txt`는 UTF-8(BOM 있음)이고 본문의 빈 줄을 그대로 둔다. `docx`(워드)와 `hwpx`(한글)는 글꼴을 넣지 않고 이름만 적는다(「바탕」, 「함초롬바탕」). 한글의 옛 `.hwp`는 만들지 않는다. `pdf`는 A4 이고 나눔명조(OFL 1.1, `crates/engram-compile/fonts/`)에서 쓰인 글자만 잘라 넣어 글꼴이 없는 기기에서도 한글이 보인다. 글꼴에 없는 글자(그림 글자 등)는 빈 네모로 나오고, 기울임은 글자를 기울여 그린다. `epub`은 EPUB 3 이고 원고 이름이 맨 앞 제목 쪽이 되며 가장 얕은 제목마다 파일 하나, 제목 줄이 차례(nav)가 된다. 글꼴과 표지 그림은 넣지 않는다. 제목 줄은 워드의 탐색 창과 PDF 책갈피에 잡힌다. 파일 이름은 `<원고 이름>.<형식>`이고 글 하나를 받으면 `<원고 이름> - <글 제목>.<형식>`이다. 묶을 글이 없거나 없는 글이면 404, 형식이 없거나 모르는 값이면 400, API 가 답하지 못하면 502 다. 묶는 일은 라이브러리 `crates/engram-compile`이 한다.
- 스크리브너: 닫힌 `.scriv` 패키지를 한 방향으로 가져오고, 공식 앱에서 컴파일할 수 있게 내보낸다. 일은 모듈 `modules/scriv`의 실행 파일 `engram-scriv`가 하고 `engram-cli ms import|export`는 옆에 놓인 그 파일을 부른다(없으면 종료 2). `ms import <패키지>`는 미리 보기다. 만들 글, 틀에 더할 선택지와 칸, 넣지 않는 것, 빠지는 서식을 보여 주고 아무것도 만들지 않는다. `--apply --actor <이름표>`를 붙이면 만든다. 패키지에 잠금 파일(`Files/user.lock` 등)이 있으면 스크리브너에서 열려 있는 것으로 보고 미리 보기도 적용도 거절한다(종료 2). 바인더 나무와 제목, 본문(RTF를 마크다운으로, 굵게와 기울임만 남는다), 줄거리, 노트, 라벨과 색(틀 선택지와 `label` 칸의 `colors`), 상태(`scene_status`), 키워드(태그), 사용자 메타데이터(시점·장소·날짜는 `pov`·`place`·`story_date`, 나머지는 같은 이름의 글 칸), 컴파일 포함(`include`), 단어 수 목표, 인물·장소 폴더의 글(`role`이 `character`·`place`, 폴더 이름이 다르면 `--characters`·`--places`), 손으로 모은 컬렉션(`role`이 `collection`인 글과 `bookmark` 연결), 자유 배치 자리(`GET|POST /ms/spots`, 화면은 아직 없다)를 넣는다. 휴지통, 글이 아닌 자료, 스크리브너 스냅샷, 저장된 검색, 글자 수 목표는 넣지 않고 미리 보기에 적는다. 비밀값으로 보이는 본문이나 칸은 미리 보기가 어느 글인지 알리고, 적용은 그 칸만 비운 채 나머지를 넣는다. 이 검사는 아무것도 쓰지 않는 `POST /ms/check`에 글을 보내 쓰기 문을 그대로 거치게 하는 것이라, 걸린 글은 다른 거절처럼 거절 기록(`rejects`)에 남는다. 같은 패키지를 같은 이름표로 다시 적용하면 이미 만든 글은 다시 만들지 않는다. `ms export <원고 id> --out <이름>.zip`은 포함된 글만 바인더 차례로 든 RTF 파일 나무를 zip 하나로 낸다(공식 앱에서 풀어서 File ▸ Import ▸ Files…). `--format scriv --out <이름>.scriv`는 줄거리·노트·라벨·상태·키워드·목표까지 실은 닫힌 패키지를 새로 만든다. 공식 맥 앱에서 바로 연다. 열리지 않으면 `--format rtf`로 내보낸다. 어느 쪽이든 있는 파일이나 열려 있는 패키지 위에는 쓰지 않는다.

이름표는 인증이 아니라서 API가 봇의 `set`을 막지는 않는다. 스냅샷과 제안은 스키마 `manuscript`에 있고 같은 데이터베이스라 덤프에 들어간다. 항목을 완전히 지우면 그 스냅샷과 제안도 지워진다.

### 그날 틀 노트

노트 틀을 고칠 때는 값이 끊기는 변경을 거절한다(400 `invalid_type`, 어느 칸인지 `key`). 칸을 빼기, 내부 이름 바꾸기, 형식이나 `ref_kind` 바꾸기, 선택지 줄이기가 그렇다. 칸 추가, `label` 고치기, 선택지 추가, `"hidden": true`로 숨기기와 다시 보이기는 바로 된다. 숨긴 칸은 화면과 `fields`에서 빠지지만 값은 남고 쓰기도 받는다. 꼭 있어야 하는 칸은 숨길 수 없다. 프로젝트 틀과 루틴에는 이 규칙이 아니라 각자의 검사가 있다.


그날 틀 노트는 틀과 날마다 하나인 노트다. 틀은 `kind`가 `note`인 `core.types` 행이고, 그 `props`의 칸이 노트의 칸이다. `POST /daily`는 그날 노트를 찾아 칸을 채우고, 없으면 만든다. 받는 칸은 `actor`, `type`, `set`(칸 1~20개, 값은 200자까지의 글), `source_key`, `text`와 있으면 `day`, `only_empty`다. 만들면 201, 아니면 200이고 답은 `{"item", "created", "noop", "replayed", "was", "kept", "fields"}`다. `replayed`는 같은 출처 키를 다시 보내 이번에는 아무것도 쓰지 않고 처음 결과를 돌려줬는지다. 틀이 없거나 `note`가 아니면 400 `invalid_type`, 틀에 없는 칸은 400 `invalid_props`다. 값의 줄바꿈과 탭 같은 공백 덩어리는 빈칸 하나로 접는다. 본문 한 줄이 칸 하나라서다. 제어 글자와 보이지 않는 서식 글자(방향 제어 글자 등)는 그 칸 이름을 단 400 `bad_request`다. 칸 이름에 그런 글자가 있으면 이름을 달지 않은 400이다. 이모지를 잇는 ZWJ와 ZWNJ는 받는다. 그러나 글자, 숫자, 부호, 기호가 하나도 없는 값은 보이는 글자가 없어서 빈 값이다. ZWJ, ZWNJ, 빈칸, 한글 채움 글자(U+3164 등), 빈 점자(U+2800)뿐인 값이 그렇다. 루틴 이름과 화면 고치기의 제목도 같은 규칙(`visible`)을 쓴다. 코드는 API(`crates/engram-api/src/routine.rs`)와 화면(`crates/engram-statuspage/src/v.rs`)에 하나씩 있다.

노트를 만든 원문의 출처 키 `daily:<YYYY-MM-DD>:<틀>`이 그 노트의 정체다. 제목은 `<틀> <YYYY-MM-DD>`, 태그는 `[<틀>]`, `day`는 그날이다. 본문은 틀의 칸 차례로 값이 있는 칸만 `- <칸>: <값>` 줄로 쓰고, 칸이 바뀔 때마다 다시 만든다. 그래서 본문은 손으로 고칠 곳이 아니다. 칸에 `label`이 있으면 본문, `fields`, CLI 글은 그것을 보인다. 보내는 키와 `props`의 키는 늘 칸 `name`이다.

합친 값이 지금 값과 같으면 아무것도 쓰지 않는다. 원문, 변경 기록, 버전이 모두 그대로다. 빈 값은 그 칸을 지운다. `only_empty`면 이미 값이 있는 칸은 두고 `kept`에 적는다. 취소한 그날 노트에 빈 아닌 값을 보내면 같은 쓰기 하나로 다시 살린다. 같은 값이어도 그렇다. 칸을 지우기만 하면 취소 그대로다. `only_empty`면 빈 칸을 실제로 채울 때만 살린다. 모든 칸을 지키거나 같은 값이면 아무것도 쓰지 않고 취소 그대로다. 원문의 `said_by`는 늘 `user`다. 찾기, 만들기, 채우기는 API 프로세스 안의 잠금 하나로 줄 세운다. 그래서 두 봇이 같은 때 다른 칸을 채워도 노트는 하나다. 잠금 밖의 쓰기(`PUT /item`)와 버전이 부딪히면 새 항목으로 다시 합쳐 다섯 번까지 다시 보낸다. 처음 보내기까지 여섯 번 모두 지면 409 `version_conflict`와 새 항목이다. 잠금은 API 프로세스마다 하나라서 모든 틀과 날의 채우기가 한 줄로 선다. 같은 DB에 쓰는 둘째 API를 띄우면 이름표가 다른 두 봇이 같은 날 노트를 둘 만들 수 있고, 이름표가 같으면 둘째가 409 `source_key_reused`다.

```bash
engram-cli daily 날씨 오전=맑음 --actor mybot --source-key mybot:dm:2001 --text '오전 맑음'
engram-cli daily 날씨 --day 2026-10-30
```

식단 넣기 `POST /meal {actor, slot, food, day?, source_key?, text?}`는 「식단」 틀의 그날 노트에서 끼니 칸(`slot`, 아침·점심·저녁·간식처럼 틀의 칸 이름) 하나에 먹은 것(`food`, 쉼표로 여럿)을 더한다. 이미 적힌 것은 지우지도 바꾸지도 않고 없는 것만 `, `로 잇는다. 같은 것만 보내면 아무것도 쓰지 않는다. 더한 칸이 200자를 넘으면 400이다. `source_key`를 빼면 새 키를 짓고, `text`를 빼면 「<끼니> <먹은 것>」이다. 범위는 `meal`(write가 품는다)이라 이 범위만 가진 토큰은 노트를 읽지 못하고, 답도 `{day, slot, added}`뿐이다. 바깥 문의 `meal_put`이 이 길을 쓴다.

`daily`는 `## <제목> · <칸> <값> · …` 한 줄을 낸다. 바뀐 칸은 `- <칸> 바꿈, 전 값 <옛 값>`, 지킨 칸은 `- <칸> 그대로 둠` 줄이 붙는다. 같은 값이면 첫 줄이 `## 이미 그대로예요`다. 틀과 칸은 `engram-cli type put`으로 올린다. 화면에서는 「노트」의 「양식 관리」(`/types`)에서 새 노트 틀을 만들고, 있는 노트 틀에 칸 더하기, 선택지 더하기, 보이는 이름 바꾸기를 한다(`POST /types/act`, 주인 기기만). 칸 지우기와 종류 바꾸기는 화면에 없다. 같은 화면의 「본문 양식」에 글을 적어 두면 그 틀로 본문 없이 만든 항목(틀 표의 「+ 새 항목」, `capture`의 `type`)에 채워진다(`POST /type/body`, CLI는 `type body`). 이미 있는 항목과 본문을 적어 보낸 항목은 그대로다. 프로젝트 틀에는 두지 못한다. 칸 종류는 글(text), 날짜(date), 숫자(number), 고르기(select), 여러 개 고르기(multiselect), 주소(url), 연결(ref), 체크(check)이고 체크 칸의 값은 참·거짓이다. 틀을 바꾸면 그 틀을 쓰는 항목을 모두 다시 검사해 하나라도 어긋나면 통째로 거절한다. 「루틴」과 「원고 글」 틀, 노트가 아닌 틀은 이 화면에서 고치지 않는다.

틀에는 늘 붙는 태그를 정해 둘 수 있다(`core.types.tags`, 마이그레이션 128). 그 틀로 글을 만들거나 글의 태그·틀을 고치면 빠진 태그를 DB가 채운다. 떼고 보내도 다시 붙고, 답의 `superseded`에 `tags`가 든다. 이미 있던 글은 그대로다. `GET /types`의 `tags`와 「양식 관리」 화면에 보이고, 화면이나 CLI로 바꾸는 길은 아직 없다.

노트 틀 「일기」는 `민감`이 늘 붙는다. 그래서 바깥 문(`remote` 읽기), 공유 링크, 리베레토, 「다시 보기」에 나오지 않는다. 맥 안에서 `read` 토큰을 쓰는 봇은 읽을 수 있다. 칸은 「기분」(고르기)과 「하이라이트」(글)이고 본문은 손으로 쓴다. 「새 노트」의 틀 칸에서 고르거나, 틀 표(`/types/items?type=일기`)의 「+ 새 항목」으로 만든다. `민감`이 늘 붙는 틀은 대시보드에 칸을 내지 않는다. 그 칸은 그날 틀 노트를 만들어 본문을 칸 값으로 다시 쓰기 때문이다.

### 루틴

루틴은 코어 틀 「루틴」(`kind` `note`)의 칸 하나다. 칸 정의는 `{"name": "r1", "label": "피아노", "format": "select", "options": ["했음"], "plan": [...]}`이다. `name`은 루틴의 key다. `add`가 지금 정의의 가장 큰 번호에 1을 더해 정하고, 바뀌지 않으며, 다시 쓰이지 않는다. key는 `r1`부터 `r999999999`까지다. `label`은 사람이 부르는 이름이고 이름을 바꾸면 이것만 바뀐다. 그래서 이름을 바꿔도 key와 지난 체크는 그대로다. label은 공백 덩어리(NBSP와 유니코드 공백 포함)를 한 칸으로 접고 앞뒤를 잘라 저장한다. 목록과 글에는 저장한 label 그대로 보인다. 살아 있거나 쉬는 루틴끼리는 label이 서로 다르다. 겹침과 이름으로 찾기는 `core.norm_name`과 같은 뜻(NFC, 소문자, 공백 접기)으로 비교한다. 그래서 `Yoga`와 `yoga`는 같은 이름이고, `yoga`를 `Yoga`로 바꾸기는 된다. 뺀 루틴의 label로 다시 더하면 새 key의 새 루틴이다.

`plan`은 날짜 붙은 일정 줄의 목록이다. 줄은 `{"from": "YYYY-MM-DD", "days": [1, 3]}`(ISO 요일, 월 1, 일 7, 일곱이면 매일)이나 `{"from", "state": "paused"}`(쉼), `{"from", "state": "ended"}`(뺌)다. 그날 적용 줄은 `from`이 그날 이하인 마지막 줄이다. 일정을 바꾸면 오늘부터 줄이 붙고, 오늘 이미 바꾼 줄이 있으면 그 줄을 마지막 뜻으로 고친다. 고친 줄이 어제까지의 줄과 같으면 오늘 줄을 지운다. 그래서 같은 날 바꿨다 되돌리면 `plan`과 `since`가 처음 그대로다. 지난날은 그때의 줄로 계산되므로 일정을 바꿔도 지난날의 표시는 바뀌지 않는다. 칸 상태는 다섯이다. `done`은 체크가 있는 날, `missed`는 할 날인데 체크 없이 지난날, `due`는 오늘부터의 할 날, `free`는 하는 루틴의 다른 요일, `none`은 쉼, 뺌, 첫 줄 앞의 날이다.

체크는 그날 「루틴」 노트(그날 틀 노트)의 `props`에서 그 key의 값 `했음`이다. `POST /daily`에 틀 `루틴`과 `{"r1": "했음"}`을 보내면 체크하고, 빈 값을 보내면 푼다. 지난날도 되고, 루틴을 시작하기 전의 날도 된다. 그래서 지난 체크를 가져올 수 있다. DB 오늘 뒤의 날은 체크도 풀기도 400 `bad_request`이고 아무것도 쓰지 않는다. 다른 값은 DB의 선택지 검사가 400 `invalid_props`로 막는다. 취소한 「루틴」 노트의 체크는 세지 않는다.

`POST /routine`은 정의 바꾸기 다섯이다. 받는 칸은 `actor`, `op`와 있으면 `name`(label), `key`, `days`, `new_name`, `expected_version`이다. `add`는 `name`과 `days`가 꼭 있다. 다른 op는 `key`나 `name` 중 하나로 루틴을 찾고, `name`으로는 뺀 루틴을 찾지 않는다. `set`은 `days`로 새 일정 줄을, `new_name`으로 새 label을 둔다. `pause`는 쉼 줄을, `resume`은 가장 최근 요일의 줄을, `remove`는 뺌 줄을 붙인다. `resume`의 가장 최근 요일은 「루틴」 판마다의 정의(`core.type_events`)에서 그 루틴이 마지막으로 하던 요일이다. 그래서 같은 날 `set` 다음 `pause`를 했어도 그 `set`의 요일로 돌아온다. 요일 줄이 한 번도 없는 루틴(`PUT /type`으로 쉼 줄만 올린 것)의 `resume`은 400 `invalid_type`과 `<이름> 루틴은 다시 할 요일이 없어요` 글이다. `set`으로 요일을 정하면 다시 한다. 칸은 지우지 않는다. 그래서 뺀 루틴의 지난 체크가 남고 key가 다시 나오지 않는다. 뺀 루틴은 `remove` 말고 다른 바꾸기를 받지 않는다. 이미 그 상태면 아무것도 쓰지 않고 `noop`이 참이다. 답은 `{"version", "routine": {"key", "label", "days", "state", "since"}, "noop"}`다. 없는 루틴은 400 `unknown_routine`, 살아 있거나 쉬는 다른 루틴과 겹친 label은 409 `routine_exists`다. `expected_version`이 낡으면 아무것도 쓰지 않고 409 `version_conflict`와 지금 `version`, `routines`를 준다. 정의 바꾸기는 API 프로세스 안의 잠금 하나로 줄 세운다. 그래서 같은 때 온 바꾸기도 모두 들어간다. 잠금 밖의 쓰기(`PUT /type`, 같은 DB의 둘째 API)와 부딪히면 판을 주지 않았을 때 다섯 번까지 다시 읽어 바꾼다.

`PUT /type`으로 「루틴」을 올려도 같은 검사를 지난다. key는 `r` 다음 0으로 시작하지 않는 1~9자리 숫자, label은 공백을 접은 NFC 글 1~40자이고 제어 글자가 없으며 그날 틀 노트 값과 같은 규칙으로 보이는 글자가 있다. 칸 키는 `name`, `label`, `format`, `options`, `plan` 다섯뿐이다. `format`은 `select`, `options`는 `["했음"]`이다. `plan`은 1~50줄이고 `from`이 줄마다 늦어진다. 지금 정의의 key를 빼거나 낡은 `expected_version`을 주면 거절한다. 새 루틴의 key는 지금 정의의 다음 key부터 빈틈 없이 이어야 한다. 뺀 루틴의 key도 센다. 틈이 있으면 그 key와 `새 루틴 key 는 r<n> 부터 빈틈 없이 이어야 해요` 글이다. 그래서 `add`가 받을 key가 늘 남는다. 지금 루틴의 `plan`은 한 줄도 바꾸거나 붙일 수 없다. 일정은 `POST /routine`으로만 바뀐다. 그래서 지난날의 표시가 바뀌지 않고 뺀 루틴이 되살아나지 않는다. 새 루틴은 지난날부터의 `plan`으로 올릴 수 있지만 DB 오늘 뒤의 줄은 둘 수 없다. label은 바꿀 수 있으나 지금 살아 있거나 쉬는 다른 루틴의 label로는 바꾸지 못한다. 다른 틀의 칸에 `plan`이 있어도 거절한다. 틀리면 400 `invalid_type`이고 칸 이름이 key 모양이면 `key`로 돌려준다.

```bash
engram-cli routine add 피아노 --days 월,수,금 --actor user
engram-cli routine check 피아노 --actor mybot --source-key mybot:dm:4001 --text '피아노 쳤어'
engram-cli routine list --all
```

`routine check`와 `uncheck`는 `GET /routines`의 정의에서 빼지 않은 루틴 가운데 이름이 같은(대소문자와 공백은 가리지 않는다) key를 찾고, 그다음 `POST /daily`로 그날 「루틴」 노트의 그 key를 `했음`이나 빈 값으로 둔다. 찾기와 쓰기 사이에 이름이 바뀌어도 key라서 같은 루틴에 들어간다. 없는 이름이면 `POST /daily`를 부르지 않고 `<이름>은 루틴에 없어요`(`unknown_routine`, 종료 코드 2)다. 정의 바꾸기(`set`, `pause`, `resume`, `remove`)도 없는 이름이면 같은 글이다. 체크 글은 저장한 이름으로 `피아노 ✓ 10/30 금`이다. 이미 체크돼 있으면 `이미 체크돼 있어요 · 피아노 ✓ 10/30 금`, 풀면 `피아노 체크 풀림 10/30 금`, 이미 풀려 있으면 `이미 풀려 있어요 · 피아노 10/30 금`이다. 정의 바꾸기 글은 `## 루틴 v<판>` 다음 `- 요가 더함 월·수`, `- 피아노 화·목으로 바꿈, 10/30부터`, `- 산책 쉼`, `- 산책 다시 매일`, `- 줄넘기 뺌, 지난 체크는 남음`, `- 산책을 걷기로 바꿈` 같은 줄이고, 이미 그 상태면 `- 산책 이미 그대로예요`다. `list`는 `## 루틴 10/30 금` 다음 그날 칸이 `none`이 아닌 루틴마다 `- ✓ 피아노`(함), `- · 산책`(할 날, 아직), `- ○ 산책`(지난날 안 함), `- 쉬는 날 수채화` 줄을 낸다. `--all`은 뺀 루틴을 빼고 `- 피아노 월·수·금, 10/1부터 [r1]`, `- 줄넘기 쉼, 10/23부터 [r3]`처럼 줄 끝에 key를 단다.

봇은 체크와 정의 바꾸기를 서로 다른 명령으로 부른다. 루틴 이름과 했다는 말이면 `routine check`를 부르고 결과 줄로 답한다. 「루틴」이라는 말이 있을 때만 정의를 바꾸고, 저장 전에 한 줄로 확인받는다. 그 밖의 말은 짧게 묻고 아무것도 쓰지 않는다.

### 회계

관리용 회계(가계부 + 사업 손익)다. 화면 이름은 「회계」. 세무 신고용 장부가 아니고, 신고는 세무사·홈택스에 맡긴다. 모듈 `ledger`, 스키마 `ledger`(마이그레이션 082~085)이고 화면은 상태 화면 `/ledger`다. 저장은 복식(거래 한 건 = 줄 여러 개, 차변 +·대변 −, 원 단위 정수), 입력은 가계부처럼 한다. 장부는 하나이고 줄마다 귀속 주체(`entity`: 가구·사업 등)를 단다.

- 범위: 읽기와 초안·영수증(`/ledger/draft`, `/ledger/draft/edit`, `/ledger/draft/discard`, `/ledger/receipt`)은 `ledger` 범위, 확정·검토 표시·잠금·계정·잔액 확인점·기초 잔액·받은 내역 정하기(확정·건너뛰기·자동 확정·결제수단·분류 짝·거래처 규칙)는 `ledger_owner` 범위, void·잠금 풀기·이관·다시 하기·자동 확정 취소·영수증 떼기·주체는 `owner` 범위이면서 `owner_actor` 이름표만 된다. `ledger_owner` 는 `ledger` 를 품고, 주인이 장부 관리를 맡긴 봇에게 준다(`--scope ledger_owner`). 그 봇이 한 일은 장부 기록에 봇 이름으로 남는다. 둘 다 토큰이 꼭 있어야 하고(강제를 꺼도 401), read·write 토큰으로는 읽지도 못한다. 봇에게는 `--scope read,work,ledger` 토큰을 준다. 받은 내역 넣기(`POST /ledger/inbox`)만 `ledger_inbox` 범위다. 이 범위만 가진 토큰은 장부를 읽지도, 초안을 만들지도 못한다. 받은 내역 보기는 `ledger_owner` 범위다. 명세서를 정리하는 봇에게는 `--scope ledger_inbox` 하나만 준다.
- 받은 내역: 봇이 명세서에서 뽑은 거래 줄을 `POST /ledger/inbox {items: [{date, time?, amount, counterparty?, instrument, ref?, kind?, category?, memo?, source?}]}`(1~200줄)로 넣는다. `amount`는 통장·카드에서 본 부호(나가면 −), `instrument`는 결제수단 이름(「현대카드(0000)」 같은 글)이다. 거래는 만들지 않고 `ledger.import_rows`에 둔다. 같은 줄은 한 번만 받는다: `ref`(승인번호 등)가 있으면 수단+`ref`, 없으면 수단·날짜·시각·거래처·금액과 그 묶음 안에서 같은 값의 순번이 열쇠다(같은 날 같은 커피 두 잔은 둘 다 받는다). 응답은 `{received, same}`뿐이다. 소유자는 `GET /ledger/inbox`로 아직 정하지 않은 줄을 보고(줄마다 결제수단 계정, 거래처 규칙의 분류 제안 `suggest`, 장부에 이미 있을 수 있는 확정 거래 `same`: 같은 계정·금액·날짜 ±1일, 계정에 잇지 않은 결제수단은 `unknown`), `POST /ledger/instrument {label, account}`로 결제수단을 통장·카드 계정에 한 번 잇는다. `POST /ledger/inbox/accept {rows: [{import_id, row_no}], category?, entity?, pattern?}`가 가계부식 거래를 만들어 바로 확정한다(`source: import`, 분류를 안 주면 규칙의 계정, 규칙도 없으면 `no_category`, `pattern`을 주면 규칙으로 남김). `POST /ledger/inbox/skip {rows, as: matched, txn}`은 장부에 이미 있는 거래에 잇고, `{rows, as: ignored, reason}`은 버린다. 바깥 이름표(`[mcp] actor`, 앱 이름표, 우편함 이름표)가 넣은 줄은 API가 `door` 표시를 달아(보낸 값은 무시) 한 번에 확정(`/ledger/inbox/auto`)에서 빼고, 목록의 `plan.wait`가 `door`, 넣은 이름표가 `by`다. 화면은 「앱이 넣은 내역」 묶음에 「앱 <이름표>」를 달아 보이고, 주인이 줄마다 확정한다. 표시는 같은 줄 열쇠에 들지 않는다.
- 확인 못 함: 거래 검토 표시 `unverified`. 이관 거래(`source: migrate`) 중 기억이 안 나 확인할 수 없는 것을 「확인함」과 섞지 않고 검토를 끝낸다. `POST /ledger/reclass {items, unverified: true}`(분류는 그대로) 또는 `POST /ledger/review {…, review: "unverified"}`. 이관 거래가 아니면 `not_migrated`.
- 초안: `POST /ledger/draft`. 가계부식 `{date, time?, account, category, amount, entity?, project_id?, memo?, counterparty?, source_key?}`의 `amount`는 통장·카드에서 본 부호다(나가면 −). `account`에 `amount`, `category`에 `−amount` 두 줄이 되고 주체·프로젝트는 `category` 줄에 붙는다. 복식 꼴은 `{date, lines: [{account, amount, entity?, project_id?, memo?}]}`. 같은 `source_key`면 새로 만들지 않고 그 거래를 `replayed: true`로 돌려준다. 초안은 지우지 않고 버린다(`discard`, 사유 필요, void로 남음).
- 확정: `POST /ledger/post {ids}`는 여러 초안을 한 번에 확정한다. 하나라도 줄 합이 0이 아니거나 초안이 아니면 하나도 확정하지 않는다. 확정 거래는 고치지 않고 `void`(사유)하거나 열린 달에 조정 거래(`source: adjust`, `adjusts`)를 둔다.
- 달 잠금: `GET /ledger/lock-check?month=YYYY-MM`이 막는 것(초안, 검토 필요 확정 거래, 잔액 확인점 불일치, 영수증 없는 사업 비용 거래)을 보여 주고, `POST /ledger/lock {month}`은 그것이 모두 0일 때만 잠그고 건수·회전액·체크섬을 남긴다. `POST /ledger/unlock {month, reason}`은 기록을 남긴다. `GET /ledger/periods`의 `intact`가 잠근 뒤 바뀌지 않았는지를 보여 준다.
- DB가 지키는 것: 확정 거래 줄 합 = 0(커밋 때), 확정·void 거래 고치기 거절(void·검토 표시만), 거래 지우기 거절, 잠긴 달의 거래 만들기·고치기 거절, 함수를 거치지 않은 SQL 쓰기 거절(`ungated_write`). 트리거는 함수 파일(`engram/functions/ledger/`)이 함수와 같이 다시 건다.
- 영수증: `POST /ledger/receipt {txn_id, file_id}` 또는 `{txn_id, name, mime, hex}`(파일째 올리기, 10MB). 파일은 `core.file_pins`에 `ledger`로 꽂혀 치우지 않고, `GET /file`에서도 `ledger` 범위를 요구한다. 상태 화면 `/file/<번호>`는 고칠 수 있는 기기(주인 기기)에서만 소유자 토큰(`token_dir/<owner_actor>`)으로 받아 영수증도 열린다.
- 읽기: `GET /ledger/txns?month=&state=&account=&waiting=1&limit=`, `/ledger/find?q=&from=&to=&account=&min=&max=&state=&limit=`(찾기: `q`는 거래처·메모·줄 메모·계정 이름에 든 말이고 숫자만이면 그 금액인 거래도, `min`·`max`는 줄 금액의 절댓값이며 부가세 줄은 빼고, 거름이 하나도 없으면 400, 답은 `{rows, more}`, 기본 200건·최대 1000건), `/ledger/txn?id=`(줄·영수증·바뀜 기록), `/ledger/accounts`, `/ledger/entities`, `/ledger/trial?from=&to=`(합계잔액시산표).
- 부가세: 계정에 `vat`를 단다(`POST /ledger/account {…, vat: "input"}`은 부가세대급금·자산, `"output"`은 부가세예수금·부채, 보관 안 한 계정 중 역할마다 하나). 가계부식 초안에 `vat`(세액, 양의 정수)를 주면 세 줄이 된다: 나가는 돈이면 대급금 `+vat`, 들어오는 돈이면 예수금 `−vat`, `category`는 그만큼 뺀 공급가액. 부가세 계정이 없으면 `no_vat_account`.
- 보고서(확정 거래만, 그때 계산): `GET /ledger/pnl?from=YYYY-MM&to=YYYY-MM&entity=`(월별 손익, 최대 24달, 계정별 달 금액 포함), `/ledger/pnl/by?by=project|counterparty&from=&to=&entity=`(프로젝트별·거래처별 손익, 묶을 것 없는 줄은 끝에 `key: null` 한 줄), `/ledger/vat?year=&entity=`(분기·과세기간별 매출세액·매입세액·공급가액, 참고용. 신고 뒤 납부·환급 정산 거래는 세지 않는다). 수익·비용 모두 + 로 보이고 순이익 = 수익 − 비용. 아직 확정 안 한 초안 수를 `drafts`로 함께 준다.
- 고치기: `POST /ledger/redo {id, expected_version, lines?|account·category·amount?, date?, memo?, counterparty?, reason?}`(owner)는 확정 거래를 고친 새 거래(`source: adjust`, `adjusts`)로 넣어 확정하고 원 거래를 void한다. 줄을 안 주면 원 줄 그대로다(이관 보류 정리, 분류 바꾸기).
- 기초 잔액: `POST /ledger/opening {account, as_of, balance}`(owner)는 통장·카드 계정의 그날 끝 실제 잔액을 확인점으로 남기고, 기록된 잔액과의 차이를 `EQ.OPENING`(기초 잔액, 없으면 만든다) 상대 거래로 그 계정 첫 거래 전날에 넣어 확정한다. 차이가 0이면 거래를 만들지 않는다. `GET /ledger/balances`는 통장·카드 계정(부가세 계정 빼고)마다 오늘 잔액과 마지막 확인점을 준다.
- 화면(`/ledger`, 주인 기기에서만): 내역(가계부식 적기, 지출·수입·이체, 부가세 10%, 거래의 줄·영수증 붙이기·취소), 검토(이관 보류·초안·검토 필요: 맞아요·고치기·확정·버리기), 받은 내역(봇이 넣은 줄을 반영하거나 넘기기, 결제수단 잇기), 통계(월별 손익·분류별·프로젝트별·부가세, 주체 필터), 마감(잠그기 전 막는 것, 잠금·풀기), 잔액(기초 잔액 맞추기), 계정, 찾기(`/ledger/find`, 내역 화면의 찾기 칸에서 들어감). 쓰기는 모두 `POST /ledger/act` 하나로 받아 칸을 거르고 소유자 이름표·소유자 토큰으로 API에 넘긴다. 소유자 토큰 파일이 없으면 회계 화면은 그 사정을 보여 준다. 보관 안 한 계정이 하나도 없으면 내역 화면은 입력 칸 대신 「시작 세트 만들기」 단추 하나를 보인다. 누르면 통장·현금·카드와 지출 분류 8개, 수입 분류 2개를 만들고(목록은 `edits::STARTER`), 개인/사업이 하나도 없으면 「개인」도 만든다. 개인/사업은 계정 화면의 「개인/사업 추가」에서 더한다(코드는 화면이 `home`·`biz`에 빈 번호를 붙여 짓는다). 확정한 내역이 없는 달은 마감 단추가 꺼진다.
- 정합성 검사: `GET /ledger/integrity`(`ledger.integrity()`)는 확정 거래 줄 합, 전체 합 0, 잠긴 달 체크섬, 영수증 핀을 다시 센다. 매일 `engram-restore-check`가 운영 DB와 복원한 DB 둘 다에서 부르고(장부 스키마가 없으면 `ledger: null`), 어긋나면 `RESTORE-ALERT`에 `key=ledger` 한 줄을 남겨 상태 화면 띠로 보인다.
- 옛 원장 이관(한 번만): 구글시트 「원장」·「계좌」 탭을 CSV로 받아 체크아웃에서 `target/release/engram-ledger-migrate --config … --ledger 원장.csv --accounts 계좌.csv --expect rows=…,sum=…,income=…,expense=…,offset=…,debt=… [--same 체크카드=통장] [--apply]`. `--expect`는 시트 월별요약 탭의 숫자(행 수, 금액 합, 수입, 총지출, 배우자 분담, 부채상환)다. 먼저 CSV에서 다시 세어 맞추고, `POST /ledger/migrate`(owner)가 DB에 넣고 확정한 뒤 장부 줄에서 다시 세어 하나라도 다르면 모두 되돌린다. `--apply`가 없으면 미리 보기(넣어 보고 세고 되돌림)다. 단식 줄은 두 줄 거래가 되고, 본인 계좌 사이 이체 짝은 거래 하나, 통장에 한 번 더 찍힌 중복 줄은 거래 없이 `ledger.legacy`·`ledger.import_rows`에만 남는다. 배우자 분담 입금은 `EXP.OFFSET.SPOUSE`, 흐름과 분류가 어긋난 줄은 시트 숫자 그대로 `*.MIGRATE.HOLD` 계정에 넣고 검토 필요로 둔다(고치는 것은 조정 거래로). 사업 후보·미분류는 주체 없이 검토 필요다. 기초 잔액과 달 잠금은 따로 한다.
- 따로 도는 회계 서버(registro)로 옮긴 뒤: 설정 `[registro]`(`url`, `token_file`, `page`)를 적고 API와 화면을 다시 띄우면 회계는 그쪽이 본체다. API의 장부 길은 받은 내역 넣기(`POST /ledger/inbox`)만 열려 있고, 누가 넣었는지(`actor`)와 바깥 문으로 왔는지(`door`)를 붙여 그쪽으로 넘긴다. 그래서 봇과 앱은 주소나 토큰을 바꾸지 않는다. 나머지 장부 길은 읽기도 `410 ledger_moved`다(멈춘 옛 장부를 지금 값으로 읽지 않게). 못 넘기면 `503 ledger_down`이고 옛 장부에 대신 넣지 않는다. 같은 줄을 다시 보내면 한 번만 들어간다. 옛 화면의 `/ledger`와 그 아래는 `page`의 같은 화면으로 보낸다. 이 DB의 `ledger` 스키마는 그대로 남고, 칸을 지우고 다시 띄우면 돌아온다.

### 공유 링크

노트 하나를 링크로 남에게 보여 준다(옵시디언 Share Note, 노션 공유 링크와 같은 쓰임). 링크를 연 사람은 그 노트의 사본 하나만 본다.

- 만들기·다시 내보내기·끊기·목록: `POST /share {item, days}`(days는 1·7·30, 0은 끝나지 않음, 없으면 7), `POST /share/refresh {id}`, `POST /share/revoke {id}`, `GET /shares?item=`. 넷 다 `owner` 범위이면서 `owner_actor` 이름표만 된다. 봇은 read·write 토큰이 있어도 못 한다. 만든 응답의 `path`(`/s/<토큰>`)가 링크다. DB에 토큰과 그 sha256이 함께 있어 목록의 `token`으로 다시 복사한다(098 전에 만든 링크는 `token`이 없다). 목록에는 열어 본 횟수 `views`(글을 내준 GET·HEAD 수. 메신저 미리보기도 센다. IP와 기기는 남기지 않는다)와, 사본을 뜬 뒤 노트가 바뀌었는지 `stale`도 있다.
- 사본: 만들 때의 제목·본문과 본문의 그림을 스키마 `share`에 복사한다. 원본을 고쳐도 링크의 글은 그대로다. 다시 내보내기(`/share/refresh`)를 하면 같은 링크의 사본이 지금 노트로 바뀌고 기간과 열어 본 횟수는 그대로다. 「민감」 태그가 붙은 노트는 링크 만들기와 다시 내보내기가 거절된다(`share_sensitive` 409). 이미 있던 링크는 끊기지 않고 마지막 사본이 남는다. 노트를 완전 삭제하면 공유도 지워진다. `[[링크]]`는 글자로, 첨부 파일과 이 서버 안 주소 링크는 글자만 보인다.
- 자동 반영: `POST /share/auto {id, on}`(`owner` 범위, `owner_actor` 이름표만)이 읽는 링크의 자동 반영을 켜고 끈다(기본 끔). 켠 링크는 노트가 저장될 때마다 링크의 글이 지금 노트로 바뀐다(봇이 고친 저장, 「표에 넣기」도). 기간과 열어 본 횟수는 그대로다. 켤 때 바로 한 번 반영한다. 노트에 「민감」 태그가 붙거나 노트를 휴지통에 넣으면 자동 반영이 꺼지고 링크에는 마지막 글이 남는다. 그런 노트에는 켤 수 없다(`share_sensitive` 409, 휴지통은 404). 그림이 50장을 넘는 등 반영이 실패하면 노트 저장은 되고 링크는 옛 글로 남는다(목록의 `auto`가 참인데 `stale`도 참). 받는 링크와 끝난 링크는 404다. 화면에서는 공유 칸 목록의 「자동 반영 켜기」·「자동 반영 끄기」다.
- 공개 쪽 `engram-share`: `share_url`(`http://127.0.0.1:8770`)에서 GET·HEAD와, 받는 링크의 `POST /s/<토큰>`만 받는다. 경로는 `/s/<토큰>`, `/s/<토큰>/img/<n>`, `/s/-/share.css`뿐이고 없거나 끝났거나 끊은 링크는 같은 404다. 응답마다 검색 제외(noindex), no-referrer, no-store, 스크립트 없는 CSP를 단다. DB에는 공개 전용 역할(`[share] user`)로 붙는다. 그 역할은 스키마 `share`의 `share.view`·`share.image`·`share.submit` 세 함수만 부를 수 있고, 표와 다른 스키마에는 닿지 못한다. 확장(vector, pgroonga) 함수가 있는 `public`도 못 쓴다.
- 받는 링크: 링크 종류가 `form`이면 `/s/<토큰>`이 글 대신 칸(스크립트 없는 HTML 폼)을 보이고, 「보내기」가 `POST /s/<토큰>`으로 한 줄을 넣는다. 본문은 16KB까지, `application/x-www-form-urlencoded`와 `application/json`만 받고, 다른 사이트에서 온 보내기는 403이다. 받으면 303으로 돌려보내 「보냈어요」만 보인다. JSON은 커넥터가 없는 봇이나 앱이 보내는 길로, 칸 이름을 키로 한 객체 하나(`{"이름": "홍길동", "인원": 2}`, 값은 글자·숫자·null)를 받아 `share.submit`이 칸 차례로 바꾼다. 없는 칸 이름이 있거나 배열이면 422다. 답은 `{"ok": true}`(200) 또는 `{"ok": false, "error": "closed"|"full"|"busy"|"bad"|"too_long"|"cross_site"|"not_found"|"down"}`이다. CORS 헤더는 달지 않는다. 받은 줄은 `share.rows`에 머물고 주인이 `share.accept`로 노트의 표에 넣는다. 한도는 칸 하나 500자(긴 글 2,000자), 링크 하나 200줄, 링크 하나 분당 10줄, 전체 분당 60줄이고 넘으면 429다. 마감했거나 다 받았으면 409다.
- 받는 링크의 주인 쪽(모두 `owner` 범위, `owner_actor` 이름표만): 만들기 `POST /share/form {item, days, fields}`(`fields`는 `[{name, format, options, required}]` 1~20칸, 응답은 `/share`와 같이 `path`가 링크이고 목록의 `token`으로 다시 복사한다. 다시 내보내기는 읽는 링크만 된다), 받은 줄 `GET /shares/rows?item=`(링크마다 칸 정의와 아직 안 넣은 줄), 표에 넣기 `POST /share/accept {link, version, rows}`(`rows`가 없으면 전부, `version`은 노트의 판 번호), 버리기 `POST /share/discard {link, rows}`, 마감 `POST /share/close {id}`. 표에 넣기는 넣을 줄에 비밀값 거르개를 먼저 돌린다. 걸린 줄은 함에 남고 응답의 `held`(`[{id, rule}]`)로 알린다. 화면에서는 노트의 「⋯」 → 「공유」에서 종류를 「받는 링크」로 골라 만들고, 받은 줄은 노트 본문 아래에 바로 보인다.
- 틀로 받는 링크: `POST /share/form {item, days, type}`처럼 `fields` 대신 틀 이름 `type`을 주면 질문이 그 틀의 칸이 된다(맨 앞은 「제목」, 다른 항목을 가리키는 칸과 숨긴 칸은 빠진다). 노트·할 일 틀만 되고, 못 쓰는 틀은 `share_type_unfit` 409다. 받은 줄은 `POST /share/accept {link, rows}`(이때 `version`은 없어도 된다)가 줄마다 그 틀의 항목으로 만들고 「바깥에서 받음」 태그를 붙인다. 틀의 칸에 맞지 않는 줄은 함에 남고 응답의 `failed`(줄 번호 목록)로 알린다. 화면에서는 받는 링크의 「받을 곳」을 틀로 고르고, 받은 줄 함의 「항목으로 넣기」를 누른다. 공개 함수는 늘지 않는다.
- 읽는 링크 끝의 의견 칸: `POST /share/comments {id}`(`owner` 범위)가 그 읽는 링크의 글 끝에 「의견」 긴 글 한 칸을 켠다. 보내기(`POST /s/<토큰>`), 한도, 받은 줄(`GET /shares/rows`), 표에 넣기, 버리기는 받는 링크와 같고, 끄기는 `POST /share/close {id}`다(글은 그대로 열려 있고 다시 켤 수 있다). 남이 보낸 의견은 링크에 보이지 않는다. 표에 넣은 의견은 노트 본문 끝의 「의견」 표가 되고, 다시 내보내면 링크의 글에도 나온다. 공개 함수가 늘지 않아 역할 스크립트는 다시 돌리지 않는다. 화면에서는 링크를 만들 때 「글 끝에 의견 칸 두기」를 고르거나 목록의 「의견 받기」·「의견 닫기」를 누른다.
- 공개 함수가 늘어난 배포(마이그레이션 097의 `share.submit`) 뒤에는 관리자 계정으로 아래 역할 스크립트를 한 번 다시 돌린다. 배포 스크립트는 이 파일을 돌리지 않는다. 안 돌리면 받는 링크가 줄을 못 받고, `engram-share`가 켜질 때 로그(`engram-share: 경고: … share.submit …`)로 알린다.
- 켜기(맥에서 한 번, 관리자 계정): 비밀번호 파일을 만들고 역할 스크립트를 돌린 뒤 `[share]`와 `share_url`을 설정에 적고 launchd에 올린다. 배포(`engram-deploy`)는 올린 맥에서만 바뀐 `engram-share`를 다시 띄운다.

```sh
(umask 077; openssl rand -hex 24 > ~/.secrets/postgres-engram_share.pw)
$PG/psql -X -v ON_ERROR_STOP=1 -d knowledge -v role=engram_share -v pw="$(cat ~/.secrets/postgres-engram_share.pw)" -f engram/share-role.sql
```

- 화면: 노트 한 건의 「⋯」 메뉴 「공유」가 제목 아래 공유 칸을 연다. 기간을 골라 「링크 만들기」를 누르면 링크를 보인다(복사 단추). 아래 목록의 줄마다 열어 본 횟수가 보이고, 「링크 복사」로 다시 복사하고, 「다시 내보내기」로 같은 링크의 글을 지금 노트로 바꾸고, 「공유 중지」를 두 번 눌러 끊는다. 화면 서버가 `POST /share/act`로 받아 소유자 토큰(`token_dir/<owner_actor>`)으로 API를 부르니 주인 기기에서만 된다. 링크 앞부분은 `share_public_url`(예: `https://<맥 이름>:8443`)이다. 이 값이 없으면 받은 사람이 열 수 없는 링크라 화면이 「링크 만들기」를 막고 그렇다고 알린다(`/share/act`도 `share_no_public` 409로 거절).
- 바깥에 열기: Tailscale Funnel로 `/s` 경로만 8443에 잇는다(오픈소스판 tailscaled 필요). 화면 서버(443)는 Funnel 요청을 받지 않는다. 링크 주소에는 이 맥의 tailnet 이름이 보인다.
- 함수 `share.view`·`share.image`의 인자나 반환형을 바꿔 다시 만들면 grant가 사라진다. 그때는 역할 스크립트를 다시 돌린다.
- 역할 스크립트는 이 DB에서 `public` 스키마를 앱 계정만 쓰게 하고, 앱 계정이 새로 만드는 함수를 아무나 부르지 못하게 한다. 그 전에 켠 곳은 스크립트를 한 번 다시 돌린다(비밀번호를 그대로 두려면 `-v pw=`). DB에 붙는 다른 역할을 만들면 `public`을 쓸 권한을 따로 준다.

### 원격 MCP

`engram-mcp-http`는 바깥에서 붙는 MCP 손님(claude.ai 맞춤 커넥터, 다른 에이전트 앱)이 Engram을 읽고, 켜 두면 작업판에 쓰는 문이다. 기본은 꺼져 있다. 설정에 `[mcp]` 칸이 없으면 시작하지 않는다.

- 127.0.0.1의 한 포트만 듣는다. HTTPS 입구(Tailscale Funnel, Cloudflare Tunnel, 리버스 프록시 등) 뒤에 둔다.
- 읽기 도구는 search, get, status, agenda(날짜 범위의 일정과 할 일), todos(안 끝난 할 일), brief(시작 안내 한 장) 여섯이다. `actor`와 `write_token_file`을 적으면 작업판 도구 여섯(`work_list` 목록, `work_add` 일 만들기, `work_claim`, `work_post`, `work_done`, `work_report`)이 더 열린다. `work_add`에 `for`(맡길 봇의 이름표)를 빼면 그 이름표 몫이 되어, 저장소 없는 일도 작업판 일로 남고 사람의 할 일 목록에 섞이지 않는다. `pr`과 `result`는 https 주소만 받는다. 쓰기 다섯은 `thread`(손님이 고르는 대화 값, 영문·숫자·`._-` 59자까지)를 받는다. 주면 자식의 작업판 세션이 `door-<thread>`가 되어, 같은 이름표를 쓰는 다른 대화와 잡기가 섞이지 않는다(잡은 세션만 그 일에 글을 남기고 끝낸다). 글(`text`)이 있으면 작업일지 끝 줄에 `스레드: <thread>`가 남는다. 이름표와 토큰은 그대로다. 빼면 세션이 비어 예전과 같다. `get`은 할 일의 작업 칸(저장소, 브랜치, PR, 결과, 증거, 막힌 까닭)을 적고, 할 일의 첫 쪽에 최근 작업일지 다섯 개(오래된 것 먼저, 모두 몇 개인지)를 붙인다. 작업일지도 항목과 같은 규칙으로 가리고, 찾기(`search`)에서 작업일지를 빼는 것은 그대로다. `work_list`와 `work_add`는 `repo`(owner/name)나 `project`(프로젝트 이름) 중 하나가 꼭 있고, 저장소 없는 일(마케팅, 매장 등)은 `project`만 준다. 이 문의 자식은 루트 폴더에서 돌아 서버 폴더의 git 저장소를 집지 않는다. 기억 제안, `capture`, `set`, 원고 도구는 이 문에 없다. `POST /mcp` 하나에 JSON-RPC 메시지 하나를 받는다(Streamable HTTP, SSE와 세션은 없다).
- 읽기 토큰은 `remote` 범위 하나다. `engram-token --config … --new <이름표> --scope remote --days 90 --out <파일>`로 만든다. `remote`는 다른 범위와 섞어 줄 수 없다.
- `remote` 범위는 API에서 `GET /find`, `/item`, `/health`, `/agenda`, `/todos`, `/brief`, `/work`만 된다. `민감` 태그가 붙은 글은 찾기에도 번호로 읽기에도 일정·할 일 목록에도 나오지 않는다. `민감` 프로젝트에 든 것, `민감` 영역(과 큰 영역이 `민감`인 작은 영역)에 붙은 것도 어디에도 나오지 않고, 그 영역 이름은 다른 항목의 이름표에도 없다. 일정·할 일 목록에는 제목·날짜·시각·상태·프로젝트 이름만 나간다(본문 없음). 작업판 목록(`/work`)에는 일의 번호·제목·상태·단계·담당·잡은 기한과 칸 셋(맡길 봇 `for`, PR 주소 `pr`, 막힌 종류 `kind`)만 나간다. 본문, 마지막 작업일지, 막힌 까닭, 가지, 세션, 선행 번호는 없다. 가린 일과 가린 선행은 300개로 자르기 전에 빠져 `외 N개`에도 세지 않는다. 가린 프로젝트는 없는 프로젝트와 같은 답이고(이름은 후보 없는 409, 번호는 404) 비슷한 이름 후보도 싣지 않는다. 민감 글과 같은 원문에서 나온 할 일도 찾기에서 빠진다. 휴지통의 노트·일정과 지운 번호는 없는 번호와 같은 답이다. 회계는 닿지 않는다. 다른 범위의 읽기는 바뀌지 않는다.
- 쓰기는 손님이 누구든 설정의 이름표(`actor`)와 그 이름표의 `work` 범위 토큰(`write_token_file`, `engram-token --new <이름표> --scope work`)으로만 한다. `remote`가 든 토큰은 API가 쓰기를 막으므로 읽기 토큰과 따로 만든다(같은 파일이면 시작하지 않는다). 작업판 일과 글은 `민감` 거르기가 없다(목록 읽기는 거른다). 작업판에 비밀값을 적지 않는다. PR 칸은 `https://` 주소만 받는다. 쓰기의 거절 답에서 프로젝트 후보(`candidates`)는 뺀다. API도 이 이름표(설정 `[mcp] actor`, 드라이브 우편함의 `[inbox] actor`)의 작업판 쓰기에서는 가린 프로젝트와 가린 일을 없는 것처럼 다룬다. 가린 프로젝트 이름과, 그 저장소의 프로젝트가 가려진 `repo`는 후보 없는 409 `unknown_project`다(비슷한 이름 후보에서도 빠진다). 가린 일을 선행(`after`)으로 주면 없는 번호와 같은 400 `invalid_link`, 가린 일을 잡기·글·끝내기·놓기 하면 없는 번호와 같은 404 `not_found`다. 그래서 일을 만들어 보거나 잡아 보는 것으로 가린 프로젝트나 일이 있는지 알 수 없다.
- 손님 확인은 둘 중 하나 이상이다.
  - 고정 토큰: 요청 머리 `Authorization: Bearer egt_…`. 그 원문의 sha256을 `token_sha256`에 적는다. 읽기는 그 토큰으로 한다.
  - 로그인(`[mcp.oauth]`): 맞춤 커넥터가 쓰는 OAuth(손님 등록 DCR이나 미리 등록, PKCE S256). 401에 보호 자원 정보 주소(`WWW-Authenticate`)를 붙이고, 손님 등록·토큰은 바깥 문에, 허락 화면은 따로 든 포트(`consent_url`)에만 있다. 그 포트는 `tailscale serve`로 tailnet 안에만 걸고 Funnel에는 걸지 않는다. 허락은 `tailscale serve`가 적은 기기 주소를 `tailscale whois`로 물어 `devices`(없으면 `[status] edit_devices`)의 기기일 때만 받는다. 허락 화면은 앱 이름과 그 앱의 이름표를 보이고, 허락·거절 뒤에는 303 대신 바로 넘어가는 작은 화면으로 돌려보낸다(폼 전송 뒤의 넘김은 CSP `form-action`이 모든 단계를 봐서, 돌아갈 곳이 다시 넘기는 앱에서 막힌다). 접근 토큰(`ema_…`)은 1시간이고 메모리에만, 갱신 토큰(`emr_…`)은 30일이고 쓸 때마다 바뀐다. 손님은 공개 손님(비밀 없음)이 기본이고, 등록 때 `client_secret_basic`·`client_secret_post`를 고르면 비밀(`ems_…`)을 한 번 준다. `state_file`에는 손님과 허락, 비밀의 sha256만 남는다(0600, 판 2. 옛 실행 파일은 판 2를 읽지 못하고 멈추니 되돌릴 때는 배포 전에 떠 둔 사본을 놓는다). 지우면 모든 허락이 풀리고 앱에서 다시 연결한다. Claude의 읽기는 `read_token_file`의 remote 토큰, 돌아갈 곳은 `[mcp.oauth] redirect_uris`(기본 claude.ai 하나)다.
- 앱(`[mcp.apps.<이름>]`): Claude 말고 다른 에이전트 앱이 붙는 칸이다. 이름은 영문 소문자·숫자·`-` 32자(`claude` 빼고). 앱마다 읽기 토큰(`read_token_file`, remote), 이름표와 쓰기 토큰(`actor`·`write_token_file`, 함께), 도구(`tools`, 줄이기만), 하루 한도(`per_day`, UTC 날이라 한국 시각 9시에 다시 센다)가 따로다. 토큰은 읽기·쓰기, 앱마다 다른 토큰이어야 시작한다(하나만 끊을 수 있게). 이름표는 `engram_actors`에 넣고, API가 바깥 이름표로 봐서(`[mcp] actor`와 같다, 꺼 둔 앱도) 가린 프로젝트와 일에 닿지 못한다.
  - OAuth로 붙는 앱은 `redirect_uris`에 그 앱이 돌아갈 곳을 글자 그대로 적는다(앞부분 맞추기·별표 없음, 앱끼리와 Claude의 것과 겹치지 않음). 손님 등록의 돌아갈 곳이 어느 앱의 목록 안인지가 그 손님의 앱을 정한다. 처음 보는 돌아갈 곳의 등록은 거절하고 로그에 `손님 등록 거절 돌아갈 곳 <수>개: <주소 …>` 한 줄을 남기니, 주인이 그 값을 보고 앱 칸에 적은 뒤 다시 띄우고 앱에서 다시 연결한다. 등록 한 번에 돌아갈 곳은 8개까지 받는다(제미나이는 구글 주소 여섯을 한꺼번에 보낸다). 허락 화면이 요청을 받지 않으면 로그에 `허락 화면 거절 칸 <칸 이름>`만 남긴다(값은 남기지 않는다). `state`는 4,096자까지 받는다(제미나이는 1,100자가 넘는다). 앱 설정 화면에 클라이언트 ID·비밀을 넣는 앱은 `client_id`와 `client_secret_sha256`(`engram-mcp-http --new-secret`이 값과 sha256을 찍는다)을 적는다. 갱신 토큰을 같은 값으로 돌려받기를 바라는 앱(제미나이 안내)은 `rotate_refresh = false`다. 그 앱은 훔친 갱신 토큰 찾기가 없다.
  - OAuth를 못 쓰는 앱(머리글 칸이나 셸만 있는 앱)은 고정 키 `Authorization: Bearer emk_…`로 붙는다. `engram-mcp-http --new-key`가 키와 `key_sha256` 줄을 찍는다. 설정에는 sha256만 적고 키는 앱의 비밀 칸에만 둔다. POST 한 번에 JSON-RPC 하나라 `initialize` 없이 `tools/call` 하나로 된다(셸의 `curl` 한 번).
  - 넣기만 하는 도구(`puts`): 쓰기 이름표가 있는 앱(과 `[mcp]`의 Claude)에 `puts = ["meal_put", "ledger_inbox_put"]`처럼 적은 것만 열린다. `tools`와 따로다(`tools`는 읽기와 작업판만 줄인다). `meal_put`은 그날 식단의 끼니 하나에 먹은 것을 더하고(그 이름표의 토큰에 `meal` 범위), `ledger_inbox_put`은 거래 한 줄을 회계 받은 내역에 넣는다(`ledger_inbox` 범위, 모듈 `ledger`로 빌드한 문만). 토큰은 작업판 토큰에 범위를 더해 만든다(`engram-token --new <이름표> --scope work,meal,ledger_inbox`). 둘 다 답은 건수뿐이라 앱은 식단도 장부도 읽지 못한다. 앱이 넣은 거래 줄은 자동 확정되지 않고 주인이 확인한 뒤 장부에 들어간다. 허락 화면에도 「넣기만」 줄이 보인다.
  - 앱 하나만 끊기: 그 칸에 `off = true`를 적거나 칸을 지우고 문을 다시 띄운다. 그 앱의 키는 401, OAuth 손님과 허락은 띄울 때 지운다(로그 `설정에 없는 앱의 손님 N, 허락 M 지움`). 토큰까지 끊으려면 그 앱의 토큰을 `engram-token --revoke <id>`.
- `allow_from`(CIDR 목록)을 적으면 바깥 문은 입구가 적은 `X-Forwarded-For` 한 값이 그 안일 때만 받는다(예: 앤트로픽이 나가는 주소 `160.79.104.0/21`). 입구가 손님 주소를 그 머리로 넘기는지 먼저 확인한다. 안 넘기면 모든 요청이 403이다. 모든 앱에 같이 걸리니, 다른 곳에서 나가는 앱을 붙이면 그 주소도 더하거나 적지 않는다.
- 틀린 토큰은 401이다(분당 30회를 넘으면 틀린 요청에만 429). 맞는 토큰은 앱마다 분당 60회(와 `per_day`), 자식은 모두 합쳐 동시 4개까지다. 손님 등록은 분당 10회. 로그 줄에는 앱 이름이 붙고, 검색어, 번호, 토큰, 키, 손님 주소는 적지 않는다. 허락과 거절은 앱과 기기 이름과 함께 한 줄 남는다.
- 켜기: 아래 칸을 설정에 적고 launchd 견본 `launchd/com.example.engram-mcp-http.plist`를 올린다. 끄기: 입구를 끊거나, 서비스를 내리거나(시스템 화면에서도 끈다), 읽기·쓰기 토큰을 `engram-token --revoke <id>`, 로그인 허락만 풀려면 서비스를 내리고 `state_file`을 지운다.

```toml
[mcp]
url = "http://127.0.0.1:8771"
host = "mcp.example.com"          # 바깥 이름. 요청의 Host 가 이것과 같아야 한다
token_sha256 = "<16진수 64자>"    # 고정 토큰을 쓸 때. printf %s "$TOKEN" | shasum -a 256
# read_token_file = "~/engram/tokens/mcp-read"     # 로그인 손님의 읽기(remote 범위)
# actor = "claude-cloud"                           # 쓰기 이름표. 둘 다 적어야 작업판 도구(목록 포함)가 열린다
# write_token_file = "~/engram/tokens/mcp-work"    # 그 이름표의 work 범위 토큰
# allow_from = ["160.79.104.0/21"]

# [mcp.oauth]
# public_url = "https://mcp.example.com"                           # 바깥 주소. 커넥터에는 이 뒤에 /mcp 를 붙여 넣는다
# authorize_url = "https://mac.example.ts.net:8774/oauth/authorize" # 허락 화면(tailnet 안)
# consent_url = "http://127.0.0.1:8774"                            # 허락 화면이 듣는 곳. tailscale serve 로만 건다
# state_file = "~/engram/state/mcp-oauth.json"
# devices = ["<기기 StableID>"]                                     # 없으면 [status] edit_devices

# [mcp.apps.gemini]                                  # OAuth 로 붙는 앱
# label = "Gemini"                                   # 허락 화면에 보일 이름
# read_token_file = "~/engram/tokens/gemini-read"    # 그 앱의 remote 토큰
# actor = "gemini"                                   # 그 앱의 이름표(engram_actors 에도)
# write_token_file = "~/engram/tokens/gemini-work"   # 그 이름표의 work 토큰
# redirect_uris = ["<로그의 「손님 등록 거절 돌아갈 곳」 값 그대로>"]
# rotate_refresh = false

# [mcp.apps.shell-agent]                             # 고정 키로 붙는 앱
# read_token_file = "~/engram/tokens/shell-agent-read"
# actor = "shell-agent"
# write_token_file = "~/engram/tokens/shell-agent-work"
# key_sha256 = "<engram-mcp-http --new-key 가 찍은 값>"
# tools = ["work_list", "work_add", "work_post", "work_claim", "work_done", "work_report"]   # 작업판만
# puts = ["meal_put", "ledger_inbox_put"]           # 넣기만(쓰기 토큰에 meal·ledger_inbox 범위)
# per_day = 200
# off = true                                         # 이 앱만 끊기
```

### 드라이브 우편함

`engram-inbox`는 맥의 API 에 닿지 않는 곳(클라우드 스레드, 대화, 폰)이 작업판에 일을 남기는 길이다. 인터넷에 문을 열지 않고, 맥이 꺼져 있어도 파일이 드라이브에 남았다가 켜진 뒤 들어간다. 대신 몇 분 늦고(드라이브 동기화와 2분 차례), 클라우드에서 엔그램 전체를 찾지는 못한다. 스레드 쪽 규칙은 `skills/engram-inbox/SKILL.md`다.

- 스레드가 드라이브 커넥터로 `<dir>/받을 것`에 JSON 파일 하나를 만든다(변환 끄기, `application/json`). 파일 하나가 작업판 글 하나다: `start`(일 만들기, 또는 `id`로 이미 있는 일 이어받기), `post`(중간 글, PR 주소), `done`(끝, 근거). 맥의 드라이브 앱이 그 폴더를 내려받고, launchd 가 2분마다 `engram-inbox`를 부른다.
- 이름표와 토큰은 파일이 아니라 설정 `[inbox]`가 정한다. 그 이름표는 `work` 범위 토큰만 가지고, API 가 바깥 이름표로 봐서(`[mcp] actor`와 같다) 가린 프로젝트와 가린 일에 닿지 못한다. 가린 프로젝트 이름은 없는 프로젝트와 같은 `unknown_project`, 가린 일 번호는 없는 번호와 같은 `not_found`다.
- 한 열쇠(`key`, 보통 스레드의 세션 주소)의 일은 한 세션(`inbox-<열쇠 해시>`)이 72시간 잡고, 글과 끝내기 앞에 다시 잡아 늘린다. 같은 열쇠·순번(`n`)은 출처 키(`inbox:<해시>:<n>`)로 한 번만 들어가니 같은 파일이 두 번 와도 한 번이다. 열쇠와 일 번호의 짝은 `state_dir/inbox.json`에 둔다. 이 파일을 잃으면 그 뒤 글은 시작을 기다리며 남는다.
- 넣은 파일은 `넣음`, 틀린 파일(모르는 칸, 64KB 넘음, API 거절)은 `못 넣음`으로 옮기고 까닭 한 줄을 `<파일 이름>.까닭.txt`에 쓴다. 시작이 아직 안 들어온 글은 `받을 것`에서 다음 차례를 기다린다. API 가 내려가 있으면 파일을 그대로 두고 다음 차례에 다시 한다.
- 가져가기를 마치면 `읽을 것/작업판.txt`에 저장소가 있는 열린 일 목록을 쓴다(`read_token_file`의 `remote` 토큰으로 `GET /work?open=1`, 가린 일 뺌, 300개까지). 글이 바뀌었을 때만 다시 쓰고 첫 줄이 쓴 때다. 시작 안내는 기존 내보내기(`ENGRAM_BRIEF_FILE`)를 `읽을 것` 안의 `.txt`로 가리키면 된다.
- 못 넣은 파일, 10분 넘게 `받을 것`에 남은 파일, 토큰 거절, 우편함 폴더가 없음은 장애 기록 「드라이브 우편함」(`inbox`)에 한 줄 남기고 종료 코드 1이다. 다음 차례에 문제가 없으면 정상 줄이 남는다. 드라이브 앱이 멈춰 파일이 맥에 내려오지 않는 것은 맥에서 알 수 없다.
- 작업판 글은 드라이브에 평문으로 남는다. 우편함 폴더는 누구와도 공유하지 않는다. `--check`는 API 를 부르지 않고 파일도 옮기지 않고 할 일만 적는다.
- 켜기: 토큰 둘을 만들고(`engram-token --config … --new claude-cloud --scope work --days 90 --out ~/engram/tokens/inbox-work`, 같은 이름표로 `--scope remote … --out ~/engram/tokens/inbox-read`), 이름표를 `engram_actors`에 넣고, 아래 칸을 적고, launchd 견본 `launchd/com.example.engram-inbox.plist`를 올린다. 끄기: 서비스를 내리거나 `[inbox]`를 지운다.

```toml
[inbox]
dir = "~/Library/CloudStorage/<드라이브 폴더>/엔그램 우편함"   # 드라이브 앱이 내려받는 폴더
actor = "claude-cloud"
token_file = "~/engram/tokens/inbox-work"       # work 범위
read_token_file = "~/engram/tokens/inbox-read"  # remote 범위. 없으면 읽을 것 목록을 안 쓴다
```

### 지우기

잘못 넣은 원문은 소유자만 지운다. 소유자는 설정 `owner_actor`에 적은 이름표 하나다. 그 이름도 `engram_actors`에 있어야 하고, 없으면 400 `unknown_actor`다. `owner_actor`가 비었거나 다른 이름표가 부르면 403 `not_owner`다.

```bash
engram-cli purge 31 --actor user --reason "잘못 넣음"           # 미리 보기. 아무것도 지우지 않는다
engram-cli purge 31 --actor user --reason "잘못 넣음" --apply   # 지운다
engram-cli purge-switch off --actor user                          # 지우기를 막는다. on 이면 다시 연다
```

`31`은 검색 줄의 `원문 #31`이다. 지우면 그 원문, 거기서 태어난 항목, 그 항목의 변경 기록·연결·연결 기록·별칭·별칭 기록, 원문의 벡터가 사라진다. 미리 보기는 지울 항목 id와 표마다 행 수를 보여 준다. 그 원문이 다른 항목을 바꿨거나, 남는 항목이 지울 프로젝트에 속하거나 그 프로젝트를 부모로 두면 얽힘이다. 얽힘이 있으면 종료 코드 3이고 아무것도 지우지 않는다.

지운 일은 `core.purges`에 남고, 그 기록은 고치거나 지울 수 없다. 원문 번호, 항목 id, 행 수, 지운 이름표, 이유, 지운 시각, 원래 원문의 이름표(`document_actor`)와 말한 쪽(`document_said_by`)만 적는다. 원문 글은 남기지 않는다.

스위치가 꺼져 있으면 `--apply`는 409 `purge_closed`, 종료 코드 3이다. 미리 보기는 꺼져 있어도 된다. 마이그레이션 018은 스위치를 켠 채로 시작한다. 지금 값은 `/health`의 `purge_open`이다.

항목 하나를 지울 때는 `purge-item`을 쓴다. 할 일, 노트, 일정, 프로젝트, 영역을 고를 수 있다.

```bash
engram-cli purge-item 42 --actor user --reason "시험 정리"                  # 미리 보기
engram-cli purge-item 42 --actor user --reason "시험 정리" --apply          # 지운다. 프로젝트 안의 항목은 인박스로 간다
engram-cli purge-item 42 --actor user --reason "시험 정리" --with-contents --apply   # 프로젝트 안의 항목까지 지운다
```

지우면 항목, 변경 기록, 연결, 연결 기록, 별칭, 캔버스 자리가 사라진다. 원문과 벡터는 다른 항목이 쓰지 않을 때만 지운다. 한 원문에서 태어난 일이 둘이면 원문은 남는다. 하위 프로젝트는 지우지 않고 부모 연결만 끊는다. 영역을 지우면 거기 잇던 일은 남고 연결만 사라진다.

옛 변경 기록만 지울 때는 `clear-history`를 쓴다. 상태, 날짜, 일정 시각, 담당은 변경 기록에만 있으므로 값마다 가장 늦은 줄을 남기고, 그 줄에서도 그 값만 남긴다. 항목의 마지막 줄과 가장 새 원문을 가리키는 줄도 내용 없이 남겨서 최근 활동 시각과 가져오기의 판 비교가 그대로다. 그래서 지금 값은 바뀌지 않는다. 대신 그 항목의 `미룸 <수>번`이 줄고, 지난 날 화면에서 그 항목의 모습이 달라질 수 있다. 기록이 가리키던 원문은 쓰는 곳이 없어지면 함께 지운다.

```bash
engram-cli clear-history 42 --actor user --reason "기록 정리"                 # 미리 보기
engram-cli clear-history 42 --actor user --reason "기록 정리" --apply         # 항목 하나
engram-cli clear-history --before 2026-10-01 --actor user --reason "기록 정리" --apply   # 그 날짜 앞의 기록 전체
```

글에 붙여 넣은 그림(`core.images`)은 어떤 글의 지금 본문에도 `/img/번호` 글자가 없으면 치운다. API 가 한 시간마다 보고, 안 쓰인다고 처음 본 때부터 7일이 지난 그림을 지운다. 그 사이에 글자를 되돌리거나 같은 그림을 다시 붙여 넣으면 남는다. 옛 변경 기록과 원문에만 남은 글자는 그림을 붙잡지 않는다. 이미 떠 둔 백업에는 보관 기간만큼 남는다. 지금 안 쓰이는 그림은 `POST /image/sweep`(소유자만, 본문 `{"actor": …}`)으로 본다. `"apply": true` 를 주면 그 자리에서 한 번 돌린다.

읽는 화면에서 그림을 누르면 메뉴가 뜬다: 크기(작게 25%, 보통 50%, 크게 75%, 꽉 차게 100%), 위로·아래로, 크게 보기, 지우기, 설명. 단추는 본문의 `![설명|크기](/img/번호)` 글자만 고쳐 저장하고 문법은 그대로다. 위로·아래로는 그림이 혼자 한 줄일 때 빈 줄로 나뉜 덩어리 하나를 넘는다. 「지우기」는 글자만 지우고 그림 바이트는 위 규칙대로 7일 뒤에 치운다. 고치는 칸 아래에는 그 글의 그림이 작은 줄로 보이고, 누르면 글 칸에서 그 그림 글자가 골라진다. 시스템 화면(`/status`)의 「그림」 줄이 장수와 용량을 보여 준다(`/health`의 `images`: `{n, bytes}`).

그림만 있는 문단은 모양이 달라진다. 그림이 둘이면 두 칸, 셋 이상이면 세 칸 묶음으로 나란히 놓인다(같은 줄에 이어 쓰거나 줄만 바꿔 쓰면 한 문단이다). 설명(`![설명]`)은 그림 아래 캡션으로 보인다. 붙여 넣을 때 들어가는 기본 설명 `그림`은 캡션으로 내지 않는다. 커버는 표식이 따로 없다. 본문이 그림 한 줄로 시작하면 그 그림이 커버이고 본문 폭을 채워 넓게 그린다(캡션 없음, 공유 화면과 같은 규칙). 그림 메뉴의 「커버로」가 그 글자를 본문 맨 앞(첫 줄이 `# 제목`이면 그 아래)으로 옮긴다. 공유 화면도 같은 변환기라 묶음, 캡션, 커버가 같이 보인다.

글에 붙인 일반 파일(`core.files`, PDF·문서·표 등)도 같은 규칙으로 치운다. 글 칸의 「파일」 단추나 `/파일` 명령, 끌어다 놓기로 붙이면 본문에 `[이름](/file/번호)` 가 들어간다. 한 개 10MB 까지이고 같은 바이트·같은 이름은 한 번만 둔다. 상태 화면의 `GET /file/<번호>` 는 늘 내려받기(`Content-Disposition: attachment`)로 주고, 페이지·스크립트가 될 수 있는 종류는 `application/octet-stream` 으로 알린다. 지금 안 쓰이는 파일은 `POST /file/sweep` 으로 본다. 모듈이 꽂아 둔 파일(`core.file_pins`, 장부 영수증 등. `core.file_pin`·`core.file_unpin`)은 본문에 없어도 치우지 않고, 핀을 빼기 전에는 지울 수도 없다. 꽂힌 파일을 `GET /file`로 받으려면 꽂은 모듈의 읽기 범위(장부는 `ledger`)도 있어야 한다.

붙인 PDF와 그림 안의 글자로도 찾는다. 맥 도우미 `engram-ocr`(Swift, 맥 기본 프레임워크 PDFKit·Vision만 쓴다. 원본은 `crates/engram-api/ocr/engram-ocr.swift`)가 PDF는 글자층을 먼저 읽고 글자층이 없는 쪽만 그림으로 읽는다(한국어·영어). API가 쓰기 요청 뒤와 한 시간마다 4개씩(한 번에 2분까지) 뽑아 `search.file_texts`에 둔다. `/find`와 화면 찾기는 그 글로 첨부를 본문에 건 항목을 찾고, 노트는 뜻 찾기 벡터에도 그 글이 붙는다(첨부마다 앞 6,000자). 같은 바이트는 한 번만 뽑고 실패도 적어 두어 다시 뽑지 않는다. 다시 뽑게 하려면 그 줄을 지운다(`delete from search.file_texts where failed is not null`). 모듈이 꽂은 파일(장부 영수증)은 뽑지 않고, 뽑은 글에 비밀값 모양이 있으면 글을 남기지 않는다(`failed`가 `secret`). 도우미는 `bin/engram-deploy`가 `swiftc`로 만들어 릴리스에 넣는다. API 옆에 도우미가 없으면(리눅스, 손으로 빌드한 맥) 뽑지 않을 뿐 나머지는 그대로다.

두 명령 모두 화면의 항목 페이지와 프로젝트 페이지에 있다. 「완전 삭제」와 「기록 지우기」를 누르면 먼저 미리 보기로 지울 것을 보여 주고, 확인을 눌러야 지운다. 프로젝트 안에 항목이 있으면 「프로젝트만 지우기」와 「안의 항목까지 모두 지우기」 중에 고른다. 확인하는 사이 안의 항목 수가 바뀌면 지우지 않고 다시 확인하게 한다. 화면에서 지울 수 있는 기기는 고치기가 되는 기기와 같고, 지운 이름표는 소유자, 이유는 `화면에서 지움`이다. 지운 일은 `core.purges`에 `kind`(`document`, `item`, `history`)와 행 수만 남는다.

DB에서 지워도 백업에는 남는다. 이 맥의 로컬 덤프는 최근 48개 시간별 사본과 그 앞 14개 날짜의 하루 사본을 남기므로 약 16일 동안 남는다. 드라이브의 날마다 사본은 60일 동안 남고, 정리로 지운 뒤에도 드라이브 휴지통에 30일 더 있다. 월말 사본은 지우지 않으므로 계속 남는다.

### 내보내기

`engram-export`는 모든 항목을 읽기 전용 마크다운 폴더로 뽑는다. DB는 읽기만 하고 SQL 한 번이라 한 시점의 행이다. 폴더는 종류마다 하나(`노트/`, `할 일/`, `일정/`, `프로젝트/`)이고 파일은 `<제목> (<id>).md`다. 파일은 앞머리와 본문이다. 앞머리 값은 한 줄 JSON이고 빈 칸은 쓰지 않는다. 본문은 항목 본문 그대로다. 폴더에서 고친 것은 Engram에 돌아가지 않는다. `--out`이 비어 있지 않으면 쓰지 않고 종료 코드 2, DB를 읽지 못하면 폴더를 만들지 않고 1이다.

```bash
engram-export --out /tmp/engram-export
engram-export                            # 설정 [export] dir 로 뽑고 바꿔치기한다
```

`--out` 없이 부르면 설정 `[export] dir`을 쓴다. 비어 있으면 `내보내기 꺼짐` 한 줄만 내고 종료 코드 0이다. `dir`은 내보내기가 관리하는 심볼릭 링크다. 새 폴더 `<dir>-<YYYYMMDD-HHMMSS>.tmp`에 다 쓴 뒤 `.tmp`를 떼고 링크를 이름 바꾸기 한 번(`rename`)으로 갈아 끼운다. 그다음 링크가 가리키지 않는 `<dir>-<시각>` 폴더를 지운다. 그래서 읽는 쪽은 늘 옛 폴더 전체나 새 폴더 전체를 본다. 지운 원문의 글은 다음 내보내기부터 폴더에 없다. `dir` 자리에 링크가 아닌 폴더나 파일이 있으면 아무것도 지우지 않고 종료 코드 2다. 두 실행은 `state_dir/export.lock`으로 겹치지 않고, 잠겨 있으면 2다. 성공하면 `state_dir/last-export.json`에 끝난 시각, 종류별 수, 폴더 이름을 쓴다. 실패하면 그 파일을 두고 표준 오류에 한 줄을 낸다. 내보낸 폴더는 평문이다. `dir`을 동기화되는 폴더 안에 두면 자물쇠 없이 맥 밖으로 나간다.

`bin/engram-export.sh`는 `engram-export`를 부르고 성공하면 내보낸 폴더를 맥 밖 사본으로 잠근다. 실패하면 그 종료 코드로 끝나고 사본을 만들지 않는다. 폴더 자리는 `engram-export --print-dir`로 설정에서 읽는다. 공개키는 덤프와 같은 `ENGRAM_AGE_PUB`(없으면 같은 기본값)이고 `age1`로 시작해야 한다. `ENGRAM_DRIVE_DIR`이 비면 사본을 건너뛰고 한 줄만 남긴다. 있으면 `tar`를 `age -r`에 파이프로 바로 넘겨 평문 tar를 디스크에 두지 않고, 머리글을 본 뒤 `engram-export.tar.age` 하나를 덮어쓴다. 날짜별로 쌓지 않으므로 지운 원문은 다음 사본부터 없다. 드라이브의 휴지통과 판 기록은 지우지 못한다. 암호화 실패는 종료 코드 4, 사본 폴더 실패는 5다. 로그는 `~/engram/logs/engram-export.log`에 한 줄씩 남는다. `engram-prune --drive`는 이 사본을 `UNTOUCHED`로만 찍고 지우지 않는다.

```bash
ENGRAM_DRIVE_DIR=<사본 폴더> bin/engram-export.sh
```

매일 03:47에 돌리려면 견본 `launchd/com.example.engram-export.plist`를 설치한다. 덤프(매시 :07), 정리(매시 :17), 복원 점검(04:30)과 겹치지 않는 시각이다. 먼저 견본의 `ENGRAM_DRIVE_DIR` 자리표시를 사본 폴더로 바꾸고, 설정 `[export] dir`이 동기화되는 폴더 밖인지 본다. 다음 날 `state_dir/last-export.json`과 로그 한 줄로 첫 실행을 본다.

```sh
me=$(id -un)
sed -e "s#/Users/YOURNAME#$HOME#g" -e "s#com\.example\.#com.$me.#g" launchd/com.example.engram-export.plist > ~/Library/LaunchAgents/com.$me.engram-export.plist
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.$me.engram-export.plist
```

되돌리려면 작업을 내리고 plist를 지운다. 내보낸 폴더와 사본은 그대로 남는다.

```sh
launchctl bootout gui/$(id -u)/com.$(id -un).engram-export
rm ~/Library/LaunchAgents/com.$(id -un).engram-export.plist
```

## 스킬

절차는 스킬이다. 봇 이름은 소유자가 아니다. 스킬을 붙인 봇은 같은 계약을 쓴다.

| 스킬 | 하는 일 |
|---|---|
| `skills/engram-record` | 원문, 항목, 프로젝트 행 |
| `skills/engram-capture` | 접수 API 하나, 즉시 저장 |
| `skills/engram-triage` | 저녁 질문 |
| `skills/engram-research` | 출처가 남는 조사 노트 |
| `skills/engram-calendar` | 캘린더와 맞추기 |
| `skills/engram-cli` | 오늘 할 일과 프로젝트 보기, 남기기, 바꾸기 |
| `skills/engram-today` | 봇이 오늘 할 일을 묻고, 말을 남기고, "2번 끝"처럼 바꾸는 법 |
| `skills/engram-work` | 작업판에서 일을 만들고 잡고 기록하고 끝내는 법 |
| `skills/engram-inbox` | 맥에 닿지 않는 곳에서 드라이브 우편함으로 작업판에 남기는 법 |
| `skills/engram-mcp` | MCP 도구(읽기 여덟, 기억 제안 하나) |
| `skills/engram-vector` | 키워드와 벡터를 한 검색으로 |

`engram-calendar`는 외부 달력을 읽어 화면에 함께 보이기(`pull`)만 된다. 캘린더로 보내는 쓰기는 아직 계약만 있다. 구현 상태는 각 `SKILL.md` 제목 아래 `상태:` 줄에 적는다.

Cursor에서는 이 폴더를 프로젝트 스킬로 붙인다. 다른 봇은 같은 `SKILL.md` 경로를 읽게 하면 된다. 봇마다 사본을 만들지 않는다.

## 지금 도구가 하는 일

로컬 Postgres에 붙어서 노트를 읽고 쓴다. 쓰기는 127.0.0.1만 받는다. 데이터베이스 이름은 `knowledge`다.

다른 사이트의 페이지가 브라우저로 보낸 요청은 `403 bad_host`·`bad_origin`으로 막는다. `Origin`이 붙은 요청과, 브라우저가 `Sec-Fetch-Site`로 다른 사이트에서 왔다고 알린 요청(`<img>`·`<script>`로 보낸 GET처럼 `Origin`이 없는 것)이 `bad_origin`이다. 봇·CLI·curl과 127.0.0.1로 연 화면은 지난다. 127.0.0.1·localhost 말고 받을 이름(예: `tailscale serve`로 붙는 이 맥의 이름)은 `config/engram.toml`의 `engram_allowed_hosts`에 적는다.

상태 화면의 tailnet 쪽(`[status] tailnet = true`)은 지금 묶인 tailscale IPv4와 `engram_allowed_hosts`의 이름(예: MagicDNS 이름)만 Host·Origin으로 받는다. 다른 이름은 127.0.0.1 쪽과 같은 403이다.

## 라이선스

MIT(`LICENSE`). 함께 실은 글꼴과 아이콘은 각자의 라이선스를 따른다: Pretendard와 나눔명조(`engram/static/LICENSE-pretendard.txt`, `engram/static/LICENSE-nanum-myeongjo.txt`, `crates/engram-compile/fonts/LICENSE-nanum.txt`), Lucide 아이콘(`engram/static/LICENSE-lucide.txt`).
