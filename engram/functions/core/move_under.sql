CREATE OR REPLACE FUNCTION core.move_under(p_self_host text, p_epoch integer, p_actor text, p_child bigint, p_parent bigint)
 RETURNS bigint
 LANGUAGE plpgsql
AS $function$
declare v_old core.links;
begin
  perform core.gate(p_self_host, p_epoch);
  select * into v_old from core.links where from_id = p_child and kind = 'parent';
  if found then
    if v_old.to_id = p_parent then return v_old.id; end if;
    perform core.remove_link(p_self_host, p_epoch, p_actor, v_old.id, null);
  end if;
  -- 빈 부모는 떼기만 한다(화면의 「큰 영역 없음」)
  if p_parent is null then return null; end if;
  return core.add_link(p_self_host, p_epoch, p_actor, p_child, p_parent, 'parent', '{}', null);
end $function$;
