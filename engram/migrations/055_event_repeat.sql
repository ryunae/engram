-- 055: 반복 일정. 일정(kind = 'event')에 반복 규칙 repeat(jsonb, 선택)를 둔다.
-- 날짜·시각·끝 날짜처럼 변경 기록(core.item_events)의 열쇠로만 남고 core.state_at 이 읽는다. 표(core.items)에는 칸을 더하지 않는다.
-- 일정 줄을 미리 만들지 않는다. 규칙만 두고 하루 기록(core.day_view)과 기간(core.period_view)이 읽을 때 그 기간의 회차만 펼친다.
-- 값이 없으면 한 번짜리 일정이고 줄의 모양은 예전과 같다. 있던 일정은 건드리지 않는다.
--
-- repeat = {"every": "day"|"week"|"month"|"year",   주기
--           "interval": 2~99,                         몇 주기마다(1 이면 적지 않는다)
--           "days": [1~7],                            매주일 때만. 요일(1 = 월 … 7 = 일, 루틴의 days 와 같다). 없으면 시작 날짜의 요일
--           "until": "YYYY-MM-DD" 또는 "count": 1~999, 끝(둘 중 하나, 없으면 끝없이). until 은 그날까지, count 는 뺀 날도 센 회차 수
--           "skip": ["YYYY-MM-DD", …]}                「이 날만」 뺀 회차의 시작 날짜(많아야 400개)
-- 매달·매년은 시작 날짜와 같은 날에만 온다. 그 달에 그 날이 없으면(31일, 2월 29일) 그 달은 건너뛴다(iCalendar RRULE 과 같다).
-- 한 회차만 고치기는 그 날을 skip 에 넣고 한 번짜리 일정을 따로 만드는 것이다(화면이 한다). 일정 전체 삭제는 예전처럼 status = cancelled 다.
-- 여러 날 일정(054)도 반복할 수 있다. 회차마다 같은 길이로 걸친다.
-- 읽기: 반복 일정의 줄에는 {"day"(그 회차의 시작 날짜), "first"(일정에 적힌 첫 날짜), "repeat"(규칙)}을 더한다.
-- 회차가 여러 날이면 end_day·on·nth·of 도 그 회차 기준이다. 같은 id 가 회차마다 한 줄씩 나온다.
-- 검사는 repeat 값의 모양만 본다. until 이 시작 날짜보다 앞서면 회차가 없는 일정이 된다(화면과 CLI 가 미리 막는다).

-- 규칙을 검사하고 정해진 모양으로 돌려준다. 어긋나면 null 이라 core.normalize 가 invalid_change 로 거절한다.
create function core.as_repeat(v jsonb) returns jsonb
language plpgsql immutable as $$
declare
  num constant text := '^[1-9][0-9]{0,2}$';
  x jsonb; n integer; days jsonb; skip jsonb; out jsonb;
