CREATE OR REPLACE FUNCTION core.tag_list()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select jsonb_build_object(
    'tags', (select coalesce(jsonb_agg(jsonb_build_object('tag', c.tag, 'n', c.n, 'notes', c.notes, 'tasks', c.tasks, 'events', c.events,
                                                          'protected', c.tag = any (core.protected_tags())) order by c.n desc, c.tag), '[]')
               from (select t as tag, count(*) as n, count(*) filter (where i.kind = 'note') as notes,
                            count(*) filter (where i.kind = 'task') as tasks, count(*) filter (where i.kind = 'event') as events
                       from core.items i, unnest(i.tags) t group by t) c),
    'aliases', (select coalesce(jsonb_agg(jsonb_build_object('alias', a.alias, 'tag', a.tag) order by a.alias), '[]') from core.tag_aliases a),
    'ops', (select coalesce(jsonb_agg(to_jsonb(o) order by o.id desc), '[]')
              from (select t.id, t.op, t.tags, t.target, t.actor, t.created_at, t.undone_at,
                           (select count(*) from core.tag_op_items x where x.op_id = t.id) as n
                      from core.tag_ops t order by t.id desc limit 20) o))
$function$;
