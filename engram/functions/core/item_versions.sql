CREATE OR REPLACE FUNCTION core.item_versions(p_id bigint, p_limit integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    select coalesce(jsonb_agg(jsonb_build_object('version', t.version, 'actor', t.actor, 'at', t.received_at,
                                                 'chars', char_length(t.changes ->> 'body'))
                              order by t.version desc), '[]')
      from (select e.version, e.actor, e.received_at, e.changes
              from core.item_events e
             where e.item_id = p_id and jsonb_typeof(e.changes -> 'body') = 'string'
             order by e.version desc limit p_limit) t);
end $function$;
