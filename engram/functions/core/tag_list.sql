CREATE OR REPLACE FUNCTION core.tag_list()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  with used as materialized (select i.id, i.kind, t as tag from core.items i, unnest(i.tags) t),
       c as (select u.tag, count(*) as n, count(*) filter (where u.kind = 'note') as notes,
                    count(*) filter (where u.kind = 'task') as tasks, count(*) filter (where u.kind = 'event') as events
               from used u group by u.tag)
  select jsonb_build_object(
    'tags', (select coalesce(jsonb_agg(jsonb_build_object('tag', c.tag, 'n', c.n, 'notes', c.notes, 'tasks', c.tasks, 'events', c.events,
                                                          'protected', c.tag = any (core.protected_tags())) order by c.n desc, c.tag), '[]')
               from c),
    -- 같은 항목에 자주 같이 붙는 태그 쌍: 3번 이상 같이 붙고, 그 수가 둘 중 많이 쓴 쪽의 80% 이상. 보호 태그는 뺀다
    'pairs', (select coalesce(jsonb_agg(jsonb_build_object('a', p.a, 'b', p.b, 'n', p.n) order by p.n desc, p.a, p.b), '[]')
                from (select x.tag as a, y.tag as b, count(distinct x.id) as n
                        from used x join used y on y.id = x.id and x.tag < y.tag
                       where not x.tag = any (core.protected_tags()) and not y.tag = any (core.protected_tags())
                       group by x.tag, y.tag) p
                join c ca on ca.tag = p.a join c cb on cb.tag = p.b
               where p.n >= 3 and p.n * 5 >= 4 * greatest(ca.n, cb.n)),
    'aliases', (select coalesce(jsonb_agg(jsonb_build_object('alias', a.alias, 'tag', a.tag) order by a.alias), '[]') from core.tag_aliases a),
    'ops', (select coalesce(jsonb_agg(to_jsonb(o) order by o.id desc), '[]')
              from (select t.id, t.op, t.tags, t.target, t.actor, t.created_at, t.undone_at,
                           (select count(*) from core.tag_op_items x where x.op_id = t.id) as n
                      from core.tag_ops t order by t.id desc limit 20) o))
$function$;
