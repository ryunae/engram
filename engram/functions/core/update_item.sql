CREATE OR REPLACE FUNCTION core.update_item(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_expected_version integer, p_changes jsonb, p_occurred_at text, p_source_key text, p_text text, p_said_by text DEFAULT 'user'::text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it core.items; v_type text; v_sub text; v_req jsonb; v_occ timestamptz; v_sha text; v_old text; v_doc bigint; v_eff jsonb;
  v_new integer; v_replayed boolean := false; v_noop boolean := false; v_item jsonb; v_who text; v_cur text;
  v_area bigint := core.area_in(p_changes); v_asked jsonb := p_changes; v_head text; v_body text; v_said jsonb := '{}'; v_next jsonb; v_tags jsonb;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  -- 연결 쓰기와 같은 차례로 잠근다. 행을 먼저 잡으면 add_link 와 서로 기다린다.
  -- 종류가 바뀌면 영역 깊이 검사가 연결을 읽으니 같은 잠금을 잡는다. 반복 할 일을 끝낼 때도 다음 회차에 연결을 옮겨 적으니 잡는다.
  if v_area is not null or p_changes ? 'subkind'
     or (p_changes ->> 'status' = 'done' and exists (select 1 from core.state_at('infinity') a where a.id = p_id and a.repeat is not null)) then
    perform pg_advisory_xact_lock(hashtext('core.links'));
  end if;
  select * into it from core.items where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  -- 영역은 사는 곳이 아니다. 프로젝트 칸에 영역이 오면 프로젝트는 그대로 두고 연결만 더한다.
  if it.kind = 'project' then v_area := null; end if;
  if v_area is not null then p_changes := (p_changes - 'project') || jsonb_build_object('project_id', it.project_id); end if;
  v_type := case when p_changes ? 'type' then p_changes ->> 'type' else it.type end;
  v_sub := case when p_changes ? 'subkind' then p_changes ->> 'subkind' else it.subkind end;
  perform 1 from core.types where name = v_type for share;
  v_req := core.normalize(it.kind, v_type, p_changes);
  -- 틀 없는 노트는 본문 첫 줄 「# 제목」과 제목이 같다. 본문이 오면 그 첫 줄로 제목을 맞추고(둘 다 오면 본문을 따른다),
  -- 제목만 오고 지금 본문이 「# 」 줄로 시작하면 그 줄을 새 제목으로 바꾼다. 「# 」 줄이 없는 본문은 예전처럼 제목과 따로다.
  -- 작업일지 노트는 뺀다(작업일지는 첫 줄이 제목인 따로 규칙이다).
  if it.kind = 'note' and v_type is null
     and not (case when v_req ? 'tags' then v_req -> 'tags' ? '작업일지' else '작업일지' = any (it.tags) end) then
    if v_req ? 'body' then
      v_head := core.title_line(v_req ->> 'body');
      if v_head is not null then
        -- 같이 온 제목이 본문 첫 줄과 다르면 답의 superseded 에 title 로 알린다
        if v_req ? 'title' then v_said := jsonb_build_object('title', v_req -> 'title'); end if;
        v_req := v_req || jsonb_build_object('title', v_head);
      end if;
    elsif v_req ? 'title' and core.title_line(it.body) is not null then
      v_body := core.with_title_line(it.body, v_req ->> 'title');
      v_head := core.title_line(v_body);
      if v_head is not null then v_req := v_req || jsonb_build_object('title', v_head, 'body', v_body); end if;
    end if;
  end if;
  -- 틀에 늘 붙는 태그(core.types.tags)는 뗄 수 없다. 태그나 틀을 고칠 때 빠진 것을 다시 붙이고, 보낸 태그와 달라지면 superseded 에 tags 로 알린다.
  if v_type is not null and v_req ?| array['type', 'tags'] then
    v_tags := core.with_type_tags(v_type, coalesce(v_req -> 'tags', to_jsonb(it.tags)));
    if v_req ? 'tags' and v_req -> 'tags' <> v_tags then v_said := v_said || jsonb_build_object('tags', v_req -> 'tags'); end if;
    v_req := v_req || jsonb_build_object('tags', v_tags);
  end if;
  -- 끝낸 일을 다시 열면 그 판의 PR 과 증거는 이번 일이 아니다. 지난 값은 변경 기록에 남는다.
  if it.kind = 'task' and v_req ->> 'status' in ('todo', 'blocked') and not v_req ? 'props' and it.props ?| array['pr', 'evidence']
     and (select a.status from core.state_at('infinity') a where a.id = p_id) in ('done', 'cancelled') then
    v_req := v_req || jsonb_build_object('props', it.props - array['pr', 'evidence']);
  end if;
  if v_req ? 'assignee' then
    v_who := coalesce(v_req ->> 'assignee', '');
    if v_who <> '' and v_who <> p_actor then raise exception 'kb_reject:invalid_change'; end if;
    select coalesce(a.assignee, '') into v_cur from core.state_at('infinity') a where a.id = p_id;
    if coalesce(v_cur, '') <> '' and v_cur <> p_actor and core.claim_live(p_id) then raise exception 'kb_reject:claimed'; end if;
  end if;
  v_occ := core.occurred(p_occurred_at);
  -- 사람, 장소와 일이 사는 곳은 서로 바뀌지 않는다. 바뀌면 붙은 일과 with 연결이 맞지 않는 행을 가리킨다.
  if coalesce(it.subkind = any (core.who_kinds()), false) <> coalesce(v_sub = any (core.who_kinds()), false) then
    raise exception 'kb_reject:invalid_change';
  end if;
  -- 영역은 두 단계까지다. 종류가 영역으로, 또는 영역에서 바뀌어도 그 모양을 지킨다.
  if v_sub is distinct from it.subkind and 'area' in (v_sub, it.subkind)
     and not core.area_nest_ok(p_id, v_sub, (select l.to_id from core.links l where l.from_id = p_id and l.kind = 'parent')) then
    raise exception 'kb_reject:invalid_change 영역은 두 단계까지예요(작은 영역이 있거나, 영역 밑이거나, 영역 연결이 있어서 종류를 못 바꿔요)';
  end if;
  -- 서랍은 평면이고 할 일·일정이 살지 않는다. 다른 종류가 서랍으로 바뀔 때도 그 모양을 지킨다(연결 쪽은 core.add_link, 사는 쪽은 core.check_project_id).
  -- 서랍을 밑에 둔 영역도 다른 종류로 못 바뀐다(서랍이 프로젝트 밑에 서게 된다).
  if (v_sub = 'drawer' and it.subkind <> 'drawer' and (
        exists (select 1 from core.links l where l.to_id = p_id and l.kind = 'parent')
        or exists (select 1 from core.links l join core.items b on b.id = l.to_id
                    where l.from_id = p_id and l.kind = 'parent' and b.subkind <> 'area')
        or exists (select 1 from core.items t where t.project_id = p_id and t.kind in ('task', 'event'))))
     or (it.subkind = 'area' and v_sub <> 'area'
         and exists (select 1 from core.links l join core.items d on d.id = l.from_id and d.subkind = 'drawer'
                      where l.to_id = p_id and l.kind = 'parent')) then
    raise exception 'kb_reject:invalid_change 서랍은 하위가 없고 부모는 영역뿐이며 할 일·일정이 살지 않아요';
  end if;
  if v_type is distinct from it.type or v_sub is distinct from it.subkind then
    if v_type is not null and not exists (select 1 from core.types t where t.name = v_type and (t.subkinds = '{}' or v_sub = any (t.subkinds))) then
      raise exception 'kb_reject:invalid_change';
    end if;
    if not v_req ? 'props' then v_req := v_req || jsonb_build_object('props',
      case when it.kind = 'project' then core.validate_project_props(v_type, it.props) else core.validate_props(v_type, it.props) end); end if;
    perform core.status_stage(v_type, case
      when v_req ? 'status' and not exists (select 1 from core.item_events e
                                            where e.item_id = p_id and e.changes ? 'status' and e.occurred_at > v_occ)
        then v_req ->> 'status'
      else (select status from core.state_at('infinity') where id = p_id) end);
  end if;
  if v_occ < it.occurred_at then raise exception 'kb_reject:before_creation'; end if;

  if p_source_key is not null then
    v_sha := core.payload_sha(jsonb_build_object('item_id', p_id, 'changes', v_asked, 'text', p_text), p_occurred_at);
    select payload_sha256 into v_old from core.documents where actor = p_actor and source_key = p_source_key;
    if found and v_old <> v_sha then raise exception 'kb_reject:source_key_reused'; end if;
    v_replayed := found;
  end if;

  if not v_replayed then
    select coalesce(jsonb_object_agg(c.key, c.value), '{}') into v_eff
      from jsonb_each(v_req) c, core.state_at(v_occ + interval '1 microsecond') a
     where a.id = p_id and (to_jsonb(it) || to_jsonb(a)) -> c.key is distinct from c.value;
    v_noop := v_eff = '{}';
  end if;

  if not v_replayed and not v_noop then
    update core.items i
       set (title, body, project_id, tags, props, archived_date, original_folder, recyclable, return_target, subkind, type) =
           (select n.title, n.body, n.project_id, n.tags, n.props, n.archived_date, n.original_folder, n.recyclable, n.return_target,
                   n.subkind, n.type
              from jsonb_populate_record(it, v_eff) n),
           version = i.version + 1
     where i.id = p_id and i.version = p_expected_version
    returning i.version into v_new;
    if v_new is null then raise exception 'kb_reject:version_conflict'; end if;
    if it.kind = 'project' and v_eff ? 'title' then perform core.claim_alias(p_id, v_eff ->> 'title', p_actor); end if;
    if v_eff ? 'body' then perform core.sync_mentions(p_id, v_eff ->> 'body', p_actor, v_occ); end if;
    if p_source_key is not null then
      insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at)
      values (p_actor, p_source_key, v_sha, p_said_by, p_text, v_occ)
      on conflict (actor, source_key) do nothing
      returning id into v_doc;
      if v_doc is null then raise exception 'kb_reject:source_key_reused'; end if;
    end if;
    insert into core.item_events (item_id, version, actor, document_id, occurred_at, changes)
    values (p_id, v_new, p_actor, v_doc, v_occ, v_eff);
    if it.kind = 'event' and v_eff ?| array['day', 'end_day', 'starts_at', 'ends_at'] then perform core.check_event_range(p_id); end if;
  elsif not v_replayed and p_source_key is not null and p_text is not null and btrim(p_text) <> '' then
    update core.items i set version = i.version + 1
     where i.id = p_id and i.version = p_expected_version
    returning i.version into v_new;
    if v_new is null then raise exception 'kb_reject:version_conflict'; end if;
    insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at)
    values (p_actor, p_source_key, v_sha, p_said_by, p_text, v_occ)
    on conflict (actor, source_key) do nothing
    returning id into v_doc;
    if v_doc is null then raise exception 'kb_reject:source_key_reused'; end if;
    insert into core.item_events (item_id, version, actor, document_id, occurred_at, changes)
    values (p_id, v_new, p_actor, v_doc, v_occ, '{}');
    v_noop := false;
  end if;

  if v_area is not null and not v_replayed then
    -- 영역만 붙이는 noop 도 읽은 판이 맞을 때만 연결한다. 칸이 바뀐 쓰기는 위에서 이미 판을 봤다.
    if v_noop and it.version is distinct from p_expected_version then
      raise exception 'kb_reject:version_conflict';
    end if;
    perform core.add_link(p_self_host, p_epoch, p_actor, p_id, v_area, 'area', '{}', p_occurred_at);
  end if;
  v_item := core.item(p_id);
  if it.kind = 'task' and not v_replayed and not v_noop then
    -- 뒤로 잡은 시각의 변경도 있어 고친 값이 아니라 지금 값으로 본다.
    if v_item ->> 'status' in ('done', 'cancelled') or (v_eff ? 'assignee' and v_item ->> 'assignee' is null) then
      delete from core.claims where item_id = p_id;
    elsif v_eff ? 'assignee' then
      insert into core.claims (item_id, actor, until) values (p_id, v_item ->> 'assignee', now() + core.claim_ttl())
      on conflict (item_id) do update set actor = excluded.actor, session = '', claimed_at = now(), until = excluded.until,
                                          ttl_seconds = excluded.ttl_seconds;
    end if;
  end if;
  -- 반복 할 일을 끝내면 다음 회차 할 일이 생긴다. 다시 열었다 끝내도 한 번만이다. 답의 next 는 생겼을 때만 있다.
  if it.kind = 'task' and not v_replayed and not v_noop and v_eff ->> 'status' = 'done' and v_item ->> 'status' = 'done'
     and v_item ->> 'repeat' is not null then
    v_next := core.repeat_next(p_self_host, p_epoch, p_actor, v_item, v_occ, p_occurred_at);
  end if;
  return jsonb_build_object('item', v_item, 'replayed', v_replayed, 'noop', v_noop,
           'area_added', v_area is not null and not v_replayed,
           'superseded', coalesce((select jsonb_agg(c.key order by c.key) from jsonb_each(v_req || v_said) c
                                    where v_item -> c.key is distinct from c.value), '[]'))
         || case when v_next is null then '{}' else jsonb_build_object('next', v_next) end;
end $function$;
