CREATE OR REPLACE FUNCTION core.add_alias(p_self_host text, p_epoch integer, p_actor text, p_item_id bigint, p_alias text)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.items where id = p_item_id) then raise exception 'kb_reject:not_found'; end if;
  perform core.claim_alias(p_item_id, p_alias, p_actor);
end $function$;
