CREATE OR REPLACE FUNCTION manuscript.replace_undo(p_self_host text, p_epoch integer, p_actor text, p_root bigint, p_rows jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_live bigint[]; r record; old manuscript.snapshots; it core.items; v_done jsonb := '[]'; v_skip jsonb := '[]';
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if jsonb_typeof(p_rows) is distinct from 'array' or jsonb_array_length(p_rows) not between 1 and 500 then
    raise exception 'kb_reject:invalid_change';
  end if;
  select coalesce(array_agg(n.id), '{}') into v_live from manuscript.live_notes(p_root) n;
  for r in select distinct (x ->> 0)::bigint as snapshot, (x ->> 1)::integer as version from jsonb_array_elements(p_rows) x order by 1 loop
    select * into old from manuscript.snapshots where id = r.snapshot;
    if not found or not (old.item_id = any (v_live)) then
      v_skip := v_skip || jsonb_build_object('id', old.item_id, 'title', coalesce(old.title, ''), 'reason', 'gone');
      continue;
    end if;
    select * into it from core.items i where i.id = old.item_id for update;
    if it.version <> r.version then
      v_skip := v_skip || jsonb_build_object('id', it.id, 'title', it.title, 'reason', 'changed');
      continue;
    end if;
    perform manuscript.restore(p_self_host, p_epoch, p_actor, old.id, it.version);
    v_done := v_done || jsonb_build_object('id', it.id, 'title', it.title);
  end loop;
  return jsonb_build_object('done', v_done, 'skipped', v_skip);
end $function$;
