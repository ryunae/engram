CREATE OR REPLACE FUNCTION manuscript.add(p_self_host text, p_epoch integer, p_actor text, p_parent bigint, p_item jsonb, p_source_key text, p_said_by text, p_text text, p_before bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare par core.items; v_cap jsonb; v_id bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  select * into par from core.items where id = p_parent;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if par.kind not in ('note', 'project') then raise exception 'kb_reject:invalid_link'; end if;
  v_cap := core.capture(p_self_host, p_epoch, p_actor, p_source_key, p_said_by, p_text, jsonb_build_array(
             p_item || jsonb_build_object('kind', 'note', 'type', manuscript.note_frame(),
                                          'project_id', case when par.kind = 'project' then par.id else par.project_id end)), null);
  v_id := (v_cap -> 'items' -> 0 ->> 'id')::bigint;
  if not (v_cap ->> 'replayed')::boolean then
    perform manuscript.move(p_self_host, p_epoch, p_actor, v_id, p_parent, p_before);
  end if;
  return jsonb_build_object('item', core.item(v_id), 'replayed', v_cap -> 'replayed', 'document_id', v_cap -> 'document_id',
                            'parent', p_parent);
end $function$;
