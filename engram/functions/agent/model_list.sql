CREATE OR REPLACE FUNCTION agent.model_list(p_engine text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (select coalesce(jsonb_agg(jsonb_build_object('engine', engine, 'slug', slug, 'title', title, 'efforts', to_jsonb(efforts), 'seen_at', seen_at)
                  order by engine, seen_at desc, slug collate "C"), '[]')
    from agent.models
   where p_engine is null or engine = p_engine);
end $function$;
