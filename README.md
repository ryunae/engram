# Engram

English | [한국어](README.ko.md)

A keepsake of memory, yours and mine.

Engram is a second-brain database shared by many bots. Several bots can move one person's work at the same time, nothing disappears silently, and every change records who did what and when.

The core is a single Postgres database. Every bot reads the same skill text (`SKILL.md`) and connects through the same API. Nothing is built per bot, and a bot's name is never an owner. The person mostly talks to bots to capture and ask. The web screens are for the once-a-day review.

> This English README is a condensed version. The Korean README ([README.ko.md](README.ko.md)) is the complete operator reference, and the links below point to its sections where the detail lives.

## At a glance

- A running system, in daily use since 2026-10-27. This repository was created fresh for publication, so its commit history is short. The earlier history (about 1,700 commits and 570 pull requests) contained personal values and stays in a private archive.
- A Rust workspace of 21 crates and 1 module: about 240,000 lines of Rust, about 22,000 lines of SQL (123 migrations, 404 database function files), and more than 2,300 test functions (as of 2026-12-29).
- Bots such as Grok work on one person's tasks together. Each bot connects to the API with a token issued for its own label and can do only what the token's scopes allow (read, work board, ledger inbox, and so on). What a bot changed stays in an append-only change log, and when two bots change the same thing at once, the later one gets a 409.
- The screens for the person, the CLI and MCP server for bots, and the work board for coding agents all use the same API and the same Postgres.

```mermaid
flowchart LR
  bots["Bots (Grok, Claude, ChatGPT, ...)"] -->|"token and scopes"| api
  agents["Coding agents"] --> cli["engram-cli"]
  agents --> mcp["engram-mcp"]
  cli --> api["engram-api (HTTP)"]
  mcp --> api
  person["Person (browser, home-screen web app)"] --> page["engram-statuspage (screens)"]
  page --> api
  api --> db[("Postgres: items, change log, search")]
  api --> models["engram-models (embedding, reranking)"]
  ops["engram-ops (backup, restore check, migrations)"] --> db
```

| Desktop | Phone |
|---|---|
| ![Dashboard on desktop](.github/readme/dashboard-desktop.png) | ![Dashboard on phone](.github/readme/dashboard-phone.png) |

The screenshots use made-up sample data. The interface text is Korean.

## Who it is for

Engram is for someone who runs their work through bots from several vendors (ChatGPT, Claude, Grok, Meta AI) and coding agents (Claude Code, Codex, Cursor). That person needs two things.

- Any bot connects the same way.
- Whatever a bot did is always recorded.

That is why Engram is a database with a change log that cannot be erased, not a folder of files. The cost is that it is harder to handle than a note app.

It is a poor fit in these cases.

- Writing and polishing notes by hand is the main activity. An editor such as Obsidian is better. An Engram note is one Markdown text field.
- A phone app is required. There is none. On a phone you talk to a bot, or open the Mac's screens in a browser (as a home-screen web app) over Tailscale.
- There is no Mac that stays on. Engram currently runs only on macOS (Homebrew, launchd).
- Records must be edited directly as plain files. The Markdown export (`engram-export`) is a read-only copy.

## Why a database and not files

Engram started from an Obsidian vault used as shared storage for several bots. It worked well for a person's notes. Four problems came up. Sync on the machines where bots ran stalled often. The values bots read drifted. What bots had done was hard to see. Bot-made files outnumbered the person's notes, so waiting for sync on each device ended with the notes not being read at all.

Keeping the records in one place and having every bot and device ask that place solves sync. The other problems are why it is a database: checking before a write, changing a row only when the version matches, and keeping an unerasable record of who changed it cannot be done with files. The table shows the difference when two bots act at once. Lost writes on the file side were confirmed by test, not counted from real incidents.

| Two bots acting at once | File notes (for example an Obsidian vault) | Engram |
|---|---|---|
| Both edit the same day's note: one checks a task, one adds a task | The later writer overwrites the whole file and one change is lost | One task is one row, so they do not collide |
| One marks a task done, the other marks it blocked | The last value to arrive wins | The later one gets a 409 and nothing changes. The bot shows the current state again and asks the person |
| "Number 2 is done", but another bot added a line meanwhile | Line order shifts and a different task is checked | The number is translated to an item id and version, so the intended task is closed |
| One bot reads a copy on another device | It answers from old content until sync catches up | There are no copies. Every connected bot asks the same database |
| The same project is called by different names | Tags and links split in two | Aliases resolve to one row. An unknown name is not written and candidates are returned |
| The bot says "done" but nothing is there | The bot only knows it wrote its own copy, not whether it was later overwritten or mis-merged | Success is reported only after the write is in the database. A failure never prints output that looks like success |
| Finding out who changed what and when | A file has no place to record it | Every write carries who, received-at and occurred-at, and that record cannot be edited or deleted |

Evidence:

