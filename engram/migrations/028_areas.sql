-- 028: 영역을 할 일·노트·일정·프로젝트에 여러 개 붙인다. 프로젝트(project_id)는 일이 사는 곳 하나이고, 영역은 끝나지 않는 책임이다.
-- 저장은 태그 글자가 아니라 연결(core.links, kind = 'area')이다. 봇이 이름을 틀리면 거절하고, 붙여도 일의 버전이 오르지 않아 봇끼리 부딪히지 않는다.
-- 프로젝트 칸에 영역이 오면(project, project_id) 영역 연결로 바꾼다. 이번 변경 전에 project_id 가 영역인 행은 그대로 두고 읽기가 같이 본다.
-- 프로젝트도 영역도 없는 할 일만 인박스다. 표 구조는 그대로이고 연결 종류 하나와 부분 색인 둘을 더한다.
insert into core.link_kinds (name, label, inverse_label, to_kinds) values ('area', '영역', '이 영역의 것', '{project}');
create index link_events_area_from on core.link_events (from_id) where kind = 'area';
create index link_events_area_to on core.link_events (to_id) where kind = 'area';

-- resolve_project 와 같은 모양이다. 영역 행만 찾고, 후보도 영역만 낸다.
create function core.resolve_area(p_name text) returns jsonb
language sql stable as $$
  select coalesce(
    (select jsonb_build_object('id', a.item_id) from core.aliases a join core.items i on i.id = a.item_id and i.subkind = 'area'
      where core.norm_name(a.alias) = core.norm_name(p_name)),
    jsonb_build_object('candidates', coalesce((
      select jsonb_agg(jsonb_build_object('id', c.id, 'name', c.title, 'subkind', c.subkind) order by c.d, c.id) from (
        select i.id, i.title, i.subkind, min(abs(length(core.norm_name(a.alias)) - length(core.norm_name(p_name)))) as d
          from core.aliases a join core.items i on i.id = a.item_id and i.subkind = 'area'
         where core.norm_name(p_name) <> ''
           and (position(core.norm_name(p_name) in core.norm_name(a.alias)) > 0
                or position(core.norm_name(a.alias) in core.norm_name(p_name)) > 0)
         group by i.id order by d, i.id limit 3) c), '[]')))
$$;

