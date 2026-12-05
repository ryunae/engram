CREATE OR REPLACE FUNCTION manuscript.restore(p_self_host text, p_epoch integer, p_actor text, p_snapshot bigint, p_version integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare old manuscript.snapshots; it core.items; s manuscript.snapshots;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  select * into old from manuscript.snapshots where id = p_snapshot;
  if not found then raise exception 'kb_reject:not_found'; end if;
  it := manuscript.note(old.item_id, true);
  if it.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  if it.body = old.body then return jsonb_build_object('item', core.item(it.id), 'noop', true, 'snapshot', null); end if;
  s := manuscript.take(p_actor, it, format('스냅샷 #%s 되돌리기 전', old.id), null);
  return manuscript.apply(p_self_host, p_epoch, p_actor, it.id, p_version, 'body', old.body, s.id)
         || jsonb_build_object('snapshot', manuscript.snapshot_head(s));
end $function$;
