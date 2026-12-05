CREATE OR REPLACE FUNCTION core.work_tasks(p_ids bigint[])
 RETURNS TABLE(id bigint, title text, status text, stage text, version integer, day date, project_id bigint, project text, assignee text, session text, until timestamp with time zone, live boolean, props jsonb, deps bigint[], waiting bigint[], last_note text)
 LANGUAGE sql
 STABLE
AS $function$
  -- 잡기 줄이 남아 있으면 봇이 아직 고치는 중이다. 기한이 지나도 검토가 아니라 만료로 보인다.
  select s.id, s.title, s.status,
         core.work_stage(s.status, case when c.item_id is null then i.props ->> 'pr' end, s.assignee, x.live, cardinality(w.ids) > 0),
         s.version, s.day, s.project_id, s.project, s.assignee, c.session, c.until, x.live, i.props, d.ids, w.ids,
         (select n.title from core.links l
            join core.state_at('infinity') n on n.id = case when l.from_id = s.id then l.to_id else l.from_id end
           where s.id in (l.from_id, l.to_id) and n.kind = 'note' and n.status = 'active' and '작업일지' = any (n.tags)
           order by n.occurred_at desc, n.id desc limit 1)
    from core.state_at('infinity') s
    join core.items i on i.id = s.id
    left join core.claims c on c.item_id = s.id
    cross join lateral (select coalesce(c.until > now(), false) as live) x
    cross join lateral (select array(select l.to_id from core.links l where l.from_id = s.id and l.kind = 'depends_on' order by l.to_id) as ids) d
    cross join lateral (select array(select p.id from core.state_at('infinity') p
                                      where p.id = any (d.ids) and p.status not in ('done', 'cancelled') order by p.id) as ids) w
   where s.id = any (p_ids)
$function$;
