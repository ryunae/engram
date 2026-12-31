CREATE OR REPLACE FUNCTION core.work_done(p_self_host text, p_epoch integer, p_actor text, p_session text, p_id bigint, p_evidence text, p_key text, p_text text, p_owner boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it core.items; v_status text; v_doc bigint;
  v_evidence text := nullif(btrim(p_evidence, E' \t\r\n'), '');
  v_text text := nullif(btrim(p_text, E' \t\r\n'), '');
begin
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  perform set_config('TimeZone', core.tz(), true);
  if v_evidence is null then raise exception 'kb_reject:invalid_change'; end if;
  -- 반복 할 일은 끝낼 때 다음 회차에 연결을 옮겨 적는다(core.repeat_next). 연결 쓰기와 같은 차례로 잠금을 먼저 잡는다(update_item 과 같다).
  if exists (select 1 from core.state_at('infinity') a where a.id = p_id and a.repeat is not null) then
    perform pg_advisory_xact_lock(hashtext('core.links'));
  end if;
  select * into it from core.items where id = p_id and kind = 'task' for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_doc := core.work_replay(p_actor, p_key, v_text, p_id, 'done');
  if v_doc is not null then return core.work_reply(p_id, v_doc, '{"replayed": true}'); end if;

  select s.status into v_status from core.state_at('infinity') s where s.id = p_id;
  if v_status = 'done' and it.props ->> 'evidence' = v_evidence then return core.work_reply(p_id, null, '{"replayed": true}'); end if;
  if v_status in ('done', 'cancelled') then raise exception 'kb_reject:done'; end if;
  perform core.work_guard(p_id, p_actor, p_session, p_owner);

  if v_text is not null then v_doc := core.work_log(p_self_host, p_epoch, p_actor, p_key, p_id, it.project_id, v_text, 'done'); end if;
  perform core.update_item(p_self_host, p_epoch, p_actor, p_id, it.version,
    jsonb_build_object('status', 'done', 'props', it.props || jsonb_build_object('evidence', v_evidence)), null, null, null);
  perform core.work_extend(p_actor, p_session, null);
  return core.work_reply(p_id, v_doc, '{}');
end $function$;
