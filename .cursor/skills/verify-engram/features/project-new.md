# Project new and show

Project new and show lets a user create a named project row and later inspect its header and task buckets through `engram-cli project`.

## Sub-features

- `project-new` creates a `kind=project` row with status `진행중`.
- `projects-lists` includes the new name in `engram-cli projects`.
- `project-show` prints the header for that name or id.
- `resolve-name` finds the same row by exact name.

## How to get to it (user POV)

- Say “Engram 프로젝트 만들어 줘”; the bot runs `project new` only when the user asked to create it.
- Ask “프로젝트 목록” / “Engram 프로젝트 보여줘”; the bot runs `projects` / `project <이름>`.

## Driving it with verify-engram

Preconditions:

- `verify-engram doctor` is OK.
- Name `VerifyDemo-<RUN_ID>` does not already exist (fresh DB).

- **Create.** Run `verify-engram evidence project-new -- verify-engram cli -- project new VerifyDemo-<RUN_ID> --kind project --status 진행중 --actor mybot --occurred-at <now+09:00> --source-key mybot:verify:pnew-<RUN_ID>`. Exit code `0`.
- **List.** Run `verify-engram evidence projects-list -- verify-engram cli -- projects`. Stdout contains `VerifyDemo-<RUN_ID>`.
- **Show.** Run `verify-engram evidence project-show -- verify-engram cli -- project VerifyDemo-<RUN_ID>`. Exit code `0`; header shows the name and status.
- **Resolve.** Run `verify-engram evidence project-resolve -- verify-engram cli -- resolve VerifyDemo-<RUN_ID>`. Exit code `0`.

## Gotchas

- Creating a project without an explicit user request is out of policy for bots; verification may still drive `project new` as the user path under test.
- Unknown names on `capture --project` / `set --project` exit `3` with candidates — that is not this feature’s create path.
- Names `new`, `set`, `show` require `project show <이름>`; avoid them as fixture titles.