-- 항목의 areas(이름 목록)를 번호로. 모르는 이름이면 unknown_area 로 거절한다.
create function core.area_ids(p_it jsonb) returns bigint[]
language plpgsql stable as $$
declare a jsonb; v jsonb; out bigint[] := '{}';
begin
  if jsonb_typeof(coalesce(p_it -> 'areas', '[]')) <> 'array' then raise exception 'kb_reject:invalid_change'; end if;
  for a in select value from jsonb_array_elements(coalesce(p_it -> 'areas', '[]')) loop
    if jsonb_typeof(a) <> 'string' then raise exception 'kb_reject:invalid_change'; end if;
    v := core.resolve_area(a #>> '{}') -> 'id';
    if v is null then raise exception 'kb_reject:unknown_area'; end if;
    out := out || (v #>> '{}')::bigint;
  end loop;
  return out;
end $$;

-- 프로젝트 칸(project 이름, project_id 번호)이 영역을 가리키면 그 번호. 둘 다 오면 normalize 가 거절하게 둔다.
create function core.area_in(p jsonb) returns bigint
language sql stable as $$
  select i.id from core.items i
   where i.subkind = 'area' and not (p ? 'project' and p ? 'project_id')
     and i.id = case when jsonb_typeof(p -> 'project_id') = 'number' and p ->> 'project_id' ~ '^[0-9]{1,18}$' then (p ->> 'project_id')::bigint
                     when jsonb_typeof(p -> 'project') = 'string' then (core.resolve_project(p ->> 'project') ->> 'id')::bigint end
$$;

-- 한 행에 든 항목. 프로젝트 행은 project_id 로 든 것이다. 영역 행은 여기에 직접 이은 것과, 이어진 프로젝트(영역 연결이나 부모) 안의 것을 더한다.
create function core.member_ids(p_id bigint) returns setof bigint
language sql stable as $$
  select i.id from core.items i where i.project_id = p_id
  union
  select l.from_id from core.links l join core.items i on i.id = l.from_id
   where l.to_id = p_id and l.kind = 'area' and i.kind <> 'project'
  union
  select i.id from core.links l join core.items a on a.id = l.to_id and a.subkind = 'area'
    join core.items i on i.project_id = l.from_id
   where l.to_id = p_id and l.kind in ('area', 'parent')
$$;

-- 항목의 영역. [{"id", "name", "link_id", "via"}]. via 는 프로젝트에서 따라왔을 때 그 프로젝트 이름이다.
-- link_id 는 직접 이은 것에만 있다. 같은 영역이 여러 길로 오면 직접이 먼저다.
create function core.areas_of(p_id bigint) returns jsonb
language sql stable as $$
  select coalesce(jsonb_agg(jsonb_build_object('id', w.id, 'name', w.name, 'link_id', w.link_id, 'via', w.via) order by w.name, w.id), '[]')
    from (select distinct on (a.id) a.id, a.title as name, x.link_id, x.via
            from (select l.to_id as id, l.id as link_id, null::text as via, 0 as ord from core.links l
                   where l.from_id = p_id and l.kind = 'area'
                  union all
                  select i.project_id, null, null, 1 from core.items i where i.id = p_id
                  union all
                  select l.to_id, null, null, 1 from core.links l where l.from_id = p_id and l.kind = 'parent'
                  union all
                  select l.to_id, null, p.title, 2 from core.items i join core.items p on p.id = i.project_id
                    join core.links l on l.from_id = p.id and l.kind in ('area', 'parent')
                   where i.id = p_id) x
            join core.items a on a.id = x.id and a.subkind = 'area'
           order by a.id, x.ord) w
$$;

create or replace function core.add_link(
  p_self_host text, p_epoch integer, p_actor text, p_from bigint, p_to bigint, p_kind text, p_props jsonb, p_occurred_at text
) returns bigint
language plpgsql as $$
declare lk core.link_kinds; v_id bigint; v_occ timestamptz; v_props jsonb := coalesce(p_props, '{}');
begin
  perform core.gate(p_self_host, p_epoch);
  v_occ := core.occurred(p_occurred_at);
  -- ponytail: 연결 쓰기를 잠금 하나로 줄 세워 부모 하나·고리 검사가 동시 요청에도 맞는다. 연결 쓰기가 몰리면 종류별 잠금으로 나눈다.
  perform pg_advisory_xact_lock(hashtext('core.links'));
  select * into lk from core.link_kinds where name = p_kind;
  if not found or p_kind = 'mention' or p_from = p_to or jsonb_typeof(v_props) <> 'object'
     or not exists (select 1 from core.items where id = p_from and kind = any (lk.from_kinds))
     or not exists (select 1 from core.items where id = p_to and kind = any (lk.to_kinds)) then
    raise exception 'kb_reject:invalid_link';
  end if;
  if p_kind = 'area' and (not exists (select 1 from core.items where id = p_to and subkind = 'area')
                          or exists (select 1 from core.items where id = p_from and subkind = 'area')) then
    raise exception 'kb_reject:invalid_link';
  end if;
  select id into v_id from core.links where from_id = p_from and to_id = p_to and kind = p_kind;
  if found then return v_id; end if;
  if lk.one_per_from then
    if exists (select 1 from core.links where from_id = p_from and kind = p_kind) then
      raise exception 'kb_reject:parent_exists';
    end if;
    if exists (with recursive up (id) as (select p_to union select l.to_id from core.links l join up on l.from_id = up.id and l.kind = p_kind)
               select 1 from up where id = p_from) then
      raise exception 'kb_reject:link_cycle';
    end if;
  end if;
  insert into core.links (from_id, to_id, kind, props, created_by, occurred_at)
  values (p_from, p_to, p_kind, v_props, p_actor, v_occ)
  returning id into v_id;
  insert into core.link_events (link_id, op, from_id, to_id, kind, props, actor, occurred_at)
  values (v_id, 'add', p_from, p_to, p_kind, v_props, p_actor, v_occ);
  return v_id;
end $$;

create or replace function core.capture(
  p_self_host text, p_epoch integer, p_actor text, p_source_key text, p_said_by text, p_text text,
  p_items jsonb, p_occurred_at text
) returns jsonb
language plpgsql as $$
declare
  v_occ timestamptz; v_sha text; v_doc bigint; v_old text; v_replayed boolean := false; r record;
  v_area bigint; v_areas bigint[]; v_id bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if jsonb_typeof(p_items) is distinct from 'array' or jsonb_array_length(p_items) = 0 then
    raise exception 'kb_reject:invalid_change';
  end if;
  if exists (select 1 from jsonb_array_elements(p_items) x where x ->> 'kind' = 'project') then
    raise exception 'kb_reject:project_via_capture';
  end if;
  v_occ := core.occurred(p_occurred_at);
  v_sha := core.payload_sha(jsonb_build_object('said_by', p_said_by, 'text', p_text, 'items', p_items), p_occurred_at);

  insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at)
  values (p_actor, p_source_key, v_sha, p_said_by, p_text, v_occ)
  on conflict (actor, source_key) do nothing
  returning id into v_doc;

  if v_doc is null then
    select id, payload_sha256 into v_doc, v_old from core.documents where actor = p_actor and source_key = p_source_key;
    if v_old <> v_sha then raise exception 'kb_reject:source_key_reused'; end if;
    v_replayed := true;
  else
    for r in select value as it from jsonb_array_elements(p_items) loop
      if jsonb_typeof(r.it) <> 'object' then raise exception 'kb_reject:invalid_change'; end if;
      -- 영역은 사는 곳이 아니다. 프로젝트 칸에 영역이 와도 영역 연결이 된다.
      v_area := core.area_in(r.it);
      v_areas := core.area_ids(r.it);
      v_id := core.create_item(v_doc, p_actor, v_occ, r.it - case when v_area is null then array['areas'] else array['areas', 'project', 'project_id'] end);
      perform core.add_link(p_self_host, p_epoch, p_actor, v_id, x.area, 'area', '{}', p_occurred_at)
         from (select distinct a as area from unnest(v_areas || v_area) a where a is not null) x;
    end loop;
  end if;

  return (select jsonb_build_object('document_id', v_doc, 'replayed', v_replayed,
                   'items', coalesce(jsonb_agg(to_jsonb(s) order by s.id), '[]'))
            from core.state_at('infinity') s where s.document_id = v_doc);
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
  if v_req ? 'assignee' then
    v_who := coalesce(v_req ->> 'assignee', '');
    if v_who <> '' and v_who <> p_actor then raise exception 'kb_reject:invalid_change'; end if;
    select coalesce(a.assignee, '') into v_cur from core.state_at('infinity') a where a.id = p_id;
    if coalesce(v_cur, '') <> '' and v_cur <> p_actor then raise exception 'kb_reject:claimed'; end if;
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
  return jsonb_build_object('item', v_item, 'replayed', v_replayed, 'noop', v_noop,
           'area_added', v_area is not null and not v_replayed,
           'superseded', coalesce((select jsonb_agg(c.key order by c.key) from jsonb_each(v_req) c
                                    where v_item -> c.key is distinct from c.value), '[]'));
end $$;

create or replace function core.item(p_id bigint) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (select (to_jsonb(i) - 'raw_frontmatter') || to_jsonb(s) || jsonb_build_object('said_by', d.said_by, 'areas', core.areas_of(s.id))
            from core.state_at('infinity') s join core.items i on i.id = s.id left join core.documents d on d.id = i.document_id
           where s.id = p_id);
end $$;

create or replace function core.links_of(p_id bigint) returns jsonb
language sql stable as $$
  select jsonb_build_object('out', coalesce(jsonb_agg(x.v order by x.kind, x.id) filter (where x.out), '[]'),
                            'in', coalesce(jsonb_agg(x.v order by x.kind, x.id) filter (where not x.out), '[]'))
    from (select l.id, l.kind, l.from_id = p_id as out,
                 jsonb_build_object('id', l.id, 'kind', l.kind, 'props', l.props,
                                    'label', case when l.from_id = p_id then k.label else k.inverse_label end,
                                    'item', jsonb_build_object('id', i.id, 'kind', i.kind, 'title', i.title, 'status', i.status)) as v
            from core.links l join core.link_kinds k on k.name = l.kind
            join core.state_at('infinity') i on i.id = case when l.from_id = p_id then l.to_id else l.from_id end
           where p_id in (l.from_id, l.to_id) and not (l.kind = 'area' and l.to_id = p_id)) x
$$;

create or replace function core.project_page(p_id bigint) returns jsonb
language plpgsql as $$
declare v jsonb; v_ids bigint[] := array(select core.member_ids(p_id));
begin
  perform set_config('TimeZone', core.tz(), true);
  with s as not materialized (select * from core.state_at('infinity'))
  select jsonb_build_object(
    'project', jsonb_build_object(
      'id', p.id, 'name', p.title, 'subkind', i.subkind, 'type', i.type, 'status', p.status,
      'stage', core.stage_of(i.type, p.status), 'due', p.day, 'summary', p.body, 'props', i.props, 'version', p.version,
      'areas', core.areas_of(p.id),
      'aliases', (select coalesce(jsonb_agg(a.alias order by a.alias), '[]') from core.aliases a
                   where a.item_id = p.id and core.norm_name(a.alias) <> core.norm_name(p.title)),
      'parent', (select jsonb_build_object('id', q.id, 'name', q.title, 'subkind', q.subkind)
                   from core.links l join core.items q on q.id = l.to_id where l.from_id = p.id and l.kind = 'parent'),
      'children', (select coalesce(jsonb_agg(jsonb_build_object('id', q.id, 'name', q.title, 'subkind', qi.subkind, 'status', q.status,
                                                                'stage', core.stage_of(qi.type, q.status)) order by q.title, q.id), '[]')
                     from (select distinct x.from_id from core.links x where x.to_id = p.id and x.kind in ('parent', 'area')) l
                     join s q on q.id = l.from_id join core.items qi on qi.id = q.id
                    where q.kind = 'project')),
    'notes', (select coalesce(jsonb_agg(to_jsonb(n) || jsonb_build_object('said_by', d.said_by) order by n.occurred_at desc, n.id desc), '[]')
                from s n left join core.documents d on d.id = n.document_id
               where n.kind = 'note' and n.status = 'active' and n.id = any (v_ids) and not '작업일지' = any (n.tags)),
    'journal', (select coalesce(jsonb_agg(to_jsonb(n) || jsonb_build_object('said_by', d.said_by) order by n.occurred_at desc, n.id desc), '[]')
                  from (select * from s n where n.kind = 'note' and n.status = 'active' and n.id = any (v_ids) and '작업일지' = any (n.tags)
                         order by n.occurred_at desc, n.id desc limit 10) n
                  left join core.documents d on d.id = n.document_id),
    'events', (select coalesce(jsonb_agg(to_jsonb(n) order by n.day desc, n.id desc), '[]')
                 from (select * from s n where n.kind = 'event' and n.status = 'active' and n.id = any (v_ids)
                        order by n.day desc, n.id desc limit 50) n),
    'links', core.links_of(p.id))
    || (select jsonb_object_agg(st, '[]'::jsonb) from unnest(core.statuses('task', null)) st)
    || coalesce((select jsonb_object_agg(g.status, g.items) from (
                   select t.status, jsonb_agg(to_jsonb(t) order by t.day nulls last, t.id) as items
                     from s t where t.kind = 'task' and t.id = any (v_ids) group by t.status) g), '{}')
    into v
    from s p join core.items i on i.id = p.id
   where p.id = p_id and p.kind = 'project';
  if v is null then raise exception 'kb_reject:not_found'; end if;
  return v;
end $$;

create or replace function core.project_list(p_subkind text default 'project', p_all boolean default false) returns jsonb
language sql stable as $$
  with s as not materialized (select * from core.state_at('infinity')),
  touch as (
    select coalesce(i.project_id, i.id) as pid, i.occurred_at as at, i.document_id
      from core.items i
     where i.kind = 'project' or i.project_id is not null
    union all
    select coalesce(i.project_id, i.id), e.occurred_at, e.document_id
      from core.item_events e join core.items i on i.id = e.item_id
     where i.kind = 'project' or i.project_id is not null),
  last as (
    select t.pid, max(t.at) as last_at
      from touch t left join core.documents d on d.id = t.document_id
     where d.said_by is distinct from 'bot'
     group by t.pid)
  select coalesce(jsonb_agg(to_jsonb(r) order by r.name, r.id), '[]') from (
    select c.*, l.last_at
      from (select p.id, p.title as name, i.subkind, i.type, p.status, core.stage_of(i.type, p.status) as stage, p.day as due,
                   count(t.id) filter (where t.status = 'todo') as todo,
                   count(t.id) filter (where t.status = 'blocked') as blocked,
                   count(t.id) filter (where t.status = 'done') as done,
                   count(t.id) filter (where t.status = 'cancelled') as cancelled
              from s p join core.items i on i.id = p.id
              left join lateral core.member_ids(p.id) m(id) on true
              left join s t on t.id = m.id and t.kind = 'task'
             where p.kind = 'project' and i.subkind = p_subkind
             group by p.id, p.title, i.subkind, i.type, p.status, p.day) c
      left join last l on l.pid = c.id) r
   where p_all or r.stage in ('계획중', '진행중')
$$;

create or replace function core.no_project_page() returns jsonb
language plpgsql as $$
declare
  closed_rows constant integer := 50;
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with t as materialized (select s.id, s.status from core.state_at('infinity') s where s.kind = 'task' and s.project is null
                                  and not exists (select 1 from core.links l where l.from_id = s.id and l.kind = 'area')),
         ids as (select id from t where status in ('todo', 'blocked')
                 union all (select id from t where status = 'done' order by id desc limit closed_rows)
                 union all (select id from t where status = 'cancelled' order by id desc limit closed_rows))
    select jsonb_build_object('project', null,
                              'done_total', (select count(*) from t where t.status = 'done'),
                              'cancelled_total', (select count(*) from t where t.status = 'cancelled'))
        || (select jsonb_object_agg(st, '[]'::jsonb) from unnest(core.statuses('task', null)) st)
        || coalesce((select jsonb_object_agg(g.status, g.items) from (
                       select x.status, jsonb_agg(to_jsonb(x) order by x.day nulls last, x.id) as items
                         from core.state_at('infinity') x where x.id in (select id from ids) group by x.status) g), '{}'));
