CREATE OR REPLACE FUNCTION core.module_switch_set(p_self_host text, p_epoch integer, p_actor text, p_module text, p_on boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 연결 스위치를 열거나 닫는다. 주인만 부른다(API 가 owner 범위와 주인 이름표를 본다). 이미 그 상태면 줄을 더하지 않고
-- changed=false 로 지금 상태를 돌려준다. 같은 연결을 둘이 동시에 바꾸면 차례대로 한다(advisory lock).
declare
  now_on boolean;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_module is null or p_module !~ '^[a-z]{1,32}$' or p_on is null then
    raise exception 'kb_reject:unknown_module';
  end if;
  perform pg_advisory_xact_lock(hashtext('module_switch:' || p_module));
  select turned_on into now_on from core.module_switches where module = p_module order by id desc limit 1;
  if coalesce(now_on, false) = p_on then
    return core.module_switch(p_module) || jsonb_build_object('changed', false);
  end if;
  insert into core.module_switches (module, turned_on, actor) values (p_module, p_on, p_actor);
  return core.module_switch(p_module) || jsonb_build_object('changed', true);
end $function$;
