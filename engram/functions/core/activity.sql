CREATE OR REPLACE FUNCTION core.activity(p_days integer, p_per_actor integer, p_actor text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_today date := (now() at time zone core.tz())::date;
  lo timestamptz := (v_today - (p_days - 1))::timestamp at time zone core.tz();
  day0 timestamptz := v_today::timestamp at time zone core.tz();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with r as (
      select d.actor, d.received_at, 0 as ord, d.id, 0 as version, d.said_by from core.documents d
       where d.received_at >= lo and (p_actor is null or d.actor = p_actor)
      union all
      select e.actor, e.received_at, 1, e.item_id, e.version, d.said_by
        from core.item_events e left join core.documents d on d.id = e.document_id
       where e.received_at >= lo and (p_actor is null or e.actor = p_actor)
      union all
      select x.document_actor, x.purged_at, 2, x.id, 0, x.document_said_by from core.purges x
       where x.purged_at >= lo and (p_actor is null or x.document_actor = p_actor)
      union all
      select e.actor, e.received_at, 3, e.link_id, case e.op when 'add' then 1 else 0 end, null from core.link_events e
       where e.kind = 'area' and e.received_at >= lo and (p_actor is null or e.actor = p_actor)),
    ranked as (
      select r.*, row_number() over (partition by r.actor order by r.received_at desc, r.ord desc, r.id desc, r.version desc) as n
        from r),
    shown as (
      select k.actor, jsonb_agg(core.change_row(k.ord, k.id, k.version) order by k.n) as rows
        from ranked k
       where k.n <= p_per_actor
       group by k.actor),
    g as (
      select r.actor, count(*) as total, count(*) filter (where r.received_at >= day0) as today, max(r.received_at) as last_at,
             count(*) filter (where r.said_by = 'user') as asked,
             count(*) filter (where r.said_by = 'user' and r.received_at >= day0) as asked_today
        from r group by r.actor)
    select coalesce(jsonb_agg(jsonb_build_object('actor', g.actor, 'total', g.total, 'today', g.today, 'last_at', g.last_at,
                                                 'asked', g.asked, 'asked_today', g.asked_today, 'rows', s.rows)
                              order by g.last_at desc, g.actor), '[]')
      from g join shown s on s.actor = g.actor);
end $function$;
