CREATE OR REPLACE FUNCTION manuscript.kids(p_parent bigint)
 RETURNS TABLE(id bigint, link bigint, n numeric, pos bigint)
 LANGUAGE sql
 STABLE
AS $function$
  select l.from_id, l.id, manuscript.n_of(l.props), row_number() over (order by manuscript.n_of(l.props) nulls last, l.id)
    from core.links l where l.to_id = p_parent and l.kind = 'in'
$function$;
