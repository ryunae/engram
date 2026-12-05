# Set with version

Set with version lets a bot finish or change a task only when the `--version` matches the current row; a stale version leaves the item unchanged and exits `3`.

## Sub-features

- `set-done-matching` with the current `v` sets `status=done` and bumps version.
- `set-stale-conflict` with an old `v` exits `3`, prints the current state on stdout, and does not change status.
- `today-reflects-done` shows the finished task as done (or omits open checkbox) after a successful set.

## How to get to it (user POV)

- After seeing `today`, say “N번 끝”; the bot takes that line’s `id` and `v` and runs `engram-cli set`.
- A second bot that still holds an older `v` must be refused without silent overwrite.

## Driving it with verify-engram

Preconditions:

- `verify-engram doctor` is OK.
- A task exists from `capture-today` (or capture one first) with known `id` and `v` from `today`/`get`.

- **Finish matching.** Run `verify-engram evidence set-done -- verify-engram cli -- set <id> --version <v> --status done --actor mybot --occurred-at <now+09:00> --source-key mybot:verify:set1 --text '끝'`. Exit code `0`.
- **Confirm.** Run `verify-engram evidence get-after-set -- verify-engram cli -- get <id>`. Stdout shows status done / version `v+1`.
- **Stale write.** Run `verify-engram evidence set-stale -- verify-engram cli -- set <id> --version <old-v> --status blocked --actor claude-code --occurred-at <now+09:00> --source-key claude-code:verify:set2 --text '막힘'`. Exit code `3`; status remains done on a following `get`.

## Gotchas

- Always take `v` from the last successful read or set in this run; never invent it.
- `--actor` is required on every write; unknown actors fail input checks.
- Exit `3` without a following `get` is incomplete proof for the conflict path.
