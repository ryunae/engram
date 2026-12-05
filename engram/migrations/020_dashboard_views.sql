-- 결과 {"from", "to", "today", "tasks": [{"id", "title", "status", "day", "done_at", "moves", "left": [{"from", "to"}]}],
--       "undated": [{"id", "title", "status"}], "undated_total", "events": [{"id", "title", "day", "starts_at", "ends_at"}],
--       "notes": [{"id", "title", "tags", "day"}], "notes_total", "note_tags": [{"tag", "n"}]}
create function core.period_view(p_from date, p_to date, p_limit integer) returns jsonb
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
      select e.item_id, e.occurred_at, e.version, (e.changes ->> 'day')::date as day,
             lag((e.changes ->> 'day')::date) over (partition by e.item_id order by e.occurred_at, e.version) as was
        from core.item_events e
       where e.changes ? 'day' and e.item_id in (select id from t)),
    moved as (
      select item_id, count(*) as moves,
             coalesce(jsonb_agg(jsonb_build_object('from', was, 'to', day) order by occurred_at, version)
                        filter (where was between p_from and p_to), '[]') as lefts
        from days where day > was group by item_id),
    done as (
      select t.id, d.occurred_at as done_at
        from t
        left join lateral (select x.occurred_at, x.version from core.item_events x
                            where x.item_id = t.id and x.changes ? 'status' and x.changes ->> 'status' <> 'done'
                            order by x.occurred_at desc, x.version desc limit 1) nd on true
        cross join lateral (select e.occurred_at from core.item_events e
                             where e.item_id = t.id and e.changes ? 'status' and e.changes ->> 'status' = 'done'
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

-- 결과 [{"id", "kind", "title", "body", "tags", "status", "day", "starts_at"}], 맞는 정도 순서
create function core.item_search(p_q text, p_limit integer) returns jsonb
language plpgsql as $$
declare
  cleaned text := nullif(btrim(regexp_replace(coalesce(p_q, ''), '[?"]', '', 'g')), '');
  n integer := least(greatest(coalesce(p_limit, 50), 1), 200);
  found jsonb;
begin
  perform set_config('TimeZone', core.tz(), true);
  if cleaned is null then
    return '[]';
  end if;
  execute $sql$
    select coalesce(jsonb_agg(to_jsonb(x) - 'score' order by x.score desc, x.id desc), '[]')
      from (select a.id, a.kind, a.title, a.body, a.tags, a.status, a.day, a.starts_at, h.score
              from (select i.id, pgroonga_score(i.tableoid, i.ctid) as score
                      from core.items i
                     where i.kind in ('task', 'event', 'note') and (i.title &@~ $1 or i.body &@~ $1)) h
              join core.state_at('infinity') a on a.id = h.id
             where a.status <> 'cancelled'
             order by h.score desc, a.id desc
             limit $2) x
  $sql$ into found using pgroonga_query_escape(cleaned), n;
  return found;
end $$;
