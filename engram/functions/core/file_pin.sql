CREATE OR REPLACE FUNCTION core.file_pin(p_self_host text, p_epoch integer, p_file_id bigint, p_owner text)
 RETURNS boolean
 LANGUAGE plpgsql
AS $function$
begin
  -- 모듈(p_owner, 예: ledger)이 쓰는 파일을 꽂는다. 꽂힌 파일은 본문에 없어도 core.file_sweep 이 지우지 않는다.
  -- 새로 꽂았으면 true, 이미 꽂혀 있으면 false. 없는 파일은 not_found 다
  perform core.gate(p_self_host, p_epoch);
  if p_owner is null or p_owner !~ '^[a-z]{1,32}$' then raise exception 'kb_reject:invalid_change'; end if;
  if not exists (select 1 from core.files where id = p_file_id) then raise exception 'kb_reject:not_found'; end if;
  insert into core.file_pins (file_id, owner) values (p_file_id, p_owner) on conflict do nothing;
  if not found then return false; end if;
  update core.files set unused_since = null where id = p_file_id and unused_since is not null;
  return true;
end $function$;