end $$;

create or replace function core.purge_document(
  p_host text, p_epoch integer, p_actor text, p_document_id bigint, p_reason text, p_apply boolean
) returns jsonb
language plpgsql as $$
declare v_items bigint[]; v_entangled jsonb; v_counts jsonb; v_purge bigint; v_doc_actor text; v_doc_said_by text;
begin
  if p_apply then
    -- ponytail: 같은 연결을 나눈 두 원문을 함께 지울 때 행 수를 겹쳐 세지 않게 지우기를 잠금 하나로 줄 세운다. 쓰기는 이 잠금을 잡지 않는다. 지우기가 잦아지면 원문별 잠금으로 바꾼다.
    perform pg_advisory_xact_lock(hashtext('core.purge'));
    perform kb.assert_writable(p_host, p_epoch);
    if not (select purge_open from kb.meta where singleton) then raise exception 'kb_reject:purge_closed'; end if;
  end if;
  if not exists (select 1 from core.documents where id = p_document_id) then raise exception 'kb_reject:not_found'; end if;

  v_items := array(select id from core.items where document_id = p_document_id order by id);
  if p_apply then
    -- 원문과 그 항목을 잠근 뒤에 얽힘과 행 수를 센다. 먼저 커밋된 행은 아래에서 보이고, 새로 가리키려는 행은
    -- 외래키 검사에서 이 트랜잭션을 기다렸다가 실패한다. 같은 원문을 먼저 지운 요청이 있었으면 여기서 0행이다.
    select actor, said_by into v_doc_actor, v_doc_said_by from core.documents where id = p_document_id for update;
    if not found then raise exception 'kb_reject:not_found'; end if;
    perform 1 from core.items where id = any (v_items) for update;
  end if;
  select coalesce(jsonb_agg(jsonb_build_object('item_id', x.item_id, 'why', x.why) order by x.item_id, x.why), '[]')
    into v_entangled
    from (select e.item_id, 'event_on_other_item' as why from core.item_events e
           where e.document_id = p_document_id and e.item_id <> all (v_items)
          union
          select i.id, 'project_of' from core.items i
           where i.project_id = any (v_items) and i.id <> all (v_items)
          union
          select l.from_id, 'parent_of' from core.links l
           where l.kind = 'parent' and l.to_id = any (v_items) and l.from_id <> all (v_items)
          union
          select l.from_id, 'area_of' from core.links l
           where l.kind = 'area' and l.to_id = any (v_items) and l.from_id <> all (v_items)) x;
  v_counts := jsonb_build_object(
    'items', cardinality(v_items),
    'item_events', (select count(*) from core.item_events where item_id = any (v_items)),
    'links', (select count(*) from core.links where from_id = any (v_items) or to_id = any (v_items)),
    'link_events', (select count(*) from core.link_events where from_id = any (v_items) or to_id = any (v_items)),
    'aliases', (select count(*) from core.aliases where item_id = any (v_items)),
    'alias_events', (select count(*) from core.alias_events where item_id = any (v_items)),
    'embeddings', (select count(*) from search.embeddings where document_id = p_document_id));

  if p_apply then
    if v_entangled <> '[]' then raise exception 'kb_reject:purge_entangled'; end if;
    perform set_config('engram.purge', txid_current()::text, true);
    delete from search.embeddings where document_id = p_document_id;
    delete from core.link_events where from_id = any (v_items) or to_id = any (v_items);
    delete from core.links where from_id = any (v_items) or to_id = any (v_items);
    delete from core.alias_events where item_id = any (v_items);
    delete from core.aliases where item_id = any (v_items);
    delete from core.item_events where item_id = any (v_items);
    delete from core.items where id = any (v_items);
    delete from core.documents where id = p_document_id;
    -- 부른 쪽 트랜잭션의 나머지는 다시 막는다.
    perform set_config('engram.purge', '', true);
    insert into core.purges (document_id, document_actor, document_said_by, item_ids, counts, actor, reason)
    values (p_document_id, v_doc_actor, v_doc_said_by, v_items, v_counts, p_actor, p_reason)
    returning id into v_purge;
  end if;
  return jsonb_build_object('document_id', p_document_id, 'items', to_jsonb(v_items), 'counts', v_counts,
                            'entangled', v_entangled, 'applied', p_apply)
         || case when p_apply then jsonb_build_object('purge_id', v_purge) else '{}' end;
