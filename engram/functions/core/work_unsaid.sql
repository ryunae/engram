CREATE OR REPLACE FUNCTION core.work_unsaid(p_actor text, p_session text)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(jsonb_agg(jsonb_build_object('id', s.id, 'title', s.title) order by s.id), '[]')
    from core.claims c join core.state_at('infinity') s on s.id = c.item_id
   where c.actor = p_actor and c.session = p_session
     and not exists (select 1 from core.links l
                       join core.state_at('infinity') n on n.id = case when l.from_id = s.id then l.to_id else l.from_id end
                      where s.id in (l.from_id, l.to_id) and n.kind = 'note' and n.status = 'active'
                        and '작업일지' = any (n.tags) and n.received_at > c.claimed_at)
$function$;
