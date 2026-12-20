CREATE OR REPLACE FUNCTION core.patch_board_spots(p_self_host text, p_epoch integer, p_actor text, p_root bigint, p_set jsonb, p_drop jsonb)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
declare
  v_drop text[];
begin
  perform core.gate(p_self_host, p_epoch);
  -- 서랍은 노트 묶음이라 판이 없다(판에서 만드는 할 일을 서랍이 못 받는다)
  if not exists (select 1 from core.items where id = p_root and kind = 'project'
                                           and subkind <> all (core.who_kinds() || 'drawer'::text)) then
    raise exception 'kb_reject:not_found';
  end if;
  if jsonb_typeof(p_set) <> 'object' or jsonb_typeof(p_drop) <> 'array' then
    raise exception 'kb_reject:invalid_change';
  end if;
  v_drop := array(select jsonb_array_elements_text(p_drop));
  insert into core.board_spots (root, spots, updated_by) values (p_root, p_set - v_drop, p_actor)
  on conflict (root) do update
     set spots = (core.board_spots.spots || p_set) - v_drop, updated_by = excluded.updated_by, updated_at = now();
  delete from core.board_spots where root = p_root and spots = '{}'::jsonb;
  if (select count(*) from core.board_spots b, jsonb_object_keys(b.spots) where b.root = p_root) > 2000 then
    raise exception 'kb_reject:invalid_change';
  end if;
end $function$;
