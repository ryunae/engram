CREATE OR REPLACE FUNCTION core.work_release(p_self_host text, p_epoch integer, p_actor text, p_session text, p_id bigint, p_key text, p_text text, p_owner boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it core.items; v_who text; v_doc bigint;
  v_text text := nullif(btrim(p_text, E' \t\r\n'), '');
begin
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  perform set_config('TimeZone', core.tz(), true);
  select * into it from core.items where id = p_id and kind = 'task' for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_doc := core.work_replay(p_actor, p_key, v_text, p_id, 'release');
  if v_doc is not null then return core.work_reply(p_id, v_doc, '{"replayed": true}'); end if;
  perform core.work_guard(p_id, p_actor, p_session, p_owner);

  if v_text is not null then v_doc := core.work_log(p_self_host, p_epoch, p_actor, p_key, p_id, it.project_id, v_text, 'release'); end if;
  delete from core.claims where item_id = p_id;
  select s.assignee into v_who from core.state_at('infinity') s where s.id = p_id;
  if v_who is not null then
    perform core.update_item(p_self_host, p_epoch, p_actor, p_id, it.version, '{"assignee": ""}', null, null, null);
  end if;
  perform core.work_extend(p_actor, p_session, null);
  return core.work_reply(p_id, v_doc, '{}');
end $function$;