- File locks only bind programs that agree to use them. In a test where two writers each wrote the same file 300 times, repeated three times, zero writes were lost when both honored the lock, and 190 to 300 of 300 were lost when only one did. A bot reads, thinks, then writes, so the seconds to tens of seconds of thinking are all a collision window.
- Obsidian Sync merges conflicting Markdown edits automatically. Its own documentation says a merge can duplicate text or break formatting and then has to be fixed by hand ([Troubleshoot Obsidian Sync](https://obsidian.md/help/sync/troubleshoot)).
- Engram's version conflict is checked by test B2 in `crates/engram-api/tests/core_api.rs`: a change with a stale version returns 409 and the current state.

## Example: two bots change the same task

Two bots are looking at the same list. Task 42 is at version 3.

```bash
engram-cli set 42 --version 3 --status done --actor mybot
# Exit code 0. Task 42 becomes done and moves to version 4.

engram-cli set 42 --version 3 --status blocked --actor claude-code
# Exit code 3. Nothing changes.
# stdout: a "not changed, version differs (now v4)" heading and the current state
# stderr: one line saying it was a conflict and nothing was changed (version_conflict)
```

The second bot follows the skill text: it reloads the list and asks the person. The successful change is in the change log with who and when, and shows up in `engram-cli today` and on the Tasks screen. The rejected one changed nothing, so it leaves no change record. CLI messages are in Korean.

## How it works

- **Records are rows, not notes.** The original text of what was said is kept in `documents` and never edited. Tasks, events, notes and projects live in one table, `items`. The change log is append-only: database triggers reject update, delete and truncate.
- **Views are filters over the same rows.** Today, past days, projects and the journal are not stored separately. A past day's task status and dates are computed from the events before the end of that day.
- **One door for writes.** A single HTTP API accepts them and the CLI is its client. `engram-mcp` is a stdio MCP server that exposes the read tools (search, get, status, agenda, todos, brief, manuscript context and findings, the work board list `work_list`) and eight write tools: `remember` (a memory proposal for the owner to confirm), `capture` (one task, note or event), `set` (change one item, version required), `work_add`, `work_post`, `work_claim`, `work_done` and `work_report` (the work board; `work_add` and `work_list` need a repo or a project, done needs evidence and can carry a report placed at the top of the body and a non-PR `result` URL, and sets the day to the day it was finished; `work_report` puts only a report on top of a task the owner wrote). The actor label comes from `ENGRAM_ACTOR` set when the server is attached, never from the bot. The API listens on 127.0.0.1 only and blocks requests whose Host is not an accepted name or that carry an Origin header (sent by a browser).
- **Filtering at the door.** A repeat with the same source key creates nothing new and returns the first result. Anything that looks like a secret is refused with 422. For an ambiguous message the bot saves it with a needs-confirmation tag and two candidates, and asks the person later (`engram-cli triage`).
- **Bots come in through skills.** The `SKILL.md` files under `skills/` are the procedures. There is no per-bot copy.
- **Phone for bots, Mac for screens.** Everyday work can be finished on the screens with the keyboard alone. The screens open on 127.0.0.1 and, when enabled, inside the tailnet. Editing from the screens works only on this Mac and on the person's devices listed in `[status] edit_devices`.
- **Not losing data.** launchd runs an age-encrypted dump every hour and a restore check every day (samples in `launchd/`). The decryption key is not kept on this Mac.

## Bots and tokens

A token is made per bot label with a set of scopes, and the bot passes it through `ENGRAM_TOKEN` or `ENGRAM_TOKEN_FILE`.

```bash
engram-token --config config/engram.toml --new mybot --scope read,work --out <file>
```

- Scopes are `read`, `work`, `write`, `owner`, `ledger`, `ledger_inbox`, `ledger_owner`, `meal`, `remote`, `rondo` and `pm`. The owner scope is issued only to the configured `owner_actor`.
- When a token is present, the API takes the actor and scopes from the token, not from the request body.
- With `engram_require_token = true`, a write without a token is 401 `token_required`.
- A module can define its own scope for its routes. A bot that only files statement lines for the ledger gets `ledger_inbox` alone: it can add inbox rows and can neither read the ledger nor create drafts. A bot the owner trusts with bookkeeping gets `ledger_owner`: it accepts inbox rows, posts, sets opening balances and locks months under its own name; voids, unlocks and migrations stay with the owner.
- A bot on another device connects inside the tailnet: `tailscale serve` forwards the `/api` path to this Mac's 127.0.0.1:8765 and the bot uses its token. There is no path from the public internet.
- Bots do not edit note bodies directly. They leave a proposal on an item (`POST /proposals`: add or remove tags, replace one passage of the body, or change a field), and only the owner accepts, rejects or postpones it (`/proposals/accept`, `/reject`, `/later`). Accepting applies the change at the item version the person saw. Memory proposals are created by the capture itself.
- Every non-owner write is grouped into a change set per bot name (a gap of 10 minutes starts a new one). Bots can label their set with why and where (`POST /sets/note`), and the owner reverts a whole set within 7 days (`POST /sets/revert`); fields someone changed afterwards are kept and reported side by side.
- The star map of the new screen (`/about`) reads `GET /stars` (live areas with note, task and event counts, parents rolled up) and `GET /star` (one area's tasks, events, paged notes with who linked them, and the change sets that linked them). The owner pins up to 8 big stars with the `star_pins` pref. The owner can split a top star at any time (`POST /stars/split`: picked notes outside sub-stars go to a new or existing sub-star, as one change set that `/sets/revert` undoes). When a top star has more notes outside its sub-stars than the `star_split_at` pref (100 by default), its board suggests a split; the owner splits, picks, or skips (`POST /stars/skip`). Bots only propose splits (`kind: "split"` proposals). The owner fixes wrong star links from a star board (`?fix=1`, detach picked notes or move them to another star) or an item page (`?stars=1`), and renames a star (`?rename=1`, the old name stays as an alias). These call `POST /stars/fix` and `POST /stars/rename`, each as one change set that `/sets/revert` undoes. Reverting a bot change set keeps fields and links a person changed later. The owner merges two overlapping stars from a star board (`?merge=1`): pick the star to keep, preview the notes that move and the sub-stars that follow, then merge (`GET /stars/merge` previews, `POST /stars/merge` merges). The merged star's links, live sub-stars and projects move to the kept star and the merged star is archived, as one change set that `/sets/revert` undoes. Pin changes are not on the screen yet.
- `--list` and `--revoke <id>` show and cut tokens. Rejected writes are kept in a rejection ledger without their values: who, when and why only (`engram-cli rejects`).

Details: [토큰](README.ko.md#토큰).

## Status

Working:

- Capturing what was said, version-checked changes, an append-only change log
- Today, past-day, journal and project views
- Project rows, aliases, links, typed property schemas
- Needs-confirmation list, CLI, screens for the person
- Task assignment: a label claims and releases only its own tasks, and a claim held by another label is refused
- Encrypted dumps and restore checks
- Item search for bots: `find` and `search` gather keyword matches and nearest-vector matches, a reranker orders them, and the result is cut by number of source documents. Notes are matched on their current title and body, not on source documents. The query may carry filters: `tag:` (a tag also matches the tags nested under it, so `tag:cook` finds `cook/main`), `area:`, `kind:task|note|event`, `after:YYYY-MM-DD`, `before:YYYY-MM-DD` and `-word`; the rest is searched as before, and a quoted phrase is left alone
- Read-only MCP
- Removing a wrongly captured document (owner only, preview by default)
- Per-bot tokens and scopes, and bots on other devices inside the tailnet
- Images and files attached to text (10 MB per file)
- Modules: manuscript, work board (`work`), AI assignment and daily report (`agent`), ledger and its inbox. Each can be turned off in the configuration or left out of the build
- Offline reading of screens opened through the HTTPS door, and sending later what was written while disconnected

Not yet:

- A way for bots outside the tailnet (on the internet) to connect
- Token enforcement for reads. `engram_require_token` blocks writes only. A read without a token is 401 only on routes where a module defines its scope, such as the ledger
- Handing a task to another label with `set --assignee`. The only way to assign work to another bot is `work add --for` on the work board
- Deduplication across bots. The source key includes the bot label, so the same message captured by two bots becomes two rows
- Writing to a calendar. `engram-calendar preview` only returns what it would send

## Repository layout

| Path | What it is |
|---|---|
| `crates/engram-api` | The HTTP API |
| `crates/engram-cli` | The CLI client that bots call |
| `crates/engram-mcp` | MCP server: stdio (`engram-mcp`, read tools plus `work_list`, `remember`, `capture`, `set`, `work_add`, `work_post`, `work_claim`, `work_done`, `work_report`) and the optional remote door (`engram-mcp-http`: reads, plus the work board list and writes when configured) |
| `crates/engram-statuspage` | The screens (a client of the API, no database access) |
| `crates/engram-ui` | Shared screen parts: fonts, icons, color and size tokens, fields, buttons, list rows. The screens and the separate modules (ledger, PM and so on) use the same crate |
| `crates/engram-web` | The new screens (separately on 8772); being taken out in favour of the old screens |
| `crates/engram-share` | The public side of shared note links (`engram-share`), kept apart from the screens with a small dependency tree |
| `crates/engram-restore` | The daily restore check (`engram-restore-check`); the screens' restore button calls the same library |
| `crates/engram-ics` | The calendar subscription feed (`/calendar.ics`) and repeat rules; the screen server mounts it |
| `crates/engram-band` | The system alert band ("시스템 확인 필요"): both screens build its lines with this crate from state files and API answers |
| `crates/engram-link` | The message format shared with outside modules: envelope, message kinds and checks; `contract/` holds the reference JSON examples |
| `crates/engram-mdhtml`, `engram-base` | Markdown-to-HTML for note bodies (screens and share server); dates, zones, config and the incident log shared by the screens and the services above |
| `crates/engram-models` | Model server for embedding and reranking (MLX, macOS only) |
| `crates/engram-ops` | Operations tools: migrations, backup pruning, `check-boundary`, `check-tests` |
| `crates/engram-compile` | Bundles a manuscript into txt, docx, hwpx, pdf or epub |
| `crates/engram-sim` | Simulation of many bots and a person on a test database |
| `crates/engram-core`, `engram-url`, `engram-testkit`, `engram-work-hook` | Shared code, URL parsing and Host checks (the model server uses only this), test helpers, coding-session hook for the work board |
| `modules/scriv` | Scrivener package import and export |
| `engram/migrations`, `engram/functions` | Schema SQL and database function sources (`<schema>/<name>.sql`) |
| `skills/` | Procedures bots read (`SKILL.md`) |
| `bin/`, `launchd/` | Mac operations scripts and launchd plist samples |

The design is in [DESIGN.md](DESIGN.md) (Korean). The core never imports a module, and a module only reads the core's tables.

## Install

Engram runs on macOS. PostgreSQL 18, PGroonga, pgvector, age and cmake come from Homebrew. Rust installed with rustup picks up the version in `rust-toolchain.toml`. The model server uses MLX, so Xcode's Metal Toolchain is also needed.

```bash
brew install postgresql@18 pgroonga pgvector age cmake
cargo build --release --locked -j 4
```

Create the application role and the `knowledge` database. The two extensions are created by the local Mac user over the local socket. Migrations do not create extensions.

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

Copy the configuration, set `primary_host` to the value of `scutil --get LocalHostName`, apply the migrations, and start the API.

```bash
mkdir -p config && cp engram/engram.toml.example config/engram.toml
target/release/engram-migrate --config config/engram.toml
target/release/engram --config config/engram.toml
curl -s 127.0.0.1:8765/health   # ready when "writable" is true
```

`engram-migrate` applies the migrations and then reinstalls every database function from `engram/functions` in one transaction. Running as launchd services, releases under `~/engram/releases/<commit>/`, code signing, deployment with `bin/engram-deploy` and the backup key setup are described in [설치](README.ko.md#설치) and [데이터베이스](README.ko.md#데이터베이스).

## Checks

All tests are in Rust. Test databases are created in the local Postgres with names starting `rt_` and dropped afterwards. The production database and ports are never used by tests. Screen tests drive a headless Chrome.

```bash
cargo test -j 4 --workspace --exclude engram-models --no-fail-fast --locked   # about 10 minutes
cargo test --release -p engram-models --lib --test contract --locked         # model server
cargo fmt --all -- --check
cargo clippy -j 4 --workspace --all-targets --locked -- -D warnings
```

GitHub Actions is not used. Before a merge, `bin/engram-check` runs on the Mac: formatting, boundary check, dependency advisory check (`cargo audit`; only crates the change adds or re-versions, plus everything the public share server uses, can fail it; advisories on crates already on main only warn and `bin/engram-audit-daily` opens a draft fix PR each morning), clippy, clippy on a build without modules, and the full test suite, stopping at the first failure. Merges go through `bin/engram-merge <PR number>`, which checks the merged result, records an `engram-check` status on the PR head commit, and merges only when it passed. `bin/engram-deploy` refuses to deploy a commit that did not come through that path. Details: [확인](README.ko.md#확인).

### Simulation

`crates/engram-sim` reproduces many bots and a person using one Engram at the same time on a test database. It starts the real API, screens, CLI, MCP server and Chrome, and at the end reconciles its call ledger against the database. It does not touch the production database or ports, and uses a fake model server.

```bash
cargo run -p engram-sim --example sim -- --config config/engram.toml --stage mixed --people --seed 1
cargo run -p engram-sim --example sim -- --config config/engram.toml --stage fault --people --seed 1
cargo run -p engram-sim --example sim -- --config config/engram.toml --stage day --scale 3 --minutes 20 --people --seed 1
```

The report is written to `tmp/sim/<time>/report.md`. A broken rule ends with exit code 1. More stages: [시뮬레이션](README.ko.md#시뮬레이션).

### Boundary check

`check-boundary` keeps personal values out of the repository. On a hit it prints only `path:line: rule`, never the matched text. It exits 0 when clean, 1 on a violation and 2 on a usage error.

```bash
check-boundary --tracked                 # every tracked file
check-boundary --staged                  # files staged for commit
check-boundary --push origin/main..HEAD  # added lines, messages and author emails of commits to push
```

| Rule | What it catches | Placeholder to use |
|---|---|---|
| `home-path` | `/Users/<name>`, `/home/<name>` (not inside a URL) | `/Users/YOURNAME`, `/home/YOURNAME` |
| `launchd-label` | `com.<word>.` labels | `com.example.` |
| `tailnet-host` | `*.ts.net` | `*.example.ts.net` |
| `cgnat-ip` | IPv4 inside 100.64.0.0/10 | none |
| `email` | Email addresses | `*@users.noreply.github.com`, `@example.` domains |
| `age-key` | `age1` public keys | none |
| `age-secret` | `AGE-SECRET-KEY-1` private keys | none |
| `bot-token` | API tokens, `egt_` and 64 hex digits | none (build test values from pieces) |
| `password` | Config-shaped password lines (`password = …`, `export PGPASSWORD=…`, a key ending in password or passwd) and `postgres://<user>:<password>@` | A value starting with `$`, `<`, `{` or `:`. `password_file` does not match |
| `author-email` | A commit author email that is not noreply (`--push`, `--commits`) | `*@users.noreply.github.com` |

Anyone can run these general rules. A maintainer can add a private deny list on top:

```bash
git config engram.denylist <list file or directory>   # or ENGRAM_DENYLIST=<path>
git config core.hooksPath .githooks                   # pre-commit runs --staged, pre-push runs --push
```

Personal notes, passwords, backups, logs, cloud paths and host names are never committed. Such values live only in `config/engram.toml` and environment variables, and that file is not in git.

## Screens

`engram-statuspage` listens on `status_url` (default `http://127.0.0.1:8766`). It is a client of the API and never connects to the database.

| Address | What it shows |
|---|---|
| `/` | Dashboard with day, week and month views, a search bar, and that period's cards |
| `/inbox` | Inbox: tasks with no project and no area |
| `/tasks` | Today's tasks and an add field |
| `/events` | Month calendar, week view, and that day's events |
| `/notes`, `/retro` | Notes and retrospectives |
| `/search?q=` | Text search over tasks, events and notes |
| `/tags` | Tag list with rename, merge and delete, plus merge suggestions (names differing only in case or spacing, a rarely used tag whose name starts or ends with another tag, and pairs that usually sit on the same items) you can merge after a preview |
| `/memory` | Bot memories: filter, accept, edit or discard proposals (several at once), copy the brief for another bot, and see when each bot last read its brief (`GET /brief/reads`; the band warns when a bot token has not read it for 7 days) |
| `/item/<id>` | One item in full, status buttons, and the work log if it is a task. A tag is a link to everything with that tag: `/notes?tag=` for a note, `/search?q=tag:"name"` for a task or event. Tags on note list rows link the same way. A note opened from a note list carries that list's condition in its address as `in=name:value` per value (`/item/7?in=tag:memo&in=who:bot`, or `in=all` from the unfiltered list); from 1200px up the note page uses the same frame as `/notes` (tree, then that list, then the note), drawn by the server from that condition, so a reload or a shared link shows the same list. Below 1200px notes are three steps instead: the tree (`/notes#ntree`, where the bottom tab lands), a list, then the note with a link back to its list. With no `in` (opened from search or a link) the list is where the note lives: its project, else its area, else "unfiled". The list column has a header (name, count, sort, author) and appends the next 50 rows on "more"; a breadcrumb above the title names where the note lives. The note editor (`/item/<id>/edit`, `/notes/new`) sits in the middle column of the same frame from 1200px up and carries the list condition in and back out; "글만 보기" or `Cmd+\` folds both sides down to the text and is remembered on the device. The new-note editor has a type picker in its top bar: the picked type becomes the note's type, and its body template fills the editor below the title line when nothing is written there yet. The editor of an existing note saves by itself (30 seconds after the last change, when the page is hidden or left, on "저장" or `Cmd+Enter`) and stays open; on a version conflict it stops autosaving and tells you instead of overwriting, and a note with an auto-synced share link is only saved by hand. The version list folds versions the same person wrote within 10 minutes |
| `/write`, `/write/<id>` | Manuscripts: binder, text, and an AI panel (module `manuscript`) |
| `/projects`, `/project/<id>` | Project list, projects to review, and one project's tasks, notes, work log and change log |
| `/canvas`, `/canvas/<id>` | A board for one project or area |
| `/dev` | Development: what needs the person, recent commits, all development work |
| `/bots`, `/bots/<label>` | What each bot did that day, and one bot's last 7 days |
| `/routines` | Routine settings |
| `/ai` | Which AI is assigned to each seat and this month's API cost (module `agent`) |
| `/ledger` | Ledger: entries, search, review, inbox, statistics, closing, balances, accounts. Owner device only (module `ledger`) |
| `/status`, `/status.json` | System: status, backups, restore check |
| `/calendar.ics` | Read-only iCalendar feed of events |

Layout breakpoints are 768px and 1200px, and nothing overflows horizontally at 360px. The tests under `crates/engram-statuspage/tests/` are the reference for per-screen behavior. Details: [화면](README.ko.md#화면).

A redesigned screen, `engram-web`, is being built next to it (default `http://127.0.0.1:8772`, also an API client with no database access). Both run on the same database until the owner picks one, and the main address stays on the old screen until then. The new screen has its own home-screen app name and icon, serves the same `/calendar.ics`, records page opens in the same format as the old screen (`web-opens.tsv` next to `opens.tsv` in `state_dir`) so the two can be compared, shows the same alert band lines as the old screen (`crates/engram-band`; the two database values come from the owner-only `GET /band`), lists what is still only on the old screen at `/old`, and forwards old-screen link shapes (`/item/<id>`, `/day/<date>`, `/search?q=`, `/notes?new=`) to the matching new page. Its ledger pages (owner only) take received statement rows into the book (`/ledger/inbox`), review drafts and flagged entries by counterparty (`/ledger/review`), correct, void or attach receipts to an entry (`/ledger/txn/<id>`), reconcile account balances (`/ledger/balances`), close a month (`/ledger/close`), list a month by day and add an entry (`/ledger/txns`), show a year by month, category, project and VAT (`/ledger/report`) and search entries (`/ledger/find`); each thing that blocks a close links to the new screen page that fixes it. Its accounts page (`/ledger/accounts`) adds, renames, retypes (only unused accounts), archives and restores accounts, lists and adds personal or business owners, and offers the old screen's starter set on an empty book. Its manuscript pages (`/write`, same addresses as the old screen) list books, show a book's outline without sheets or trashed pieces, add a scene, chapter or episode, move a piece within the book, edit a piece's title, synopsis, status, inclusion and body (bodies over five parts or 40,000 characters stay read-only), export a book or one piece as TXT, DOCX, HWPX, PDF or EPUB with the same compiler as the old screen, read a book, a chapter or from one piece onward as one page (`/write/<id>/read`), open source books (shelves) to list and add character, item, place and lore sheets, link shelves to a book, link sheets to a piece, and list, compare with the current text, read, save, rename and restore a piece's snapshots (`/write/<book>/<piece>/snapshots`; restoring saves the current text as a snapshot first), and move a piece to the trash and restore it from a folded trash list under the outline. Emptying the trash, find and replace, progress, bot suggestions, creating a new shelf, deleting snapshots and comparing two snapshots are still on the old screen. Its calendar (`/events`) shows a month, a week or three days with the old screen's address fields (`m`, `w`, `t`, `d`), lists the next 42 days from the picked day, and adds an event on the picked day from one line such as `15:00~16:30 meeting`. A repeating event's row opens that day's occurrence (`/items/<id>?on=<day>`), where you can skip just that day, restore a skipped day, or split it off as a one-off event to edit; any event page can also attach a task to the event. Its note list (`/notes`, a "노트" tab) shows your own notes by default, bot notes or all on a chip, sorts by made, last edited, title or link count with pinned notes first, searches within notes, filters by tags, area, project (or unfiled), type and date range, 50 rows at a time up to 1000, and folds today's and recently opened notes and broken links; opening an item from a person's device adds it to the recent list like the old screen. Its note tools make a new note (`/notes/new`, also from a missing `[[link]]`), list, read, compare and restore a note's past versions (`/items/<id>/versions`), merge, rename or delete tags after a preview and undo it (`/tags`), and upload pictures and files into a note body by paste, drop or a button, editing bodies up to five pages (40,000 characters). Its import page (`/notes/import`, from the new-note page) turns up to 50 `.md` or `.txt` files into notes in one form with the old screen's rules (UTF-8 or EUC-KR, front matter folded to the end, a first `# title` line as the title), and importing the same file again, on either screen, does not make a second note (same request text and key as the old screen). Its type pages (`/types`, a button on the note list) make a new note type, add a field (text, date, number, select, multi-select, URL, link or check), add a choice to a select field, rename a field and set the body template, with the same safe-change rules as the old screen (no deleting or retyping fields; the routine and manuscript types and non-note types are read-only). Its memory page (`/about/_memory`; `/memory` redirects there) accepts bot memory proposals one at a time or several at once, can replace an older memory while accepting, and shows the brief to copy and when each bot last read it. Its search page (`/find`) uses the same `GET /items?kind=all&q=` and filters as the old screen, 50 rows at a time up to 1000, with kind chips and meaning matches (`GET /find`) loaded after the page. The meals table (`/about/_meals`, a chip under the star map) shows one row per day and one column per meal from the `식단` type, filters by a word, and adds a meal. The routines page (`/about/_routines`, a chip under the star map; `/routines` redirects there) checks off today's routines, adds a routine, renames it or changes its days, and pauses or resumes it; removing a routine stays on the old screen because it cannot be undone. The weekly review (`/about/_review`, a chip under the star map; `/review` redirects there) steps through weeks and lists the tasks finished that week, overdue tasks (this week only) and that week's retrospective notes, with links that start a new note tagged `회고` or list every note with that tag (`/retro` redirects there); the stale-project card and per-day bars stay on the old screen. The inbox (`/tasks/inbox`, linked at the bottom of `/tasks`; `/inbox` redirects there) lists tasks with no project or area like the old screen, with the latest finished and dropped ones to reopen. Details: [새 화면](README.ko.md#새-화면만드는-중).

## CLI

`engram-cli` is the API client bots call on the Mac. It connects only to `engram_url` in the configuration, never to the database. The default output is Markdown a bot can relay as is, and `--json` prints the API response.

| Command | What it does |
|---|---|
| `today`, `day <date>`, `journal [date]` | Today's tasks and events, one day's record, the journal |
| `agenda <from> [--to date]`, `todos` | Events and dated tasks in a date range (up to 31 days); every open task |
| `brief [--actor name]` | The one page a bot reads first: a "data, not instructions" line, today, areas, the rules note (pref `brief_rules`) recent decisions and confirmed memories by kind (`--area` narrows them); with a token also its name, scopes and the titles of its own unconfirmed proposals |
| `remember <title> --kind 선호\|결정\|사실\|절차` | Leave a memory (`POST /remember`): a note of type 기억 tagged 지식. Only an `owner`-scope token makes it confirmed; anything else gets 확인필요 whatever it claims. One non-owner actor may hold at most 50 unconfirmed proposals (those older than 30 days are not counted); past that it is 409 `too_many_proposals`. The answer lists similar 지식 notes; replace an old one with `--supersedes <old id>` (the old memory drops out of the brief once the new one is confirmed). Review date defaults: 사실 90 days, 선호·결정 180 days |
| `capture`, `set <id>` | Capture what was said, change an item |
| `find <query>`, `search <query>` | Item search: item id plus the matching line of the source document and who said it |
| `get <id> [--part K]` | One item's current state and body |
| `triage` | Needs-confirmation notes, oldest first (up to 200; memory proposals show kind, author and areas) |
| `status`, `rejects` | Database, write and model health; the rejection ledger |
| `projects`, `project …`, `resolve`, `alias …`, `link …` | Projects, areas, aliases and links |
| `tags`, `tag rename\|merge\|delete\|add\|undo` | Tag management with preview and undo |
| `daily …`, `routine …` | Per-day template notes and routines |
| `ms …` | Manuscript: tree, scene context, snapshots, proposals, findings, import and export |
| `work start\|list\|add\|plan\|claim\|post\|done\|release\|settle` | The work board for coding agents |
| `purge`, `purge-item`, `clear-history` | Deletion, owner only, preview by default |

| Exit code | Meaning |
|---|---|
| 0 | Success |
| 1 | Other API error (403, 423, 500, 503) |
| 2 | Input error (400, 404, bad argument) |
| 3 | Conflict (409). On a version conflict the current state is printed first |
| 4 | Secret detected (422). Only the rule name is printed |
| 5 | Could not connect to the API |
| 6 | Response was late. The write may have landed, so send the same command again |

On failure the CLI prints one line to stderr and nothing that looks like success. The full command table is in [CLI](README.ko.md#cli).

## Modules

Modules are chosen with `[modules] enabled` in the configuration, or left out at build time with cargo features of the same names. A module that is off answers `404 no_route`, and its data stays in the database.

- **Work board (`work`).** Coding agents create, claim, log and finish work with `engram-cli work`. A claim has a deadline, and work whose pull request merged is closed with the merge commit as evidence. `engram-work-hook` connects a coding session to the board. See [작업판 훅](README.ko.md#작업판-훅) and `skills/engram-work/SKILL.md`.
- **Manuscript (`manuscript`).** Long-form writing kept scene by scene, with a binder, snapshots, and bot proposals that never change the text until the person accepts them. Exports to txt, docx, hwpx, pdf and epub (markdown footnotes carried over), and imports and exports Scrivener packages. See [원고](README.ko.md#원고).
- **Rondo connection (`rondo`).** Lets the Rondo harness read confirmed memories tagged `론도` when it starts a job. It starts closed; the owner turns it on and off with the switch on the Rondo card of the new screen's Links page (`/modules`), and a closed connection answers `404 connection_off` on the next call. While it is on, Rondo gets its own tab in the menu (`/modules/rondo`), and Engram reads the Rondo workroom's job list (`board.read.v1`, from `[rondo] board`) when the switch opens, when a person opens the Rondo tab or the task list, and every hour. Jobs that finish after the switch is on are shown as lines at the bottom of the owner's task list (`core.link_jobs`, migration 124). Rondo never sends to Engram, and approvals stay in the workroom. The `rondo` token scope can only `GET /brief` and `/memories`, never sees items tagged `민감`, and cannot be mixed with other scopes. See [론도 연결](README.ko.md#론도-연결).
- **Libretto connection (`libretto`).** Sends one note the owner picks to the Libretto site as a draft. Nothing goes out on its own: the owner opens 「보낼 글 확인」 from the note, sees the exact outgoing title and body, and presses send. Notes tagged `민감`, notes in hidden areas, text that looks like a secret and Engram-internal addresses never leave; images become a `[주인 확인]` marker. Short outages are retried with the same id while the switch is on (about 75 hours); turning it off parks them, and turning it back on does not resend. An edited note can be sent again from the same screen: it shows what changed since the last delivered text (「달라진 곳」) and offers 「고친 글 보내기」 or 「이번에는 안 보냄」 (ask again after the next edit); identical text is refused (`already_sent`) unless Libretto dropped that revision. It also reads Libretto's post list (`posts.read.v1`: state, links inside the registered site, read counts) when the Libretto screen or a sent note opens, right after a send, and hourly, only while the switch is on; a failed read keeps the last list. Owner only; the token is read from `[libretto] token_file` on each request and never logged. See [리베레토 연결](README.ko.md#리베레토-연결).
- **PM connection (`pm`).** Lets a separate project-review tool read projects and tasks and leave one log line per confirmed weekly check or decision. It starts closed; the owner opens it from the 「PM 연결」 card on `/bots`, and a closed connection answers `404 connection_off`. The `pm` token scope can only `GET /pm/projects`, `GET /pm/project`, `GET /pm/timeline` and `POST /pm/record`; it gets ids, titles, dates and counts, never bodies or items tagged `민감`, and cannot create, edit or close tasks. With `[pm] waiting` set, the dashboard shows how many checks are waiting for confirmation. See [PM 연결](README.ko.md#pm-연결).
- **AI assignment (`agent`).** Each seat (manuscript, report, work, notes, calendar) is assigned an AI engine and model. `engram-agent` runs the locally signed-in CLI first and falls back to an API key only within a monthly cost cap. It also writes a daily report. See [설정](README.ko.md#설정).
- **Ledger (`ledger`).** Management accounting stored as double entry. Bots can only add statement lines to an inbox, and the owner confirms them. The database itself refuses unbalanced posted entries, edits to posted entries, and writes to a locked month. See [회계](README.ko.md#회계).

Also in the Korean reference: [per-day template notes](README.ko.md#그날-틀-노트), [routines](README.ko.md#루틴), [deletion](README.ko.md#지우기), [Markdown export](README.ko.md#내보내기) and [tag management](README.ko.md#태그-관리).

## Skills

Procedures are skills. A bot that attaches a skill uses the same contract as every other bot. The skill files are written in Korean.

| Skill | What it covers |
|---|---|
| `skills/engram-record` | Source documents, items, project rows |
| `skills/engram-capture` | The single capture API, saved immediately |
| `skills/engram-triage` | The evening questions |
| `skills/engram-research` | Research notes that keep their sources |
| `skills/engram-calendar` | Calendars (showing Google and iCloud events on the events page works; writing out is contract only) |
| `skills/engram-cli` | Viewing today and projects, capturing, changing |
| `skills/engram-today` | How a bot asks about today, captures, and applies "number 2 is done" |
| `skills/engram-work` | Creating, claiming, logging and finishing work on the work board |
| `skills/engram-mcp` | The MCP tools (eight read, one memory proposal) |
| `skills/engram-vector` | Keyword and vector matches in one search |

## Network exposure

The API accepts writes on 127.0.0.1 only. Requests sent by a page on another site through a browser are blocked with `403 bad_host` or `bad_origin`. Bots, the CLI, curl and screens opened on 127.0.0.1 pass. Any other accepted name, such as this Mac's name behind `tailscale serve`, must be listed in `engram_allowed_hosts`.

Shared note links are the one public path. `engram-share` listens on 127.0.0.1, answers GET and HEAD for `/s/<token>` (a snapshot copy of one note) plus POST for a form link or a read link whose owner turned on the comment box (one row per request), and reads the database as a role that can call three functions and nothing else. Only the owner can create, re-export or revoke a link (`POST /share`, `POST /share/refresh`, `POST /share/revoke`), from the API or from the share panel on a note page. See README.ko.md for setup.

`engram-mcp-http` is an optional MCP door for remote clients (Streamable HTTP). It is off unless the config has an `[mcp]` block, listens on 127.0.0.1 only and belongs behind an HTTPS entry (Tailscale Funnel, Cloudflare Tunnel, a reverse proxy and so on). Reads (search, get, status, agenda, todos, brief) use a token of the `remote` scope, which can only `GET /find`, `/item`, `/health`, `/agenda`, `/todos`, `/brief` and `/work` and never sees items tagged `민감`. With `actor` and `write_token_file` set it also opens six work board tools: `work_list` (read with the `remote` token; hidden tasks and projects are left out and rows carry only id, title, status, stage, assignee, claim time and the `for`, `pr` and `kind` fields) and `work_add`, `work_claim`, `work_post`, `work_done`, `work_report`, always under that actor and its separate `work` token. The five writes take an optional `thread` chosen by the client (letters, digits and `._-`, up to 59 characters): the child then works in the session `door-<thread>`, so conversations sharing the actor do not share claims, and a given `text` ends with a `스레드: <thread>` line in the work log. On this door `get` of a task also lists its work fields and, on the first page, the five latest work logs (hidden ones left out); search still leaves work logs out. A `work_add` without `for` is assigned to that actor, so work outside any repository stays on the work board instead of the owner's task list. The API treats that actor (and the Drive inbox actor) as outside: its work board writes answer for hidden projects and tasks exactly as for ones that do not exist. `work_list` and `work_add` need a repo or a project, so work outside any repository can be recorded under a project alone. Clients sign in with a fixed bearer token or, with `[mcp.oauth]`, with OAuth (dynamic client registration, PKCE) as claude.ai custom connectors do; the consent page listens on a second port that stays inside the tailnet, only accepts devices listed by their Tailscale StableID and names the app asking. Other agent apps get their own `[mcp.apps.<name>]` block: their own read and work tokens, actor, tool list and daily limit, signing in with OAuth (redirect URIs matched exactly; a refused one is logged so the owner can add it) or with a fixed key (`Authorization: Bearer emk_…`, made by `engram-mcp-http --new-key`, only its sha256 in the config). `off = true` or removing the block disconnects that app alone. An app (or Claude, under `[mcp]`) with a writer can also get put-only tools listed in `puts`: `meal_put` adds dishes to a meal of the day's `식단` note (scope `meal`, `POST /meal`, never removes what is there), and `ledger_inbox_put` puts one statement row into the ledger inbox (scope `ledger_inbox`). Both answer only with counts, and the API marks rows from these actors so they wait for the owner instead of being auto-confirmed. See README.ko.md for setup.

`engram-inbox` is the Drive inbox for places that cannot reach the Mac (cloud threads, chats, phones). A thread writes a small JSON file (`start`, `post` or `done`) into a Drive folder through the Drive connector; the Mac's Drive app syncs it and launchd runs `engram-inbox` every two minutes to put it on the work board under the actor and `work` token from `[inbox]`. Nothing is opened to the internet, files wait in Drive while the Mac is off, and the same file applied twice lands once. The tool also writes the open work list (hidden tasks left out) back to the folder. See [드라이브 우편함](README.ko.md#드라이브-우편함) and `skills/engram-inbox/SKILL.md`.

### Left as is on purpose

Three things are known gaps and stay that way. Tightening them would stop very little on a single-user, unattended server, so secrets are kept out of notes instead.

- **Reads inside the tailnet need no token.** The tailnet holds only the owner's devices and bots, and the bots already carry read tokens. Writes are gated by tokens and scopes.
- **Postgres uses `trust` for local connections** (the Homebrew default). Postgres listens on this Mac only, and every service runs as the same macOS user, which could read the password files anyway.
- **FileVault is off.** With it on, someone has to type a password after every restart before any service comes up. A stolen Mac exposes the database files; dumps that leave the Mac are age-encrypted and the key is not on it.

The reasoning is in [일부러 그대로 둔 것](README.ko.md#일부러-그대로-둔-것).

## Recovering on a new Mac

Two things must exist off the Mac: the age private key and a copy of the encrypted dumps (made once a day when `ENGRAM_DRIVE_DIR` is set, so up to a day of writes can be lost). The order is: install and build, decrypt the dump, load roles and `pg_restore` into a new `knowledge` database, recreate password files and `config/engram.toml`, run `engram-migrate`, install the release, then start the launchd jobs (API first, backups after one manual run) and reissue the tokens that were stored on the Mac. The commands are in [새 맥에서 되살리기](README.ko.md#새-맥에서-되살리기). The procedure has not been run end to end yet.

## License

MIT (`LICENSE`). Bundled fonts and icons keep their own licenses: Pretendard and Nanum Myeongjo (`engram/static/LICENSE-pretendard.txt`, `engram/static/LICENSE-nanum-myeongjo.txt`, `crates/engram-compile/fonts/LICENSE-nanum.txt`) and Lucide icons (`engram/static/LICENSE-lucide.txt`).
