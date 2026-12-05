create function core.kinds() returns text[]
language sql immutable as $$ select array['task', 'event', 'note', 'project'] $$;

create function core.subkinds() returns text[]
language sql immutable as $$ select array['project', 'area', 'client', 'repo'] $$;

create function core.stages() returns text[]
language sql immutable as $$ select array['계획중', '진행중', '완료', '보류', '보관'] $$;

-- 쓰기 도우미는 문지기를 거친 트랜잭션에서만 돈다. DB 주인 역할에는 revoke가 듣지 않아서 표식으로 막는다.
-- 표식은 그 트랜잭션 번호라 세션 수준으로 한 번 켜 둔 값이 다음 트랜잭션을 열지 못한다.
create function core.gate(p_self_host text, p_epoch integer) returns void
language plpgsql as $$
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  perform set_config('core.gated', txid_current()::text, true);
end $$;

create function core.assert_gated() returns void
language plpgsql as $$
begin
  if current_setting('core.gated', true) is distinct from txid_current()::text then raise exception 'kb_reject:ungated_write'; end if;
end $$;

create table core.types (
  name       text primary key check (name <> ''),
  kind       text not null check (kind = any (core.kinds())),
  subkinds   text[] not null default '{}',
  statuses   jsonb not null default '[]',
  props      jsonb not null default '[]',
  version    integer not null default 1 check (version >= 1),
  updated_by text not null check (updated_by <> ''),
  updated_at timestamptz not null default now()
);

create table core.type_events (
  name        text not null references core.types (name),
  version     integer not null,
  actor       text not null check (actor <> ''),
  received_at timestamptz not null default now(),
  definition  jsonb not null,
  primary key (name, version)
);

alter table core.items drop constraint items_kind_check;
alter table core.items
  add constraint items_kind_check check (kind = any (core.kinds())),
  add column subkind text,
  add constraint items_subkind_check check (
    (kind = 'project') = (subkind is not null) and (subkind is null or subkind = any (core.subkinds()))),
  add column type text references core.types (name),
  add column props jsonb not null default '{}' check (jsonb_typeof(props) = 'object'),
  add column raw_frontmatter jsonb,
  add column source_path text,
  add column archived_date date,
  add column original_folder text,
  add column recyclable text check (recyclable in ('no', 'partial', 'yes')),
  add column return_target text,
  add column project_id bigint references core.items (id);
create index items_project on core.items (project_id);

create function core.check_project_id() returns trigger
language plpgsql as $$
begin
  if new.kind = 'project' or not exists (select 1 from core.items where id = new.project_id and kind = 'project') then
    raise exception 'kb_reject:not_a_project';
  end if;
  return new;
end $$;
create trigger items_project_is_project before insert or update of project_id on core.items
  for each row when (new.project_id is not null) execute function core.check_project_id();

-- 이름 비교는 모두 이 함수로 한다. NFC, lower()의 한 글자씩 소문자 바꾸기(유니코드 case folding 아님, ß와 ss는 다르다),
-- 공백 덩어리(탭·NBSP·전각 공백 포함)는 공백 하나, 앞뒤 공백 없음.
-- 정렬을 pg_c_utf8로 못박는다. 부른 쪽 정렬(lit()은 "C")이나 OS 로캘에 따라 소문자가 달라지면 색인과 비교가 어긋난다.
create function core.norm_name(p text) returns text
language sql immutable as $$
  select btrim(regexp_replace(lower(normalize(p, NFC) collate pg_c_utf8), '[\s\u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+', ' ', 'g'))
$$;

create table core.aliases (
  alias       text not null check (core.norm_name(alias) <> ''),
  item_id     bigint not null references core.items (id),
  created_by  text not null check (created_by <> ''),
  received_at timestamptz not null default now()
);
create unique index aliases_name on core.aliases (core.norm_name(alias));
create index aliases_item on core.aliases (item_id);

create table core.alias_events (
  id          bigint generated always as identity primary key,
  op          text not null check (op in ('add', 'remove')),
  alias       text not null,
  item_id     bigint not null references core.items (id),
  actor       text not null check (actor <> ''),
  received_at timestamptz not null default now()
);
create index alias_events_item on core.alias_events (item_id);

