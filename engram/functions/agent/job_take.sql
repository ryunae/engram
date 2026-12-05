CREATE OR REPLACE FUNCTION agent.job_take(p_stale_min integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare j agent.jobs;
begin
  -- 실행기(engram-agent jobs)만 부른다. 오래 도는 채로 멈춘 일(실행기가 죽음)은 실패로 닫고, 가장 먼저 맡긴 일 하나를 집는다
  update agent.jobs set state = 'failed', finished_at = now()
   where state = 'running' and started_at < now() - make_interval(mins => p_stale_min);
  select * into j from agent.jobs where state = 'queued' order by created_at, id limit 1 for update skip locked;
  if not found then return null; end if;
  update agent.jobs set state = 'running', started_at = now() where id = j.id returning * into j;
  return to_jsonb(j);
end $function$;
