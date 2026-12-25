-- 117: 봇 묶음(core.change_sets). 봇이 한 번 돌며 바꾼 것을 묶음 하나로 남기고, 사람이 묶음째 되돌린다.
-- 주인 쓰기(engram.owner)가 아닌 항목 변경(core.item_events)과 연결 변경(core.link_events, 글 속 언급은 빼고)에
-- 트리거가 묶음 번호를 붙인다. 같은 이름표가 10분 안에 다시 쓰면 같은 묶음이다. 왜(why)와 어디서(source)는 봇이 나중에 적는다.
-- 되돌리기(core.set_revert)는 7일 안의 묶음만 한다. 그 뒤 다른 쓰기가 같은 칸을 고쳤으면 그 칸은 두고 두 값을 kept 에 남긴다.
-- 지금 있는 변경에는 번호를 붙이지 않는다(누가 주인 쓰기였는지 옛 기록에 없다). 함수와 트리거는 engram/functions/core/set_*.sql.
create table core.change_sets (
  id          bigint generated always as identity primary key,
  actor       text not null check (actor <> ''),
  why         text check (why <> '' and length(why) <= 500),
  source      text check (source <> '' and length(source) <= 200),
  started_at  timestamptz not null default now(),
  last_at     timestamptz not null default now(),
  changes     integer not null default 0 check (changes >= 0),
  reverted_at timestamptz,
  reverted_by text check (reverted_by <> ''),
  kept        jsonb check (jsonb_typeof(kept) = 'array'),
  check ((reverted_at is null) = (reverted_by is null))
);
create index change_sets_actor on core.change_sets (actor, last_at desc);
create index change_sets_last on core.change_sets (last_at desc);

alter table core.item_events add column set_id bigint references core.change_sets (id);
create index item_events_set on core.item_events (set_id, item_id, version) where set_id is not null;
alter table core.link_events add column set_id bigint references core.change_sets (id);
create index link_events_set on core.link_events (set_id) where set_id is not null;
