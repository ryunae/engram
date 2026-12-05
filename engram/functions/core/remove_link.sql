CREATE OR REPLACE FUNCTION core.remove_link(p_self_host text, p_epoch integer, p_actor text, p_link_id bigint, p_occurred_at text)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
declare l core.links; v_occ timestamptz;
begin
  perform core.gate(p_self_host, p_epoch);
  v_occ := core.occurred(p_occurred_at);
  delete from core.links where id = p_link_id and kind <> 'mention' returning * into l;
  if not found then
    if exists (select 1 from core.link_events where link_id = p_link_id and op = 'remove' and kind <> 'mention') then return; end if;
    raise exception 'kb_reject:not_found';
  end if;
  insert into core.link_events (link_id, op, from_id, to_id, kind, props, actor, occurred_at)
  values (l.id, 'remove', l.from_id, l.to_id, l.kind, l.props, p_actor, v_occ);
end $function$;
