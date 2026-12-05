-- 035: 작업판. 일은 그대로 task 항목이고, 선후는 depends_on, 작업 칸은 틀 없는 할 일도 받는 기본 틀 「작업」이다.

update core.link_kinds set from_kinds = '{task}', to_kinds = '{task}' where name = 'depends_on';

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
  if lk.one_per_from and exists (select 1 from core.links where from_id = p_from and kind = p_kind) then
    raise exception 'kb_reject:parent_exists';
  end if;
  if lk.one_per_from or p_kind = 'depends_on' then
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

create function core.work_frame() returns text language sql immutable as $$ select '작업'::text $$;

insert into core.types (name, kind, props, updated_by) values (core.work_frame(), 'task', '[
  {"name": "repo", "format": "text"}, {"name": "for", "format": "text"}, {"name": "ref", "format": "text"},
  {"name": "branch", "format": "text"}, {"name": "pr", "format": "url"},
  {"name": "evidence", "format": "text"}, {"name": "blocked_on", "format": "text"}]', 'system');
insert into core.type_events (name, version, actor, definition)
select name, version, updated_by, jsonb_build_object('kind', kind, 'subkinds', subkinds, 'statuses', statuses, 'props', props)
  from core.types where name = core.work_frame();

-- 틀 하나로 재는 원래 검사는 이름을 바꿔 두고, validate_props 는 할 일이면 작업 칸까지 받게 감싼다.
-- 그래서 put_type 의 재검사와 create_item 은 고치지 않아도 작업 칸을 지나간다.
alter function core.validate_props(text, jsonb) rename to props_against;

-- 사용자 틀이 같은 이름을 이미 정의했으면 그 틀이 이긴다. 있던 자료가 작업 칸 때문에 거절되면 안 된다.
create function core.validate_task_props(p_type text, p_props jsonb) returns jsonb
language plpgsql stable as $$
declare
  v_own jsonb := coalesce((select props from core.types where name = p_type), '[]');
  v_work jsonb := (select props from core.types where name = core.work_frame());
  v_rest jsonb; v_mine jsonb;
begin
  if jsonb_typeof(p_props) is distinct from 'object' then raise exception 'kb_reject:invalid_props'; end if;
  select coalesce(jsonb_object_agg(e.key, e.value), '{}') into v_rest from jsonb_each(p_props) e
   where exists (select 1 from jsonb_array_elements(v_work) w where w ->> 'name' = e.key)
     and not exists (select 1 from jsonb_array_elements(v_own) o where o ->> 'name' = e.key or coalesce(o -> 'aliases', '[]') ? e.key);
  v_mine := core.props_against(p_type, p_props - array(select jsonb_object_keys(v_rest)));
  v_rest := core.props_against(core.work_frame(), v_rest);
  -- GitHub 은 대소문자를 가리지 않으므로 비교하는 값은 소문자로 맞춘다.
  if v_rest ? 'repo' then
    if v_rest ->> 'repo' !~ '^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$' then raise exception 'kb_reject:invalid_props'; end if;
    v_rest := v_rest || jsonb_build_object('repo', lower(v_rest ->> 'repo'));
  end if;
  return v_mine || v_rest;
end $$;

create function core.validate_props(p_type text, p_props jsonb) returns jsonb
language sql stable as $$
  select case when (select kind from core.types where name = p_type) = 'task' then core.validate_task_props(p_type, p_props)
              else core.props_against(p_type, p_props) end
$$;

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

create index items_work_repo on core.items ((props ->> 'repo')) where kind = 'task';

-- 누가 어느 세션으로 언제까지 맡았는지. 기한을 늘릴 때마다 버전이 오르면 다른 쓰기가 부딪히므로 변경 기록 밖에 둔다(board_spots 와 같다).
-- 맡고 내려놓은 기록은 assignee 변경 기록에 남는다.
create function core.claim_ttl() returns interval language sql immutable as $$ select interval '2 hours' $$;

