CREATE OR REPLACE FUNCTION core.pm_project(p_id bigint, p_days integer, p_hide text[])
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
-- PM 연결의 프로젝트 하나(GET /pm/project). 주간 점검 초안을 쓸 재료다. project 는 core.pm_projects 의 그 줄이다.
-- done: 오늘까지 p_days 일 동안 끝난 할 일(by 는 끝낸 이름표라 사람이 끝냈는지 봇이 끝냈는지 가른다). blocked: 막힌 할 일.
-- overdue: 날짜가 지난 남은 할 일. next: 오늘부터 이레 안의 남은 할 일. logs: 그동안의 작업일지 제목(봇이 쓴 것은 뺀다).
-- 칸마다 50줄까지, 번호와 제목과 날짜만. 본문은 주지 않는다. 가릴 태그가 붙었거나 가린 영역의 것은 뺀다.
-- 없는 번호, 프로젝트가 아닌 번호, 가린 프로젝트는 모두 not_found 다(가린 것이 있다는 것도 알리지 않는다).
declare
  v_today date := (now() at time zone core.tz())::date;
  v_row jsonb := core.pm_projects(p_hide, p_id) -> 'projects' -> 0;
begin
  if v_row is null then
    raise exception 'kb_reject:not_found';
  end if;
  return (
    with t as materialized (
      select i.id, i.title, st.status, st.actor, (st.at at time zone core.tz())::date as since,
             (select (e.changes_slim ->> 'day')::date from core.item_events e
               where e.item_id = i.id and e.changes_slim ? 'day'
               order by e.occurred_at desc, e.version desc limit 1) as day
        from core.items i
       cross join lateral (select e.changes_slim ->> 'status' as status, e.occurred_at as at, e.actor from core.item_events e
                            where e.item_id = i.id and e.changes_slim ? 'status'
                            order by e.occurred_at desc, e.version desc limit 1) st
       where i.project_id = p_id and i.kind = 'task' and not core.area_hidden(i.id, p_hide)),
    l as (
      select i.id, i.title, (i.occurred_at at time zone core.tz())::date as day
        from core.items i join core.documents c on c.id = i.document_id
       where i.project_id = p_id and i.kind = 'log' and c.said_by is distinct from 'bot'
         and (i.occurred_at at time zone core.tz())::date > v_today - p_days and not core.area_hidden(i.id, p_hide))
    select jsonb_build_object(
      'at', now(), 'today', v_today, 'days', p_days, 'project', v_row,
      'done', (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title, 'day', x.since, 'by', x.actor) order by x.since desc, x.id desc), '[]')
                 from (select * from t where t.status = 'done' and t.since > v_today - p_days order by t.since desc, t.id desc limit 50) x),
      'blocked', (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title, 'day', x.day) order by x.day nulls last, x.id), '[]')
                    from (select * from t where t.status = 'blocked' order by t.day nulls last, t.id limit 50) x),
      'overdue', (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title, 'day', x.day) order by x.day, x.id), '[]')
                    from (select * from t where t.status in ('todo', 'blocked') and t.day < v_today order by t.day, t.id limit 50) x),
      'next', (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title, 'day', x.day) order by x.day, x.id), '[]')
                 from (select * from t where t.status in ('todo', 'blocked') and t.day between v_today and v_today + 6
                        order by t.day, t.id limit 50) x),
      'logs', (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title, 'day', x.day) order by x.day desc, x.id desc), '[]')
                 from (select * from l order by l.day desc, l.id desc limit 50) x)));
end $function$;
