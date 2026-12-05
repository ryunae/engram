CREATE OR REPLACE FUNCTION agent.report_list(p_kind text, p_limit integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  return jsonb_build_object(
    'unread', (select count(*) from agent.reports where kind = p_kind and read_at is null),
    'items', (select coalesce(jsonb_agg(to_jsonb(r) order by r.day desc), '[]')
                from (select id, kind, day, body, engine, model, made_at, read_at, read_by
                        from agent.reports
                       where kind = p_kind
                       order by day desc
                       limit p_limit) r));
end $function$;
