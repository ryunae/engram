@AGENTS.md

# Engram

Rust 워크스페이스. Postgres 하나를 본체로 둔 세컨드브레인 DB와 API·CLI·MCP·상태 화면·모델 서버. 설계는 `DESIGN.md`, 설치·사용법은 `README.ko.md`(한글, 전체)와 `README.md`(영문, 간추림)가 기준이다. 여기에는 다시 적지 않는다.

## 명령 (저장소 루트, 판은 `rust-toolchain.toml`)

- 머지 전 전체 검사(맥, 약 10분): `bin/engram-check` (fmt → check-boundary → cargo audit → clippy → 모듈 뺀 빌드 clippy → 시험, 하나라도 실패하면 멈춤)
- 모양: `cargo fmt --all -- --check`
- 린트: `cargo clippy -j 4 --workspace --all-targets --locked -- -D warnings`
- 시험: `cargo test -j 4 --workspace --exclude engram-models --no-fail-fast --locked`
- 모델 서버 시험: `cargo test --release -p engram-models --lib --test contract --locked`
- 빌드: `cargo build --release --locked -j 4`
- 시험이 실패하면 실패한 것만 다시 돌린다: `cargo test -p <크레이트> <시험 이름>`

## 이 환경에서 되는 것

- 시험은 로컬 Postgres에 `rt_` 임시 DB를 만든다. 실행은 맥에서만 한다. 리눅스(클라우드)에서는 `cargo test --workspace --exclude engram-models --no-run`으로 컴파일 확인까지만.
- `engram-models`는 MLX(cmake, Metal) 때문에 맥 전용이다. 모델 서버 `golden` 시험은 서버가 떠 있는 동안 돌리지 않는다.
- `engram-cli`와 작업판(`engram-cli work`)은 맥 안쪽 주소에만 닿는다. 클라우드 세션은 직접 쓰지 못한다.
- 실DB `knowledge`와 운영 포트(8765·8766·8768)에는 시험으로 쓰지 않는다.

## 폴더

- `crates/` — `engram-api`(HTTP API), `engram-cli`, `engram-compile`(원고를 txt·docx·hwpx·pdf·epub 으로 묶기), `engram-core`, `engram-mcp`, `engram-models`(모델 서버), `engram-ops`(운영 도구, `check-boundary`), `engram-sim`, `engram-statuspage`(옛 화면), `engram-share`(공유 링크 공개 서버), `engram-restore`(복원 점검 `engram-restore-check`와 화면 단추가 쓰는 코드), `engram-ics`(일정 구독 `/calendar.ics`와 반복 규칙, 화면이 같은 길에 단다), `engram-band`(장애 띠 줄. 옛 화면과 새 화면이 같은 코드로 만든다), `engram-link`(바깥 모듈과 주고받는 형식과 검사. 정본은 그 안 `contract/`의 예시 JSON), `engram-mdhtml`(본문 마크다운을 HTML로), `engram-base`(날짜·시간대·설정·장애 기록 공용 조각), `engram-testkit`, `engram-ui`(공용 화면 부품. 옛 화면과 따로 도는 모듈이 같이 쓴다. 색·크기·글꼴·아이콘·입력 칸·단추·목록 줄은 여기서만 고친다), `engram-url`(주소 읽기와 Host·Origin 검사. 모델 서버가 engram-core 없이 쓴다), `engram-web`(새 화면, 만드는 중. 옛 화면과 따로 8772), `engram-work-hook`
- `engram/` — `migrations/`(스키마 SQL), `functions/`(DB 함수 원본, `<스키마>/<이름>.sql`), `static/`, `engram.toml.example`
- 함수를 고치면 `engram/functions`의 그 파일만 고친다. 077부터 마이그레이션에 `create function`을 쓰면 시험(`functions_split`)이 실패한다. 인자·반환형이 바뀌면 마이그레이션에 `drop function`, 새 모양은 함수 파일에. 함수 파일이 바뀐 배포도 `--migrate`가 필요하다. `engram-migrate`는 체크아웃의 `engram/functions`를 읽으니, 함수를 되돌릴 때는 그 폴더를 옛 커밋으로 맞춘 뒤 `engram-migrate --config … --functions-only`. 함수 파일을 지웠는데 그 함수가 DB에 남아 있으면 다시 깔기가 멈춘다. 지운 함수는 마이그레이션에 `drop function`을 쓰고, 옛 판으로 되돌리며 새 함수를 남겨 둘 때만 `--keep-missing`을 더한다.
- `skills/` — 봇이 읽는 절차(`SKILL.md`). `.cursor/skills/`는 그쪽을 가리키는 링크
- `bin/` — 맥 운영 스크립트. `launchd/` — plist 견본. `.githooks/` — 경계 검사 훅

