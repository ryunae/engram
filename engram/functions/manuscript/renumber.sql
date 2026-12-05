CREATE OR REPLACE FUNCTION manuscript.renumber(p_self_host text, p_epoch integer, p_actor text, p_parent bigint, p_order bigint[])
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare v_now bigint[];
begin
  perform core.gate(p_self_host, p_epoch);
  perform pg_advisory_xact_lock(hashtext('core.links'));
  if not exists (select 1 from core.items where id = p_parent) then raise exception 'kb_reject:not_found'; end if;
  select coalesce(array_agg(k.id order by k.pos), '{}') into v_now from manuscript.kids(p_parent) k;
  if p_order is not null and (cardinality(p_order) <> cardinality(v_now) or not (p_order @> v_now and v_now @> p_order)) then
    raise exception 'kb_reject:invalid_change';
  end if;
  perform manuscript.lay(p_self_host, p_epoch, p_actor, p_parent, coalesce(p_order, v_now));
  return manuscript.children(p_parent);
end $function$;
