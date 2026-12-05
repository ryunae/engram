CREATE OR REPLACE FUNCTION manuscript.apply(p_self_host text, p_epoch integer, p_actor text, p_item bigint, p_version integer, p_field text, p_text text, p_snapshot bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare it core.items;
begin
  perform core.gate(p_self_host, p_epoch);
  it := manuscript.note(p_item, true);
  if it.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  if not exists (select 1 from manuscript.snapshots s
                  where s.id = p_snapshot and s.item_id = p_item and s.item_version = it.version and s.body = it.body) then
    raise exception 'kb_reject:snapshot_required';
  end if;
  return core.update_item(p_self_host, p_epoch, p_actor, p_item, p_version,
           case p_field when 'body' then jsonb_build_object('body', p_text)
                        when 'synopsis' then jsonb_build_object('props', it.props || jsonb_build_object('synopsis', p_text)) end,
           null, null, null);
end $function$;
