CREATE OR REPLACE FUNCTION core.work_post(p_self_host text, p_epoch integer, p_actor text, p_session text, p_id bigint, p_fields jsonb, p_key text, p_text text, p_owner boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it core.items; v_status text; v_doc bigint; v_props jsonb; v_changes jsonb := '{}';
  v_text text := nullif(btrim(p_text, E' \t\r\n'), '');
  v_unblock boolean := coalesce(p_fields -> 'unblock' = 'true', false);
begin
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  perform set_config('TimeZone', core.tz(), true);
  if v_text is null or jsonb_typeof(p_fields) is distinct from 'object'
     or p_fields - array['branch', 'pr', 'blocked_on', 'unblock', 'kind'] <> '{}'
     or (p_fields ? 'unblock' and (not v_unblock or p_fields ? 'blocked_on' or p_fields ? 'kind'))
     or (p_fields ? 'blocked_on' and coalesce(btrim(p_fields ->> 'blocked_on'), '') = '')
     or (p_fields ? 'kind' and coalesce(p_fields ->> 'kind' not in ('hold', 'decision'), true)) then
    raise exception 'kb_reject:invalid_change';
  end if;
  select * into it from core.items where id = p_id and kind = 'task' for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_doc := core.work_replay(p_actor, p_key, v_text, p_id, 'post');
  if v_doc is not null then return core.work_reply(p_id, v_doc, '{"replayed": true}'); end if;
  perform core.work_guard(p_id, p_actor, p_session, p_owner);

  select s.status into v_status from core.state_at('infinity') s where s.id = p_id;
  if p_fields ? 'kind' and not p_fields ? 'blocked_on' and v_status is distinct from 'blocked' then
    raise exception 'kb_reject:invalid_change';
  end if;
  v_props := it.props - case when v_unblock then array['blocked_on', 'kind']
                             when p_fields ? 'blocked_on' then array['kind'] else '{}'::text[] end;
  v_props := v_props || (p_fields - 'unblock');
  if v_props <> it.props then v_changes := jsonb_build_object('props', v_props); end if;
  if p_fields ? 'blocked_on' then v_changes := v_changes || '{"status": "blocked"}'; end if;
  if v_unblock then v_changes := v_changes || '{"status": "todo"}'; end if;
  if v_status in ('done', 'cancelled') and p_fields <> '{}' then raise exception 'kb_reject:done'; end if;

  v_doc := core.work_log(p_self_host, p_epoch, p_actor, p_key, p_id, it.project_id, v_text, 'post');
  if v_changes <> '{}' then
    perform core.update_item(p_self_host, p_epoch, p_actor, p_id, it.version, v_changes, null, null, null);
  end if;
  -- 봇의 몫이 끝났다. 검토 대기가 만료로 보이면 안 된다.
  if coalesce(btrim(p_fields ->> 'pr'), '') <> '' then delete from core.claims where item_id = p_id; end if;
  perform core.work_extend(p_actor, p_session, null);
  return core.work_reply(p_id, v_doc, '{}');
end $function$;
