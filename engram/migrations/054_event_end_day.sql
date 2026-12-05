-- 054: 여러 날 일정. 일정(kind = 'event')에 끝 날짜 end_day(date, 선택)를 둔다.
-- 날짜·시각처럼 변경 기록(core.item_events)의 열쇠로만 남고 core.state_at 이 읽는다. 표(core.items)에는 칸을 더하지 않는다.
-- 값이 없거나 day 와 같으면 하루짜리다. 있던 일정은 건드리지 않는다.
-- 검사: end_day >= day. 하루짜리면 끝 시각이 시작 시각보다 늦어야 한다. 여러 날이면 시각끼리 비교하지 않는다.
-- 검사는 일정의 날짜·시각을 바꾸는 쓰기에서만 한다. 제목만 바꾸는 쓰기는 옛 값이 어긋나 있어도 지나간다.
-- 읽기: 하루 기록(core.day_view)과 기간(core.period_view)은 일정이 걸친 모든 날에 그 일정을 낸다.
-- 여러 날 일정의 줄에만 {"end_day", "on"(그 줄의 날), "nth"(몇째 날), "of"(모두 며칠)}를 더한다. 하루짜리 줄의 모양은 그대로다.

-- 걸친 날의 표시. 하루짜리면 빈 객체다.
create function core.event_on(p_day date, p_end date, p_on date) returns jsonb
language sql immutable as $$
  select case when p_end > p_day then
    jsonb_build_object('end_day', p_end, 'on', p_on, 'nth', p_on - p_day + 1, 'of', p_end - p_day + 1)
  else '{}' end
$$;

-- 지금 값으로 기간을 본다. 뒤로 잡은 시각의 변경도 지금 값이 어긋나면 거절한다.
create function core.check_event_range(p_id bigint) returns void
language plpgsql as $$
declare a record;
begin
  select s.day, s.end_day, s.starts_at, s.ends_at into a from core.state_at('infinity') s where s.id = p_id and s.kind = 'event';
  if not found then return; end if;
  if a.end_day < a.day
     or (coalesce(a.end_day, a.day) = a.day and a.starts_at is not null and a.ends_at is not null and a.ends_at <= a.starts_at) then
    raise exception 'kb_reject:invalid_event_range';
  end if;
end $$;

