CREATE OR REPLACE FUNCTION core.day_view(p_day date, p_changes_limit integer DEFAULT 200)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  lo timestamptz := p_day::timestamp at time zone core.tz();
  hi timestamptz := (p_day + 1)::timestamp at time zone core.tz();
  -- 오늘이나 앞날이면 그날 끝의 상태가 지금 상태다(core.occurred 가 앞날 시각을 막는다)
  cur boolean := hi > now();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    -- 작업판 일(core.work_task)은 뺀다
    with wt as materialized (select i.id from core.items i where i.kind = 'task' and core.work_props(i.props)),
    -- 그날 끝낸 할 일은 그날 끝냄 기록이 있다(아래 done 의 끝낸 때가 그 기록이다). 그 밖의 끝낸 할 일은 줄로 셈하지 않는다
    fin as materialized (select e.item_id from core.item_events e
                          where e.changes_slim ? 'status' and e.changes_slim ->> 'status' = 'done'
                            and e.occurred_at >= lo and e.occurred_at < hi),
    -- 아래 칸에서 쓸 줄만 남긴다. 이 거름은 상태 셈 안에서 먼저 걸려, 버릴 줄은 상태(와 날짜)만 셈하고 나머지 칸은 셈하지 않는다.
    -- 오늘이나 앞날이면 일정도 같은 셈에서 꺼낸다. 지난날이면 일정은 지금 상태로 따로 셈한다
    -- 아래에 s 를 쓰는 칸을 더하거나 칸의 거름을 바꾸면 이 거름도 같이 넓힌다(빠진 줄은 오류 없이 칸에서 사라진다)
    s as materialized (select a.* from core.state_at(case when cur then 'infinity' else hi end) a
                        where (a.kind = 'task' and a.id not in (select id from wt)
                               and (a.status in ('todo', 'blocked') or (a.status = 'done' and a.id in (select item_id from fin))))
                           or (a.kind in ('note', 'log') and a.status = 'active' and a.day = p_day)
                           or (cur and a.kind = 'event' and a.status = 'active' and a.day <= p_day
                               and (a.repeat is not null or coalesce(a.end_day, a.day) >= p_day))),
    ev as (select * from s where cur and s.kind = 'event'
           union all
           select a.* from core.state_at('infinity') a
            where not cur and a.kind = 'event' and a.status = 'active' and a.day <= p_day
              and (a.repeat is not null or coalesce(a.end_day, a.day) >= p_day)),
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
      -- 작업일지(log)는 노트와 따로 준다. 그날 한 일(journal)에만 들어간다
      'logs', (select coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object('said_by', d.said_by) order by s.occurred_at, s.id), '[]')
                  from s join core.documents d on d.id = s.document_id
                 where s.kind = 'log' and s.status = 'active' and s.day = p_day and not core.day_hidden(s.id, s.tags)),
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
end $function$;
