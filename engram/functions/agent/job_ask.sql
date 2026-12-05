CREATE OR REPLACE FUNCTION agent.job_ask(p_self_host text, p_epoch integer, p_actor text, p_module text, p_kind text, p_target bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare a agent.assign; j agent.jobs;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  -- 맥의 실행기(engram-agent jobs)가 돌릴 수 있는 담당만 받는다. 끔·박스 봇(grok) 자리는 맡길 곳이 없다
  select * into a from agent.assign where module = p_module;
  if not found or a.engine not in ('claude', 'gemini') then raise exception 'kb_reject:no_worker'; end if;
  if p_target is not null and not exists (select 1 from core.items where id = p_target) then
    raise exception 'kb_reject:not_found';
  end if;
  -- 같은 일이 이미 기다리거나 도는 중이면 새로 만들지 않고 그것을 돌려준다(단추를 두 번 눌러도 한 번)
  select * into j from agent.jobs
   where module = p_module and kind = p_kind and target is not distinct from p_target and state in ('queued', 'running')
   order by id desc limit 1;
  if found then
    return to_jsonb(j) || jsonb_build_object('again', true);
  end if;
  if (select count(*) from agent.jobs where module = p_module and state = 'queued') >= 5 then
    raise exception 'kb_reject:too_many';
  end if;
  insert into agent.jobs (module, kind, target, asked_by) values (p_module, p_kind, p_target, p_actor) returning * into j;
  return to_jsonb(j) || jsonb_build_object('again', false);
end $function$;