end $$;

create or replace function core.change_row(p_ord integer, p_id bigint, p_version integer) returns jsonb
language sql stable as $$
  select case p_ord
    when 0 then (select jsonb_build_object('type', 'document', 'received_at', d.received_at, 'occurred_at', d.occurred_at,
                                           'actor', d.actor, 'document_id', d.id, 'said_by', d.said_by, 'text', left(d.text, 301))
                   from core.documents d where d.id = p_id)
    when 1 then (select jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                           'actor', e.actor, 'item_id', e.item_id, 'kind', i.kind, 'title', i.title,
                                           'version', e.version, 'document_id', e.document_id, 'said_by', d.said_by,
                                           'changes', (e.changes_slim - 'project_id')
                                             || jsonb_strip_nulls(jsonb_build_object('body', left(e.changes ->> 'body', 301)))
                                             || case when e.changes_slim ? 'project_id' then jsonb_build_object('project',
                                                  (select p.title from core.items p where p.id = (e.changes_slim ->> 'project_id')::bigint))
                                                else '{}' end)
                   from core.item_events e join core.items i on i.id = e.item_id
                   left join core.documents d on d.id = e.document_id
                  where e.item_id = p_id and e.version = p_version)
    when 2 then (select jsonb_build_object('type', 'purge', 'received_at', x.purged_at, 'occurred_at', x.purged_at,
                                           'actor', x.document_actor, 'said_by', x.document_said_by, 'purged_by', x.actor,
                                           'document_id', x.document_id, 'items', cardinality(x.item_ids), 'reason', x.reason,
                                           'purge_id', x.id)
                   from core.purges x where x.id = p_id)
    when 3 then (select jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                           'actor', e.actor, 'item_id', e.from_id, 'kind', i.kind, 'title', i.title,
                                           'version', i.version, 'document_id', null, 'said_by', null,
                                           'changes', jsonb_build_object(case e.op when 'add' then 'area' else 'area_removed' end, a.title))
                   from core.link_events e join core.items i on i.id = e.from_id join core.items a on a.id = e.to_id
                  where e.link_id = p_id and e.op = case p_version when 1 then 'add' else 'remove' end)
  end
