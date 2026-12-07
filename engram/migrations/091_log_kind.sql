-- 091: 작업일지를 노트에서 떼어 새 종류 log 로 둔다. 노트는 사람이 쓰는 글만 남는다.
-- 작업일지는 지금까지 kind note + 태그 작업일지였다. 같은 행의 kind 만 log 로 바꾸므로 번호, [[#번호]] 링크,
-- 연결(links), 바뀐 기록(item_events), 원문(documents)은 그대로다. 태그 작업일지도 그대로 남는다.
-- 노트 목록, 화면 검색, 날짜 보기, 캔버스는 kind note 만 읽어 작업일지가 저절로 빠진다. 찾기(/find)와 연결(백링크)은 함수 파일에서 뺀다.
-- 옮긴 행은 ops.kind_moves 에 남긴다. 되돌릴 때(옛 실행 파일로 돌아가기 전에 먼저):
--   begin;
--   alter table core.items disable trigger items_kind_fixed;
--   update core.items i set kind = m.from_kind from ops.kind_moves m where m.item_id = i.id and i.kind = m.to_kind;
--   alter table core.items enable trigger items_kind_fixed;
--   update core.link_kinds set from_kinds = array_remove(from_kinds, 'log'), to_kinds = array_remove(to_kinds, 'log');
--   commit;
-- 그 뒤 옛 릴리스를 깔고 옛 함수 폴더로 --functions-only. note_list 는 인자가 하나 늘었으니
-- drop function core.note_list(text[], text, integer, integer, text, text, text); 도 그 전에 한다.

-- 종류 검사. 함수 파일(core.kinds)은 마이그레이션 뒤에 깔리므로 여기서는 글자로 적는다.
alter table core.items drop constraint items_kind_check;
alter table core.items add constraint items_kind_check check (kind in ('task', 'event', 'note', 'project', 'log'));

-- 연결 종류가 노트를 받던 곳은 작업일지도 받는다(관련, 출처, 본문 언급 등). 원고 글 전용 연결(in, cast, setting)은 그대로.
update core.link_kinds set from_kinds = from_kinds || '{log}'
 where 'note' = any (from_kinds) and not 'log' = any (from_kinds) and name not in ('in', 'cast', 'setting');
update core.link_kinds set to_kinds = to_kinds || '{log}'
 where 'note' = any (to_kinds) and not 'log' = any (to_kinds) and name not in ('in', 'cast', 'setting');

-- note_list 에 종류 인자(p_kind, 기본 note)가 붙는다. 새 모양은 engram/functions/core/note_list.sql.
drop function if exists core.note_list(text[], text, integer, integer, text, text);

create table ops.kind_moves (
  item_id   bigint not null references core.items (id),
  from_kind text not null,
  to_kind   text not null,
  moved_at  timestamptz not null default now(),
  primary key (item_id, moved_at)
);

-- 옮길 대상: 태그 작업일지가 붙은 노트 전부(쓴 사람 무관). 원고 글처럼 틀(type)이 있는 노트는 그대로 둔다.
insert into ops.kind_moves (item_id, from_kind, to_kind)
select i.id, 'note', 'log' from core.items i
 where i.kind = 'note' and i.type is null and '작업일지' = any (i.tags);

alter table core.items disable trigger items_kind_fixed;
update core.items i set kind = 'log'
  from ops.kind_moves m
 where m.item_id = i.id and m.to_kind = 'log' and i.kind = 'note';
alter table core.items enable trigger items_kind_fixed;
