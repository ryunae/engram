-- 표를 다시 쓰는 일은 행 UPDATE 가 아니라서 덧붙이기만 허용하는 트리거를 거치지 않는다.
alter table core.item_events add column changes_slim jsonb generated always as (changes - 'body') stored;

drop index core.item_events_status, core.item_events_day, core.item_events_starts_at, core.item_events_ends_at;
create index item_events_status on core.item_events (item_id, occurred_at desc, version desc) where changes_slim ? 'status';
create index item_events_day on core.item_events (item_id, occurred_at desc, version desc) where changes_slim ? 'day';
create index item_events_starts_at on core.item_events (item_id, occurred_at desc, version desc) where changes_slim ? 'starts_at';
create index item_events_ends_at on core.item_events (item_id, occurred_at desc, version desc) where changes_slim ? 'ends_at';

create or replace function core.state_at(p_cut timestamptz)
returns table (id bigint, kind text, document_id bigint, title text, body text, project text, tags text[],
               version integer, created_by text, received_at timestamptz, occurred_at timestamptz,
               status text, day date, starts_at time, ends_at time, project_id bigint, assignee text)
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
        order by e.occurred_at desc, e.version desc limit 1) end
  from core.items i left join core.items p on p.id = i.project_id and p.kind = 'project'
  where i.occurred_at < p_cut
$$;

create function core.change_row(p_ord integer, p_id bigint, p_version integer) returns jsonb
language sql stable as $$
  select case p_ord
    when 0 then (select jsonb_build_object('type', 'document', 'received_at', d.received_at, 'occurred_at', d.occurred_at,
                                           'actor', d.actor, 'document_id', d.id, 'said_by', d.said_by, 'text', left(d.text, 301))
                   from core.documents d where d.id = p_id)
    when 1 then (select jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                           'actor', e.actor, 'item_id', e.item_id, 'kind', i.kind, 'title', i.title,
                                           'version', e.version, 'document_id', e.document_id,
                                           'changes', (e.changes_slim - 'project_id')
                                             || jsonb_strip_nulls(jsonb_build_object('body', left(e.changes ->> 'body', 301)))
                                             || case when e.changes_slim ? 'project_id' then jsonb_build_object('project',
                                                  (select p.title from core.items p where p.id = (e.changes_slim ->> 'project_id')::bigint))
                                                else '{}' end)
                   from core.item_events e join core.items i on i.id = e.item_id
                  where e.item_id = p_id and e.version = p_version)
    when 2 then (select jsonb_build_object('type', 'purge', 'received_at', x.purged_at, 'occurred_at', x.purged_at,
                                           'actor', x.document_actor, 'said_by', x.document_said_by, 'purged_by', x.actor,
                                           'document_id', x.document_id, 'items', cardinality(x.item_ids), 'reason', x.reason,
                                           'purge_id', x.id)
                   from core.purges x where x.id = p_id)
  end
$$;

create or replace function core.note_list(p_tag text, p_q text, p_limit integer) returns jsonb
language plpgsql as $$
declare
  cleaned text := nullif(btrim(regexp_replace(coalesce(p_q, ''), '[?"]', '', 'g')), '');
  n integer := least(greatest(coalesce(p_limit, 50), 1), 200);
  hits jsonb;
begin
  perform set_config('TimeZone', core.tz(), true);
  if cleaned is not null then
    execute $sql$
      select coalesce(jsonb_object_agg(i.id, pgroonga_score(i.tableoid, i.ctid)), '{}')
        from core.items i
       where i.kind = 'note' and (i.title &@~ $1 or i.body &@~ $1)
    $sql$ into hits using pgroonga_query_escape(cleaned);
  end if;
  return (
    with active as materialized (
      select a.id, a.title, a.tags, a.day, a.occurred_at, a.created_by, a.project
        from core.state_at('infinity') a
       where a.kind = 'note' and a.status = 'active'),
    picked as (
      select a.*, (hits ->> a.id::text)::double precision as score
        from active a
       where (p_tag is null or p_tag = any (a.tags)) and (hits is null or hits ? a.id::text)),
    per_day as (
      select t.tag, a.day, count(*) as c from active a, unnest(a.tags) t(tag) group by t.tag, a.day),
    per_tag as (
      select tag, sum(c)::integer as n, max(day) as last_day, (array_agg(c order by day desc nulls last))[1] as last_day_n
        from per_day group by tag)
    select jsonb_build_object(
      'total', (select count(*) from picked),
      'tags', (select coalesce(jsonb_agg(to_jsonb(t) order by t.n desc, t.tag), '[]') from per_tag t),
      'items', (select coalesce(jsonb_agg(to_jsonb(x) - 'score' || jsonb_build_object('body', i.body)
                                          order by x.score desc nulls last, x.occurred_at desc, x.id desc), '[]')
                  from (select * from picked order by score desc nulls last, occurred_at desc, id desc limit n) x
                  join core.items i on i.id = x.id)));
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
            where e.received_at >= lo and e.received_at < hi and i.kind <> 'project'),
    top as (select * from ch order by received_at desc, ord desc, id desc, version desc limit p_changes_limit)
    select jsonb_build_object(
      'date', p_day,
      'done', (select coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object('done_at', d.occurred_at, 'done_by', d.actor)
                                         order by d.occurred_at, s.id), '[]')
                 from s
                 left join lateral (select n.occurred_at, n.version from core.item_events n
                                     where n.item_id = s.id and n.changes_slim ? 'status' and n.occurred_at < hi
                                       and n.changes_slim ->> 'status' <> 'done'
                                     order by n.occurred_at desc, n.version desc limit 1) nd on true
                 cross join lateral (select e.occurred_at, e.actor from core.item_events e
                                      where e.item_id = s.id and e.changes_slim ? 'status' and e.occurred_at < hi
                                        and e.changes_slim ->> 'status' = 'done'
                                        and (nd.occurred_at is null or (e.occurred_at, e.version) > (nd.occurred_at, nd.version))
                                      order by e.occurred_at, e.version limit 1) d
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

