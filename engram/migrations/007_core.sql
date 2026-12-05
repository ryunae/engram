-- 받은 말과 항목과 바뀐 기록. 상태·날짜·시각은 기록에만 있고 어느 시점의 값은 core.state_at(R1)이 정한다.
-- 제목·본문·프로젝트·태그는 지금 값 하나라서 나중에 고친 프로젝트가 지난 날 보기에도 보인다(사용자 승인).
create schema core;

create function core.tz() returns text
language sql immutable as $$ select 'Asia/Seoul' $$;

create function core.reject() returns trigger
language plpgsql as $$
begin
  raise exception 'kb_reject:%', tg_argv[0];
end $$;

create table core.documents (
  id             bigint generated always as identity primary key,
  actor          text not null check (actor <> ''),
  source_key     text not null check (source_key <> ''),
  payload_sha256 text not null,
  said_by        text not null check (said_by in ('user', 'bot')),
  text           text not null,
  received_at    timestamptz not null default now(),
  occurred_at    timestamptz not null,
  unique (actor, source_key)
);
create index documents_received on core.documents (received_at);

create table core.items (
  id          bigint generated always as identity primary key,
  kind        text not null check (kind in ('task', 'event', 'note')),
  document_id bigint not null references core.documents (id),
  title       text not null check (title <> ''),
  body        text not null default '',
  project     text check (project <> ''),
  tags        text[] not null default '{}',
  version     integer not null default 1 check (version >= 1),
  created_by  text not null check (created_by <> ''),
  received_at timestamptz not null default now(),
  occurred_at timestamptz not null
);
create index items_document on core.items (document_id);

create table core.item_events (
  item_id     bigint not null references core.items (id),
  version     integer not null,
  actor       text not null check (actor <> ''),
  document_id bigint references core.documents (id),
  received_at timestamptz not null default now(),
  occurred_at timestamptz not null,
  changes     jsonb not null,
  primary key (item_id, version)
);
create index item_events_received on core.item_events (received_at);
create index item_events_status on core.item_events (item_id, occurred_at desc, version desc) where changes ? 'status';
create index item_events_day on core.item_events (item_id, occurred_at desc, version desc) where changes ? 'day';
create index item_events_starts_at on core.item_events (item_id, occurred_at desc, version desc) where changes ? 'starts_at';
create index item_events_ends_at on core.item_events (item_id, occurred_at desc, version desc) where changes ? 'ends_at';

create trigger documents_append_only before update or delete on core.documents
  for each row execute function core.reject('history_append_only');
create trigger documents_no_truncate before truncate on core.documents
  for each statement execute function core.reject('history_append_only');
create trigger item_events_append_only before update or delete on core.item_events
  for each row execute function core.reject('history_append_only');
create trigger item_events_no_truncate before truncate on core.item_events
  for each statement execute function core.reject('history_append_only');
create trigger items_kind_fixed before update of kind on core.items
  for each row when (new.kind is distinct from old.kind) execute function core.reject('invalid_change');

create function core.statuses(p_kind text) returns text[]
language sql immutable as $$
  select case p_kind when 'task' then array['todo', 'blocked', 'done', 'cancelled'] else array['active', 'cancelled'] end
$$;

create function core.as_date(p text) returns date
language plpgsql as $$
begin
  if p ~ '^\d{4}-\d{2}-\d{2}$' then return p::date; end if;
  return null;
exception when datetime_field_overflow or invalid_datetime_format then
  return null;
end $$;

create function core.as_time(p text) returns time
language plpgsql as $$
begin
  if p ~ '^\d{2}:\d{2}(:\d{2})?$' then return p::time; end if;
  return null;
exception when datetime_field_overflow or invalid_datetime_format then
  return null;
end $$;

