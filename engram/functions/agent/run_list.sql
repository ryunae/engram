CREATE OR REPLACE FUNCTION agent.run_list(p_module text, p_limit integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (select coalesce(jsonb_agg(to_jsonb(r) order by r.at desc, r.id desc), '[]')
    from (select id, job_id, module, engine, model, effort, auth, ok, error, ms, prompt_chars, reply_chars, cost_usd, at
            from agent.runs
           where p_module is null or module = p_module
           order by at desc, id desc
           limit p_limit) r);
end $function$;