create table core.claims (
  item_id     bigint primary key references core.items (id) on delete cascade,
  actor       text not null,
  session     text not null default '',
  claimed_at  timestamptz not null default now(),
  until       timestamptz not null,
  ttl_seconds integer not null default extract(epoch from core.claim_ttl())::integer  -- 연장은 잡을 때 고른 길이로 한다
);

create function core.claim_live(p_id bigint) returns boolean
language sql stable as $$ select exists (select 1 from core.claims where item_id = p_id and until > now()) $$;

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

-- 단계는 저장하지 않고 읽을 때 계산한다. 위에서부터 처음 맞는 줄이다.
create function core.work_stage(p_status text, p_pr text, p_assignee text, p_live boolean, p_waiting boolean) returns text
language sql immutable as $$
  select case
    when p_status in ('done', 'cancelled', 'blocked') then p_status
    when p_live then 'doing'
    when coalesce(p_pr, '') <> '' then 'review'
    when coalesce(p_assignee, '') <> '' then 'expired'
    when p_waiting then 'waiting'
    else 'ready' end
$$;

create function core.work_tasks(p_ids bigint[])
returns table (id bigint, title text, status text, stage text, version integer, day date, project_id bigint, project text,
               assignee text, session text, until timestamptz, live boolean, props jsonb, deps bigint[], waiting bigint[], last_note text)
language sql stable as $$
  -- 잡기 줄이 남아 있으면 봇이 아직 고치는 중이다. 기한이 지나도 검토가 아니라 만료로 보인다.
  select s.id, s.title, s.status,
         core.work_stage(s.status, case when c.item_id is null then i.props ->> 'pr' end, s.assignee, x.live, cardinality(w.ids) > 0),
         s.version, s.day, s.project_id, s.project, s.assignee, c.session, c.until, x.live, i.props, d.ids, w.ids,
         (select n.title from core.links l
            join core.state_at('infinity') n on n.id = case when l.from_id = s.id then l.to_id else l.from_id end
           where s.id in (l.from_id, l.to_id) and n.kind = 'note' and n.status = 'active' and '작업일지' = any (n.tags)
           order by n.occurred_at desc, n.id desc limit 1)
    from core.state_at('infinity') s
    join core.items i on i.id = s.id
    left join core.claims c on c.item_id = s.id
    cross join lateral (select coalesce(c.until > now(), false) as live) x
    cross join lateral (select array(select l.to_id from core.links l where l.from_id = s.id and l.kind = 'depends_on' order by l.to_id) as ids) d
    cross join lateral (select array(select p.id from core.state_at('infinity') p
                                      where p.id = any (d.ids) and p.status not in ('done', 'cancelled') order by p.id) as ids) w
   where s.id = any (p_ids)
$$;

-- 뿌리 프로젝트와 그 parent 하위의 일, 또는 한 저장소의 일. 취소한 일은 빼고 열린 일 먼저, 그다음 최근에 끝낸 일이다.
create function core.work_view(p_root bigint, p_repo text) returns jsonb
language plpgsql as $$
declare v_all bigint[]; v_ids bigint[];
begin
  perform set_config('TimeZone', core.tz(), true);
  if p_root is not null and not exists (select 1 from core.items where id = p_root and kind = 'project') then
    raise exception 'kb_reject:not_found';
  end if;
  with recursive tree (id) as (select p_root union select l.from_id from core.links l join tree on l.to_id = tree.id and l.kind = 'parent')
  select array(
    select s.id from core.state_at('infinity') s join core.items i on i.id = s.id
     where s.kind = 'task' and s.status <> 'cancelled'
       and (p_root is null or i.project_id in (select id from tree) or i.id in (select core.member_ids(p_root)))
       and (p_repo is null or i.props ->> 'repo' = p_repo)
     order by s.status = 'done',
              case when s.status = 'done' then (select max(e.occurred_at) from core.item_events e where e.item_id = s.id and e.changes ? 'status') end desc,
              s.id) into v_all;
  v_ids := v_all[1:300];
  return jsonb_build_object(
    'items', (select coalesce(jsonb_agg(to_jsonb(t) order by array_position(v_ids, t.id)), '[]') from core.work_tasks(v_ids) t),
    'outside', (select coalesce(jsonb_agg(jsonb_build_object('id', s.id, 'title', s.title, 'status', s.status) order by s.id), '[]')
                  from core.state_at('infinity') s
                 where s.id in (select l.to_id from core.links l where l.from_id = any (v_ids) and l.kind = 'depends_on')
                   and s.id <> all (v_ids)),
    'more', cardinality(v_all) - cardinality(v_ids));
