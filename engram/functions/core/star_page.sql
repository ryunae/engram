-- 별 하나의 판(새 화면 /about/<별>, 2026-12-26). 큰 별은 아래 별 것까지 싣고, 줄마다 어느 아래 별 것인지(sub)를 붙인다.
-- 노트는 새것부터 p_limit 개씩, 다음 쪽은 next(마이크로초_id)로 이어 읽는다. p_own 이면 아래 별에 없는 노트만(나누기 제안을 볼 때).
-- 노트 줄의 linked 는 그 노트를 이 별(이나 아래 별)에 이은 영역 연결을 누가 어느 묶음에서 붙였는지다(봇이 붙인 것을 사람이 보고 고르려고).
-- 할 일은 남은 것(todo, blocked), 일정은 오늘부터, 일지는 새것 10개, sets 는 이 별(과 아래 별)에 영역 연결을 붙인 묶음 새것 10개다.
-- split 은 나누기 형편(core.star_split_state)과, 맨 위 별이면 나눌 거리(groups, best: core.star_suggest)와 열린 나누기 제안(proposal)이다.
-- merged 는 보관한 이 별을 합쳐 넣은 살아 있는 별(core.star_merged_into)이다.
-- 117 앞의 DB 에 함수 파일만 깔아도 되게 plpgsql 로 둔다(본문은 부를 때 읽는다).
CREATE OR REPLACE FUNCTION core.star_page(p_id bigint, p_own boolean DEFAULT false, p_before_at timestamp with time zone DEFAULT NULL::timestamp with time zone, p_before_id bigint DEFAULT NULL::bigint, p_limit integer DEFAULT 50, p_today date DEFAULT NULL::date)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare v_today date := coalesce(p_today, (now() at time zone core.tz())::date); v jsonb; v_scope bigint[]; v_kids bigint[];
begin
  perform set_config('TimeZone', core.tz(), true);
  if not exists (select 1 from core.items where id = p_id and kind = 'project' and subkind = 'area') then
    raise exception 'kb_reject:not_found';
  end if;
  v_kids := array(select x from core.area_scope(p_id) x where x <> p_id);
  v_scope := p_id || v_kids;
  with s as not materialized (select * from core.state_at('infinity')),
  direct as materialized (select * from core.star_direct(v_scope)),
  mem as materialized (
    select d.item, bool_or(d.star = p_id) as here,
           (select c.title from direct x join core.items c on c.id = x.star
             where x.item = d.item and x.star <> p_id order by c.title collate "C", c.id limit 1) as sub
      from direct d group by d.item),
  m as materialized (
    select t.id, t.kind, t.title, t.status, t.day, coalesce(t.end_day, t.day) as last_day, t.end_day, t.starts_at, t.tags,
           t.occurred_at, t.created_by, i.type, x.sub, x.here and x.sub is null as own,
           t.kind = 'note' and t.status = 'active' and i.type is distinct from '원고 글' as note
      from mem x join s t on t.id = x.item join core.items i on i.id = t.id),
  notes as (
    select n.* from m n
     where n.note and (not p_own or n.own)
       and (p_before_at is null or (n.occurred_at, n.id) < (p_before_at, coalesce(p_before_id, 0)))
     order by n.occurred_at desc, n.id desc limit p_limit + 1),
  page as (select * from notes order by occurred_at desc, id desc limit p_limit)
  select jsonb_build_object(
    'today', v_today,
    'split_at', core.star_split_at(),
    'split', (select st || case when (st ->> 'top')::boolean then core.star_suggest(p_id) || jsonb_build_object('proposal',
                (select core.proposal_head(to_jsonb(q)) || jsonb_build_object(
                          'count', (select count(*) from core.star_pick(p_id, q.change)),
                          'later', q.later_until is not null and q.later_until > now())
                   from core.proposals q where q.item_id = p_id and q.kind = 'split' and q.status = 'open' order by q.id limit 1))
                else '{}'::jsonb end
                from (select core.star_split_state(p_id) as st) z),
    'star', (select jsonb_build_object('id', a.id, 'name', a.title, 'status', t.status, 'stage', core.stage_of(a.type, t.status),
                                       'live', core.stage_of(a.type, t.status) in ('계획중', '진행중'))
               from core.items a join s t on t.id = a.id where a.id = p_id),
    -- 보관한 별을 다른 별에 합쳤으면 합친 별(그 큰 별이 살아 있으면 그 이름도). 판이 그리로 안내한다
    'merged', (select jsonb_build_object('id', c.id, 'name', c.title,
                        'parent', (select b.title from core.links l join core.items b on b.id = l.to_id and b.subkind = 'area'
                                     join s t on t.id = b.id
                                    where l.from_id = c.id and l.kind = 'parent' and core.stage_of(b.type, t.status) in ('계획중', '진행중')
                                    order by l.id limit 1))
                 from core.items c join s t on t.id = c.id
                where c.id = core.star_merged_into(p_id) and core.stage_of(c.type, t.status) in ('계획중', '진행중')
                  and not exists (select 1 from core.items a join s u on u.id = a.id
                                   where a.id = p_id and core.stage_of(a.type, u.status) in ('계획중', '진행중'))),
    'parent', (select jsonb_build_object('id', b.id, 'name', b.title, 'live', core.stage_of(b.type, t.status) in ('계획중', '진행중'))
                 from core.links l join core.items b on b.id = l.to_id and b.subkind = 'area' join s t on t.id = b.id
                where l.from_id = p_id and l.kind = 'parent' order by l.id limit 1),
    'children', (select coalesce(jsonb_agg(jsonb_build_object(
                    'id', c.id, 'name', c.title, 'live', core.stage_of(c.type, t.status) in ('계획중', '진행중'),
                    'notes', (select count(*) from direct x join m n on n.id = x.item where x.star = c.id and n.note),
                    'total', (select count(*) from direct x join m n on n.id = x.item
                               where x.star = c.id and (n.note or (n.kind = 'task' and n.status in ('todo', 'blocked'))
                                                        or (n.kind in ('event', 'log') and n.status = 'active'))))
                    order by c.title collate "C", c.id), '[]')
                   from core.items c join s t on t.id = c.id where c.id = any (v_kids)),
    'counts', (select jsonb_build_object(
                 'notes', count(*) filter (where n.note),
                 'notes_own', count(*) filter (where n.note and n.own),
                 'tasks', count(*) filter (where n.kind = 'task' and n.status in ('todo', 'blocked')),
                 'events', count(*) filter (where n.kind = 'event' and n.status = 'active' and n.last_day >= v_today),
                 'logs', count(*) filter (where n.kind = 'log' and n.status = 'active'),
                 'today', count(*) filter (where (n.kind = 'task' and n.status in ('todo', 'blocked') and n.day <= v_today)
                                              or (n.kind = 'event' and n.status = 'active' and n.day <= v_today and n.last_day >= v_today)))
                 from m n),
    'tasks', (select coalesce(jsonb_agg(jsonb_build_object('id', n.id, 'title', n.title, 'status', n.status, 'day', n.day,
                                                           'tags', n.tags, 'created_by', n.created_by, 'sub', n.sub)
                                        order by n.day nulls last, n.id), '[]')
                from (select * from m n where n.kind = 'task' and n.status in ('todo', 'blocked')
                       order by n.day nulls last, n.id limit 100) n),
    'events', (select coalesce(jsonb_agg(jsonb_build_object('id', n.id, 'title', n.title, 'day', n.day, 'end_day', n.end_day,
                                                            'starts_at', n.starts_at, 'created_by', n.created_by, 'sub', n.sub)
                                         order by n.day, n.starts_at nulls first, n.id), '[]')
                 from (select * from m n where n.kind = 'event' and n.status = 'active' and n.last_day >= v_today
                        order by n.day, n.starts_at nulls first, n.id limit 50) n),
    'notes', (select coalesce(jsonb_agg(jsonb_build_object(
                'id', n.id, 'title', n.title, 'type', n.type, 'tags', n.tags, 'occurred_at', n.occurred_at,
                'created_by', n.created_by, 'sub', n.sub,
                'linked', (select jsonb_build_object('actor', e.actor, 'set_id', e.set_id)
                             from core.links l join core.link_events e on e.link_id = l.id and e.op = 'add'
                            where l.from_id = n.id and l.kind = 'area' and l.to_id = any (v_scope) order by l.id limit 1))
                order by n.occurred_at desc, n.id desc), '[]') from page n),
    'next', (select (extract(epoch from n.occurred_at) * 1000000)::bigint || '_' || n.id
               from page n where (select count(*) from notes) > p_limit order by n.occurred_at, n.id limit 1),
    'logs', (select coalesce(jsonb_agg(jsonb_build_object('id', n.id, 'title', n.title, 'occurred_at', n.occurred_at,
                                                          'created_by', n.created_by, 'sub', n.sub)
                                       order by n.occurred_at desc, n.id desc), '[]')
               from (select * from m n where n.kind = 'log' and n.status = 'active' order by n.occurred_at desc, n.id desc limit 10) n),
    'sets', (select coalesce(jsonb_agg(core.set_head(to_jsonb(cs)) || jsonb_build_object(
                'added', x.n,
                'items', (select count(distinct y.item_id) from core.item_events y where y.set_id = cs.id),
                'made', (select count(*) from core.item_events y where y.set_id = cs.id and y.version = 1),
                'links', (select count(*) from core.link_events y where y.set_id = cs.id),
                'titles', '[]'::jsonb) order by cs.last_at desc, cs.id desc), '[]')
               from (select e.set_id, count(*) as n from core.link_events e
                      where e.kind = 'area' and e.op = 'add' and e.to_id = any (v_scope) and e.set_id is not null
                      group by e.set_id order by max(e.received_at) desc, e.set_id desc limit 10) x
               join core.change_sets cs on cs.id = x.set_id))
    into v;
  return v;
end $function$;
