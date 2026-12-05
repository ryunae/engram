CREATE OR REPLACE FUNCTION core.item_version(p_id bigint, p_version integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    select jsonb_build_object('id', i.id, 'kind', i.kind, 'title', i.title, 'current', i.version,
                              'version', e.version, 'actor', e.actor, 'at', e.received_at, 'body', e.changes ->> 'body')
      from core.items i
      join lateral (select v.version, v.actor, v.received_at, v.changes
                      from core.item_events v
                     where v.item_id = i.id and v.version <= p_version and jsonb_typeof(v.changes -> 'body') = 'string'
                     order by v.version desc limit 1) e on true
     where i.id = p_id);
end $function$;
