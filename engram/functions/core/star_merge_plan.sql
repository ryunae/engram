-- 별 합치기 미리 보기(새 화면 별 판 ?merge=1, 2026-12-27). 별 p_from 을 p_into 에 합치면 무엇이 옮겨 가는지 센다. 쓰지는 않는다.
-- core.star_merge 가 합치기 전에 같은 셈으로 다시 본다(거절 까닭도 여기서 정한다).
-- 옮기는 것: from 에 영역 연결로 붙은 항목(노트, 할 일, 일정, 일지, 프로젝트)과 from 에 사는 옛 항목(028 앞의 project_id),
-- from 밑의 프로젝트·서랍(parent 연결), from 의 살아 있는 아래 별(parent 연결, 그 별에 붙은 노트는 그대로 그 별에 있다).
-- both 는 이미 into 에도 붙은 노트다(from 연결만 떨어진다). 보관한 아래 별은 from 밑에 그대로 둔다.
-- 거절(refuse): same_star(같은 별), star_not_live(어느 쪽이 보관한 별), into_sub_star(아래 별이 있는 별을 아래 별에 합치기:
-- 영역은 두 단계까지다), no_shelf(from 의 틀에 보관 상태가 없음). reverse 는 반대로(into 를 from 에) 합칠 수 있는지다.
-- pin 은 from 이 고정한 큰 별(설정 star_pins, 합쳐 넘겨받은 자리도)일 때: move(into 가 그 자리를 잇는다), same(into 도 이미 고정),
-- drop(into 가 아래 별이라 고정이 풀린다). 지도는 고정 목록을 고치지 않고 읽을 때 합친 별로 따라간다(core.star_map).
-- notes 는 옮길 노트 새것부터 p_limit 개(more 는 그 밖의 수), subs 는 옮길 아래 별이다.
CREATE OR REPLACE FUNCTION core.star_merge_plan(p_from bigint, p_into bigint, p_limit integer DEFAULT 50, p_today date DEFAULT NULL::date)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  v_today date := coalesce(p_today, (now() at time zone core.tz())::date);
  a jsonb; b jsonb; v_refuse text; v_pins jsonb; v_pa boolean; v_pb boolean; v_pin text; v_kids_a boolean; v_kids_b boolean;
  v_counts jsonb; v_notes jsonb; v_subs jsonb; v_type text; v_limit integer := least(greatest(coalesce(p_limit, 50), 0), 200);
