-- 068: 담당 봇(props.for)이 적힌 할 일도 봇 일이다. 040 의 repo 표시는 그대로다.
-- 개인 할 일 화면은 core.work_task 를 쓴다. 인박스(core.no_project_page)만 그 함수를 안 써서, 프로젝트와 영역이 없는 봇 일이 남았다.
-- day_view·period_view·추이(trend)는 이미 work_task 를 부르므로 본문을 다시 쓰지 않는다. 프로젝트 화면과 작업판 목록은 그대로다.
-- 행은 고치지 않는다. 함수 둘만 바꾼다.

create or replace function core.work_task(p_id bigint) returns boolean
language sql stable as $$
  select exists (
    select 1 from core.items i
     where i.id = p_id
       and (i.props ? 'repo' or nullif(btrim(i.props ->> 'for'), '') is not null)
  )
$$;

create or replace function core.no_project_page() returns jsonb
language plpgsql as $$
declare
  closed_rows constant integer := 50;
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with t as materialized (select s.id, s.status from core.state_at('infinity') s where s.kind = 'task' and s.project is null
                                  and not exists (select 1 from core.links l where l.from_id = s.id and l.kind = 'area')
                                  and not core.work_task(s.id)),
         ids as (select id from t where status in ('todo', 'blocked')
                 union all (select id from t where status = 'done' order by id desc limit closed_rows)
                 union all (select id from t where status = 'cancelled' order by id desc limit closed_rows))
    select jsonb_build_object('project', null,
                              'done_total', (select count(*) from t where t.status = 'done'),
                              'cancelled_total', (select count(*) from t where t.status = 'cancelled'))
        || (select jsonb_object_agg(st, '[]'::jsonb) from unnest(core.statuses('task', null)) st)
        || coalesce((select jsonb_object_agg(g.status, g.items) from (
                       select x.status, jsonb_agg(to_jsonb(x) order by x.day nulls last, x.id) as items
                         from core.state_at('infinity') x where x.id in (select id from ids) group by x.status) g), '{}'));
end $$;
