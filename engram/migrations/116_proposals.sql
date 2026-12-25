-- 116: 일반 제안(core.proposals). 봇이 항목 하나에 대해 「이렇게 바꿀까요」를 남기고 사람이 받아들이기, 그대로 두기, 나중에를 고른다.
-- 원고 제안(manuscript.proposals)과 같은 모양을 코어로 넓힌 것이다(원고는 끌 수 있는 모듈이라 코어가 기댈 수 없다).
-- 종류(kind):
--   memory  봇이 남긴 기억(확인필요 태그). 받아들이면 확인필요를 떼고, 그대로 두면 그 기억을 그만둠으로 둔다.
--   tags    태그 더하기·빼기 {"add": [...], "remove": [...]}
--   text    본문 한 곳 바꾸기 {"find": "...", "replace": "..."}. 찾는 글이 본문에 꼭 한 번 있어야 한다
--   change  칸 바꾸기 {"title"|"day"|"starts_at"|"props": ...}. PUT /item 의 changes 와 같은 이름
-- 받아들이기는 사람이 화면에서 본 항목 판으로 core.update_item 을 부른다(그사이 바뀌었으면 version_conflict).
-- 「나중에」는 later_until 까지 목록에서 뺀다(다음 날 8시). 함수는 engram/functions/core/proposal*.sql, propose.sql.
create table core.proposals (
  id            bigint generated always as identity primary key,
  item_id       bigint not null references core.items (id) on delete cascade,
  kind          text not null check (kind in ('memory', 'tags', 'text', 'change')),
  change        jsonb not null default '{}' check (jsonb_typeof(change) = 'object'),
  why           text check (why <> ''),
  base_version  integer not null,
  status        text not null default 'open' check (status in ('open', 'accepted', 'rejected')),
  later_until   timestamptz,
  actor         text not null check (actor <> ''),
  source_key    text unique check (source_key <> ''),
  created_at    timestamptz not null default now(),
  decided_by    text,
  decided_at    timestamptz,
  decision_note text,
  applied       jsonb,
  check ((status = 'open') = (decided_by is null))
);
create index proposals_open on core.proposals (id) where status = 'open';
create index proposals_item on core.proposals (item_id, id);
-- 기억 하나에 기억 제안은 하나다(같은 접수를 다시 보내도 둘이 생기지 않는다)
create unique index proposals_memory_once on core.proposals (item_id) where kind = 'memory';

-- 지금 남아 있는 기억 제안(확인필요가 붙은 살아 있는 틀 「기억」 노트)을 옮겨 둔다. 원래 노트는 그대로다.
insert into core.proposals (item_id, kind, base_version, actor, created_at)
select s.id, 'memory', s.version, coalesce(nullif(s.created_by, ''), 'unknown'), s.occurred_at
  from core.state_at('infinity') s join core.items i on i.id = s.id
 where s.kind = 'note' and s.status = 'active' and i.type = '기억' and '확인필요' = any(s.tags)
 order by s.occurred_at, s.id
on conflict do nothing;