create function core.normalize(p_kind text, p_changes jsonb) returns jsonb
language plpgsql as $$
declare k text; v jsonb; s text; out jsonb := '{}';
begin
  if jsonb_typeof(p_changes) is distinct from 'object' or p_changes = '{}' then
    raise exception 'kb_reject:invalid_change';
  end if;
  for k, v in select * from jsonb_each(p_changes) loop
    s := case when jsonb_typeof(v) = 'string' then v #>> '{}' end;
    v := case
      when k = 'title' and s <> '' then v
      when k = 'body' and s is not null then v
      when k = 'project' and (s <> '' or v = 'null') then v
      when k = 'tags' and jsonb_typeof(v) = 'array'
           and not exists (select 1 from jsonb_array_elements(v) t where jsonb_typeof(t) <> 'string' or t #>> '{}' = '') then v
      when k = 'status' and s = any (core.statuses(p_kind)) then v
      when k = 'day' and v = 'null' and p_kind = 'task' then v
      when k = 'day' then to_jsonb(core.as_date(s))
      when k in ('starts_at', 'ends_at') and p_kind = 'event' then
        case when v = 'null' then v else to_jsonb(core.as_time(s)) end
    end;
    if v is null then raise exception 'kb_reject:invalid_change'; end if;
    out := out || jsonb_build_object(k, v);
  end loop;
  return out;
end $$;

-- 5분까지의 미래는 시계 차이로 보고 지금으로 당긴다.
create function core.occurred(p text) returns timestamptz
language plpgsql as $$
declare t timestamptz;
begin
  if p is null then return now(); end if;
  if p !~ '^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}(:\d{2}(\.\d{1,6})?)?(Z|[+-]\d{2}(:?\d{2})?)$' then
    raise exception 'kb_reject:invalid_occurred_at';
  end if;
  begin
    t := p::timestamptz;
  exception when datetime_field_overflow or invalid_datetime_format then
    raise exception 'kb_reject:invalid_occurred_at';
  end;
  if t > now() + interval '5 minutes' then raise exception 'kb_reject:future_occurred_at'; end if;
  return least(t, now());
end $$;

-- occurred_at 은 보낸 때만 넣는다. 안 보낸 재시도도 같은 해시가 나와야 한다.
create function core.payload_sha(p jsonb, p_occurred_at text) returns text
language sql as $$
  select encode(sha256(convert_to((p || case when p_occurred_at is null then '{}'
    else jsonb_build_object('occurred_at', extract(epoch from p_occurred_at::timestamptz)) end)::text, 'UTF8')), 'hex')
$$;

create function core.state_at(p_cut timestamptz)
returns table (id bigint, kind text, document_id bigint, title text, body text, project text, tags text[],
               version integer, created_by text, received_at timestamptz, occurred_at timestamptz,
               status text, day date, starts_at time, ends_at time)
language sql stable as $$
  select i.id, i.kind, i.document_id, i.title, i.body, i.project, i.tags, i.version, i.created_by, i.received_at, i.occurred_at,
    (select e.changes ->> 'status' from core.item_events e
      where e.item_id = i.id and e.changes ? 'status' and e.occurred_at < p_cut
      order by e.occurred_at desc, e.version desc limit 1),
    (select (e.changes ->> 'day')::date from core.item_events e
      where e.item_id = i.id and e.changes ? 'day' and e.occurred_at < p_cut
      order by e.occurred_at desc, e.version desc limit 1),
    case when i.kind = 'event' then
      (select (e.changes ->> 'starts_at')::time from core.item_events e
        where e.item_id = i.id and e.changes ? 'starts_at' and e.occurred_at < p_cut
        order by e.occurred_at desc, e.version desc limit 1) end,
    case when i.kind = 'event' then
      (select (e.changes ->> 'ends_at')::time from core.item_events e
        where e.item_id = i.id and e.changes ? 'ends_at' and e.occurred_at < p_cut
        order by e.occurred_at desc, e.version desc limit 1) end
  from core.items i
  where i.occurred_at < p_cut
$$;

create function core.item(p_id bigint) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (select to_jsonb(s) from core.state_at('infinity') s where s.id = p_id);
end $$;

create function core.capture(
  p_self_host text, p_epoch integer, p_actor text, p_source_key text, p_said_by text, p_text text,
  p_items jsonb, p_occurred_at text
) returns jsonb
language plpgsql as $$
declare
  v_occ timestamptz; v_sha text; v_doc bigint; v_old text; v_replayed boolean := false;
  r record; v_kind text; v_init jsonb; v_id bigint;
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if jsonb_typeof(p_items) is distinct from 'array' or jsonb_array_length(p_items) = 0 then
    raise exception 'kb_reject:invalid_change';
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
      v_kind := case when jsonb_typeof(r.it) = 'object' then r.it ->> 'kind' end;
      if v_kind is null or v_kind not in ('task', 'event', 'note') then raise exception 'kb_reject:invalid_change'; end if;
      v_init := core.normalize(v_kind, r.it - 'kind');
      if not v_init ? 'title' or (v_kind = 'event' and not v_init ? 'day') then
        raise exception 'kb_reject:invalid_change';
      end if;
      v_init := jsonb_build_object('body', '', 'project', null, 'tags', '[]'::jsonb, 'status', (core.statuses(v_kind))[1],
                  'day', case when v_kind = 'note' then to_jsonb((v_occ at time zone core.tz())::date) else 'null' end)
                || case when v_kind = 'event' then '{"starts_at": null, "ends_at": null}'::jsonb else '{}' end
                || v_init;
      insert into core.items (kind, document_id, title, body, project, tags, created_by, occurred_at)
      values (v_kind, v_doc, v_init ->> 'title', v_init ->> 'body', v_init ->> 'project',
              array(select jsonb_array_elements_text(v_init -> 'tags')), p_actor, v_occ)
      returning id into v_id;
      insert into core.item_events (item_id, version, actor, document_id, occurred_at, changes)
      values (v_id, 1, p_actor, v_doc, v_occ, v_init);
    end loop;
  end if;

  return (select jsonb_build_object('document_id', v_doc, 'replayed', v_replayed,
                   'items', coalesce(jsonb_agg(to_jsonb(s) order by s.id), '[]'))
            from core.state_at('infinity') s where s.document_id = v_doc);
end $$;

create function core.update_item(
  p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_expected_version integer, p_changes jsonb,
  p_occurred_at text, p_source_key text, p_text text
) returns jsonb
language plpgsql as $$
declare
  it core.items; v_req jsonb; v_occ timestamptz; v_sha text; v_old text; v_doc bigint; v_eff jsonb;
  v_new integer; v_replayed boolean := false; v_noop boolean := false; v_item jsonb;
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  select * into it from core.items where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_req := core.normalize(it.kind, p_changes);
  v_occ := core.occurred(p_occurred_at);
  if v_occ < it.occurred_at then raise exception 'kb_reject:before_creation'; end if;

  if p_source_key is not null then
    v_sha := core.payload_sha(jsonb_build_object('item_id', p_id, 'changes', p_changes, 'text', p_text), p_occurred_at);
    select payload_sha256 into v_old from core.documents where actor = p_actor and source_key = p_source_key;
    if found and v_old <> v_sha then raise exception 'kb_reject:source_key_reused'; end if;
    v_replayed := found;
  end if;

  if not v_replayed then
    -- 새 기록은 같은 occurred_at 의 기록보다 뒤에 선다(version 이 큼). timestamptz 는 마이크로초 단위라 +1µs 미만이 그 시각까지다.
    select coalesce(jsonb_object_agg(c.key, c.value), '{}') into v_eff
      from jsonb_each(v_req) c, core.state_at(v_occ + interval '1 microsecond') a
     where a.id = p_id and to_jsonb(a) -> c.key is distinct from c.value;
    -- 바뀔 것이 없으면 버전이 낡아도 잃는 것이 없어서 쓰지 않고 지금 상태를 돌려준다.
    v_noop := v_eff = '{}';
  end if;

  if not v_replayed and not v_noop then
    update core.items
       set version = version + 1,
           title = coalesce(v_eff ->> 'title', title),
           body = coalesce(v_eff ->> 'body', body),
           project = case when v_eff ? 'project' then v_eff ->> 'project' else project end,
           tags = case when v_eff ? 'tags' then array(select jsonb_array_elements_text(v_eff -> 'tags')) else tags end
     where id = p_id and version = p_expected_version
    returning version into v_new;
    if v_new is null then raise exception 'kb_reject:version_conflict'; end if;
    if p_source_key is not null then
      insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at)
      values (p_actor, p_source_key, v_sha, 'user', p_text, v_occ)
      on conflict (actor, source_key) do nothing
      returning id into v_doc;
      if v_doc is null then raise exception 'kb_reject:source_key_reused'; end if;
    end if;
    insert into core.item_events (item_id, version, actor, document_id, occurred_at, changes)
    values (p_id, v_new, p_actor, v_doc, v_occ, v_eff);
  end if;

  v_item := core.item(p_id);
  return jsonb_build_object('item', v_item, 'replayed', v_replayed, 'noop', v_noop,
           'superseded', coalesce((select jsonb_agg(c.key order by c.key) from jsonb_each(v_req) c
                                    where v_item -> c.key is distinct from c.value), '[]'));
