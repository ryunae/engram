CREATE OR REPLACE FUNCTION core.days()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(jsonb_agg(d order by d desc), '[]') from (
    select distinct (t at time zone core.tz())::date as d from (
      select occurred_at as t from core.documents x where not exists (select 1 from core.item_events e join core.items i on i.id = e.item_id
                                                                      where e.document_id = x.id and i.kind = 'project')
      union all select received_at from core.documents x where not exists (select 1 from core.item_events e join core.items i on i.id = e.item_id
                                                                           where e.document_id = x.id and i.kind = 'project')
      union all select e.occurred_at from core.item_events e join core.items i on i.id = e.item_id where i.kind <> 'project'
      union all select e.received_at from core.item_events e join core.items i on i.id = e.item_id where i.kind <> 'project') x) y
$function$;
