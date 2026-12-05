---
name: verify-engram
description: "Drive Engram the way a bot/user does via engram-cli against an isolated API+rt_ DB. Use when proving capture/today/set/project/status behavior, after CLI or API changes, or when a PR needs user-path evidence without touching production knowledge or ports 8765/8766/8768."
---

# Verify Engram

Primary surface: **CLI** (`engram-cli`) talking to the HTTP API (`engram`). Secondary surfaces (statuspage, MCP) are out of scope for this skill's first map; prefer CLI recipes here. Isolation always uses an `rt_` temp database and free ports outside `{8765,8766,8768}`.

Helpers live in `.cursor/skills/verify-engram/bin/`. From the Engram checkout root:

```bash
VE=.cursor/skills/verify-engram/bin/verify-engram
chmod +x .cursor/skills/verify-engram/bin/*
```

Requires: local Postgres with the same credentials as `~/engram/config/engram.toml` (or `ENGRAM_TEST_CONFIG`), and built binaries `engram`, `engram-cli`, `engram-migrate` under `target/release/` (or `ENGRAM_BIN_DIR`).

## Launch

Starts a disposable stack: create `rt_verify_*` DB → migrate → run API on a free port in a new process session (`start_new_session`) → write `tmp/verify-engram/ACTIVE`.

```bash
$VE launch
```

Ready when:

- stdout ends with `verify-engram launch: ready (... port=... db=rt_verify_...)`
- `GET /health` on that port returns JSON with `"db":"up"`
- `tmp/verify-engram/ACTIVE` exists

Teardown is `cleanup` (below). There is no long-lived TUI; each drive uses the same API process via `cli` (`ENGRAM_CONFIG` points at the ACTIVE toml).

Never launch against DB `knowledge` or ports 8765/8766/8768 — helpers refuse those names/ports.

## Doctor

Read-only “is this instance worth driving?” check. Run before any drive when something looks off, and always before `prove`.

```bash
$VE doctor
```

Pass requires: ACTIVE present, `API_PID` alive and listening on `API_PORT`, port not in ops set, `DB_NAME` matches `rt_verify_*`, config `engram_url` matches that port, `engram-cli status` reports `DB 켜짐` (or `status --json` has `"db":"up"`). Exit 0 = OK; exit 1 = FAIL.

## Drive

Use the dispatcher’s CLI passthrough so every command hits the isolated config:

```bash
$VE cli -- status
$VE cli -- today
$VE cli -- capture --file /path/to.json
$VE cli -- set <id> --version <v> --status done --actor mybot \
  --occurred-at "$(TZ=Asia/Seoul date +%Y-%m-%dT%H:%M:%S+09:00)" \
  --source-key "mybot:verify:demo" --text '끝'
$VE cli -- get <id>
$VE cli -- project new VerifyDemo --kind project --status 진행중 --actor mybot \
  --occurred-at "$(TZ=Asia/Seoul date +%Y-%m-%dT%H:%M:%S+09:00)" \
  --source-key "mybot:verify:pnew"
```

Feature recipes live under `features/`. Prefer stable handles from CLI output: `id N`, `vM`, exit codes (`0` success, `3` conflict, `5` unreachable). Do not call internal SQL or test-only HTTP helpers as the user path.

One-shot proof for the mapped `capture-today` feature:

```bash
$VE prove capture-today
```

## Evidence

Proof artifacts go to `tmp/verify-engram/evidence/<run-id>/` (gitignored). Capture any command with:

```bash
$VE evidence <label> -- $VE cli -- today
$VE evidence capture-action --stdin payload.json -- $VE cli -- capture --file payload.json
```

Each label writes `meta.txt`, `stdout.txt`, `stderr.txt`, `exit_code.txt` (and `stdin.txt` when `--stdin` is used). Standards:

- Exercise the real CLI path (`capture` / `today` / `set` / `get`), not direct table inserts.
- Capture the action and a second read that shows the resulting state.
- Mutation proof includes the second view (`today` or `get`) plus `exit_code.txt`.
- `prove capture-today` also writes `PROOF.txt` and `parsed-item.txt`.

## Cleanup

```bash
$VE cleanup
```

Stops **only** the `API_PID` recorded in ACTIVE (never `killall engram`), drops the `rt_verify_*` DB, deletes `tmp/verify-engram/run/<run-id>/` and ACTIVE. **Does not delete** `tmp/verify-engram/evidence/<run-id>/`. After cleanup, confirm:

```bash
test -f "$(ls -d tmp/verify-engram/evidence/*/PROOF.txt | tail -1)"
$VE evidence-path
```

Run cleanup after failed iterations too so ports and `rt_` DBs are not stranded.

## Helpers

| Invocation | Role |
|---|---|
| `bin/verify-engram launch` | create rt_ DB, migrate, start API, write ACTIVE |
| `bin/verify-engram doctor` | read-only readiness |
| `bin/verify-engram cli -- …` | `engram-cli --config <ACTIVE>` |
| `bin/verify-engram evidence <label> [--stdin f] -- …` | record proof files |
| `bin/verify-engram prove capture-today` | full drive of `features/capture-today.md` |
| `bin/verify-engram cleanup` | tear down instance; keep evidence |
| `bin/verify-engram active` / `evidence-path` | inspect pointer |

All scripts under `bin/` are executable bash. Shared guards: `bin/common.sh` (`assert_not_ops_port`, `assert_rt_db`).

## Feature map

See [`features/README.md`](features/README.md). Keep the map honest with `/maintain-verification-skill` as Engram’s user paths change.
