CREATE OR REPLACE FUNCTION core.work_replay(p_actor text, p_key text, p_text text)
 RETURNS bigint
 LANGUAGE plpgsql
 STABLE
AS $function$
declare d core.documents;
begin
  select * into d from core.documents where actor = p_actor and source_key = p_key;
  if not found then return null; end if;
  if p_text is not null and position(p_text in d.text) = 0 then raise exception 'kb_reject:source_key_reused'; end if;
  return d.id;
end $function$;
