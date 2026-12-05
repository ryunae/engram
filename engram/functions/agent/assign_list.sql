CREATE OR REPLACE FUNCTION agent.assign_list(p_modules text[])
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (select coalesce(jsonb_agg(jsonb_build_object(
           'module', m.module,
           'engine', coalesce(a.engine, 'off'),
           'model', a.model,
           'effort', a.effort,
           'fallback', coalesce(a.fallback, false),
           'month_cap_usd', a.month_cap_usd,
           'labels', to_jsonb(coalesce(a.labels, '{}'::text[])),
           'updated_by', a.updated_by,
           'updated_at', a.updated_at)
         order by m.n), '[]')
    from unnest(p_modules) with ordinality as m(module, n)
    left join agent.assign a on a.module = m.module);
end $function$;