create or replace function core.normalize(p_kind text, p_type text, p_changes jsonb) returns jsonb
language plpgsql as $$
declare k text; v jsonb; s text; out jsonb := '{}';
begin
  if jsonb_typeof(p_changes) is distinct from 'object' or p_changes = '{}' or (p_changes ? 'project' and p_changes ? 'project_id') then
    raise exception 'kb_reject:invalid_change';
  end if;
  for k, v in select * from jsonb_each(p_changes) loop
    s := case when jsonb_typeof(v) = 'string' then v #>> '{}' end;
    if k = 'title' and p_kind = 'project' and s is not null then
      s := btrim(normalize(s, NFC));
      v := to_jsonb(s);
    end if;
    if k = 'project' then
      if s is null and v <> 'null' then raise exception 'kb_reject:invalid_change'; end if;
      if p_kind <> 'project' and s <> '' then
        v := core.resolve_project(s) -> 'id';
        if v is null then raise exception 'kb_reject:unknown_project'; end if;
      end if;
      k := 'project_id';
    end if;
    if k = 'status' and p_kind = 'project' then perform core.status_stage(p_type, s); end if;
    v := case
      when k = 'title' and s <> '' then v
      when k = 'body' and s is not null then v
      when k = 'project_id' and p_kind <> 'project'
           and (v = 'null' or (jsonb_typeof(v) = 'number' and v #>> '{}' ~ '^[0-9]{1,18}$')) then v
      when k = 'tags' and jsonb_typeof(v) = 'array'
           and not exists (select 1 from jsonb_array_elements(v) t where jsonb_typeof(t) <> 'string' or t #>> '{}' = '') then v
      when k = 'status' and s = any (core.statuses(p_kind, p_type)) then v
      when k = 'day' and v = 'null' and p_kind in ('task', 'project') then v
      when k = 'day' then to_jsonb(core.as_date(s))
      when k in ('starts_at', 'ends_at') and p_kind = 'event' then
        case when v = 'null' then v else to_jsonb(core.as_time(s)) end
      when k = 'end_day' and p_kind = 'event' then
        case when v = 'null' then v else to_jsonb(core.as_date(s)) end
      when k = 'props' then case when p_kind = 'task' then core.validate_task_props(p_type, v) else core.validate_props(p_type, v) end
      when k = 'type' and p_kind = 'project'
           and (v = 'null' or exists (select 1 from core.types t where t.name = s and t.kind = 'project')) then v
      when k = 'subkind' and p_kind = 'project' and s = any (core.subkinds()) then v
      when k = 'archived_date' then case when v = 'null' then v else to_jsonb(core.as_date(s)) end
      when k in ('original_folder', 'return_target') and (s <> '' or v = 'null') then v
      when k = 'recyclable' and (s in ('no', 'partial', 'yes') or v = 'null') then v
      when k = 'assignee' and p_kind = 'task' and (v = 'null' or s is not null) then
        to_jsonb(case when v = 'null' or btrim(s) = '' then '' else btrim(s) end)
    end;
    if v is null then raise exception 'kb_reject:invalid_change'; end if;
    out := out || jsonb_build_object(k, v);
  end loop;
  return out;
end $$;

-- 칸을 끝에 더한다. 반환 모양이 바뀌어 다시 만든다(017 과 같다).
drop function core.state_at(timestamptz);

create function core.state_at(p_cut timestamptz)
returns table (id bigint, kind text, document_id bigint, title text, body text, project text, tags text[],
               version integer, created_by text, received_at timestamptz, occurred_at timestamptz,
               status text, day date, starts_at time, ends_at time, project_id bigint, assignee text, end_day date)
language sql stable as $$
  select i.id, i.kind, i.document_id, i.title, i.body, p.title, i.tags, i.version, i.created_by,
    i.received_at, i.occurred_at,
    (select e.changes_slim ->> 'status' from core.item_events e
      where e.item_id = i.id and e.changes_slim ? 'status' and e.occurred_at < p_cut
      order by e.occurred_at desc, e.version desc limit 1),
    (select (e.changes_slim ->> 'day')::date from core.item_events e
      where e.item_id = i.id and e.changes_slim ? 'day' and e.occurred_at < p_cut
      order by e.occurred_at desc, e.version desc limit 1),
    case when i.kind = 'event' then
      (select (e.changes_slim ->> 'starts_at')::time from core.item_events e
        where e.item_id = i.id and e.changes_slim ? 'starts_at' and e.occurred_at < p_cut
        order by e.occurred_at desc, e.version desc limit 1) end,
    case when i.kind = 'event' then
      (select (e.changes_slim ->> 'ends_at')::time from core.item_events e
        where e.item_id = i.id and e.changes_slim ? 'ends_at' and e.occurred_at < p_cut
        order by e.occurred_at desc, e.version desc limit 1) end,
    i.project_id,
    case when i.kind = 'task' then
      (select nullif(e.changes_slim ->> 'assignee', '') from core.item_events e
        where e.item_id = i.id and e.changes_slim ? 'assignee' and e.occurred_at < p_cut
        order by e.occurred_at desc, e.version desc limit 1) end,
    case when i.kind = 'event' then
      (select (e.changes_slim ->> 'end_day')::date from core.item_events e
        where e.item_id = i.id and e.changes_slim ? 'end_day' and e.occurred_at < p_cut
        order by e.occurred_at desc, e.version desc limit 1) end
  from core.items i left join core.items p on p.id = i.project_id and p.kind = 'project'
  where i.occurred_at < p_cut
$$;

create index item_events_end_day on core.item_events (item_id, occurred_at desc, version desc) where changes_slim ? 'end_day';

create or replace function core.create_item(p_doc bigint, p_actor text, p_occ timestamptz, p_it jsonb) returns bigint
language plpgsql as $$
declare
  v_kind text := case when jsonb_typeof(p_it) = 'object' then p_it ->> 'kind' end;
  v_sub text := p_it ->> 'subkind';
  v_type text := p_it ->> 'type';
  v_init jsonb; v_id bigint;
begin
  perform core.assert_gated();
  -- 틀로 검사한 쓰기가 커밋할 때까지 그 틀의 put_type 을 기다리게 한다(put_type 의 update 와 부딪힘).
  perform 1 from core.types where name = v_type for share;
  if not coalesce(v_kind = any (core.kinds()), false)
     or (case when v_kind = 'project' then not coalesce(v_sub = any (core.subkinds()), false) else v_sub is not null end)
     or (v_type is not null and not exists (select 1 from core.types t where t.name = v_type and t.kind = v_kind
                                             and (t.subkinds = '{}' or v_sub = any (t.subkinds))))
     or jsonb_typeof(coalesce(p_it -> 'aliases', '[]')) <> 'array'
     or exists (select 1 from jsonb_array_elements(case when jsonb_typeof(p_it -> 'aliases') = 'array' then p_it -> 'aliases' end) a
                 where jsonb_typeof(a) <> 'string')
     or jsonb_typeof(coalesce(p_it -> 'raw_frontmatter', 'null')) not in ('object', 'null')
     or jsonb_typeof(coalesce(p_it -> 'source_path', 'null')) not in ('string', 'null') then
    raise exception 'kb_reject:invalid_change';
  end if;
  v_init := core.normalize(v_kind, v_type, p_it - array['kind', 'subkind', 'type', 'aliases', 'raw_frontmatter', 'source_path']);
  if not v_init ? 'title' or (v_kind = 'event' and not v_init ? 'day') then
    raise exception 'kb_reject:invalid_change';
  end if;
  v_init := jsonb_build_object('body', '', 'tags', '[]'::jsonb, 'status', (core.statuses(v_kind, v_type))[1],
              'day', case when v_kind = 'note' then to_jsonb((p_occ at time zone core.tz())::date) else 'null' end)
            || case when v_kind = 'project' then '{}' else '{"project_id": null}' end::jsonb
            || case when v_kind = 'event' then '{"starts_at": null, "ends_at": null}' else '{}' end::jsonb
            || case when v_type is not null and not v_init ? 'props' then jsonb_build_object('props', core.validate_props(v_type, '{}'))
                    else '{}' end
            || v_init;
  insert into core.items (kind, subkind, type, document_id, title, body, project_id, tags, props, raw_frontmatter, source_path,
                          archived_date, original_folder, recyclable, return_target, created_by, occurred_at)
  select v_kind, v_sub, v_type, p_doc, r.title, r.body, r.project_id, r.tags, coalesce(r.props, '{}'),
         nullif(p_it -> 'raw_frontmatter', 'null'), p_it ->> 'source_path',
         r.archived_date, r.original_folder, r.recyclable, r.return_target, p_actor, p_occ
    from jsonb_populate_record(null::core.items, v_init) r
  returning id into v_id;
  insert into core.item_events (item_id, version, actor, document_id, occurred_at, changes)
  values (v_id, 1, p_actor, p_doc, p_occ, v_init);
  if v_kind = 'project' then perform core.claim_alias(v_id, v_init ->> 'title', p_actor); end if;
  perform core.claim_alias(v_id, a, p_actor) from jsonb_array_elements_text(coalesce(p_it -> 'aliases', '[]')) a;
  perform core.sync_mentions(v_id, v_init ->> 'body', p_actor, p_occ);
  if v_kind = 'event' then perform core.check_event_range(v_id); end if;
  return v_id;
end $$;

create or replace function core.update_item(
  p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_expected_version integer, p_changes jsonb,
  p_occurred_at text, p_source_key text, p_text text
) returns jsonb
language plpgsql as $$
declare
  it core.items; v_type text; v_sub text; v_req jsonb; v_occ timestamptz; v_sha text; v_old text; v_doc bigint; v_eff jsonb;
  v_new integer; v_replayed boolean := false; v_noop boolean := false; v_item jsonb; v_who text; v_cur text;
  v_area bigint := core.area_in(p_changes); v_asked jsonb := p_changes;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  -- 연결 쓰기와 같은 차례로 잠근다. 행을 먼저 잡으면 add_link 와 서로 기다린다.
  if v_area is not null then perform pg_advisory_xact_lock(hashtext('core.links')); end if;
  select * into it from core.items where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  -- 영역은 사는 곳이 아니다. 프로젝트 칸에 영역이 오면 프로젝트는 그대로 두고 연결만 더한다.
  if it.kind = 'project' then v_area := null; end if;
  if v_area is not null then p_changes := (p_changes - 'project') || jsonb_build_object('project_id', it.project_id); end if;
  v_type := case when p_changes ? 'type' then p_changes ->> 'type' else it.type end;
  v_sub := case when p_changes ? 'subkind' then p_changes ->> 'subkind' else it.subkind end;
  perform 1 from core.types where name = v_type for share;
  v_req := core.normalize(it.kind, v_type, p_changes);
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
  if v_type is distinct from it.type or v_sub is distinct from it.subkind then
    if v_type is not null and not exists (select 1 from core.types t where t.name = v_type and (t.subkinds = '{}' or v_sub = any (t.subkinds))) then
      raise exception 'kb_reject:invalid_change';
    end if;
    if not v_req ? 'props' then v_req := v_req || jsonb_build_object('props', core.validate_props(v_type, it.props)); end if;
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
      values (p_actor, p_source_key, v_sha, 'user', p_text, v_occ)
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
    values (p_actor, p_source_key, v_sha, 'user', p_text, v_occ)
    on conflict (actor, source_key) do nothing
    returning id into v_doc;
    if v_doc is null then raise exception 'kb_reject:source_key_reused'; end if;
    insert into core.item_events (item_id, version, actor, document_id, occurred_at, changes)
    values (p_id, v_new, p_actor, v_doc, v_occ, '{}');
    v_noop := false;
  end if;

  if v_area is not null and not v_replayed then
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
  return jsonb_build_object('item', v_item, 'replayed', v_replayed, 'noop', v_noop,
           'area_added', v_area is not null and not v_replayed,
           'superseded', coalesce((select jsonb_agg(c.key order by c.key) from jsonb_each(v_req) c
                                    where v_item -> c.key is distinct from c.value), '[]'));
end $$;

create or replace function core.day_view(p_day date, p_changes_limit integer default 200) returns jsonb
language plpgsql as $$
declare
  lo timestamptz := p_day::timestamp at time zone core.tz();
  hi timestamptz := (p_day + 1)::timestamp at time zone core.tz();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with s as materialized (select a.* from core.state_at(hi) a
                             where not (a.kind = 'task' and core.work_task(a.id))),
    ev as materialized (select * from core.state_at('infinity')),
    ch as (select d.received_at, 0 as ord, d.id, 0 as version
             from core.documents d where d.received_at >= lo and d.received_at < hi
              and d.id not in (select e.document_id from core.item_events e join core.items i on i.id = e.item_id
                                where i.kind = 'project' and e.document_id is not null and e.received_at >= lo and e.received_at < hi)
           union all
           select e.received_at, 1, e.item_id, e.version
             from core.item_events e join core.items i on i.id = e.item_id
            where e.received_at >= lo and e.received_at < hi and i.kind <> 'project'
           union all
           select e.received_at, 3, e.link_id, case e.op when 'add' then 1 else 0 end from core.link_events e
            where e.kind = 'area' and e.received_at >= lo and e.received_at < hi),
    top as (select * from ch order by received_at desc, ord desc, id desc, version desc limit p_changes_limit)
    select jsonb_build_object(
      'date', p_day,
      'done', (select coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object('done_at', d.occurred_at, 'done_by', d.actor,
                                                                           'done_said_by', w.said_by)
                                         order by d.occurred_at, s.id), '[]')
                 from s
                 left join lateral (select n.occurred_at, n.version from core.item_events n
                                     where n.item_id = s.id and n.changes_slim ? 'status' and n.occurred_at < hi
                                       and n.changes_slim ->> 'status' <> 'done'
                                     order by n.occurred_at desc, n.version desc limit 1) nd on true
                 cross join lateral (select e.occurred_at, e.actor, e.document_id from core.item_events e
                                      where e.item_id = s.id and e.changes_slim ? 'status' and e.occurred_at < hi
                                        and e.changes_slim ->> 'status' = 'done'
                                        and (nd.occurred_at is null or (e.occurred_at, e.version) > (nd.occurred_at, nd.version))
                                      order by e.occurred_at, e.version limit 1) d
                 left join core.documents w on w.id = d.document_id
                where s.kind = 'task' and s.status = 'done' and d.occurred_at >= lo),
      'open', (select coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object('overdue', s.day < p_day, 'blocked', s.status = 'blocked')
                                         order by s.project nulls last, s.id), '[]')
                 from s where s.kind = 'task' and s.status in ('todo', 'blocked') and s.day <= p_day),
      'notes', (select coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object('said_by', d.said_by) order by s.occurred_at, s.id), '[]')
                  from s join core.documents d on d.id = s.document_id
                 where s.kind = 'note' and s.status = 'active' and s.day = p_day and not core.day_hidden(s.id, s.tags)),
      'events', (select coalesce(jsonb_agg(to_jsonb(ev) || core.event_on(ev.day, ev.end_day, p_day)
                                           order by ev.day < p_day desc, ev.starts_at nulls first, ev.id), '[]')
                   from ev where ev.kind = 'event' and ev.status = 'active' and ev.day <= p_day and coalesce(ev.end_day, ev.day) >= p_day),
      'changes', (select coalesce(jsonb_agg(core.change_row(t.ord, t.id, t.version)
                                            order by t.received_at desc, t.ord desc, t.id desc, t.version desc), '[]')
                    from top t),
      'changes_total', (select count(*) from ch),
      'undated', (select count(*) from s where s.kind = 'task' and s.status in ('todo', 'blocked') and s.day is null))
  );