create or replace function core.item_changes(p_id bigint, p_limit integer) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    select coalesce(jsonb_agg(core.change_row(1, e.item_id, e.version)
                              order by e.received_at desc, e.item_id desc, e.version desc), '[]')
      from (select e.item_id, e.version, e.received_at from core.item_events e join core.items i on i.id = e.item_id
             where i.id = p_id or i.project_id = p_id
             order by e.received_at desc, e.item_id desc, e.version desc limit p_limit) e);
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
      select d.actor, d.received_at, 0 as ord, d.id, 0 as version from core.documents d
       where d.received_at >= lo and (p_actor is null or d.actor = p_actor)
      union all
      select e.actor, e.received_at, 1, e.item_id, e.version from core.item_events e
       where e.received_at >= lo and (p_actor is null or e.actor = p_actor)
      union all
      select x.document_actor, x.purged_at, 2, x.id, 0 from core.purges x
       where x.purged_at >= lo and (p_actor is null or x.document_actor = p_actor)),
    ranked as (
      select r.*, row_number() over (partition by r.actor order by r.received_at desc, r.ord desc, r.id desc, r.version desc) as n
        from r),
    shown as (
      select k.actor, jsonb_agg(core.change_row(k.ord, k.id, k.version) order by k.n) as rows
        from ranked k
       where k.n <= p_per_actor
       group by k.actor),
    g as (
      select r.actor, count(*) as total, count(*) filter (where r.received_at >= day0) as today, max(r.received_at) as last_at
        from r group by r.actor)
    select coalesce(jsonb_agg(jsonb_build_object('actor', g.actor, 'total', g.total, 'today', g.today, 'last_at', g.last_at,
                                                 'rows', s.rows) order by g.last_at desc, g.actor), '[]')
      from g join shown s on s.actor = g.actor);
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
      select a.id, a.kind, a.title, a.tags, a.status, a.day, a.starts_at, a.ends_at, a.occurred_at
        from core.state_at('infinity') a
       where a.kind in ('task', 'event', 'note') and a.status <> 'cancelled'),
    t as materialized (select * from s where kind = 'task'),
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
      select t.id, t.title, t.status, t.day, d.done_at, coalesce(m.moves, 0) as moves, coalesce(m.lefts, '[]') as lefts
        from t left join done d on d.id = t.id left join moved m on m.item_id = t.id
       where t.day between p_from and p_to
          or (d.done_at >= lo and d.done_at < hi)
          or jsonb_array_length(m.lefts) > 0
          or (v_today between p_from and p_to and t.status in ('todo', 'blocked') and t.day < p_from)),
    undated as (select id, title, status from t where status in ('todo', 'blocked') and day is null),
    nt as (select id, title, tags, day, occurred_at from s where kind = 'note' and day between p_from and p_to)
    select jsonb_build_object(
      'from', p_from, 'to', p_to, 'today', v_today,
      'tasks', (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title, 'status', x.status, 'day', x.day,
                                                             'done_at', x.done_at, 'moves', x.moves, 'left', x.lefts)
                                          order by x.day nulls last, x.id), '[]') from picked x),
      'undated', (select coalesce(jsonb_agg(to_jsonb(x) order by x.id), '[]') from (select * from undated order by id limit n) x),
      'undated_total', (select count(*) from undated),
      'events', (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title, 'day', x.day,
                                                              'starts_at', x.starts_at, 'ends_at', x.ends_at)
                                           order by x.day, x.starts_at nulls first, x.id), '[]')
                   from s x where x.kind = 'event' and x.day between p_from and p_to),
      'notes', (select coalesce(jsonb_agg(to_jsonb(x) - 'occurred_at' order by x.day, x.occurred_at, x.id), '[]')
                  from (select * from nt order by day, occurred_at, id limit n) x),
      'notes_total', (select count(*) from nt),
      'note_tags', (select coalesce(jsonb_agg(jsonb_build_object('tag', x.tag, 'n', x.c) order by x.c desc, x.tag), '[]')
                      from (select g.tag, count(*) as c from nt, unnest(nt.tags) g(tag) group by g.tag) x)));
end $$;
