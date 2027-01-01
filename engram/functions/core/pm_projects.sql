CREATE OR REPLACE FUNCTION core.pm_projects(p_hide text[], p_id bigint DEFAULT NULL::bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- PM 연결(범위 pm)의 프로젝트 목록(GET /pm/projects). 틀이 프로젝트인 것만, 끝난 것까지(stage 로 가른다) 준다.
  -- 영역, 거래처, 저장소, 사람은 안 든다. 가릴 태그(p_hide)가 붙었거나 가린 영역(core.area_hidden)의 프로젝트와 할 일은 세지도 않는다.
  -- 이름, 단계, 마감과 마지막으로 사람이 손댄 때(last_at)는 분류 화면과 같은 값이다(core.project_lists, 봇 기록은 빠진다).
  -- overdue: 날짜가 지난 남은 할 일(할 일, 막힘). done_week: 오늘까지 이레 동안 끝난 할 일. next_due: 오늘부터 가장 가까운 남은 할 일의 날.
  -- p_id 를 주면 그 프로젝트 줄만(core.pm_project). 본문, 태그, 틀 칸은 주지 않는다.
  with d as (select (now() at time zone core.tz())::date as today),
  p as materialized (
    select (x.r ->> 'id')::bigint as id, x.r
      from jsonb_array_elements(core.project_lists(array['project'], true) -> 'project') x(r)
     where (p_id is null or (x.r ->> 'id')::bigint = p_id) and not core.area_hidden((x.r ->> 'id')::bigint, p_hide)),
  t as materialized (
    select i.project_id as pid, s.status, s.day, (s.done_at at time zone core.tz())::date as done_day
      from p join core.items i on i.project_id = p.id and i.kind = 'task'
     cross join lateral (
       select st.status, st.at as done_at,
              (select (e.changes_slim ->> 'day')::date from core.item_events e
                where e.item_id = i.id and e.changes_slim ? 'day'
                order by e.occurred_at desc, e.version desc limit 1) as day
         from (select e.changes_slim ->> 'status' as status, e.occurred_at as at from core.item_events e
                where e.item_id = i.id and e.changes_slim ? 'status'
                order by e.occurred_at desc, e.version desc limit 1) st) s
     where not core.area_hidden(i.id, p_hide)),
  n as (
    select t.pid,
           count(*) filter (where t.status = 'todo') as todo,
           count(*) filter (where t.status = 'blocked') as blocked,
           count(*) filter (where t.status in ('todo', 'blocked') and t.day < d.today) as overdue,
           count(*) filter (where t.status = 'done' and t.done_day > d.today - 7) as done_week,
           min(t.day) filter (where t.status in ('todo', 'blocked') and t.day >= d.today) as next_due
      from t cross join d group by t.pid)
  select jsonb_build_object(
    'at', now(),
    'today', (select today from d),
    'projects', (select coalesce(jsonb_agg(jsonb_build_object(
        'id', p.id, 'name', p.r -> 'name', 'stage', p.r -> 'stage', 'due', p.r -> 'due', 'last_at', p.r -> 'last_at',
        'todo', coalesce(n.todo, 0), 'blocked', coalesce(n.blocked, 0), 'overdue', coalesce(n.overdue, 0),
        'done_week', coalesce(n.done_week, 0), 'next_due', n.next_due) order by p.r ->> 'name' collate "C", p.id), '[]')
      from p left join n on n.pid = p.id))
$function$;
