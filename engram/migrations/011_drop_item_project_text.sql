-- 옛 글자 프로젝트를 이름·별칭이 정확히 맞는 프로젝트 행에 잇고 글자 칸을 지운다.
-- 버전은 올리지 않는다(봇이 "2번 끝"에 쓸 버전을 들고 있을 수 있다). 칸 옮기기라 바뀐 기록도 남기지 않는다.
update core.items i set project_id = (core.resolve_project(i.project) ->> 'id')::bigint
 where i.project is not null and i.project_id is null and core.resolve_project(i.project) ? 'id';

do $$
declare n integer; names text;
begin
  select count(distinct project), string_agg(distinct format('%L', project), ', ' order by format('%L', project))
    into n, names
    from core.items where project is not null and project_id is null;
  if n > 0 then
    raise exception '프로젝트 행에 잇지 못한 이름 %개(별칭을 더하거나 그 항목의 프로젝트를 비우고 다시 돌린다): %', n, names;
  end if;
end $$;

alter table core.items drop column project;

create or replace function core.state_at(p_cut timestamptz)
returns table (id bigint, kind text, document_id bigint, title text, body text, project text, tags text[],
               version integer, created_by text, received_at timestamptz, occurred_at timestamptz,
               status text, day date, starts_at time, ends_at time, project_id bigint)
language sql stable as $$
  select i.id, i.kind, i.document_id, i.title, i.body, p.title, i.tags, i.version, i.created_by,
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
  end if;

  v_item := core.item(p_id);
  return jsonb_build_object('item', v_item, 'replayed', v_replayed, 'noop', v_noop,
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
    with s as materialized (select * from core.state_at(hi)),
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
                                         'version', e.version, 'document_id', e.document_id,
                                         -- project_id 는 그 행의 지금 이름으로 바꿔 낸다. 봇과 화면이 같은 cli.change_line 으로 그린다.
                                         'changes', case when e.changes ? 'project_id' then (e.changes - 'project_id')
                                           || jsonb_build_object('project', (select p.title from core.items p
                                                                              where p.id = (e.changes ->> 'project_id')::bigint))
                                           else e.changes end)
                    end order by t.received_at desc, t.ord desc, t.id desc, t.version desc), '[]')
                    from top t
                    left join core.documents d on t.ord = 0 and d.id = t.id
                    left join core.item_events e on t.ord = 1 and e.item_id = t.id and e.version = t.version
                    left join core.items i on i.id = e.item_id),
      'changes_total', (select count(*) from ch),
      'undated', (select count(*) from s where s.kind = 'task' and s.status in ('todo', 'blocked') and s.day is null))
  );
end $$;

-- day_view 와 같은 규칙으로 날짜를 모은다: 프로젝트 행의 기록과 그 기록이 가리키는 원문은 세지 않는다.
-- 시드로 들어온 프로젝트 행은 노트의 created 날짜로 거슬러 올라간 시각을 가져, 세면 빈 날이 지난 날에 뜬다.
create or replace function core.days() returns jsonb
language sql stable as $$
  select coalesce(jsonb_agg(d order by d desc), '[]') from (
    select distinct (t at time zone core.tz())::date as d from (
      select occurred_at as t from core.documents x where not exists (select 1 from core.item_events e join core.items i on i.id = e.item_id
                                                                      where e.document_id = x.id and i.kind = 'project')
      union all select received_at from core.documents x where not exists (select 1 from core.item_events e join core.items i on i.id = e.item_id
                                                                           where e.document_id = x.id and i.kind = 'project')
      union all select e.occurred_at from core.item_events e join core.items i on i.id = e.item_id where i.kind <> 'project'
      union all select e.received_at from core.item_events e join core.items i on i.id = e.item_id where i.kind <> 'project') x) y
$$;
