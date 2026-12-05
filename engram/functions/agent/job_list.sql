CREATE OR REPLACE FUNCTION agent.job_list(p_module text, p_target bigint, p_limit integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  -- 새 일부터. 그 일의 마지막 실행 기록에서 어떻게 돌았는지와 실패 까닭을 붙인다
  return (select coalesce(jsonb_agg(to_jsonb(x) order by x.id desc), '[]')
    from (select j.id, j.module, j.kind, j.target, j.state, j.asked_by, j.created_at, j.started_at, j.finished_at,
                 r.engine, r.model, r.auth, r.error
            from agent.jobs j
            left join lateral (select engine, model, auth, error from agent.runs where job_id = j.id order by id desc limit 1) r on true
           where (p_module is null or j.module = p_module) and (p_target is null or j.target = p_target)
           order by j.id desc
           limit p_limit) x);
end $function$;
