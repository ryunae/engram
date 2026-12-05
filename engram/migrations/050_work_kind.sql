-- 050: 막힌 일의 종류. 작업 칸에 kind(hold = 보류, decision = 결정 대기)를 더한다. 없으면 그냥 막힘이다.
-- 있던 일에는 값을 채우지 않는다. 옛 코드는 이 칸을 읽지 않으므로 그대로 동작한다.

with up as (
  update core.types
     set props = props || '[{"name": "kind", "format": "select", "options": ["hold", "decision"]}]'::jsonb,
         version = version + 1, updated_by = 'system', updated_at = now()
   where name = core.work_frame()
     and not exists (select 1 from jsonb_array_elements(props) p
                      where p ->> 'name' = 'kind' or coalesce(p -> 'aliases', '[]') ? 'kind')
  returning *)
insert into core.type_events (name, version, actor, definition)
select name, version, updated_by, jsonb_build_object('kind', kind, 'subkinds', subkinds, 'statuses', statuses, 'props', props) from up;

-- work post 가 kind 를 받는다. 막는 글(blocked_on)과 함께 주거나 이미 막힌 일에만 줄 수 있다.
-- 막는 글만 새로 쓰면 종류는 지워진다(새 이유는 그냥 막힘에서 시작한다). 풀면 둘 다 지운다.
create or replace function core.work_post(
  p_self_host text, p_epoch integer, p_actor text, p_session text, p_id bigint, p_fields jsonb, p_key text, p_text text, p_owner boolean
) returns jsonb
language plpgsql as $$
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
  v_doc := core.work_replay(p_actor, p_key, v_text);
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

  v_doc := core.work_log(p_self_host, p_epoch, p_actor, p_key, p_id, it.project_id, v_text);
  if v_changes <> '{}' then
    perform core.update_item(p_self_host, p_epoch, p_actor, p_id, it.version, v_changes, null, null, null);
  end if;
  -- 봇의 몫이 끝났다. 검토 대기가 만료로 보이면 안 된다.
  if coalesce(btrim(p_fields ->> 'pr'), '') <> '' then delete from core.claims where item_id = p_id; end if;
  perform core.work_extend(p_actor, p_session, null);
  return core.work_reply(p_id, v_doc, '{}');
end $$;
