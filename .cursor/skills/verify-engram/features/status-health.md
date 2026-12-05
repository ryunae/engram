# Status health

Status health is the bot’s check that Engram’s API can see the database and whether writes or models are available, exposed as `engram-cli status`.

## Sub-features

- `status-db-up` prints `DB 켜짐` on a healthy isolated instance.
- `status-json` with `--json` includes `"db":"up"`.
- `status-unreachable` against a wrong port/config exits `5` (do not use ops ports to demonstrate this).

## How to get to it (user POV)

- Ask whether Engram is up; the bot runs `engram-cli status`.
- Automation runs `status --json` before writes.

## Driving it with verify-engram

Preconditions:

- ACTIVE instance from `launch` (or explicitly none, for the unreachable case with a throwaway config pointing at a free closed port — never 8765/8766/8768).

- **Healthy.** Run `verify-engram evidence status-ok -- verify-engram cli -- status`. Exit code `0`; stdout contains `DB 켜짐`.
- **JSON.** Run `verify-engram evidence status-json -- verify-engram cli -- status --json`. Body includes `"db":"up"`.
- **Doctor.** `verify-engram doctor` must also pass; treat doctor FAIL as this feature failing.

## Gotchas

- Models are off in the verification config (`models = false`); `의미 검색 꺼짐` / `리랭커 꺼짐` is expected, not a failure.
- Do not interpret a TCP open on an unrelated process as Engram health — doctor checks PID ownership when `lsof` exists.