end $$;

create function core.day_view(p_day date) returns jsonb
language plpgsql as $$
declare
  lo timestamptz := p_day::timestamp at time zone core.tz();
  hi timestamptz := (p_day + 1)::timestamp at time zone core.tz();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with s as materialized (select * from core.state_at(hi))
    select jsonb_build_object(
      'date', p_day,
      -- 끝난 시각은 마지막 끝나지 않은 상태 뒤의 첫 끝남이고 그 시각이 든 날에만 보인다. 끝남이 한 번 더 와도 끝난 날이 옮겨지지 않는다.
      'done', (select coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object('done_at', d.occurred_at, 'done_by', d.actor)
                                         order by d.occurred_at, s.id), '[]')
                 from s
                 left join lateral (select n.occurred_at, n.version from core.item_events n
                                     where n.item_id = s.id and n.changes ? 'status' and n.occurred_at < hi
                                       and n.changes ->> 'status' <> 'done'
                                     order by n.occurred_at desc, n.version desc limit 1) nd on true
                 cross join lateral (select e.occurred_at, e.actor from core.item_events e
                                      where e.item_id = s.id and e.changes ? 'status' and e.occurred_at < hi
                                        and e.changes ->> 'status' = 'done'
                                        and (nd.occurred_at is null or (e.occurred_at, e.version) > (nd.occurred_at, nd.version))
                                      order by e.occurred_at, e.version limit 1) d
                where s.kind = 'task' and s.status = 'done' and d.occurred_at >= lo),
      'open', (select coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object('overdue', s.day < p_day, 'blocked', s.status = 'blocked')
                                         order by s.project nulls last, s.id), '[]')
                 from s where s.kind = 'task' and s.status in ('todo', 'blocked') and s.day <= p_day),
      'notes', (select coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object('said_by', d.said_by) order by s.occurred_at, s.id), '[]')
                  from s join core.documents d on d.id = s.document_id
                 where s.kind = 'note' and s.status = 'active' and s.day = p_day),
      'events', (select coalesce(jsonb_agg(to_jsonb(s) order by s.starts_at nulls first, s.id), '[]')
                   from s where s.kind = 'event' and s.status = 'active' and s.day = p_day),
      'changes', (select coalesce(jsonb_agg(c.v order by c.received_at, c.ord, c.id, c.version), '[]') from (
                    select d.received_at, 0 as ord, d.id, 0 as version,
                           jsonb_build_object('type', 'document', 'received_at', d.received_at, 'occurred_at', d.occurred_at,
                                              'actor', d.actor, 'document_id', d.id, 'said_by', d.said_by, 'text', d.text) as v
                      from core.documents d where d.received_at >= lo and d.received_at < hi
                    union all
                    select e.received_at, 1, e.item_id, e.version,
                           jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                              'actor', e.actor, 'item_id', e.item_id, 'kind', i.kind, 'title', i.title,
                                              'version', e.version, 'document_id', e.document_id, 'changes', e.changes)
                      from core.item_events e join core.items i on i.id = e.item_id
                     where e.received_at >= lo and e.received_at < hi) c),
      'undated', (select count(*) from s where s.kind = 'task' and s.status in ('todo', 'blocked') and s.day is null))
  );