begin
  if jsonb_typeof(v) is distinct from 'object' then return null; end if;
  if exists (select 1 from jsonb_object_keys(v) k where k not in ('every', 'interval', 'days', 'until', 'count', 'skip'))
     or jsonb_typeof(v -> 'every') is distinct from 'string'
     or v ->> 'every' not in ('day', 'week', 'month', 'year')
     or (v ? 'until' and v ? 'count') then
    return null;
  end if;
  out := jsonb_build_object('every', v -> 'every');
  if v ? 'interval' then
    x := v -> 'interval';
    if jsonb_typeof(x) <> 'number' or x #>> '{}' !~ num then return null; end if;
    if (x #>> '{}')::integer > 99 then return null; end if;
    if (x #>> '{}')::integer > 1 then out := out || jsonb_build_object('interval', (x #>> '{}')::integer); end if;
  end if;
  if v ? 'days' then
    x := v -> 'days';
    if jsonb_typeof(x) <> 'array' or (v ->> 'every' <> 'week' and x <> '[]') then return null; end if;
    if exists (select 1 from jsonb_array_elements(x) d where jsonb_typeof(d) <> 'number' or d #>> '{}' !~ '^[1-7]$') then
      return null;
    end if;
    select jsonb_agg(d order by d) into days from (select distinct (d #>> '{}')::integer as d from jsonb_array_elements(x) d) t;
    if days is not null then out := out || jsonb_build_object('days', days); end if;
  end if;
  if v ? 'until' then
    x := v -> 'until';
    if jsonb_typeof(x) <> 'string' or core.as_date(x #>> '{}') is null then return null; end if;
    out := out || jsonb_build_object('until', core.as_date(x #>> '{}'));
  end if;
  if v ? 'count' then
    x := v -> 'count';
    if jsonb_typeof(x) <> 'number' or x #>> '{}' !~ num then return null; end if;
    out := out || jsonb_build_object('count', (x #>> '{}')::integer);
  end if;
  if v ? 'skip' then
    x := v -> 'skip';
    if jsonb_typeof(x) <> 'array' then return null; end if;
    if jsonb_array_length(x) > 400
       or exists (select 1 from jsonb_array_elements(x) d where jsonb_typeof(d) <> 'string' or core.as_date(d #>> '{}') is null) then
      return null;
    end if;
    select jsonb_agg(d order by d) into skip from (select distinct core.as_date(d #>> '{}') as d from jsonb_array_elements(x) d) t;
    if skip is not null then out := out || jsonb_build_object('skip', skip); end if;
  end if;
  return out;
end $$;

-- p_from~p_to 에 시작하는 회차의 시작 날짜. 규칙이 없으면 p_day 하나다(그 기간 안일 때).
-- 회차 수(count)는 첫 날짜부터 세고, 뺀 날(skip)도 한 회차로 센다. 그래서 첫 날짜부터 p_to 까지 훑는다.
create function core.event_starts(p_day date, p_repeat jsonb, p_from date, p_to date) returns setof date
language sql immutable as $$
  with r as (
    select p_repeat ->> 'every' as every, coalesce((p_repeat ->> 'interval')::integer, 1) as n,
           (p_repeat ->> 'count')::integer as cnt, coalesce(p_repeat -> 'days', '[]') as days,
           least(p_to, coalesce((p_repeat ->> 'until')::date, p_to)) as hi,
           extract(isodow from p_day)::integer as dow),
  c as (
    select p_day as d where p_repeat is null
    union all
    select p_day + k * r.n from r, generate_series(0, (r.hi - p_day) / r.n) k where r.every = 'day'
    union all
    select p_day + k from r, generate_series(0, r.hi - p_day) k
     where r.every = 'week' and ((k + r.dow - 1) / 7) % r.n = 0
       and case when r.days = '[]' then k % 7 = 0 else r.days @> to_jsonb((k + r.dow - 1) % 7 + 1) end
    union all
    select m.d from r, generate_series(0, (r.hi - p_day) / 28 / r.n + 1) k,
           lateral (select (p_day + make_interval(months => k * r.n))::date as d) m
     where r.every = 'month' and extract(day from m.d) = extract(day from p_day)
    union all
    select y.d from r, generate_series(0, (r.hi - p_day) / 365 / r.n + 1) k,
           lateral (select (p_day + make_interval(years => k * r.n))::date as d) y
     where r.every = 'year' and extract(day from y.d) = extract(day from p_day)),
  o as (select c.d, row_number() over (order by c.d) as i from c)
  select o.d from o, r
   where o.d between p_from and r.hi and (r.cnt is null or o.i <= r.cnt)
     and not coalesce(p_repeat -> 'skip', '[]') @> to_jsonb(o.d)
   order by o.d
$$;

-- 줄에 더하는 회차 표시. 한 번짜리는 054 의 core.event_on 그대로다(하루짜리면 빈 객체).
create function core.event_occ(p_day date, p_end date, p_repeat jsonb, p_start date, p_on date) returns jsonb
language sql immutable as $$
  select case when p_repeat is null then core.event_on(p_day, p_end, p_on)
    else jsonb_build_object('day', p_start, 'first', p_day, 'repeat', p_repeat)
         || case when p_end > p_day then core.event_on(p_start, p_start + (p_end - p_day), p_on) else '{}' end end
$$;

-- 054 의 core.normalize 에 repeat 한 줄을 더한다.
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

-- 칸을 끝에 더한다. 반환 모양이 바뀌어 다시 만든다(054 와 같다).
drop function core.state_at(timestamptz);

create function core.state_at(p_cut timestamptz)
returns table (id bigint, kind text, document_id bigint, title text, body text, project text, tags text[],
               version integer, created_by text, received_at timestamptz, occurred_at timestamptz,
               status text, day date, starts_at time, ends_at time, project_id bigint, assignee text, end_day date, repeat jsonb)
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
        order by e.occurred_at desc, e.version desc limit 1) end
  from core.items i left join core.items p on p.id = i.project_id and p.kind = 'project'
  where i.occurred_at < p_cut
$$;

create index item_events_repeat on core.item_events (item_id, occurred_at desc, version desc) where changes_slim ? 'repeat';

-- 054 의 core.day_view 에서 일정만 회차로 펼친다.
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
      'events', (select coalesce(jsonb_agg(to_jsonb(ev) || core.event_occ(ev.day, ev.end_day, ev.repeat, o.d, p_day)
                                           order by o.d < p_day desc, ev.starts_at nulls first, ev.id), '[]')
                   from ev
                   cross join lateral (select greatest(coalesce(ev.end_day, ev.day) - ev.day, 0) as span) w
                   cross join lateral core.event_starts(ev.day, ev.repeat, p_day - w.span, p_day) o(d)
                  where ev.kind = 'event' and ev.status = 'active' and ev.day <= p_day
                    and (ev.repeat is not null or coalesce(ev.end_day, ev.day) >= p_day)),
      'changes', (select coalesce(jsonb_agg(core.change_row(t.ord, t.id, t.version)
                                            order by t.received_at desc, t.ord desc, t.id desc, t.version desc), '[]')
                    from top t),
      'changes_total', (select count(*) from ch),
      'undated', (select count(*) from s where s.kind = 'task' and s.status in ('todo', 'blocked') and s.day is null))
  );
end $$;

-- 054 의 core.period_view 에서 일정만 회차로 펼친다.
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
      select a.id, a.kind, a.title, a.tags, a.status, a.day, a.starts_at, a.ends_at, a.occurred_at, a.project_id, a.end_day, a.repeat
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

-- 반복 규칙도 값마다 가장 늦은 줄을 남긴다. 빠지면 기록 지우기가 규칙을 지운다.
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
                    cross join unnest(array['status', 'day', 'starts_at', 'ends_at', 'assignee', 'end_day', 'repeat']) as k(key)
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