end $$;

create or replace function core.period_view(p_from date, p_to date, p_limit integer) returns jsonb
language plpgsql as $$
declare
  v_today date := (now() at time zone core.tz())::date;
  lo timestamptz := p_from::timestamp at time zone core.tz();
  hi timestamptz := (p_to + 1)::timestamp at time zone core.tz();
  n integer := least(greatest(coalesce(p_limit, 200), 1), 1000);
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with s as materialized (
      select a.id, a.kind, a.title, a.tags, a.status, a.day, a.starts_at, a.ends_at, a.occurred_at, a.project_id, a.end_day
        from core.state_at('infinity') a
       where a.kind in ('task', 'event', 'note') and a.status <> 'cancelled'),
    t as materialized (select * from s where kind = 'task' and not core.work_task(id)),
    days as (
      select e.item_id, e.occurred_at, e.version, (e.changes_slim ->> 'day')::date as day,
             lag((e.changes_slim ->> 'day')::date) over (partition by e.item_id order by e.occurred_at, e.version) as was
        from core.item_events e
       where e.changes_slim ? 'day' and e.item_id in (select id from t)),
    moved as (
      select item_id, count(*) as moves,
             coalesce(jsonb_agg(jsonb_build_object('from', was, 'to', day) order by occurred_at, version)
                        filter (where was between p_from and p_to), '[]') as lefts
        from days where day > was group by item_id),
    done as (
      select t.id, d.occurred_at as done_at
        from t
        left join lateral (select x.occurred_at, x.version from core.item_events x
                            where x.item_id = t.id and x.changes_slim ? 'status' and x.changes_slim ->> 'status' <> 'done'
                            order by x.occurred_at desc, x.version desc limit 1) nd on true
        cross join lateral (select e.occurred_at from core.item_events e
                             where e.item_id = t.id and e.changes_slim ? 'status' and e.changes_slim ->> 'status' = 'done'
                               and (nd.occurred_at is null or (e.occurred_at, e.version) > (nd.occurred_at, nd.version))
                             order by e.occurred_at, e.version limit 1) d
       where t.status = 'done'),
    picked as (
      select t.id, t.title, t.status, t.day, t.project_id, d.done_at, coalesce(m.moves, 0) as moves, coalesce(m.lefts, '[]') as lefts
        from t left join done d on d.id = t.id left join moved m on m.item_id = t.id
       where t.day between p_from and p_to
          or (d.done_at >= lo and d.done_at < hi)
          or jsonb_array_length(m.lefts) > 0
          or (v_today between p_from and p_to and t.status in ('todo', 'blocked') and t.day < p_from)),
    undated as (select t.id, t.title, t.status, p.title as project from t left join core.items p on p.id = t.project_id
                 where t.status in ('todo', 'blocked') and t.day is null),
    nt as (select id, title, tags, day, occurred_at from s
            where kind = 'note' and day between p_from and p_to and not core.day_hidden(id, tags))
    select jsonb_build_object(
      'from', p_from, 'to', p_to, 'today', v_today,
      'tasks', (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title, 'status', x.status, 'day', x.day,
                                                             'done_at', x.done_at, 'moves', x.moves, 'left', x.lefts,
                                                             'project', p.title)
                                          order by x.day nulls last, x.id), '[]')
                  from picked x left join core.items p on p.id = x.project_id),
      'undated', (select coalesce(jsonb_agg(to_jsonb(x) order by x.id), '[]') from (select * from undated order by id limit n) x),
      'undated_total', (select count(*) from undated),
      'events', (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title, 'day', x.day,
                                                              'starts_at', x.starts_at, 'ends_at', x.ends_at)
                                             || core.event_on(x.day, x.end_day, x.day + g.k)
                                           order by x.day + g.k, g.k > 0 desc, x.starts_at nulls first, x.id), '[]')
                   from s x cross join lateral generate_series(greatest(p_from - x.day, 0), least(coalesce(x.end_day, x.day), p_to) - x.day) g(k)
                  where x.kind = 'event' and x.day <= p_to and coalesce(x.end_day, x.day) >= p_from),
      'notes', (select coalesce(jsonb_agg(to_jsonb(x) - 'occurred_at' order by x.day, x.occurred_at, x.id), '[]')
                  from (select * from nt order by day, occurred_at, id limit n) x),
      'notes_total', (select count(*) from nt),
      'note_tags', (select coalesce(jsonb_agg(jsonb_build_object('tag', x.tag, 'n', x.c) order by x.c desc, x.tag), '[]')
                      from (select g.tag, count(*) as c from nt, unnest(nt.tags) g(tag) group by g.tag) x)));
