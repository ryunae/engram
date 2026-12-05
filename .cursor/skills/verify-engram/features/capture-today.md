# Capture into today

Capture into today lets a bot leave a user’s spoken task for the current Seoul day through `engram-cli capture`, then confirm the same title appears in `today` and `get`.

## Sub-features

- `capture-task-today` persists one `kind=task` item with `day` set to today (Asia/Seoul).
- `today-lists-task` shows that title with `id` and `v` in `engram-cli today`.
- `get-shows-task` reopens the item by id and shows the same title.
- `capture-replay` sending the same `source_key` again does not create a second row (exit 0, already-recorded wording or identical id).

## How to get to it (user POV)

- Tell a bot “오늘 … 해야 해”; the bot runs `engram-cli capture` with a task for today.
- Ask “오늘 할 일”; the bot runs `engram-cli today` and reads back the numbered list.
- Ask about one item by id; the bot runs `engram-cli get <id>`.

## Driving it with verify-engram

Preconditions:

- `verify-engram doctor` is OK.
- No existing item titled `verify-engram proof task <RUN_ID>` (fresh launch satisfies this).
- Actor `mybot` is allowed.

- **Build payload.** Write JSON with `actor=mybot`, unique `source_key`, `said_by=user`, `occurred_at` now (`+09:00`), and one task whose `day` is `TZ=Asia/Seoul date +%Y-%m-%d` and title `verify-engram proof task <RUN_ID>`.
- **Capture.** Run `verify-engram evidence capture-action --stdin payload.json -- verify-engram cli -- capture --file payload.json`. Exit code `0`.
- **List today.** Run `verify-engram evidence today-after-capture -- verify-engram cli -- today`. Exit code `0`; stdout contains the title and a line matching `· id <N> · v<M>`.
- **Reopen.** Parse `id`/`v` from that line; run `verify-engram evidence get-after-capture -- verify-engram cli -- get <id>`. Exit code `0`; stdout contains the title.
- **One-shot.** Equivalent: `verify-engram prove capture-today` writes `PROOF.txt` under the run’s evidence dir.

## Gotchas

- `day` must be the Seoul calendar date of “today”; UTC midnight can land on the wrong day.
- `source_key` must be unique per new content; reuse with different JSON exits `3`.
- Inbox tasks have no project; do not invent a project name that does not exist (exit `3` with candidates).
- A capture exit `0` alone is insufficient proof — require `today` (or `get`) to show the title.
