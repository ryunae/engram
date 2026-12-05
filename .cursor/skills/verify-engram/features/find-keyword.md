# Find by keyword

Find by keyword returns items whose source text matches a query. With models off (verification default), results are keyword-only and may be marked partial; that is still a valid user path.

## Sub-features

- `find-hit` after capturing a distinctive title returns a row with that item id.
- `find-miss` for a nonsense token prints `없음` (exit `0`).
- `search-alias` `engram-cli search` is the same item search as `find`.

## How to get to it (user POV)

- Ask a bot to look something up; the bot runs `engram-cli find <질의>` or `search <질의>`.
- The bot treats a leading “모델이 멈춰 키워드로 찾은 결과예요” line as keyword-only, not as empty.

## Driving it with verify-engram

Preconditions:

- `verify-engram doctor` is OK.
- A captured item whose title/text includes the unique token `VerifyFindToken-<RUN_ID>` (capture a note or task first).

- **Capture seed.** Capture a note whose `text` and `title` include `VerifyFindToken-<RUN_ID>`.
- **Find hit.** Run `verify-engram evidence find-hit -- verify-engram cli -- find VerifyFindToken-<RUN_ID>`. Exit code `0`; stdout contains the token and an `id` line for the item. Partial keyword banner is allowed.
- **Miss.** Run `verify-engram evidence find-miss -- verify-engram cli -- find zzznofindtoken99999`. Exit code `0`; stdout contains `없음`.

## Gotchas

- Verification config sets `models = false`; do not fail the feature because embed/rerank are off.
- `GET /search` path search is a different API surface — do not use it as proof for this CLI feature.
- Empty string queries are input errors; use a real token.