end $$;

-- 세션이 시작할 때 볼 것. 이 저장소의 일과 나에게 지정된 일만 보므로 일 없는 저장소에서는 전부 비어 있다.
-- 저장소를 모르거나 저장소 없는 일을 잡고 있으면 내 잡기는 그대로 보인다.
create function core.work_start(p_actor text, p_session text, p_repo text, p_limit integer) returns jsonb
language plpgsql as $$
declare
  v_repo text := nullif(p_repo, '');
  v_lim integer := least(greatest(coalesce(p_limit, 8), 1), 50);
  v_ids bigint[];
begin
  perform set_config('TimeZone', core.tz(), true);
  v_ids := array(select i.id from core.items i
                  where i.kind = 'task' and (i.props ->> 'repo' = v_repo or i.props ->> 'for' = p_actor)
                 union
                 select c.item_id from core.claims c join core.items i on i.id = c.item_id
                  where c.actor = p_actor and (v_repo is null or i.props ->> 'repo' is null));
  return (
    with t as materialized (select * from core.work_tasks(v_ids))
    select jsonb_build_object(
      'mine', (select coalesce(jsonb_agg(to_jsonb(x) order by x.id), '[]') from (
                 select * from t where assignee = p_actor and stage not in ('done', 'cancelled') order by id limit v_lim) x),
      'assigned', (select coalesce(jsonb_agg(to_jsonb(x) order by x.id), '[]') from (
                     select * from t where props ->> 'for' = p_actor and assignee is distinct from p_actor
                                       and stage not in ('done', 'cancelled') order by id limit v_lim) x),
      'ready', (select coalesce(jsonb_agg(to_jsonb(x) order by x.id), '[]') from (
                  select * from t where stage in ('ready', 'expired') and cardinality(waiting) = 0 and assignee is distinct from p_actor
                                    and coalesce(props ->> 'for', p_actor) = p_actor order by id limit v_lim) x),
      'check', (select coalesce(jsonb_agg(to_jsonb(x) order by x.id), '[]') from (
                  select * from t where stage in ('blocked', 'review') and props ->> 'repo' = v_repo
                   order by id limit v_lim) x)));
end $$;

-- 화면의 「지금 하는 일」과 「확인 필요」. 담당이나 작업 칸이 있는 일만 본다. 사람이 막아 둔 일과 끝낸 일이 뜨지 않게 하려는 것이다.
create function core.work_now() returns jsonb
language plpgsql as $$
declare v_ids bigint[];
begin
  perform set_config('TimeZone', core.tz(), true);
  v_ids := array(select s.id from core.state_at('infinity') s join core.items i on i.id = s.id
                  where s.kind = 'task'
                    and ((s.status = 'blocked' and (s.assignee is not null or i.props ? 'blocked_on'))
                         or (s.status = 'todo' and (s.assignee is not null or i.props ? 'pr'))
                         or (s.status = 'done' and s.assignee is not null and coalesce(i.props ->> 'evidence', '') = ''
                             and (select max(e.occurred_at) from core.item_events e where e.item_id = s.id and e.changes ? 'status')
                                 >= now() - interval '14 days')));
  return (
    with t as materialized (select * from core.work_tasks(v_ids))
    select jsonb_build_object(
      'now', (select coalesce(jsonb_agg(to_jsonb(x) order by x.until, x.id), '[]') from t x where x.live),
      'check', (select coalesce(jsonb_agg(to_jsonb(x) order by x.stage, x.id), '[]') from t x
                 where x.stage in ('blocked', 'review', 'expired', 'done'))));
end $$;