begin
  perform set_config('TimeZone', core.tz(), true);
  select jsonb_build_object('id', x.id, 'name', x.title, 'live', coalesce(core.stage_of(x.type, t.status) in ('계획중', '진행중'), false),
           'parent', (select jsonb_build_object('id', p.id, 'name', p.title,
                                                'live', coalesce(core.stage_of(p.type, pt.status) in ('계획중', '진행중'), false))
                        from core.links l join core.items p on p.id = l.to_id and p.subkind = 'area'
                        join core.state_at('infinity') pt on pt.id = p.id
                       where l.from_id = x.id and l.kind = 'parent' order by l.id limit 1)), x.type
    into a, v_type
    from core.items x join core.state_at('infinity') t on t.id = x.id where x.id = p_from and x.kind = 'project' and x.subkind = 'area';
  select jsonb_build_object('id', x.id, 'name', x.title, 'live', coalesce(core.stage_of(x.type, t.status) in ('계획중', '진행중'), false),
           'parent', (select jsonb_build_object('id', p.id, 'name', p.title,
                                                'live', coalesce(core.stage_of(p.type, pt.status) in ('계획중', '진행중'), false))
                        from core.links l join core.items p on p.id = l.to_id and p.subkind = 'area'
                        join core.state_at('infinity') pt on pt.id = p.id
                       where l.from_id = x.id and l.kind = 'parent' order by l.id limit 1))
    into b
    from core.items x join core.state_at('infinity') t on t.id = x.id where x.id = p_into and x.kind = 'project' and x.subkind = 'area';
  if a is null or b is null then raise exception 'kb_reject:not_found'; end if;
  -- 살아 있는 아래 별(영역)
  v_kids_a := exists (select 1 from core.links l join core.items c on c.id = l.from_id and c.subkind = 'area'
                       join core.state_at('infinity') t on t.id = c.id
                      where l.to_id = p_from and l.kind = 'parent' and core.stage_of(c.type, t.status) in ('계획중', '진행중'));
  v_kids_b := exists (select 1 from core.links l join core.items c on c.id = l.from_id and c.subkind = 'area'
                       join core.state_at('infinity') t on t.id = c.id
                      where l.to_id = p_into and l.kind = 'parent' and core.stage_of(c.type, t.status) in ('계획중', '진행중'));
  v_refuse := case
    when p_from = p_into then 'same_star'
    when not (a ->> 'live')::boolean or not (b ->> 'live')::boolean then 'star_not_live'
    when v_kids_a and jsonb_typeof(b -> 'parent') = 'object' then 'into_sub_star'
    when not exists (select 1 from core.type_statuses(v_type) t where t.stage = '보관') then 'no_shelf' end;
  -- 고정: 목록의 번호가 그 별이거나 합쳐 그 별로 온 것
  v_pins := coalesce((select f.value from core.prefs f where f.name = 'star_pins' and jsonb_typeof(f.value) = 'array'), '[]');
  select coalesce(bool_or(x = p_from), false), coalesce(bool_or(x = p_into), false) into v_pa, v_pb
    from (select coalesce(core.star_merged_into((e #>> '{}')::bigint), (e #>> '{}')::bigint) as x
            from jsonb_array_elements(v_pins) e where jsonb_typeof(e) = 'number') z;
  v_pin := case when not v_pa then null
                when jsonb_typeof(b -> 'parent') = 'object' then 'drop'
                when v_pb then 'same' else 'move' end;
  with mv as materialized (
    select l.from_id as id from core.links l where l.kind = 'area' and l.to_id = p_from
    union
    select i.id from core.items i where i.project_id = p_from and i.kind <> 'project'),
  m as materialized (
    select t.id, t.kind, t.title, t.status, t.occurred_at, coalesce(t.end_day, t.day) as last_day, t.created_by, i.type, i.subkind,
           exists (select 1 from core.links l where l.from_id = t.id and l.kind = 'area' and l.to_id = p_into)
             or i.project_id is not distinct from p_into as there,
           t.kind = 'note' and t.status = 'active' and i.type is distinct from '원고 글' as note
      from mv join core.state_at('infinity') t on t.id = mv.id join core.items i on i.id = t.id),
  under as materialized (
    select c.id, c.title, c.subkind, core.stage_of(c.type, t.status) in ('계획중', '진행중') as live
      from core.links l join core.items c on c.id = l.from_id join core.state_at('infinity') t on t.id = c.id
     where l.to_id = p_from and l.kind = 'parent')
  select jsonb_build_object(
           'items', (select count(*) from m),
           'notes', (select count(*) from m where m.note),
           'both', (select count(*) from m where m.note and m.there),
           'tasks', (select count(*) from m where m.kind = 'task' and m.status in ('todo', 'blocked')),
           'events', (select count(*) from m where m.kind = 'event' and m.status = 'active' and m.last_day >= v_today),
           'logs', (select count(*) from m where m.kind = 'log' and m.status = 'active'),
           'projects', (select count(*) from m where m.kind = 'project')
                       + (select count(*) from under u where u.subkind is distinct from 'area'),
           'subs', (select count(*) from under u where u.subkind = 'area' and u.live),
           'rest', (select count(*) from m where m.kind <> 'project' and not m.note
                      and not (m.kind = 'task' and m.status in ('todo', 'blocked'))
                      and not (m.kind = 'event' and m.status = 'active' and m.last_day >= v_today)
                      and not (m.kind = 'log' and m.status = 'active'))),
         (select coalesce(jsonb_agg(jsonb_build_object('id', n.id, 'title', n.title, 'type', n.type, 'occurred_at', n.occurred_at,
                                                       'created_by', n.created_by, 'both', n.there)
                                    order by n.occurred_at desc, n.id desc), '[]')
            from (select * from m where m.note order by m.occurred_at desc, m.id desc limit v_limit) n),
         (select coalesce(jsonb_agg(jsonb_build_object('id', u.id, 'name', u.title,
                                                       'notes', (select count(*) from core.star_own(u.id)))
                                    order by u.title collate "C", u.id), '[]')
            from under u where u.subkind = 'area' and u.live)
    into v_counts, v_notes, v_subs;
  return jsonb_build_object(
    'from', a || jsonb_build_object('pinned', v_pa, 'top', jsonb_typeof(a -> 'parent') is distinct from 'object'),
    'into', b || jsonb_build_object('pinned', v_pb, 'top', jsonb_typeof(b -> 'parent') is distinct from 'object'),
    'refuse', v_refuse,
    'reverse', p_from <> p_into and (a ->> 'live')::boolean and (b ->> 'live')::boolean
               and not (v_kids_b and jsonb_typeof(a -> 'parent') = 'object'),
    'pin', v_pin,
    'counts', v_counts,
    'notes', v_notes,
    'more', greatest((v_counts ->> 'notes')::integer - jsonb_array_length(v_notes), 0),
    'subs', v_subs);
end $function$;
