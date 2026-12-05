CREATE OR REPLACE FUNCTION manuscript.snapshot_rename(p_self_host text, p_epoch integer, p_actor text, p_snapshot bigint, p_label text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare s manuscript.snapshots;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if char_length(coalesce(p_label, '')) > 200 then raise exception 'kb_reject:invalid_change'; end if;
  select * into s from manuscript.snapshots where id = p_snapshot for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  perform manuscript.note(s.item_id, true);
  update manuscript.snapshots set label = coalesce(p_label, '') where id = p_snapshot returning * into s;
  return manuscript.snapshot_head(s);
end $function$;
