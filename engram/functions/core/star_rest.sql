-- 별 밖의 판(새 화면 /about/_floating, /about/_memory, 2026-12-26). p_what 이 floating 이면 어느 별에도 없는 것,
-- memory 면 기억 노트 모두(별과 상관없이, 붙은 별 이름 stars 와 확인했는지 confirmed 를 붙인다).
-- 떠 있는 것은 core.star_map 의 floating 과 같이 센다: 노트(기억·원고 글·그날 노트 빼고), 남은 할 일, 오늘부터의 일정.
-- 노트는 새것부터 p_limit 개씩, 다음 쪽은 next(마이크로초_id)로 이어 읽는다. plpgsql 인 까닭은 core.star_page 와 같다.
CREATE OR REPLACE FUNCTION core.star_rest(p_what text, p_before_at timestamp with time zone DEFAULT NULL::timestamp with time zone, p_before_id bigint DEFAULT NULL::bigint, p_limit integer DEFAULT 50, p_today date DEFAULT NULL::date)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare v_today date := coalesce(p_today, (now() at time zone core.tz())::date); v jsonb; v_float boolean := p_what = 'floating';
begin
  if p_what is null or p_what not in ('floating', 'memory') then
    raise exception 'kb_reject:not_found';
  end if;
  perform set_config('TimeZone', core.tz(), true);
  with s as materialized (
    select t.id, t.kind, t.title, t.status, t.day, coalesce(t.end_day, t.day) as last_day, t.end_day, t.starts_at, t.tags,
           t.occurred_at, t.created_by, i.type, coalesce(d.source_key like 'daily:%', false) as daily
      from core.state_at('infinity') t join core.items i on i.id = t.id left join core.documents d on d.id = t.document_id
     where t.kind in ('note', 'task', 'event')),
  direct as materialized (
    select * from core.star_direct(array(select a.id from core.items a where a.kind = 'project' and a.subkind = 'area'))),
  m as materialized (
    select n.*, exists (select 1 from direct x where x.item = n.id) as starred,
           n.kind = 'note' and n.status = 'active' and (
             case when v_float then n.type is distinct from '원고 글' and n.type is distinct from '기억' and not n.daily
                  else n.type = '기억' end) as note
      from s n),
  shown as materialized (select * from m n where n.note and (not v_float or not n.starred)),
  notes as (
    select n.* from shown n
     where p_before_at is null or (n.occurred_at, n.id) < (p_before_at, coalesce(p_before_id, 0))
     order by n.occurred_at desc, n.id desc limit p_limit + 1),
  page as (select * from notes order by occurred_at desc, id desc limit p_limit)
  select jsonb_build_object(
    'what', p_what,
    'today', v_today,
    'counts', jsonb_build_object(
      'notes', (select count(*) from shown),
      'confirmed', (select count(*) from shown n where not (n.tags @> array['확인필요'])),
      'tasks', case when v_float then (select count(*) from m n where n.kind = 'task' and n.status in ('todo', 'blocked') and not n.starred) else 0 end,
      'events', case when v_float then (select count(*) from m n where n.kind = 'event' and n.status = 'active' and n.last_day >= v_today
                                                              and not n.starred) else 0 end),
    'tasks', case when v_float then (
               select coalesce(jsonb_agg(jsonb_build_object('id', n.id, 'title', n.title, 'status', n.status, 'day', n.day,
                                                            'tags', n.tags, 'created_by', n.created_by) order by n.day nulls last, n.id), '[]')
                 from (select * from m n where n.kind = 'task' and n.status in ('todo', 'blocked') and not n.starred
                        order by n.day nulls last, n.id limit 100) n) else '[]'::jsonb end,
    'events', case when v_float then (
                select coalesce(jsonb_agg(jsonb_build_object('id', n.id, 'title', n.title, 'day', n.day, 'end_day', n.end_day,
                                                             'starts_at', n.starts_at, 'created_by', n.created_by)
                                          order by n.day, n.starts_at nulls first, n.id), '[]')
                  from (select * from m n where n.kind = 'event' and n.status = 'active' and n.last_day >= v_today and not n.starred
                         order by n.day, n.starts_at nulls first, n.id limit 50) n) else '[]'::jsonb end,
    'notes', (select coalesce(jsonb_agg(jsonb_build_object(
                'id', n.id, 'title', n.title, 'type', n.type, 'tags', n.tags, 'occurred_at', n.occurred_at, 'created_by', n.created_by,
                'confirmed', not (n.tags @> array['확인필요']),
                'stars', (select coalesce(jsonb_agg(a.title order by a.title collate "C", a.id), '[]')
                            from direct x join core.items a on a.id = x.star where x.item = n.id))
                order by n.occurred_at desc, n.id desc), '[]') from page n),
    'next', (select (extract(epoch from n.occurred_at) * 1000000)::bigint || '_' || n.id
               from page n where (select count(*) from notes) > p_limit order by n.occurred_at, n.id limit 1))
    into v;
  return v;
end $function$;
