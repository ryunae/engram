-- 최근 p_days 일(오늘 포함)의 날짜별 건수. 화면의 추이 선이 읽는다. 표는 바꾸지 않고 읽기만 한다.
-- 완료와 노트는 일어난 날(occurred_at), 이름표별 건수는 core.activity 처럼 받은 날(received_at)로 센다.
-- 완료: 상태를 마지막으로 바꾼 기록이 done 인 할 일을 그 기록의 날에 센다. 다시 연 일과 작업판 일은 뺀다.
-- 노트: 남긴 날에 센다. 나중에 취소한 노트도 남긴 날에는 센다.
create function core.trend(p_days integer) returns jsonb
language plpgsql stable as $$
declare
  v_today date := (now() at time zone core.tz())::date;
  v_from date := v_today - (p_days - 1);
  lo timestamptz := v_from::timestamp at time zone core.tz();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with d as (select g::date as day from generate_series(v_from, v_today, interval '1 day') g),
    last_status as (
      select distinct on (e.item_id) e.item_id, e.occurred_at, e.changes_slim ->> 'status' as status
        from core.item_events e
       where e.changes_slim ? 'status'
       order by e.item_id, e.occurred_at desc, e.version desc),
    done as (
      select s.occurred_at::date as day, count(*) as n
        from last_status s join core.items i on i.id = s.item_id
       where s.status = 'done' and s.occurred_at >= lo and i.kind = 'task' and not core.work_task(i.id)
       group by 1),
    notes as (
      select i.occurred_at::date as day, count(*) as n
        from core.items i
       where i.kind = 'note' and i.occurred_at >= lo
       group by 1),
    r as (
      select x.actor, x.received_at from core.documents x where x.received_at >= lo
      union all
      select e.actor, e.received_at from core.item_events e where e.received_at >= lo
      union all
      select x.document_actor, x.purged_at from core.purges x where x.purged_at >= lo
      union all
      select e.actor, e.received_at from core.link_events e where e.kind = 'area' and e.received_at >= lo),
    acts as (select r.actor, r.received_at::date as day, count(*) as n from r group by 1, 2),
    by_actor as (
      select a.actor, jsonb_agg(coalesce(c.n, 0) order by d.day) as n
        from (select distinct actor from acts) a cross join d
        left join acts c on c.actor = a.actor and c.day = d.day
       group by a.actor)
    select jsonb_build_object(
      'days', (select jsonb_agg(d.day order by d.day) from d),
      'done', (select jsonb_agg(coalesce(x.n, 0) order by d.day) from d left join done x on x.day = d.day),
      'notes', (select jsonb_agg(coalesce(x.n, 0) order by d.day) from d left join notes x on x.day = d.day),
      'by_actor', (select coalesce(jsonb_agg(jsonb_build_object('actor', b.actor, 'n', b.n) order by b.actor), '[]') from by_actor b)));
end $$;
