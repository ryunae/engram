CREATE OR REPLACE FUNCTION core.file_unpin(p_self_host text, p_epoch integer, p_file_id bigint, p_owner text)
 RETURNS boolean
 LANGUAGE plpgsql
AS $function$
begin
  -- 핀을 뺀다. 뺀 뒤 본문에도 없으면 다음 core.file_sweep 부터 유예(7일)를 센다. 뺐으면 true, 없던 핀이면 false
  perform core.gate(p_self_host, p_epoch);
  delete from core.file_pins where file_id = p_file_id and owner = p_owner;
  return found;
end $function$;