create table core.link_kinds (
  name          text primary key,
  label         text not null,
  inverse_label text not null,
  from_kinds    text[] not null default core.kinds(),
  to_kinds      text[] not null default core.kinds(),
  one_per_from  boolean not null default false
);
insert into core.link_kinds (name, label, inverse_label) values
  ('source', '출처', '파생'), ('related', '관련', '관련'), ('mention', '본문 언급', '언급됨'),
  ('depends_on', '선행', '후행'), ('result_of', '만든 일', '결과물');
insert into core.link_kinds (name, label, inverse_label, from_kinds, to_kinds, one_per_from) values
  ('parent', '부모', '하위', '{project}', '{project}', true);

create table core.links (
  id          bigint generated always as identity primary key,
  from_id     bigint not null references core.items (id),
  to_id       bigint not null references core.items (id),
  kind        text not null references core.link_kinds (name),
  props       jsonb not null default '{}' check (jsonb_typeof(props) = 'object'),
  created_by  text not null check (created_by <> ''),
  received_at timestamptz not null default now(),
  occurred_at timestamptz not null,
  unique (from_id, to_id, kind),
  check (from_id <> to_id)
);
create index links_from on core.links (from_id, kind);
create unique index links_one_parent on core.links (from_id) where kind = 'parent';
create index links_to on core.links (to_id, kind);

create table core.link_events (
  link_id     bigint not null,
  op          text not null check (op in ('add', 'remove')),
  from_id     bigint not null references core.items (id),
  to_id       bigint not null references core.items (id),
  kind        text not null references core.link_kinds (name),
  props       jsonb not null default '{}',
  actor       text not null check (actor <> ''),
  received_at timestamptz not null default now(),
  occurred_at timestamptz not null,
  primary key (link_id, op)
);

create trigger type_events_append_only before update or delete on core.type_events
  for each row execute function core.reject('history_append_only');
create trigger type_events_no_truncate before truncate on core.type_events
  for each statement execute function core.reject('history_append_only');
create trigger link_events_append_only before update or delete on core.link_events
  for each row execute function core.reject('history_append_only');
create trigger link_events_no_truncate before truncate on core.link_events
  for each statement execute function core.reject('history_append_only');
create trigger alias_events_append_only before update or delete on core.alias_events
  for each row execute function core.reject('history_append_only');
create trigger alias_events_no_truncate before truncate on core.alias_events
  for each statement execute function core.reject('history_append_only');

create function core.type_statuses(p_type text) returns table (value text, stage text, n bigint)
language sql stable as $$
  select s ->> 'value', s ->> 'stage', x.n from core.types t, jsonb_array_elements(t.statuses) with ordinality x(s, n)
   where t.name = p_type
  union all
  select g, g, y.n from unnest(core.stages()) with ordinality y(g, n)
   where not exists (select 1 from core.types t where t.name = p_type and t.statuses <> '[]')
$$;

drop function core.statuses(text);
create function core.statuses(p_kind text, p_type text) returns text[]
language sql stable as $$
  select case p_kind
    when 'task' then array['todo', 'blocked', 'done', 'cancelled']
    when 'project' then array(select value from core.type_statuses(p_type) order by n)
    else array['active', 'cancelled'] end
$$;

create function core.stage_of(p_type text, p_status text) returns text
language sql stable as $$ select stage from core.type_statuses(p_type) where value = p_status $$;

create function core.status_stage(p_type text, p_status text) returns text
language plpgsql stable as $$
declare v text := core.stage_of(p_type, p_status);
begin
  if v is null then raise exception 'kb_reject:invalid_status'; end if;
  return v;
end $$;

create function core.validate_props(p_type text, p_props jsonb) returns jsonb
language plpgsql stable as $$
declare
  defs jsonb := (select props from core.types where name = p_type);
  k text; v jsonb; d jsonb; s text; opts jsonb; seen text[] := '{}'; out jsonb := '{}';
