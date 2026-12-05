CREATE OR REPLACE FUNCTION core.claim_alias(p_item_id bigint, p_alias text, p_actor text)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform core.assert_gated();
  if coalesce(core.norm_name(p_alias), '') = '' or core.norm_name(p_alias) in (core.norm_name('(없음)'), core.norm_name('인박스')) then
    raise exception 'kb_reject:invalid_change';
  end if;
  with added as (insert into core.aliases (alias, item_id, created_by) values (btrim(normalize(p_alias, NFC)), p_item_id, p_actor)
                 on conflict ((core.norm_name(alias))) do nothing
                 returning alias)
  insert into core.alias_events (op, alias, item_id, actor) select 'add', alias, p_item_id, p_actor from added;
  if (select item_id from core.aliases where core.norm_name(alias) = core.norm_name(p_alias)) is distinct from p_item_id then
    raise exception 'kb_reject:alias_taken';
  end if;
end $function$;
