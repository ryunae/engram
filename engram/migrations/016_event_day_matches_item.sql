-- 일정의 그날 화면은 항목과 같은 시작·끝·버전이다. 할 일의 지난 날 상태는 그날 끝 전 기록을 그대로 쓴다.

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
      'events', (select coalesce(jsonb_agg(to_jsonb(ev) order by ev.starts_at nulls first, ev.id), '[]')
                   from ev where ev.kind = 'event' and ev.status = 'active' and ev.day = p_day),
      'changes', (select coalesce(jsonb_agg(
                    case when t.ord = 0 then
                      jsonb_build_object('type', 'document', 'received_at', d.received_at, 'occurred_at', d.occurred_at,
                                         'actor', d.actor, 'document_id', d.id, 'said_by', d.said_by, 'text', d.text)
                    else
                      jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                         'actor', e.actor, 'item_id', e.item_id, 'kind', i.kind, 'title', i.title,
                                         'version', e.version, 'document_id', e.document_id,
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