## 맥에서 커밋 (Cursor 훅)

- 맥 작업 폴더의 `core.hooksPath`는 Cursor가 `~/.cursor/agent-hooks/<경로를 base64로 적은 이름>`으로 바꿔 둔다. 그 안의 훅이 커밋 글에 `Co-authored-by` 줄을 붙이고, 이 줄은 푸시·머지 검사에 걸린다. Cursor에서 쓰는 설정이니 이 값과 그 폴더는 바꾸지도 지우지도 않는다.
- Claude가 맥에서 커밋을 만들 때는 그 명령에만 저장소 훅을 쓴다: `git -c core.hooksPath=.githooks commit ...`. `merge`, `revert`, `commit --amend`처럼 커밋 글이 생기는 명령은 모두 같다. `git config`로 설정을 바꾸지 않고 `--no-verify`도 쓰지 않는다. 이렇게 해도 `.githooks/pre-commit`은 그대로 돈다.
- 원래 훅 경로는 Cursor 폴더의 `.cursor-original-hooks-path` 한 줄에 적혀 있고 지금은 저장소의 `.githooks`다. 파일이 없거나 비었거나 다른 곳을 가리켜도 `.githooks`를 쓴다.
- `git push`는 그대로 쓴다. Cursor 훅이 `.githooks/pre-push`를 불러 준다.
- 커밋한 뒤 `git log -1 --format=%B`로 `Co-authored-by` 줄이 없는지 본다. 붙었으면 푸시하기 전에 같은 방법으로 `--amend`해 뺀다.

## 머지·배포

- GitHub Actions는 쓰지 않는다. 머지는 맥에서 `bin/engram-merge <PR 번호>`로 한다(맥 검사를 거치고 PR 머리 커밋에 `engram-check` 상태를 남긴다). 화면에서 직접 머지하지 않는다. PR 머지는 사람이 정한다.
- 마이그레이션 번호는 main 끝 다음으로 잡되, 겹치면 `bin/engram-merge`가 머지 전에 다시 매겨 PR 브랜치에 올린다(`migration-renumber`). 시험에서 새 마이그레이션의 「앞까지」는 `migrate_upto(&db, Some(N))`처럼 그 줄에 적어야 따라 옮겨진다.
- 배포는 맥에서 `bin/engram-deploy`. `--check`는 할 일만 보여 준다. 마이그레이션이 바뀌었으면 `--migrate`가 있어야 한다.
- `bin/`에 스크립트를 더하면 `engram-deploy`의 `OPS_SCRIPTS`에 넣을지 시험의 `CHECKOUT_ONLY`에 넣을지 정한다. 정하지 않으면 시험이 실패한다.
- PR 본문은 `.github/pull_request_template.md` 칸을 따른다.

## 하면 안 되는 것

- 개발 문서를 커밋하지 않는다(`AGENTS.md`). `docs/`, `sessions/`는 gitignore다.
- 개인 값을 커밋하지 않는다: 홈 경로, 이메일, tailnet 호스트, age 키, `config/engram.toml`, 비밀번호. `check-boundary`가 막는다. 커밋 작성자 이메일은 noreply 주소만 쓴다(`--push` 검사).
- 코어가 모듈(`modules/`)을 import하지 않는다. 모듈은 코어를 읽기만 한다(`DESIGN.md`).
