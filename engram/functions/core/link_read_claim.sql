CREATE OR REPLACE FUNCTION core.link_read_claim(p_self_host text, p_epoch integer, p_module text, p_kind text, p_gap_s integer)
 RETURNS boolean
 LANGUAGE plpgsql
AS $function$
-- 바깥 모듈에 물어도 되는지 정하고, 되면 묻기 시작한 때를 적는다(API, 정본 기기에서만).
-- 연결 스위치가 닫혀 있으면 묻지 않는다. 마지막으로 묻기 시작한 지 p_gap_s 초(1 이상)가 안 됐으면 묻지 않는다.
-- 둘이 동시에 불러도 하나만 참을 받는다(화면을 열 때 1분, 뒤에서 도는 고리는 한 시간).
declare
  v_ok boolean;
begin
  perform core.gate(p_self_host, p_epoch);
  if not coalesce((core.module_switch(p_module) ->> 'on')::boolean, false) then
    return false;
  end if;
  insert into core.link_reads (module, kind) values (p_module, p_kind) on conflict do nothing;
  update core.link_reads
     set tried_at = now()
   where module = p_module and kind = p_kind
     and (tried_at is null or tried_at <= now() - make_interval(secs => greatest(1, coalesce(p_gap_s, 3600))))
  returning true into v_ok;
  return coalesce(v_ok, false);
end $function$;
