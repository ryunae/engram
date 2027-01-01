CREATE OR REPLACE FUNCTION core.pm_timeline(p_from date, p_to date, p_hide text[])
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- PM 연결의 기간 읽기(GET /pm/timeline). p_from 부터 p_to 까지(두 날 다) 날짜가 놓인 할 일을 프로젝트마다 묶는다.
  -- 남은 할 일(todo, blocked)의 day 는 그 일의 날짜, 끝난 할 일(done)의 day 는 끝난 날이다. undated: 날짜가 없는 남은 할 일 수(기간과 상관없음).
  -- 프로젝트는 core.pm_projects 와 같은 것이 같은 차례로 모두 나온다. 하나에 200줄까지, 남은 일이 먼저다. more: 잘린 줄 수.
  -- 번호와 제목과 날짜만. 가릴 태그가 붙었거나 가린 영역의 것은 세지도 않는다.
  with p as materialized (
    select (x.r ->> 'id')::bigint as id, x.n
      from jsonb_array_elements(core.pm_projects(p_hide) -> 'projects') with ordinality x(r, n)),
  t as materialized (
    select i.project_id as pid, i.id, i.title, st.status,
           case when st.status = 'done' then (st.at at time zone core.tz())::date
                else (select (e.changes_slim ->> 'day')::date from core.item_events e
                       where e.item_id = i.id and e.changes_slim ? 'day'
                       order by e.occurred_at desc, e.version desc limit 1) end as day
      from p join core.items i on i.project_id = p.id and i.kind = 'task'
     cross join lateral (select e.changes_slim ->> 'status' as status, e.occurred_at as at from core.item_events e
                          where e.item_id = i.id and e.changes_slim ? 'status'
                          order by e.occurred_at desc, e.version desc limit 1) st
     where st.status in ('todo', 'blocked', 'done') and not core.area_hidden(i.id, p_hide)),
  r as (
    select t.*, row_number() over (partition by t.pid order by t.status = 'done', t.day, t.id) as n
      from t where t.day between p_from and p_to),
  g as (
    select r.pid, count(*) filter (where r.n > 200) as more,
           jsonb_agg(jsonb_build_object('id', r.id, 'title', r.title, 'day', r.day, 'status', r.status) order by r.day, r.id)
             filter (where r.n <= 200) as tasks
      from r group by r.pid),
  u as (select t.pid, count(*) as undated from t where t.day is null group by t.pid)
  select jsonb_build_object(
    'at', now(), 'today', (now() at time zone core.tz())::date, 'from', p_from, 'to', p_to,
    'projects', (select coalesce(jsonb_agg(jsonb_build_object(
        'id', p.id, 'undated', coalesce(u.undated, 0), 'more', coalesce(g.more, 0), 'tasks', coalesce(g.tasks, '[]')) order by p.n), '[]')
      from p left join g on g.pid = p.id left join u on u.pid = p.id))
$function$;