-- 잡은 뒤 작업일지가 없는 일. 잡기와 한 트랜잭션에 남긴 글은 받은 시각이 같아 세지 않는다.
create function core.work_unsaid(p_actor text, p_session text) returns jsonb
language sql stable as $$
  select coalesce(jsonb_agg(jsonb_build_object('id', s.id, 'title', s.title) order by s.id), '[]')
    from core.claims c join core.state_at('infinity') s on s.id = c.item_id
   where c.actor = p_actor and c.session = p_session
     and not exists (select 1 from core.links l
                       join core.state_at('infinity') n on n.id = case when l.from_id = s.id then l.to_id else l.from_id end
                      where s.id in (l.from_id, l.to_id) and n.kind = 'note' and n.status = 'active'
                        and '작업일지' = any (n.tags) and n.received_at > c.claimed_at)
$$;

-- 작업 명령. 모두 core.gate 로 시작하고 그 일을 잠근 뒤 읽은 버전을 update_item 에 넘기므로 버전 충돌이 나지 않는다.
-- 글이 있는 쓰기는 원문 키로 재시도가 안전하다. 글이 없는 쓰기는 원문을 만들지 않고 같은 일을 다시 해도 결과가 같다.

-- 한 세션의 명령을 줄 세운다. 명령은 그 일의 잡기 줄을 먼저 잡고 세션의 나머지 줄을 늘리므로, 세션을 함께 쓰는 병렬 서브에이전트끼리 교착할 수 있다.
create function core.work_lock(p_actor text, p_session text) returns void
language sql as $$ select pg_advisory_xact_lock(hashtext('core.claims:' || p_actor || '/' || p_session)) $$;

create function core.work_replay(p_actor text, p_key text, p_text text) returns bigint
language plpgsql stable as $$
declare d core.documents;
begin
  select * into d from core.documents where actor = p_actor and source_key = p_key;
  if not found then return null; end if;
  if p_text is not null and position(p_text in d.text) = 0 then raise exception 'kb_reject:source_key_reused'; end if;
  return d.id;
end $$;

create function core.work_reply(p_id bigint, p_doc bigint, p_extra jsonb) returns jsonb
language sql stable as $$
  select jsonb_build_object('item', to_jsonb(t), 'document_id', p_doc) || p_extra from core.work_tasks(array[p_id]) t
$$;

-- 일에 이어진 작업일지. 제목 규칙은 화면의 「작업일지 남기기」와 같다.
create function core.work_log(
  p_self_host text, p_epoch integer, p_actor text, p_key text, p_id bigint, p_project bigint, p_text text
) returns bigint
language plpgsql as $$
declare
  v_line text := split_part(p_text, E'\n', 1);
  v_first text := btrim(v_line, E' \t\r');
  v_cut boolean := char_length(v_first) > 120;
  v_rest text := case when v_cut then p_text else substr(p_text, char_length(v_line) + 1) end;
begin
  return (core.capture(p_self_host, p_epoch, p_actor, coalesce(p_key, gen_random_uuid()::text), 'bot', p_text,
    jsonb_build_array(jsonb_build_object(
      'kind', 'note', 'title', case when v_cut then rtrim(left(v_first, 119)) || '…' else v_first end,
      'body', btrim(v_rest || E'\n\n[[#' || p_id || ']]', E' \t\r\n'),
      'tags', jsonb_build_array('작업일지'), 'project_id', p_project)), null) ->> 'document_id')::bigint;
end $$;

-- 이 세션의 잡기 기한을 잡을 때 고른 길이로 늘린다. 세션이 있으면 만료된 줄도 되살린다.
-- 다른 쪽이 넘겨받았으면 줄이 덮였으니 걸리지 않는다. 빈 세션은 누구인지 몰라 살아 있는 줄만 늘린다.
create function core.work_extend(p_actor text, p_session text, p_ttl integer) returns integer
language plpgsql as $$
declare n integer;
begin
  update core.claims set ttl_seconds = coalesce(p_ttl, ttl_seconds), until = now() + make_interval(secs => coalesce(p_ttl, ttl_seconds))
   where actor = p_actor and session = p_session and (p_session <> '' or until > now());
  get diagnostics n = row_count;
  return n;
