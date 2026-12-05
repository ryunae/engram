CREATE OR REPLACE FUNCTION agent.job_finish(p_id bigint, p_ok boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare j agent.jobs;
begin
  -- 실행기만 부른다. 도는 중인 일만 닫는다(이미 닫힌 일은 그대로)
  update agent.jobs set state = case when p_ok then 'done' else 'failed' end, finished_at = now()
   where id = p_id and state = 'running' returning * into j;
  if not found then select * into j from agent.jobs where id = p_id; end if;
  return to_jsonb(j);
end $function$;