$$;

create or replace function core.item_changes(p_id bigint, p_limit integer) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with ids as materialized (select p_id as id union select core.member_ids(p_id)),
    r as (select 1 as ord, e.item_id as id, e.version, e.received_at from core.item_events e where e.item_id in (select id from ids)
          union all
          select 3, e.link_id, case e.op when 'add' then 1 else 0 end, e.received_at from core.link_events e
           where e.kind = 'area' and (e.from_id in (select id from ids) or e.to_id = p_id))
    select coalesce(jsonb_agg(core.change_row(t.ord, t.id, t.version)
                              order by t.received_at desc, t.ord desc, t.id desc, t.version desc), '[]')
      from (select * from r order by received_at desc, ord desc, id desc, version desc limit p_limit) t);
end $$;

create or replace function core.activity(p_days integer, p_per_actor integer, p_actor text) returns jsonb
language plpgsql as $$
declare
  v_today date := (now() at time zone core.tz())::date;
  lo timestamptz := (v_today - (p_days - 1))::timestamp at time zone core.tz();
  day0 timestamptz := v_today::timestamp at time zone core.tz();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with r as (
      select d.actor, d.received_at, 0 as ord, d.id, 0 as version, d.said_by from core.documents d
       where d.received_at >= lo and (p_actor is null or d.actor = p_actor)
      union all
      select e.actor, e.received_at, 1, e.item_id, e.version, d.said_by
        from core.item_events e left join core.documents d on d.id = e.document_id
       where e.received_at >= lo and (p_actor is null or e.actor = p_actor)
      union all
      select x.document_actor, x.purged_at, 2, x.id, 0, x.document_said_by from core.purges x
       where x.purged_at >= lo and (p_actor is null or x.document_actor = p_actor)
      union all
      select e.actor, e.received_at, 3, e.link_id, case e.op when 'add' then 1 else 0 end, null from core.link_events e
       where e.kind = 'area' and e.received_at >= lo and (p_actor is null or e.actor = p_actor)),
    ranked as (
      select r.*, row_number() over (partition by r.actor order by r.received_at desc, r.ord desc, r.id desc, r.version desc) as n
        from r),
    shown as (
      select k.actor, jsonb_agg(core.change_row(k.ord, k.id, k.version) order by k.n) as rows
        from ranked k
       where k.n <= p_per_actor
       group by k.actor),
    g as (
      select r.actor, count(*) as total, count(*) filter (where r.received_at >= day0) as today, max(r.received_at) as last_at,
             count(*) filter (where r.said_by = 'user') as asked,
             count(*) filter (where r.said_by = 'user' and r.received_at >= day0) as asked_today
        from r group by r.actor)
    select coalesce(jsonb_agg(jsonb_build_object('actor', g.actor, 'total', g.total, 'today', g.today, 'last_at', g.last_at,
                                                 'asked', g.asked, 'asked_today', g.asked_today, 'rows', s.rows)
                              order by g.last_at desc, g.actor), '[]')
      from g join shown s on s.actor = g.actor);
