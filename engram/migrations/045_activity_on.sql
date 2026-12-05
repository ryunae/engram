-- 하루치 「봇이 한 일」. core.activity 와 같은 줄을 주되 최근 며칠이 아니라 고른 날 하나만 본다.
-- 날짜를 고르는 화면(/bots?day=)이 읽는다. 표는 바꾸지 않고 읽기만 한다.
-- core.day_view 의 변경 기록은 지운 기록과 프로젝트 변경을 빼고 이름표를 가리지 않고 잘라서 이 화면에 맞지 않는다.
-- 여기서는 지운 기록, 프로젝트 변경, 영역 연결을 모두 넣고 이름표마다 p_per_actor 줄까지 준다. total 은 자르기 전의 수다.
create function core.activity_on(p_day date, p_per_actor integer) returns jsonb
language plpgsql stable as $$
declare
  lo timestamptz := p_day::timestamp at time zone core.tz();
  hi timestamptz := (p_day + 1)::timestamp at time zone core.tz();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with r as (
      select d.actor, d.received_at, 0 as ord, d.id, 0 as version, d.said_by from core.documents d
       where d.received_at >= lo and d.received_at < hi
      union all
      select e.actor, e.received_at, 1, e.item_id, e.version, d.said_by
        from core.item_events e left join core.documents d on d.id = e.document_id
       where e.received_at >= lo and e.received_at < hi
      union all
      select x.document_actor, x.purged_at, 2, x.id, 0, x.document_said_by from core.purges x
       where x.purged_at >= lo and x.purged_at < hi
      union all
      select e.actor, e.received_at, 3, e.link_id, case e.op when 'add' then 1 else 0 end, null from core.link_events e
       where e.kind = 'area' and e.received_at >= lo and e.received_at < hi),
    ranked as (
      select r.*, row_number() over (partition by r.actor order by r.received_at desc, r.ord desc, r.id desc, r.version desc) as n
        from r),
    shown as (
      select k.actor, jsonb_agg(core.change_row(k.ord, k.id, k.version) order by k.n) as rows
        from ranked k
       where k.n <= p_per_actor
       group by k.actor),
    g as (
      select r.actor, count(*) as total, max(r.received_at) as last_at, count(*) filter (where r.said_by = 'user') as asked
        from r group by r.actor)
    select coalesce(jsonb_agg(jsonb_build_object('actor', g.actor, 'total', g.total, 'last_at', g.last_at, 'asked', g.asked,
                                                 'rows', s.rows)
                              order by g.last_at desc, g.actor), '[]')
      from g join shown s on s.actor = g.actor);
end $$;
