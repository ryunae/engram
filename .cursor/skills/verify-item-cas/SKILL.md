---
name: verify-item-cas
description: "Model-check Engram item compare-and-swap. Use when a change touches core.update_item, item versions, or version_conflict, before calling the write safe."
---

# Verify item compare-and-swap

A stale `expected_version` must not change the item. Two bots that both read version 1 and then call `core.update_item` with different statuses: one write sticks, the version becomes 2, and the other write leaves that result in place. If the version predicate is dropped, the later call overwrites the earlier one.

The check is a TLA+ model of that function, run with TLC. The ordering question is which of the two calls lands. TLC explores both orders. A Python test would have to schedule those orders by hand. Java is required because TLC runs on the JVM. This machine uses Homebrew OpenJDK at `/opt/homebrew/opt/openjdk/bin/java`. The jar is `vendor/tla2tools.jar` from the TLA+ 1.7.4 release. It is not in the repository. If it is missing, `check.sh` prints the download command, and it refuses a jar whose sha256 is not the 1.7.4 release's.

## When a change needs this check

Run it when the diff touches any of these:

- `engram/migrations/011_drop_item_project_text.sql`, function `core.update_item`
- the `where i.id = p_id and i.version = p_expected_version` update, or the `version_conflict` raise that follows it
- `crates/engram-api/src/writes.rs` `PUT /item`, which calls that function
- `crates/engram-cli/src/commands.rs` `set`, which sends `expected_version`

## Run

From the repository root:

```bash
sh .cursor/skills/verify-item-cas/check.sh
```

Exit 0 and a TLC line `Model checking completed. No error has been found.` means the invariant holds for this model. The script first requires `i.version = p_expected_version` and `kb_reject:version_conflict` to still be in `core.update_item`. If either string is gone, it exits 1 and does not treat the model as a pass. Any other non-zero exit is a failure. Read the TLC output with `/statechart`. Do not copy `/statechart` flags into this skill.

To see the check fail, which is how you tell a real break from a broken model, run:

```bash
sh .cursor/skills/verify-item-cas/check.sh broken
```

That sets `Broken` so the version predicate is ignored. TLC must report that `Inv` is violated, with a behavior of two successful writes and `version` 3. If `broken` exits 0, the invariant no longer detects the lost update. Fix the model, not the product code.

## Property

Of two `core.update_item` calls that both send `expected_version` 1 and a real status change, exactly one call changes the item. The stored status is that call's status, and the version is 2.

The harm is the README case: one bot marks the task done and the other marks it blocked from the same version, and the later write silently replaces the earlier one.

A counterexample is a short sequence: both bots have read version 1; `mybot` sets `done` and the version becomes 2; `claude-code` sets `blocked` anyway and the version becomes 3 with status `blocked`. In the code that sequence is the `UPDATE` in `core.update_item` matching a row whose version is no longer the expected one.

## Scope

The model has one item, version 1, status `todo`, and two actors, `mybot` and `claude-code`. Each update is one step because the function locks the row with `for update` and runs in one transaction. `Broken` is false in `ItemCas.cfg`.

Left out, so a pass does not cover them:

- a noop, where the requested values equal the current row and the function returns without checking the version
- source-key replay and `before_creation`
- note CAS (`notes.cas_update`) and type CAS (`core.put_type`)
- the append-only triggers on `core.item_events`
- more than two writers, or a writer that read a version other than 1

## Coverage

Last confirmed at commit `c7e5169b6cba720f36121b881db7dba6c0091e7a`.

| Check | Code |
|---|---|
| `Inv` in `ItemCas.tla` | `core.update_item` in `engram/migrations/011_drop_item_project_text.sql` lines 56-57 and 93-101 |

Move that commit forward only after you open the function at the new commit and the model still describes it: the row lock, the conditional update on `i.version = p_expected_version`, and `version_conflict` when the update matches nothing. A later migration that replaces `core.update_item` makes this record stale even if the line numbers moved only.

## Modeling error or product bug

If `check.sh` fails on the current model, compare the trace with the `UPDATE` above. The trace's second write succeeding means the product lost the predicate, or the model set `Broken`. A failure that needs a third actor or a noop is outside this model. Say so, and do not weaken `Inv` to make the run pass. Do not change product code from this skill.
