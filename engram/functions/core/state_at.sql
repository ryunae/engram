CREATE OR REPLACE FUNCTION core.state_at(p_cut timestamp with time zone)
 RETURNS TABLE(id bigint, kind text, document_id bigint, title text, body text, project text, tags text[], version integer, created_by text, received_at timestamp with time zone, occurred_at timestamp with time zone, status text, day date, starts_at time without time zone, ends_at time without time zone, project_id bigint, assignee text, end_day date, repeat jsonb, tz text)
 LANGUAGE sql
 STABLE
AS $function$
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
    case when i.kind in ('event', 'task') then
      (select nullif(e.changes_slim -> 'repeat', 'null') from core.item_events e
        where e.item_id = i.id and e.changes_slim ? 'repeat' and e.occurred_at < p_cut
        order by e.occurred_at desc, e.version desc limit 1) end,
    case when i.kind = 'event' then
      (select e.changes_slim ->> 'tz' from core.item_events e
        where e.item_id = i.id and e.changes_slim ? 'tz' and e.occurred_at < p_cut
        order by e.occurred_at desc, e.version desc limit 1) end
  from core.items i left join core.items p on p.id = i.project_id and p.kind = 'project'
  where i.occurred_at < p_cut
$function$;