end $$;

create or replace function core.day_view(p_day date, p_changes_limit integer default 200) returns jsonb
language plpgsql as $$
declare
  lo timestamptz := p_day::timestamp at time zone core.tz();
  hi timestamptz := (p_day + 1)::timestamp at time zone core.tz();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with s as materialized (select * from core.state_at(hi)),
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
                 where s.kind = 'note' and s.status = 'active' and s.day = p_day),
      'events', (select coalesce(jsonb_agg(to_jsonb(ev) order by ev.starts_at nulls first, ev.id), '[]')
                   from ev where ev.kind = 'event' and ev.status = 'active' and ev.day = p_day),
      'changes', (select coalesce(jsonb_agg(core.change_row(t.ord, t.id, t.version)
                                            order by t.received_at desc, t.ord desc, t.id desc, t.version desc), '[]')
                    from top t),
      'changes_total', (select count(*) from ch),
      'undated', (select count(*) from s where s.kind = 'task' and s.status in ('todo', 'blocked') and s.day is null))
  );
end $$;

create or replace function core.board_view(p_root bigint) returns jsonb
language plpgsql stable as $$
begin
  if not exists (select 1 from core.items where id = p_root and kind = 'project') then
    raise exception 'kb_reject:not_found';
  end if;
  return (
    with s as materialized (
      select a.id, a.kind, a.title, a.tags, a.status, a.day, a.version, a.project_id, a.occurred_at
        from core.state_at('infinity') a
       where a.kind in ('project', 'task', 'note')),
    root as materialized (
      select p.id, p.title as name, i.subkind, core.stage_of(i.type, p.status) as stage, p.day as due
        from s p join core.items i on i.id = p.id where p.id = p_root),
    kids as materialized (
      select c.id, c.title as name, i.subkind, core.stage_of(i.type, c.status) as stage, c.day as due, l.id as parent_link
        from (select distinct on (x.from_id) x.from_id, x.id from core.links x
               where x.to_id = p_root and x.kind in ('parent', 'area') order by x.from_id, x.id) l
        join s c on c.id = l.from_id join core.items i on i.id = c.id
       where c.kind = 'project' and core.stage_of(i.type, c.status) in ('계획중', '진행중')),
    pool as materialized (
      -- project_id 는 판에서 놓일 구역이다. 영역에 이어져 판에 든 일은 판의 주인 구역에 놓이고, lives 가 실제로 사는 프로젝트다.
      select t.id, t.kind, t.title, t.tags, t.status, t.day, t.version, t.occurred_at, t.project_id as lives, a.id as area_link,
             case when t.project_id = p_root or t.project_id in (select id from kids) then t.project_id else p_root end as project_id,
             case when t.kind = 'note' then 1 when t.status in ('todo', 'blocked') then 0 else 2 end as class
        from s t left join core.links a on a.from_id = t.id and a.to_id = p_root and a.kind = 'area'
       where t.kind in ('task', 'note') and t.status is distinct from 'cancelled'
         and (t.project_id = p_root or t.project_id in (select id from kids) or a.id is not null)),
    ranked as materialized (
      select p.*, row_number() over (partition by p.project_id, p.class
                                     order by case when p.class = 0 then p.day end nulls last, p.occurred_at desc, p.id desc) as n
        from pool p),
    shown as materialized (
      select * from ranked
       where n <= case when project_id = p_root then (array[60, 30, 12])[class + 1] else (array[8, 4, 2])[class + 1] end),
    counts as materialized (
      select r.project_id,
             count(*) filter (where r.class = 0) as open, count(*) filter (where r.class = 1) as notes,
             count(*) filter (where r.class = 2) as done, count(*) - (select count(*) from shown k where k.project_id = r.project_id) as more
        from ranked r group by r.project_id)
    select jsonb_build_object(
      'root', (select to_jsonb(q) from (
        select r.*, coalesce(c.open, 0) as open, coalesce(c.notes, 0) as notes, coalesce(c.done, 0) as done, coalesce(c.more, 0) as more,
               (select jsonb_build_object('id', u.id, 'name', u.title) from core.links l join core.items u on u.id = l.to_id
                 where l.from_id = r.id and l.kind = 'parent') as parent
          from root r left join counts c on c.project_id = r.id) q),
      'children', (select coalesce(jsonb_agg(to_jsonb(q) order by q.name, q.id), '[]') from (
        select k.*, coalesce(c.open, 0) as open, coalesce(c.notes, 0) as notes, coalesce(c.done, 0) as done, coalesce(c.more, 0) as more
          from kids k left join counts c on c.project_id = k.id) q),
      'cards', (select coalesce(jsonb_agg(jsonb_build_object('id', k.id, 'kind', k.kind, 'title', k.title, 'tags', k.tags, 'status', k.status,
                                                             'day', k.day, 'version', k.version, 'project_id', k.project_id,
                                                             'lives', k.lives, 'area_link', k.area_link)
                                          order by k.project_id, k.class, k.n), '[]') from shown k),
      'links', (select coalesce(jsonb_agg(jsonb_build_object('id', l.id, 'from', l.from_id, 'to', l.to_id, 'kind', l.kind, 'label', k.label)
                                          order by l.id), '[]')
                  from core.links l join core.link_kinds k on k.name = l.kind
                 where l.kind <> 'parent'
                   and l.from_id in (select id from shown union all select id from kids)
                   and l.to_id in (select id from shown union all select id from kids))));
end $$;
