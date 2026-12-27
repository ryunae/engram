-- 121: 별 합치기 기록(core.star_merges). 주인이 겹치는 별(영역) 둘 가운데 하나(from)를 다른 하나(into)에 합친 것 하나가 한 줄이다.
-- 합치기 하나는 묶음(core.change_sets) 하나라 줄은 그 묶음 번호로 잇는다. 되돌리면 묶음의 reverted_at 이 차고 줄은 남는다
-- (읽는 쪽은 되돌리지 않은 묶음의 줄만 본다). 그래서 되돌리기가 이 표를 고칠 일이 없다.
-- 읽는 곳: 고정한 큰 별(설정 star_pins)이 합쳐졌으면 지도가 그 자리를 합친 별에 준다(core.star_map), 보관된 별 판이 합친 별로
-- 안내한다(core.star_page), 뒤에 한 합치기가 남아 있으면 앞 합치기를 먼저 되돌리지 못한다(core.set_revert).
-- 함수는 engram/functions/core/star_merge.sql, star_merge_plan.sql, star_merged_into.sql.
-- 되돌릴 때: 옛 릴리스를 깐 뒤
--   drop table core.star_merges;
--   drop function core.star_merge(text, integer, text, bigint, bigint, text), core.star_merge_plan(bigint, bigint, integer, date),
--     core.star_merged_into(bigint);
--   그다음 engram/functions 를 옛 커밋으로 맞춰 --functions-only. 합친 별은 보관된 채 남는다(묶음 화면에서 먼저 되돌리면 살아난다).

create table core.star_merges (
  set_id  bigint primary key references core.change_sets (id),
  from_id bigint not null references core.items (id) on delete cascade,
  to_id   bigint not null references core.items (id) on delete cascade,
  -- 합칠 때 본 수(노트, 할 일, 아래 별 같은 것). 화면과 묶음 기록에 보이는 몫이다
  plan    jsonb not null default '{}' check (jsonb_typeof(plan) = 'object'),
  at      timestamptz not null default now(),
  check (from_id <> to_id)
);
create index star_merges_from on core.star_merges (from_id, set_id desc);
create index star_merges_to on core.star_merges (to_id);