begin
  if jsonb_typeof(p_props) is distinct from 'object' then raise exception 'kb_reject:invalid_props'; end if;
  for k, v in select * from jsonb_each(p_props) loop
    d := (select p from jsonb_array_elements(defs) p where p ->> 'name' = k or coalesce(p -> 'aliases', '[]') ? k);
    if d is null or d ->> 'name' = any (seen) then raise exception 'kb_reject:invalid_props'; end if;
    seen := seen || (d ->> 'name');
    s := case when jsonb_typeof(v) = 'string' then v #>> '{}' end;
    continue when v = 'null' or core.norm_name(s) = ''
                  or (jsonb_typeof(v) = 'array' and not exists (select 1 from jsonb_array_elements(v) e
                                                                 where jsonb_typeof(e) <> 'string' or core.norm_name(e #>> '{}') <> ''));
    opts := coalesce(nullif(d -> 'options', 'null'), '[]');
    if not coalesce(case d ->> 'format'
        when 'text' then jsonb_typeof(v) in ('string', 'number')
        when 'date' then core.as_date(s) is not null
        when 'number' then jsonb_typeof(v) = 'number'
        when 'url' then s ~ '^https?://\S+$'
        when 'select' then s is not null and (opts = '[]' or opts ? s)
        when 'multiselect' then jsonb_typeof(v) = 'array' and not exists (
          select 1 from jsonb_array_elements(v) e
           where jsonb_typeof(e) <> 'string' or core.norm_name(e #>> '{}') = '' or not (opts = '[]' or opts ? (e #>> '{}')))
        when 'ref' then case when jsonb_typeof(v) = 'number' and v #>> '{}' ~ '^[0-9]{1,18}$' then exists (
          select 1 from core.items i where i.id = (v #>> '{}')::bigint and i.kind = coalesce(d ->> 'ref_kind', i.kind)) end
      end, false) then
      raise exception 'kb_reject:invalid_props';
    end if;
    out := out || jsonb_build_object(d ->> 'name', v);
  end loop;
  if exists (select 1 from jsonb_array_elements(defs) p
              where coalesce((p ->> 'required')::boolean, false) and not out ? (p ->> 'name')) then
    raise exception 'kb_reject:invalid_props';
  end if;
  return out;
end $$;

create function core.put_type(
  p_self_host text, p_epoch integer, p_actor text, p_name text, p_kind text, p_subkinds text[], p_statuses jsonb, p_props jsonb,
  p_expected_version integer
) returns integer
language plpgsql as $$
declare v integer; v_subs text[] := coalesce(p_subkinds, '{}');
begin
  perform core.gate(p_self_host, p_epoch);
  -- jsonb_array_elements 는 배열이 아니면 오류를 내므로 모양 검사를 앞 단계로 떼어 둔다.
  if not coalesce(p_kind = any (core.kinds()), false) or coalesce(p_name, '') = ''
     or not v_subs <@ (case when p_kind = 'project' then core.subkinds() else '{}' end)
     or jsonb_typeof(p_statuses) is distinct from 'array' or jsonb_typeof(p_props) is distinct from 'array'
     or (p_kind <> 'project' and p_statuses <> '[]')
     or exists (select 1 from core.types where name = p_name and kind <> p_kind) then
    raise exception 'kb_reject:invalid_type';
  end if;
  if exists (select 1 from jsonb_array_elements(p_statuses) s
              where jsonb_typeof(s -> 'value') is distinct from 'string' or s ->> 'value' = ''
                 or not coalesce(s ->> 'stage' = any (core.stages()), false))
     or exists (select 1 from jsonb_array_elements(p_props) p
                 where jsonb_typeof(p -> 'name') is distinct from 'string' or p ->> 'name' = ''
                    or coalesce(p ->> 'format' not in ('text', 'date', 'number', 'select', 'multiselect', 'url', 'ref'), true)
                    or jsonb_typeof(coalesce(p -> 'aliases', '[]')) <> 'array'
                    or jsonb_typeof(coalesce(p -> 'required', 'false')) <> 'boolean'
                    or jsonb_typeof(coalesce(p -> 'options', 'null')) not in ('array', 'null')
                    or jsonb_typeof(coalesce(p -> 'ref_kind', 'null')) not in ('string', 'null')) then
    raise exception 'kb_reject:invalid_type';
  end if;
  if (select count(distinct s ->> 'value') <> count(*) from jsonb_array_elements(p_statuses) s)
     or (select count(distinct n) <> count(*) from jsonb_array_elements(p_props) p,
           lateral (select p ->> 'name' union all select jsonb_array_elements_text(coalesce(p -> 'aliases', '[]'))) x(n))
     or exists (select 1 from jsonb_array_elements(p_props) p,
                  jsonb_array_elements(coalesce(p -> 'aliases', '[]') || coalesce(nullif(p -> 'options', 'null'), '[]')) x
                 where jsonb_typeof(x) <> 'string')
     or exists (select 1 from jsonb_array_elements(p_props) p where p ->> 'ref_kind' <> all (core.kinds())) then
    raise exception 'kb_reject:invalid_type';
  end if;

  select version into v from core.types where name = p_name and subkinds = v_subs and statuses = p_statuses and props = p_props;
  if found then return v; end if;
  if p_expected_version is null then
    insert into core.types (name, kind, subkinds, statuses, props, updated_by)
    values (p_name, p_kind, v_subs, p_statuses, p_props, p_actor)
    on conflict (name) do nothing
    returning version into v;
  else
    update core.types set subkinds = v_subs, statuses = p_statuses, props = p_props, version = version + 1,
                          updated_by = p_actor, updated_at = now()
     where name = p_name and version = p_expected_version
    returning version into v;
  end if;
  if v is null then raise exception 'kb_reject:version_conflict'; end if;
  if exists (select 1 from core.items i join core.state_at('infinity') s on s.id = i.id
              where i.type = p_name
                and not (coalesce(v_subs = '{}' or i.subkind = any (v_subs), false)
                         and coalesce(s.status = any (core.statuses(i.kind, p_name)), false))) then
    raise exception 'kb_reject:type_in_use';
  end if;
  begin
    perform core.validate_props(p_name, i.props) from core.items i where i.type = p_name;
  exception when raise_exception then
    raise exception 'kb_reject:type_in_use';
  end;
  insert into core.type_events (name, version, actor, definition)
  values (p_name, v, p_actor, jsonb_build_object('kind', p_kind, 'subkinds', v_subs, 'statuses', p_statuses, 'props', p_props));
  return v;
end $$;

create function core.claim_alias(p_item_id bigint, p_alias text, p_actor text) returns void
language plpgsql as $$
begin
  perform core.assert_gated();
  if coalesce(core.norm_name(p_alias), '') = '' then raise exception 'kb_reject:invalid_change'; end if;
  with added as (insert into core.aliases (alias, item_id, created_by) values (btrim(normalize(p_alias, NFC)), p_item_id, p_actor)
                 on conflict ((core.norm_name(alias))) do nothing
                 returning alias)
  insert into core.alias_events (op, alias, item_id, actor) select 'add', alias, p_item_id, p_actor from added;
  if (select item_id from core.aliases where core.norm_name(alias) = core.norm_name(p_alias)) is distinct from p_item_id then
    raise exception 'kb_reject:alias_taken';
  end if;
end $$;

create function core.add_alias(p_self_host text, p_epoch integer, p_actor text, p_item_id bigint, p_alias text) returns void
language plpgsql as $$
begin
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.items where id = p_item_id) then raise exception 'kb_reject:not_found'; end if;
  perform core.claim_alias(p_item_id, p_alias, p_actor);
end $$;

create function core.remove_alias(p_self_host text, p_epoch integer, p_actor text, p_item_id bigint, p_alias text) returns void
language plpgsql as $$
begin
  perform core.gate(p_self_host, p_epoch);
  if exists (select 1 from core.items where id = p_item_id and kind = 'project' and core.norm_name(title) = core.norm_name(p_alias)) then
    raise exception 'kb_reject:invalid_change';
  end if;
  with gone as (delete from core.aliases where item_id = p_item_id and core.norm_name(alias) = core.norm_name(p_alias)
                returning alias)
  insert into core.alias_events (op, alias, item_id, actor) select 'remove', alias, p_item_id, p_actor from gone;
  if not found then raise exception 'kb_reject:not_found'; end if;
end $$;

create function core.resolve_project(p_name text) returns jsonb
language sql stable as $$
  select coalesce(
    (select jsonb_build_object('id', a.item_id) from core.aliases a join core.items i on i.id = a.item_id and i.kind = 'project'
      where core.norm_name(a.alias) = core.norm_name(p_name)),
    jsonb_build_object('candidates', coalesce((
      select jsonb_agg(jsonb_build_object('id', c.id, 'name', c.title, 'subkind', c.subkind) order by c.d, c.id) from (
        select i.id, i.title, i.subkind, min(abs(length(core.norm_name(a.alias)) - length(core.norm_name(p_name)))) as d
          from core.aliases a join core.items i on i.id = a.item_id and i.kind = 'project'
         where core.norm_name(p_name) <> ''
           and (position(core.norm_name(p_name) in core.norm_name(a.alias)) > 0
                or position(core.norm_name(a.alias) in core.norm_name(p_name)) > 0)
         group by i.id order by d, i.id limit 3) c), '[]')))
$$;

create function core.sync_mentions(p_id bigint, p_body text, p_actor text, p_occ timestamptz) returns void
language sql as $$
  select core.assert_gated();
  with want as (select distinct m[1]::bigint as to_id from regexp_matches(p_body, '\[\[#([0-9]{1,18})\]\]', 'g') m
                 where m[1]::bigint <> p_id and exists (select 1 from core.items where id = m[1]::bigint)),
  gone as (delete from core.links l where l.from_id = p_id and l.kind = 'mention' and l.to_id not in (select to_id from want)
           returning l.id, l.to_id),
  added as (insert into core.links (from_id, to_id, kind, created_by, occurred_at)
            select p_id, to_id, 'mention', p_actor, p_occ from want
            on conflict (from_id, to_id, kind) do nothing
            returning id, to_id)
  insert into core.link_events (link_id, op, from_id, to_id, kind, actor, occurred_at)
  select id, 'remove', p_id, to_id, 'mention', p_actor, p_occ from gone
  union all
  select id, 'add', p_id, to_id, 'mention', p_actor, p_occ from added
$$;

create function core.add_link(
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

create function core.remove_link(p_self_host text, p_epoch integer, p_actor text, p_link_id bigint, p_occurred_at text) returns void
language plpgsql as $$
declare l core.links; v_occ timestamptz;
begin
  perform core.gate(p_self_host, p_epoch);
  v_occ := core.occurred(p_occurred_at);
  delete from core.links where id = p_link_id and kind <> 'mention' returning * into l;
  if not found then
    if exists (select 1 from core.link_events where link_id = p_link_id and op = 'remove' and kind <> 'mention') then return; end if;
    raise exception 'kb_reject:not_found';
  end if;
  insert into core.link_events (link_id, op, from_id, to_id, kind, props, actor, occurred_at)
  values (l.id, 'remove', l.from_id, l.to_id, l.kind, l.props, p_actor, v_occ);
end $$;

drop function core.normalize(text, jsonb);
create function core.normalize(p_kind text, p_type text, p_changes jsonb) returns jsonb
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
      when k = 'props' then core.validate_props(p_type, v)
      when k = 'type' and p_kind = 'project'
           and (v = 'null' or exists (select 1 from core.types t where t.name = s and t.kind = 'project')) then v
      when k = 'subkind' and p_kind = 'project' and s = any (core.subkinds()) then v
      when k = 'archived_date' then case when v = 'null' then v else to_jsonb(core.as_date(s)) end
      when k in ('original_folder', 'return_target') and (s <> '' or v = 'null') then v
      when k = 'recyclable' and (s in ('no', 'partial', 'yes') or v = 'null') then v
    end;
    if v is null then raise exception 'kb_reject:invalid_change'; end if;
    out := out || jsonb_build_object(k, v);
  end loop;
  return out;
end $$;

drop function core.state_at(timestamptz);
create function core.state_at(p_cut timestamptz)
returns table (id bigint, kind text, document_id bigint, title text, body text, project text, tags text[],
               version integer, created_by text, received_at timestamptz, occurred_at timestamptz,
               status text, day date, starts_at time, ends_at time, project_id bigint)
language sql stable as $$
  select i.id, i.kind, i.document_id, i.title, i.body, coalesce(p.title, i.project), i.tags, i.version, i.created_by,
    i.received_at, i.occurred_at,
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
        order by e.occurred_at desc, e.version desc limit 1) end,
    i.project_id
  from core.items i left join core.items p on p.id = i.project_id and p.kind = 'project'
  where i.occurred_at < p_cut
$$;

create or replace function core.item(p_id bigint) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (select (to_jsonb(i) - 'raw_frontmatter') || to_jsonb(s)
            from core.state_at('infinity') s join core.items i on i.id = s.id where s.id = p_id);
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
    -- 프로젝트 행의 기록과 그 원문은 아직 빼 둔다. 봇과 화면이 프로젝트 상태를 그리는 것은 다음 PR이다.
    ch as (select d.received_at, 0 as ord, d.id, 0 as version
             from core.documents d where d.received_at >= lo and d.received_at < hi
              and d.id not in (select e.document_id from core.item_events e join core.items i on i.id = e.item_id
                                where i.kind = 'project' and e.document_id is not null and e.received_at >= lo and e.received_at < hi)
           union all
           select e.received_at, 1, e.item_id, e.version
             from core.item_events e join core.items i on i.id = e.item_id
            where e.received_at >= lo and e.received_at < hi and i.kind <> 'project'),
    top as (select * from ch order by received_at desc, ord desc, id desc, version desc limit p_changes_limit)
    select jsonb_build_object(
      'date', p_day,
      -- 끝난 시각은 마지막 끝나지 않은 상태 뒤의 첫 끝남이다. 끝남이 한 번 더 와도 끝난 날이 옮겨지지 않고,
      -- 다시 열었다 그날 다시 끝내면 그날 끝난 일이다.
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
      'changes', (select coalesce(jsonb_agg(
                    case when t.ord = 0 then
                      jsonb_build_object('type', 'document', 'received_at', d.received_at, 'occurred_at', d.occurred_at,
                                         'actor', d.actor, 'document_id', d.id, 'said_by', d.said_by, 'text', d.text)
                    else
                      jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                         'actor', e.actor, 'item_id', e.item_id, 'kind', i.kind, 'title', i.title,
                                         'version', e.version, 'document_id', e.document_id, 'changes', e.changes)
                    end order by t.received_at desc, t.ord desc, t.id desc, t.version desc), '[]')
                    from top t
                    left join core.documents d on t.ord = 0 and d.id = t.id
                    left join core.item_events e on t.ord = 1 and e.item_id = t.id and e.version = t.version
                    left join core.items i on i.id = e.item_id),
      'changes_total', (select count(*) from ch),
      'undated', (select count(*) from s where s.kind = 'task' and s.status in ('todo', 'blocked') and s.day is null))
  );
end $$;

create function core.create_item(p_doc bigint, p_actor text, p_occ timestamptz, p_it jsonb) returns bigint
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
  return v_id;
end $$;

create or replace function core.capture(
  p_self_host text, p_epoch integer, p_actor text, p_source_key text, p_said_by text, p_text text,
  p_items jsonb, p_occurred_at text
) returns jsonb
language plpgsql as $$
declare
  v_occ timestamptz; v_sha text; v_doc bigint; v_old text; v_replayed boolean := false; r record;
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
      perform core.create_item(v_doc, p_actor, v_occ, r.it);
    end loop;
  end if;

  return (select jsonb_build_object('document_id', v_doc, 'replayed', v_replayed,
                   'items', coalesce(jsonb_agg(to_jsonb(s) order by s.id), '[]'))
            from core.state_at('infinity') s where s.document_id = v_doc);
end $$;

-- 결과 {"document_id", "replayed", "project": core.project_page 의 머리}. POST /project 와 볼트에서 넣는 도구가 부른다.
create function core.create_project(
  p_self_host text, p_epoch integer, p_actor text, p_name text, p_subkind text, p_type text, p_status text, p_due text,
  p_summary text, p_aliases jsonb, p_parent bigint, p_props jsonb, p_raw_frontmatter jsonb, p_source_path text,
  p_archive jsonb, p_source_key text, p_occurred_at text
) returns jsonb
language plpgsql as $$
declare
  v_it jsonb := jsonb_build_object('kind', 'project', 'subkind', p_subkind, 'type', p_type, 'title', p_name, 'status', p_status,
                  'day', p_due, 'body', p_summary, 'aliases', p_aliases, 'parent', p_parent, 'props', p_props,
                  'raw_frontmatter', p_raw_frontmatter, 'source_path', p_source_path);
  v_occ timestamptz; v_sha text; v_doc bigint; v_old text; v_id bigint; v_replayed boolean := false;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if coalesce(p_source_key, '') = '' or jsonb_typeof(coalesce(p_archive, '{}')) <> 'object'
     or coalesce(p_archive, '{}') - array['archived_date', 'original_folder', 'recyclable', 'return_target'] <> '{}' then
    raise exception 'kb_reject:invalid_change';
  end if;
  v_it := v_it || coalesce(p_archive, '{}');
  v_occ := core.occurred(p_occurred_at);
  v_sha := core.payload_sha(v_it, p_occurred_at);

  insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at)
  values (p_actor, p_source_key, v_sha, 'user', coalesce(p_name, ''), v_occ)
  on conflict (actor, source_key) do nothing
  returning id into v_doc;

  if v_doc is null then
    select id, payload_sha256 into v_doc, v_old from core.documents where actor = p_actor and source_key = p_source_key;
    if v_old <> v_sha then raise exception 'kb_reject:source_key_reused'; end if;
    v_replayed := true;
    select id into v_id from core.items where document_id = v_doc;
  else
    v_id := core.create_item(v_doc, p_actor, v_occ,
              (select jsonb_object_agg(key, value) from jsonb_each(v_it - 'parent') where value <> 'null'));
    if p_parent is not null then
      perform core.add_link(p_self_host, p_epoch, p_actor, v_id, p_parent, 'parent', '{}', p_occurred_at);
    end if;
  end if;
  return jsonb_build_object('document_id', v_doc, 'replayed', v_replayed, 'project', core.project_page(v_id) -> 'project');
end $$;

create or replace function core.update_item(
  p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_expected_version integer, p_changes jsonb,
  p_occurred_at text, p_source_key text, p_text text
) returns jsonb
language plpgsql as $$
declare
  it core.items; v_type text; v_sub text; v_req jsonb; v_occ timestamptz; v_sha text; v_old text; v_doc bigint; v_eff jsonb;
  v_new integer; v_replayed boolean := false; v_noop boolean := false; v_item jsonb;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  select * into it from core.items where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_type := case when p_changes ? 'type' then p_changes ->> 'type' else it.type end;
  v_sub := case when p_changes ? 'subkind' then p_changes ->> 'subkind' else it.subkind end;
  perform 1 from core.types where name = v_type for share;
  v_req := core.normalize(it.kind, v_type, p_changes);
  v_occ := core.occurred(p_occurred_at);
  if v_type is distinct from it.type or v_sub is distinct from it.subkind then
    if v_type is not null and not exists (select 1 from core.types t where t.name = v_type and (t.subkinds = '{}' or v_sub = any (t.subkinds))) then
      raise exception 'kb_reject:invalid_change';
    end if;
    if not v_req ? 'props' then v_req := v_req || jsonb_build_object('props', core.validate_props(v_type, it.props)); end if;
    -- 새 상태 기록은 그보다 늦은 상태 기록이 없을 때만 현재 상태가 된다. 아니면 지금 상태가 새 틀에 맞아야 한다.
    perform core.status_stage(v_type, case
      when v_req ? 'status' and not exists (select 1 from core.item_events e
                                            where e.item_id = p_id and e.changes ? 'status' and e.occurred_at > v_occ)
        then v_req ->> 'status'
      else (select status from core.state_at('infinity') where id = p_id) end);
  end if;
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
     where a.id = p_id and ((to_jsonb(it) || to_jsonb(a)) -> c.key is distinct from c.value
                            or (c.key = 'project_id' and it.project is not null));
    v_noop := v_eff = '{}';
  end if;

  if not v_replayed and not v_noop then
    update core.items i
       set (title, body, project_id, tags, props, archived_date, original_folder, recyclable, return_target, subkind, type) =
           (select n.title, n.body, n.project_id, n.tags, n.props, n.archived_date, n.original_folder, n.recyclable, n.return_target,
                   n.subkind, n.type
              from jsonb_populate_record(it, v_eff) n),
           project = case when v_eff ? 'project_id' then null else i.project end,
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
  end if;

  v_item := core.item(p_id);
  return jsonb_build_object('item', v_item, 'replayed', v_replayed, 'noop', v_noop,
           'superseded', coalesce((select jsonb_agg(c.key order by c.key) from jsonb_each(v_req) c
                                    where v_item -> c.key is distinct from c.value), '[]'));
end $$;

create function core.project_list(p_subkind text default 'project', p_all boolean default false) returns jsonb
language sql stable as $$
  with s as not materialized (select * from core.state_at('infinity'))
  select coalesce(jsonb_agg(to_jsonb(r) order by r.name, r.id), '[]') from (
    select p.id, p.title as name, i.subkind, i.type, p.status, core.stage_of(i.type, p.status) as stage, p.day as due,
           count(t.id) filter (where t.status = 'todo') as todo,
           count(t.id) filter (where t.status = 'blocked') as blocked,
           count(t.id) filter (where t.status = 'done') as done,
           count(t.id) filter (where t.status = 'cancelled') as cancelled
      from s p join core.items i on i.id = p.id
      left join s t on t.project_id = p.id and t.kind = 'task'
     where p.kind = 'project' and i.subkind = p_subkind
     group by p.id, p.title, i.subkind, i.type, p.status, p.day) r
   where p_all or r.stage in ('계획중', '진행중')
$$;

create function core.links_of(p_id bigint) returns jsonb
language sql stable as $$
  select jsonb_build_object('out', coalesce(jsonb_agg(x.v order by x.kind, x.id) filter (where x.out), '[]'),
                            'in', coalesce(jsonb_agg(x.v order by x.kind, x.id) filter (where not x.out), '[]'))
    from (select l.id, l.kind, l.from_id = p_id as out,
                 jsonb_build_object('id', l.id, 'kind', l.kind, 'props', l.props,
                                    'label', case when l.from_id = p_id then k.label else k.inverse_label end,
                                    'item', jsonb_build_object('id', i.id, 'kind', i.kind, 'title', i.title)) as v
            from core.links l join core.link_kinds k on k.name = l.kind
            join core.items i on i.id = case when l.from_id = p_id then l.to_id else l.from_id end
           where p_id in (l.from_id, l.to_id)) x
$$;

create function core.project_page(p_id bigint) returns jsonb
language plpgsql as $$
declare v jsonb;
begin
  perform set_config('TimeZone', core.tz(), true);
  with s as not materialized (select * from core.state_at('infinity'))
  select jsonb_build_object(
    'project', jsonb_build_object(
      'id', p.id, 'name', p.title, 'subkind', i.subkind, 'type', i.type, 'status', p.status,
      'stage', core.stage_of(i.type, p.status), 'due', p.day, 'summary', p.body, 'props', i.props, 'version', p.version,
      'aliases', (select coalesce(jsonb_agg(a.alias order by a.alias), '[]') from core.aliases a
                   where a.item_id = p.id and core.norm_name(a.alias) <> core.norm_name(p.title)),
      'parent', (select jsonb_build_object('id', q.id, 'name', q.title, 'subkind', q.subkind)
                   from core.links l join core.items q on q.id = l.to_id where l.from_id = p.id and l.kind = 'parent'),
      'children', (select coalesce(jsonb_agg(jsonb_build_object('id', q.id, 'name', q.title, 'subkind', qi.subkind, 'status', q.status,
                                                                'stage', core.stage_of(qi.type, q.status)) order by q.title, q.id), '[]')
                     from core.links l join s q on q.id = l.from_id join core.items qi on qi.id = q.id
                    where l.to_id = p.id and l.kind = 'parent')),
    'notes', (select coalesce(jsonb_agg(to_jsonb(n) order by n.occurred_at desc, n.id desc), '[]') from s n
               where n.kind = 'note' and n.status = 'active' and n.project_id = p.id and not '작업일지' = any (n.tags)),
    'journal', (select coalesce(jsonb_agg(to_jsonb(n) order by n.occurred_at desc, n.id desc), '[]') from (
                  select * from s n where n.kind = 'note' and n.status = 'active' and n.project_id = p.id and '작업일지' = any (n.tags)
                   order by n.occurred_at desc, n.id desc limit 10) n),
    'links', core.links_of(p.id))
    || (select jsonb_object_agg(st, '[]'::jsonb) from unnest(core.statuses('task', null)) st)
    || coalesce((select jsonb_object_agg(g.status, g.items) from (
                   select t.status, jsonb_agg(to_jsonb(t) order by t.day nulls last, t.id) as items
                     from s t where t.kind = 'task' and t.project_id = p.id group by t.status) g), '{}')
    into v
    from s p join core.items i on i.id = p.id
   where p.id = p_id and p.kind = 'project';
  if v is null then raise exception 'kb_reject:not_found'; end if;
  return v;
end $$;