end $$;

-- post, done, release 의 쓰기 권한: 잡은 쪽이거나 살아 있는 잡기가 없거나 소유자다.
create function core.work_guard(p_id bigint, p_actor text, p_session text, p_owner boolean) returns void
language plpgsql stable as $$
begin
  if not coalesce(p_owner, false) and exists (select 1 from core.claims c where c.item_id = p_id and c.until > now()
                                               and (c.actor <> p_actor or c.session <> p_session)) then
    raise exception 'kb_reject:claimed';
  end if;
end $$;

create function core.work_claim(
  p_self_host text, p_epoch integer, p_actor text, p_session text, p_id bigint, p_ttl integer, p_force boolean, p_key text, p_text text
) returns jsonb
language plpgsql as $$
declare
  it core.items; c core.claims; v_status text; v_who text; v_doc bigint; v_from text; v_already boolean; v_ttl integer;
  v_force boolean := coalesce(p_force, false);
  v_text text := nullif(btrim(p_text, E' \t\r\n'), '');
begin
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  perform set_config('TimeZone', core.tz(), true);
  if p_ttl is not null and p_ttl not between 60 and 259200 then raise exception 'kb_reject:invalid_change'; end if;
  select * into it from core.items where id = p_id and kind = 'task' for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_doc := core.work_replay(p_actor, p_key, v_text);
  if v_doc is not null then return core.work_reply(p_id, v_doc, '{"replayed": true}'); end if;

  select s.status, s.assignee into v_status, v_who from core.state_at('infinity') s where s.id = p_id;
  if v_status in ('done', 'cancelled') then raise exception 'kb_reject:done'; end if;
  if v_status = 'blocked' then raise exception 'kb_reject:blocked'; end if;
  if exists (select 1 from core.links l join core.state_at('infinity') p on p.id = l.to_id
              where l.from_id = p_id and l.kind = 'depends_on' and p.status not in ('done', 'cancelled')) then
    raise exception 'kb_reject:waiting';
  end if;
  if not v_force and it.props ->> 'for' <> p_actor then raise exception 'kb_reject:reserved'; end if;
  select * into c from core.claims where item_id = p_id;
  v_already := coalesce(c.until > now() and c.actor = p_actor and c.session = p_session, false);
  if not v_force and not v_already and c.until > now() then raise exception 'kb_reject:claimed'; end if;

  v_ttl := coalesce(p_ttl, case when v_already then c.ttl_seconds end, extract(epoch from core.claim_ttl())::integer);
  v_from := nullif(v_who, p_actor);
  if not v_already then delete from core.claims where item_id = p_id; end if;
  if v_who is distinct from p_actor then
    perform core.update_item(p_self_host, p_epoch, p_actor, p_id, it.version, jsonb_build_object('assignee', p_actor), null, null, null);
  end if;
  insert into core.claims (item_id, actor, session, until, ttl_seconds)
  values (p_id, p_actor, p_session, now() + make_interval(secs => v_ttl), v_ttl)
  on conflict (item_id) do update set actor = excluded.actor, session = excluded.session, until = excluded.until,
    ttl_seconds = excluded.ttl_seconds, claimed_at = case when v_already then core.claims.claimed_at else now() end;

  if v_from is not null then v_text := v_from || '에게서 넘겨받음' || coalesce(E'\n\n' || v_text, ''); end if;
  if v_text is not null then v_doc := core.work_log(p_self_host, p_epoch, p_actor, p_key, p_id, it.project_id, v_text); end if;
  perform core.work_extend(p_actor, p_session, null);
  return core.work_reply(p_id, v_doc, jsonb_build_object('already', v_already, 'took_from', v_from));
end $$;

