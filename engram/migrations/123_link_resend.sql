-- 123: 고친 노트를 리베레토로 다시 보내기. 받은 줄(core.link_sends 의 done)에 「이번에는 안 보냄」으로 넘긴 노트 판을 적는다.
-- 다시 보내는 글은 형식 그대로다(engram-link draft.put.v1, 같은 doc, 다음 rev, 새 메시지 id). 리베레토가 거기서 고친 것이
-- 없으면 초안을 바꾸고(accepted), 있으면 덮지 않고 곁에 둔다(held). 공개한 글은 리베레토에서 「공개」를 누를 때까지 그대로다.
-- 막는 것은 마지막으로 받은 글과 제목, 본문이 똑같을 때만이다(already_sent). 리베레토 글 목록에서 그 글을 버렸으면 같은 글도 간다.
-- skip_version: 주인이 「이번에는 안 보냄」을 누를 때 본 노트 판. 노트가 이보다 새 판이 되면 리베레토 화면의 「손볼 글」에 다시 나온다.
-- 함수는 engram/functions/core/link_send_new.sql(막는 것), link_send_same.sql, link_send_skip.sql, link_resends.sql.
-- 되돌릴 때: 옛 릴리스를 깔고 engram/functions 를 옛 커밋으로 맞춰 --functions-only(link_send_new 가 이미 받은 노트를 모두 막는 판)를
--   한 뒤
--   drop function core.link_send_same(text, bigint, text, text), core.link_send_skip(text, integer, text, text, bigint, integer),
--     core.link_resends(text, bigint, integer);
--   alter table core.link_sends drop column skip_version;
--   보낸 기록과 리베레토의 글은 그대로다. 「이번에는 안 보냄」으로 넘긴 판만 사라진다.

alter table core.link_sends add column skip_version integer check (skip_version >= 1);
