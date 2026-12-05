CREATE OR REPLACE FUNCTION core.remove_alias(p_self_host text, p_epoch integer, p_actor text, p_item_id bigint, p_alias text)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform core.gate(p_self_host, p_epoch);
  if exists (select 1 from core.items where id = p_item_id and kind = 'project' and core.norm_name(title) = core.norm_name(p_alias)) then
    raise exception 'kb_reject:invalid_change';
  end if;
  with gone as (delete from core.aliases where item_id = p_item_id and core.norm_name(alias) = core.norm_name(p_alias)
                returning alias)
  insert into core.alias_events (op, alias, item_id, actor) select 'remove', alias, p_item_id, p_actor from gone;
  if not found then raise exception 'kb_reject:not_found'; end if;
end $function$;
