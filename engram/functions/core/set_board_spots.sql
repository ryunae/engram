CREATE OR REPLACE FUNCTION core.set_board_spots(p_self_host text, p_epoch integer, p_actor text, p_root bigint, p_spots jsonb)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.items where id = p_root and kind = 'project' and subkind <> all (core.who_kinds())) then
    raise exception 'kb_reject:not_found';
  end if;
  if p_spots = '{}'::jsonb then
    delete from core.board_spots where root = p_root;
  else
    insert into core.board_spots (root, spots, updated_by) values (p_root, p_spots, p_actor)
    on conflict (root) do update set spots = excluded.spots, updated_by = excluded.updated_by, updated_at = now();
  end if;
end $function$;
