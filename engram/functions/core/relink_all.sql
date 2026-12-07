CREATE OR REPLACE FUNCTION core.relink_all(p_actor text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 링크 규칙을 바꾼 뒤 옛 글을 한 번 다시 잇는다(운영 DB 에서 한 번, 주인 승인 뒤). 더하기만 하고 지우지 않는다.
--  1) 이름을 바꾸기 전 제목을 다른 글이 [[옛 제목]] 으로 가리키면 옛 제목을 별칭으로 남긴다(relink_refs 와 같은 조건).
--  2) 본문 [[이름]] 이 이제 하나로 정해지면(경로 링크, 표 안 [[이름\|별칭]], 옛 제목) 본문 언급 연결을 더한다.
-- 먼저 셀 때: begin; select core.relink_all('relink-<날짜>'); rollback;
-- 되돌리기: 이 함수가 남긴 것은 created_by = p_actor 다.
--   delete from core.links where kind = 'mention' and created_by = '<p_actor>';   (link_events 에 remove 를 남길 것)
--   delete from core.aliases where created_by = '<p_actor>';                       (alias_events 에 remove 를 남길 것)
declare
  n_alias int; n_link int; now_ timestamptz := now();
begin
  if coalesce(btrim(p_actor), '') = '' then raise exception 'kb_reject:invalid_change'; end if;
  with olds as (
    select distinct e.item_id, btrim(normalize(e.changes ->> 'title', NFC)) as name
      from core.item_events e join core.items i on i.id = e.item_id
     where e.changes ? 'title' and jsonb_typeof(e.changes -> 'title') = 'string'
       and btrim(normalize(e.changes ->> 'title', NFC)) <> i.title),
  usable as (
    select o.item_id, o.name from olds o
     where coalesce(core.norm_name(o.name), '') <> ''
       and core.norm_name(o.name) not in (core.norm_name('(없음)'), core.norm_name('인박스'))
       and not exists (select 1 from core.items t where t.title = o.name)
       and not exists (select 1 from core.aliases a where core.norm_name(a.alias) = core.norm_name(o.name))
       and not exists (select 1 from olds x where core.norm_name(x.name) = core.norm_name(o.name) and x.item_id <> o.item_id)
       and exists (select 1 from core.items b, unnest(core.body_refs(b.body)) r(ref)
                    where b.id <> o.item_id and strpos(b.body, o.name) > 0
                      and o.name in (core.ref_name(r.ref), core.ref_leaf(core.ref_name(r.ref))))),
  one as (select distinct on (core.norm_name(name)) item_id, name from usable order by core.norm_name(name), item_id),
  added as (insert into core.aliases (alias, item_id, created_by) select name, item_id, p_actor from one
            on conflict ((core.norm_name(alias))) do nothing
            returning alias, item_id),
  ev as (insert into core.alias_events (op, alias, item_id, actor) select 'add', alias, item_id, p_actor from added returning 1)
  select count(*) into n_alias from ev;

  with want as (
    select distinct b.id as from_id, t.to_id
      from core.items b, unnest(core.body_refs(b.body)) r(ref), lateral (select core.ref_target(r.ref, b.id) as to_id) t
     where strpos(b.body, '[[') > 0 and t.to_id is not null),
  added as (insert into core.links (from_id, to_id, kind, created_by, occurred_at)
            select from_id, to_id, 'mention', p_actor, now_ from want
            on conflict (from_id, to_id, kind) do nothing
            returning id, from_id, to_id),
  ev as (insert into core.link_events (link_id, op, from_id, to_id, kind, actor, occurred_at)
         select id, 'add', from_id, to_id, 'mention', p_actor, now_ from added returning 1)
  select count(*) into n_link from ev;
  return jsonb_build_object('aliases', n_alias, 'links', n_link);
end $function$;
