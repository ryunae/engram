CREATE OR REPLACE FUNCTION manuscript.place(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_parent bigint, p_n numeric)
 RETURNS bigint
 LANGUAGE plpgsql
AS $function$
declare v_old core.links;
begin
  select * into v_old from core.links where from_id = p_id and kind = 'in';
  if found then
    if v_old.to_id = p_parent and manuscript.n_of(v_old.props) = p_n then return v_old.id; end if;
    perform core.remove_link(p_self_host, p_epoch, p_actor, v_old.id, null);
  end if;
  return core.add_link(p_self_host, p_epoch, p_actor, p_id, p_parent, 'in', jsonb_build_object('n', trim_scale(p_n)), null);
end $function$;
