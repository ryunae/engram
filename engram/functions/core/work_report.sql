CREATE OR REPLACE FUNCTION core.work_report(p_self_host text, p_epoch integer, p_actor text, p_session text, p_id bigint, p_report text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it core.items; v_status text;
  v_report text := nullif(btrim(p_report, E' \t\r\n'), '');
begin
  -- 노션 「봇 규칙」의 「사용자가 이미 쓴 같은 일」: 그 할 일 본문 맨 위에 보고만 넣는다. 상태, 날, 담당은 그대로다
  -- (끝내기는 사용자 몫). 작업판 일(core.work_task)은 잡아서 work_done 으로 끝낸다.
  -- 잡지 않고 쓰니 다른 세션이 잡고 있는 일에는 못 쓴다. 같은 보고가 이미 맨 위에 있으면 다시 넣지 않는다(되풀이).
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  perform set_config('TimeZone', core.tz(), true);
  if v_report is null then raise exception 'kb_reject:invalid_change'; end if;
  select * into it from core.items where id = p_id and kind = 'task' for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if core.work_task(p_id) then raise exception 'kb_reject:invalid_change'; end if;
  select s.status into v_status from core.state_at('infinity') s where s.id = p_id;
  if v_status = 'cancelled' then raise exception 'kb_reject:done'; end if;
  if exists (select 1 from core.claims c where c.item_id = p_id and c.until > now()
              and (c.actor <> p_actor or c.session <> p_session)) then
    raise exception 'kb_reject:claimed';
  end if;
  if starts_with(coalesce(it.body, ''), v_report) then return core.work_reply(p_id, null, '{"replayed": true}'); end if;
  perform core.update_item(p_self_host, p_epoch, p_actor, p_id, it.version, jsonb_build_object('body',
    case when nullif(btrim(coalesce(it.body, ''), E' \t\r\n'), '') is null then v_report else v_report || E'\n\n' || it.body end),
    null, null, null);
  return core.work_reply(p_id, null, '{}');
end $function$;
