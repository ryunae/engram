-- 056: 일정별 시간대. 일정(kind = 'event')에 시간대 tz(IANA 이름, 선택)를 둔다.
-- 일정의 날짜·시각은 예전처럼 시간대 없는 벽시계 값이다. tz 는 그 벽시계가 어느 곳의 것인지만 알려 준다.
-- 값이 없으면 집 시간대(core.tz(), Asia/Seoul)다. 집 시간대를 적어 보내면 값 없음으로 고쳐 둔다. 있던 일정은 건드리지 않는다.
-- end_day·repeat 처럼 변경 기록(core.item_events)의 열쇠로만 남고 core.state_at 이 읽는다. 표(core.items)에는 칸을 더하지 않는다.
-- 「오늘」과 하루의 경계(core.tz())는 그대로다. 반복 회차와 종일 일정은 날짜만 쓰므로 시간대와 상관없다.
-- 읽기: tz 가 있는 일정 줄에만 {"tz"} 를 더한다. core.period_view 는 끝 날짜(until)가 있는 반복 일정에
-- {"until_utc"}(그 시간대로 그날 23:59:59 의 UTC, 일정 구독의 RRULE UNTIL 이 쓴다)도 더한다. tz 가 없는 줄의 모양은 예전과 같다.

-- 이 Postgres 가 아는 지역 이름(Area/City)만 받는다. 아니면 null 이라 core.normalize 가 invalid_change 로 거절한다.
create function core.as_tz(p text) returns text
language sql stable as $$
  select n.name from pg_timezone_names n
   where p ~ '^[A-Za-z_]+(/[A-Za-z0-9_+-]+){1,2}$' and n.name = p
$$;

-- core.period_view 의 일정 줄에 더하는 시간대 표시. 시간대가 없으면 빈 객체다.
create function core.event_tz(p_tz text, p_repeat jsonb) returns jsonb
language sql stable as $$
  select case when p_tz is null then '{}'::jsonb
    else jsonb_build_object('tz', p_tz)
         || case when p_repeat ? 'until' then jsonb_build_object('until_utc',
              to_char((((p_repeat ->> 'until')::date + 1)::timestamp at time zone p_tz) at time zone 'UTC' - interval '1 second',
                      'YYYYMMDD"T"HH24MISS"Z"'))
            else '{}' end end
$$;

-- 055 의 core.normalize 에 tz 한 줄을 더한다.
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
      when k = 'repeat' and p_kind = 'event' then
        case when v = 'null' then v else core.as_repeat(v) end
      when k = 'tz' and p_kind = 'event' then
        case when v = 'null' or s = core.tz() then 'null' else to_jsonb(core.as_tz(s)) end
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

-- 칸을 끝에 더한다. 반환 모양이 바뀌어 다시 만든다(055 와 같다).
drop function core.state_at(timestamptz);

create function core.state_at(p_cut timestamptz)
returns table (id bigint, kind text, document_id bigint, title text, body text, project text, tags text[],
               version integer, created_by text, received_at timestamptz, occurred_at timestamptz,
               status text, day date, starts_at time, ends_at time, project_id bigint, assignee text, end_day date, repeat jsonb, tz text)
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
        order by e.occurred_at desc, e.version desc limit 1) end,
    case when i.kind = 'event' then
      (select nullif(e.changes_slim -> 'repeat', 'null') from core.item_events e
        where e.item_id = i.id and e.changes_slim ? 'repeat' and e.occurred_at < p_cut
        order by e.occurred_at desc, e.version desc limit 1) end,
    case when i.kind = 'event' then
      (select e.changes_slim ->> 'tz' from core.item_events e
        where e.item_id = i.id and e.changes_slim ? 'tz' and e.occurred_at < p_cut
        order by e.occurred_at desc, e.version desc limit 1) end
  from core.items i left join core.items p on p.id = i.project_id and p.kind = 'project'
  where i.occurred_at < p_cut
$$;

create index item_events_tz on core.item_events (item_id, occurred_at desc, version desc) where changes_slim ? 'tz';

-- 055 의 core.period_view 에서 일정 줄에 시간대를 더한다. core.day_view 는 to_jsonb 로 읽어 그대로 둔다.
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
      select a.id, a.kind, a.title, a.tags, a.status, a.day, a.starts_at, a.ends_at, a.occurred_at, a.project_id, a.end_day, a.repeat, a.tz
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
                                             || core.event_occ(x.day, x.end_day, x.repeat, o.d, o.d + g.k)
                                             || core.event_tz(x.tz, x.repeat)
                                           order by o.d + g.k, g.k > 0 desc, x.starts_at nulls first, x.id), '[]')
                   from s x
                   cross join lateral (select greatest(coalesce(x.end_day, x.day) - x.day, 0) as span) w
                   cross join lateral core.event_starts(x.day, x.repeat, p_from - w.span, p_to) o(d)
                   cross join lateral generate_series(greatest(p_from - o.d, 0), least(o.d + w.span, p_to) - o.d) g(k)
                  where x.kind = 'event' and x.day <= p_to and (x.repeat is not null or coalesce(x.end_day, x.day) >= p_from)),
      'notes', (select coalesce(jsonb_agg(to_jsonb(x) - 'occurred_at' order by x.day, x.occurred_at, x.id), '[]')
                  from (select * from nt order by day, occurred_at, id limit n) x),
      'notes_total', (select count(*) from nt),
      'note_tags', (select coalesce(jsonb_agg(jsonb_build_object('tag', x.tag, 'n', x.c) order by x.c desc, x.tag), '[]')
                      from (select g.tag, count(*) as c from nt, unnest(nt.tags) g(tag) group by g.tag) x)));
end $$;

-- 시간대도 값마다 가장 늦은 줄을 남긴다. 빠지면 기록 지우기가 시간대를 지운다.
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
                    cross join unnest(array['status', 'day', 'starts_at', 'ends_at', 'assignee', 'end_day', 'repeat', 'tz']) as k(key)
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
