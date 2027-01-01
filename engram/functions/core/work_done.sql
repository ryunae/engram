CREATE OR REPLACE FUNCTION core.work_done(p_self_host text, p_epoch integer, p_actor text, p_session text, p_id bigint, p_evidence text, p_key text, p_text text, p_owner boolean, p_report text DEFAULT NULL::text, p_result text DEFAULT NULL::text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it core.items; v_status text; v_doc bigint; v_day date; v_repeat jsonb; v_changes jsonb; v_props jsonb;
  v_evidence text := nullif(btrim(p_evidence, E' \t\r\n'), '');
  v_text text := nullif(btrim(p_text, E' \t\r\n'), '');
  v_report text := nullif(btrim(p_report, E' \t\r\n'), '');
  v_result text := nullif(btrim(p_result, E' \t\r\n'), '');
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

  select s.status, s.day, s.repeat into v_status, v_day, v_repeat from core.state_at('infinity') s where s.id = p_id;
  if v_status = 'done' and it.props ->> 'evidence' = v_evidence then return core.work_reply(p_id, null, '{"replayed": true}'); end if;
  if v_status in ('done', 'cancelled') then raise exception 'kb_reject:done'; end if;
  perform core.work_guard(p_id, p_actor, p_session, p_owner);

  -- 노션 「봇 규칙」의 끝: 날은 끝낸 날이다. 다른 날이 적혀 있었으면 바꾸기 전에 그 날을 작업일지 끝 줄에 남긴다
  -- (첫 줄은 작업일지 제목이라 봇의 마지막 글로 둔다). 반복 할 일은 날로 다음 회차를 정하니 날을 그대로 둔다.
  if v_repeat is null and v_day is not null and v_day <> current_date then
    v_text := concat_ws(E'\n', v_text, '원래 날: ' || to_char(v_day, 'YYYY-MM-DD'));
  end if;
  if v_text is not null then v_doc := core.work_log(p_self_host, p_epoch, p_actor, p_key, p_id, it.project_id, v_text, 'done'); end if;
  -- 결과 주소(result)는 PR 이 아닌 결과물(문서, 시안)이다. 주소 모양은 작업 틀(url)이 본다.
  v_props := it.props || jsonb_build_object('evidence', v_evidence);
  if v_result is not null then v_props := v_props || jsonb_build_object('result', v_result); end if;
  v_changes := jsonb_build_object('status', 'done', 'props', v_props);
  if v_repeat is null then v_changes := v_changes || jsonb_build_object('day', current_date); end if;
  -- 보고(report)는 본문 맨 위에 둔다. 있던 본문은 빈 줄 하나 아래로 내려간다.
  if v_report is not null then
    v_changes := v_changes || jsonb_build_object('body',
      case when nullif(btrim(coalesce(it.body, ''), E' \t\r\n'), '') is null then v_report else v_report || E'\n\n' || it.body end);
  end if;
  perform core.update_item(p_self_host, p_epoch, p_actor, p_id, it.version, v_changes, null, null, null);
  perform core.work_extend(p_actor, p_session, null);
  return core.work_reply(p_id, v_doc, '{}');
end $function$;