create function core.work_post(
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
     or p_fields - array['branch', 'pr', 'blocked_on', 'unblock'] <> '{}'
     or (p_fields ? 'unblock' and (not v_unblock or p_fields ? 'blocked_on'))
     or (p_fields ? 'blocked_on' and coalesce(btrim(p_fields ->> 'blocked_on'), '') = '') then
    raise exception 'kb_reject:invalid_change';
  end if;
  select * into it from core.items where id = p_id and kind = 'task' for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_doc := core.work_replay(p_actor, p_key, v_text);
  if v_doc is not null then return core.work_reply(p_id, v_doc, '{"replayed": true}'); end if;
  perform core.work_guard(p_id, p_actor, p_session, p_owner);

  select s.status into v_status from core.state_at('infinity') s where s.id = p_id;
  v_props := (it.props || (p_fields - 'unblock')) - case when v_unblock then 'blocked_on' else '' end;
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

create function core.work_done(
  p_self_host text, p_epoch integer, p_actor text, p_session text, p_id bigint, p_evidence text, p_key text, p_text text, p_owner boolean
) returns jsonb
language plpgsql as $$
declare
  it core.items; v_status text; v_doc bigint;
  v_evidence text := nullif(btrim(p_evidence, E' \t\r\n'), '');
  v_text text := nullif(btrim(p_text, E' \t\r\n'), '');
begin
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  perform set_config('TimeZone', core.tz(), true);
  if v_evidence is null then raise exception 'kb_reject:invalid_change'; end if;
  select * into it from core.items where id = p_id and kind = 'task' for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_doc := core.work_replay(p_actor, p_key, v_text);
  if v_doc is not null then return core.work_reply(p_id, v_doc, '{"replayed": true}'); end if;

  select s.status into v_status from core.state_at('infinity') s where s.id = p_id;
  if v_status = 'done' and it.props ->> 'evidence' = v_evidence then return core.work_reply(p_id, null, '{"replayed": true}'); end if;
  if v_status in ('done', 'cancelled') then raise exception 'kb_reject:done'; end if;
  perform core.work_guard(p_id, p_actor, p_session, p_owner);

  if v_text is not null then v_doc := core.work_log(p_self_host, p_epoch, p_actor, p_key, p_id, it.project_id, v_text); end if;
  perform core.update_item(p_self_host, p_epoch, p_actor, p_id, it.version,
    jsonb_build_object('status', 'done', 'props', it.props || jsonb_build_object('evidence', v_evidence)), null, null, null);
  perform core.work_extend(p_actor, p_session, null);
  return core.work_reply(p_id, v_doc, '{}');
end $$;

create function core.work_release(
  p_self_host text, p_epoch integer, p_actor text, p_session text, p_id bigint, p_key text, p_text text, p_owner boolean
) returns jsonb
language plpgsql as $$
declare
  it core.items; v_who text; v_doc bigint;
  v_text text := nullif(btrim(p_text, E' \t\r\n'), '');
begin
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  perform set_config('TimeZone', core.tz(), true);
  select * into it from core.items where id = p_id and kind = 'task' for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_doc := core.work_replay(p_actor, p_key, v_text);
  if v_doc is not null then return core.work_reply(p_id, v_doc, '{"replayed": true}'); end if;
  perform core.work_guard(p_id, p_actor, p_session, p_owner);

  if v_text is not null then v_doc := core.work_log(p_self_host, p_epoch, p_actor, p_key, p_id, it.project_id, v_text); end if;
  delete from core.claims where item_id = p_id;
  select s.assignee into v_who from core.state_at('infinity') s where s.id = p_id;
  if v_who is not null then
    perform core.update_item(p_self_host, p_epoch, p_actor, p_id, it.version, '{"assignee": ""}', null, null, null);
  end if;
  perform core.work_extend(p_actor, p_session, null);
  return core.work_reply(p_id, v_doc, '{}');
end $$;

-- 기록 없이 기한만 건드린다. 세션 끝은 곧바로 이어 받을 여유만 남긴다.
create function core.work_touch(
  p_self_host text, p_epoch integer, p_actor text, p_session text, p_ttl integer, p_end boolean
) returns jsonb
language plpgsql as $$
declare n integer := 0;
begin
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  if p_ttl is not null and p_ttl not between 60 and 259200 then raise exception 'kb_reject:invalid_change'; end if;
  if coalesce(p_end, false) then
    update core.claims set until = least(until, now() + interval '600 seconds')
     where actor = p_actor and session = p_session and p_session <> '';
    get diagnostics n = row_count;
  else
    n := core.work_extend(p_actor, p_session, p_ttl);
  end if;
  return jsonb_build_object('touched', n);
end $$;

-- 일 여러 개와 그 사이 선행을 한 트랜잭션에 만든다. after 의 글자는 같은 묶음의 key, 숫자는 이미 있는 일이다.
create function core.work_add(
  p_self_host text, p_epoch integer, p_actor text, p_session text, p_items jsonb, p_key text, p_text text
) returns jsonb
language plpgsql as $$
declare v_items jsonb; v_out jsonb; v_keys jsonb := '{}'; r record; a jsonb; v_to bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  perform set_config('TimeZone', core.tz(), true);
  if jsonb_typeof(p_items) is distinct from 'array' or jsonb_array_length(p_items) not between 1 and 100
     or exists (select 1 from jsonb_array_elements(p_items) x where jsonb_typeof(x) <> 'object') then
    raise exception 'kb_reject:invalid_change';
  end if;
  select jsonb_agg(jsonb_strip_nulls(jsonb_build_object('kind', 'task', 'title', x -> 'title', 'body', x -> 'body', 'project_id', x -> 'project_id'))
                   || jsonb_build_object('props', jsonb_strip_nulls(jsonb_build_object('repo', x -> 'repo', 'for', x -> 'for', 'ref', x -> 'ref')))
                   order by n)
    into v_items from jsonb_array_elements(p_items) with ordinality t (x, n);
  v_out := core.capture(p_self_host, p_epoch, p_actor, coalesce(p_key, gen_random_uuid()::text), 'bot',
                        coalesce(nullif(btrim(p_text, E' \t\r\n'), ''), (select string_agg(x ->> 'title', E'\n') from jsonb_array_elements(p_items) x)),
                        v_items, null);
  select coalesce(jsonb_object_agg(t.x ->> 'key', v_out -> 'items' -> (t.n::integer - 1) -> 'id') filter (where t.x ? 'key'), '{}')
    into v_keys from jsonb_array_elements(p_items) with ordinality t (x, n);
  if not (v_out -> 'replayed')::boolean then
    for r in select t.x, (v_out -> 'items' -> (t.n::integer - 1) ->> 'id')::bigint as id
               from jsonb_array_elements(p_items) with ordinality t (x, n) loop
      if jsonb_typeof(coalesce(r.x -> 'after', '[]')) <> 'array' then raise exception 'kb_reject:invalid_change'; end if;
      for a in select value from jsonb_array_elements(coalesce(r.x -> 'after', '[]')) loop
        v_to := case when jsonb_typeof(a) = 'string' then (v_keys ->> (a #>> '{}'))::bigint
                     when jsonb_typeof(a) = 'number' and a #>> '{}' ~ '^[0-9]{1,18}$' then (a #>> '{}')::bigint end;
        if v_to is null then raise exception 'kb_reject:invalid_change'; end if;
        perform core.add_link(p_self_host, p_epoch, p_actor, r.id, v_to, 'depends_on', '{}', null);
      end loop;
    end loop;
    perform core.work_extend(p_actor, p_session, null);
  end if;
  return jsonb_build_object('document_id', v_out -> 'document_id', 'replayed', v_out -> 'replayed',
    'items', (select jsonb_agg(jsonb_build_object('key', t.x -> 'key', 'id', v_out -> 'items' -> (t.n::integer - 1) -> 'id') order by t.n)
                from jsonb_array_elements(p_items) with ordinality t (x, n)));
end $$;

insert into core.claims (item_id, actor, until)
select s.id, s.assignee, now() + core.claim_ttl() from core.state_at('infinity') s
 where s.kind = 'task' and s.assignee is not null and s.status not in ('done', 'cancelled');
