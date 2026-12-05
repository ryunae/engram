CREATE OR REPLACE FUNCTION manuscript.tree(p_root bigint)
 RETURNS TABLE(id bigint, parent bigint, depth integer, path numeric[], counted boolean)
 LANGUAGE sql
 STABLE
AS $function$
  with recursive t (id, parent, depth, path, counted) as (
    select i.id, null::bigint, 0, '{}'::numeric[], manuscript.counted(i.id) from core.items i where i.id = p_root
    union all
    select l.from_id, t.id, t.depth + 1, t.path || coalesce(manuscript.n_of(l.props), 'infinity') || l.id::numeric,
           t.counted and manuscript.counted(l.from_id)
      from t join core.links l on l.to_id = t.id and l.kind = 'in')
  select * from t
$function$;
