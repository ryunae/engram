CREATE OR REPLACE FUNCTION core.item_changes(p_id bigint, p_limit integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with ids as materialized (select p_id as id union select core.member_ids(p_id)),
    r as (select 1 as ord, e.item_id as id, e.version, e.received_at from core.item_events e where e.item_id in (select id from ids)
          union all
          select 3, e.link_id, case e.op when 'add' then 1 else 0 end, e.received_at from core.link_events e
           where e.kind = 'area' and (e.from_id in (select id from ids) or e.to_id in (select * from core.area_scope(p_id))))
    select coalesce(jsonb_agg(core.change_row(t.ord, t.id, t.version)
                              order by t.received_at desc, t.ord desc, t.id desc, t.version desc), '[]')
      from (select * from r order by received_at desc, ord desc, id desc, version desc limit p_limit) t);
end $function$;