end $$;

create function core.today() returns jsonb
language sql as $$ select core.day_view((now() at time zone core.tz())::date) $$;

create function core.projects() returns jsonb
language sql stable as $$
  with s as materialized (select kind, project, status from core.state_at('infinity'))
  select coalesce(jsonb_agg(to_jsonb(p) order by p.name = '(없음)', p.name), '[]') from (
    select coalesce(s.project, '(없음)') as name,
           count(*) filter (where s.kind = 'task' and s.status = 'todo') as todo,
           count(*) filter (where s.kind = 'task' and s.status = 'blocked') as blocked,
           count(*) filter (where s.kind = 'task' and s.status = 'done') as done,
           count(*) filter (where s.kind = 'task' and s.status = 'cancelled') as cancelled
      from s
     where s.kind = 'task' or s.project is not null
     group by 1) p
$$;

create function core.project(p_name text) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (select jsonb_build_object('name', p_name, 'todo', '[]'::jsonb, 'blocked', '[]'::jsonb, 'done', '[]'::jsonb, 'cancelled', '[]'::jsonb)
                 || coalesce(jsonb_object_agg(g.status, g.items), '{}')
            from (select s.status, jsonb_agg(to_jsonb(s) order by s.day nulls last, s.id) as items
                    from core.state_at('infinity') s
                   where s.kind = 'task' and coalesce(s.project, '(없음)') = p_name
                   group by s.status) g);
end $$;

create function core.days() returns jsonb
language sql stable as $$
  select coalesce(jsonb_agg(d order by d desc), '[]') from (
    select distinct (t at time zone core.tz())::date as d from (
      select occurred_at as t from core.documents union all select received_at from core.documents
      union all select occurred_at from core.item_events union all select received_at from core.item_events) x) y
$$;