end $$;

-- 끝 날짜도 날짜·시각처럼 값마다 가장 늦은 줄을 남긴다.
create or replace function core.clear_history(
  p_host text, p_epoch integer, p_actor text, p_item_id bigint, p_before timestamptz, p_reason text, p_apply boolean
) returns jsonb
language plpgsql as $$
declare
  v_items bigint[]; v_keep jsonb; v_keys jsonb; v_slim jsonb; e record; v_removed text[] := '{}'; v_trimmed integer := 0; v_kept integer := 0;
  v_docs bigint[] := '{}'; v_hit bigint[] := '{}'; v_counts jsonb; v_purge bigint; v_root bigint; v_doc_actor text; v_doc_said_by text;
begin
  if p_item_id is null and p_before is null then raise exception 'kb_reject:invalid_change'; end if;
  if p_apply then
    perform pg_advisory_xact_lock(hashtext('core.purge'));
    perform core.gate(p_host, p_epoch);
    if not (select purge_open from kb.meta where singleton) then raise exception 'kb_reject:purge_closed'; end if;
  end if;
  if p_item_id is not null and not exists (select 1 from core.items where id = p_item_id) then raise exception 'kb_reject:not_found'; end if;
  v_items := array(select id from core.items where p_item_id is null or id = p_item_id order by id);
  if p_apply then perform 1 from core.items where id = any (v_items) for update; end if;

  select coalesce(jsonb_object_agg(x.at, x.keys), '{}') into v_keep
    from (select l.item_id || ':' || l.version as at, coalesce(jsonb_agg(l.key) filter (where l.key is not null), '[]') as keys
            from (select distinct on (i.item_id, k.key) i.item_id, i.version, k.key
                    from core.item_events i
                    cross join unnest(array['status', 'day', 'starts_at', 'ends_at', 'assignee', 'end_day']) as k(key)
                   where i.item_id = any (v_items) and i.changes_slim ? k.key
                   order by i.item_id, k.key, i.occurred_at desc, i.version desc) l
           group by l.item_id, l.version
          union
          select f.item_id || ':' || f.version, '[]'::jsonb
            from (select distinct on (i.item_id) i.item_id, i.version from core.item_events i
                   where i.item_id = any (v_items) order by i.item_id, i.occurred_at desc, i.version desc) f
          union
          select f.item_id || ':' || f.version, '[]'::jsonb
            from (select distinct on (i.item_id) i.item_id, i.version from core.item_events i join core.items t on t.id = i.item_id
                   where i.item_id = any (v_items) and i.document_id is distinct from t.document_id and i.document_id is not null
                   order by i.item_id, i.document_id desc) f) x;

  for e in select * from core.item_events
            where item_id = any (v_items) and (p_before is null or occurred_at < p_before)
            order by item_id, version loop
    v_keys := v_keep -> (e.item_id || ':' || e.version);
    if v_keys is null then
      v_removed := v_removed || (e.item_id || ':' || e.version);
      v_hit := v_hit || e.item_id;
      if e.document_id is not null then v_docs := v_docs || e.document_id; end if;
    else
      v_kept := v_kept + 1;
      select coalesce(jsonb_object_agg(k, e.changes -> k), '{}') into v_slim from jsonb_array_elements_text(v_keys) k;
      if v_slim <> e.changes then
        v_trimmed := v_trimmed + 1;
        v_hit := v_hit || e.item_id;
        if p_apply then
          perform set_config('engram.purge', txid_current()::text, true);
          delete from core.item_events where item_id = e.item_id and version = e.version;
          perform set_config('engram.purge', '', true);
          insert into core.item_events (item_id, version, actor, document_id, received_at, occurred_at, changes)
          values (e.item_id, e.version, e.actor, e.document_id, e.received_at, e.occurred_at, v_slim);
        end if;
      end if;
    end if;
  end loop;

  v_docs := array(select distinct d from unnest(v_docs) d);
  v_counts := jsonb_build_object(
    'items', (select count(distinct h) from unnest(v_hit) h), 'item_events', cardinality(v_removed), 'trimmed', v_trimmed, 'kept', v_kept,
    'documents', (select count(*) from unnest(v_docs) d
                   where not exists (select 1 from core.items i where i.document_id = d)
                     and not exists (select 1 from core.item_events x where x.document_id = d and not (x.item_id || ':' || x.version = any (v_removed)))));

  if p_apply and (cardinality(v_removed) > 0 or v_trimmed > 0) then
    perform set_config('engram.purge', txid_current()::text, true);
    delete from core.item_events x where x.item_id || ':' || x.version = any (v_removed);
    perform core.drop_unused_documents(v_docs);
    perform set_config('engram.purge', '', true);
    select i.document_id, d.actor, d.said_by into v_root, v_doc_actor, v_doc_said_by
      from core.items i join core.documents d on d.id = i.document_id where i.id = p_item_id;
    insert into core.purges (kind, document_id, document_actor, document_said_by, item_ids, counts, actor, reason)
    values ('history', coalesce(v_root, 0), coalesce(v_doc_actor, p_actor), coalesce(v_doc_said_by, 'user'),
            array(select distinct h from unnest(v_hit) h order by h), v_counts, p_actor, p_reason)
    returning id into v_purge;
  end if;
  return jsonb_build_object('items', (v_counts ->> 'items')::integer, 'counts', v_counts, 'applied', p_apply)
         || case when v_purge is not null then jsonb_build_object('purge_id', v_purge) else '{}' end;
end $$;
