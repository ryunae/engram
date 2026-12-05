# Engram verification map

This directory is the maintained source for verifying Engram’s user-facing CLI behavior. Read this index before driving, then use the matching feature file as the recipe.

## Baseline preconditions

- Launch with `.cursor/skills/verify-engram/bin/verify-engram launch` (creates `rt_verify_*` DB and a free API port outside 8765/8766/8768).
- Binaries `engram`, `engram-cli`, `engram-migrate` available under `target/release/` or `ENGRAM_BIN_DIR`.
- Base config at `~/engram/config/engram.toml` or `ENGRAM_TEST_CONFIG` (credentials only; verification never opens DB `knowledge`).
- Actor `mybot` is in the isolated config’s `engram_actors`.
- Run `verify-engram doctor` and require OK before any mutation.
- Never drive an instance that was not started by this verification run (refuse production ports and non-`rt_` DB names).

## Driving conventions

- Start every recipe from a freshly launched empty `rt_verify_*` DB unless the feature lists extra seed steps.
- Drive only through `verify-engram cli -- …` so `--config` always points at ACTIVE.
- Treat every command as literal. Keep quoted JSON, `--actor`, `--source-key`, and `--occurred-at` unchanged in shape.
- Capture evidence with `verify-engram evidence <label> -- …` before asserting.
- Cleanup removes the instance and DB; proof under `tmp/verify-engram/evidence/<run-id>/` must remain.

## Proof and skip reporting

- CLI proof includes argv (in `meta.txt`), stdout, stderr, and exit code.
- Mutation proof includes a second user-facing read (`today`, `get`, `projects`, or `status`).
- Record the feature ID and entry point with every artifact (`PROOF.txt` for the one-shot prover).
- Report an unreachable path with the attempted command and the unmet precondition.
- Do not report a skipped entry point as verified through a different path.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph describing the user-visible behavior. It then uses exactly four H2 sections in this order.

1. `Sub-features`
2. `How to get to it (user POV)`
3. `Driving it with verify-engram`
4. `Gotchas`

## Features

- [Capture into today](./capture-today.md) — leave a task for today via `capture`, confirm with `today` and `get`.
- [Set with version](./set-version.md) — finish a task with matching version; stale version must conflict.
- [Status health](./status-health.md) — `status` reports DB up on the isolated instance.
- [Project new and show](./project-new.md) — create a project row and read it back.
- [Find by keyword](./find-keyword.md) — keyword find returns a captured item when models are off.
