-- 025: core.period_view 의 할 일 줄과 날짜 없는 할 일 줄에 project(프로젝트 이름, 없으면 null)를 더한다.
-- 대시보드 일간·주간의 할 일 줄이 어느 프로젝트의 일인지 보이게 한다. 읽기 함수만 다시 쓴다. 표, 트리거, 쓰기 함수는 그대로다.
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
      select a.id, a.kind, a.title, a.tags, a.status, a.day, a.starts_at, a.ends_at, a.occurred_at, a.project_id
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
      select t.id, t.title, t.status, t.day, t.project_id, d.done_at, coalesce(m.moves, 0) as moves, coalesce(m.lefts, '[]') as lefts
        from t left join done d on d.id = t.id left join moved m on m.item_id = t.id
       where t.day between p_from and p_to
          or (d.done_at >= lo and d.done_at < hi)
          or jsonb_array_length(m.lefts) > 0
          or (v_today between p_from and p_to and t.status in ('todo', 'blocked') and t.day < p_from)),
    undated as (select t.id, t.title, t.status, p.title as project from t left join core.items p on p.id = t.project_id
                 where t.status in ('todo', 'blocked') and t.day is null),
    nt as (select id, title, tags, day, occurred_at from s where kind = 'note' and day between p_from and p_to)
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
                                           order by x.day, x.starts_at nulls first, x.id), '[]')
                   from s x where x.kind = 'event' and x.day between p_from and p_to),
      'notes', (select coalesce(jsonb_agg(to_jsonb(x) - 'occurred_at' order by x.day, x.occurred_at, x.id), '[]')
                  from (select * from nt order by day, occurred_at, id limit n) x),
      'notes_total', (select count(*) from nt),
      'note_tags', (select coalesce(jsonb_agg(jsonb_build_object('tag', x.tag, 'n', x.c) order by x.c desc, x.tag), '[]')
                      from (select g.tag, count(*) as c from nt, unnest(nt.tags) g(tag) group by g.tag) x)));
end $$;
