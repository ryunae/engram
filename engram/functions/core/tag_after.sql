CREATE OR REPLACE FUNCTION core.tag_after(p_op text, p_tags text[], p_target text, p_before text[])
 RETURNS text[]
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select coalesce(array_agg(y.t order by y.n), '{}')
    from (select x.t, min(x.n) as n
            from (select case when p_op in ('rename', 'merge') and u.t = any (p_tags) then p_target else u.t end as t, u.n
                    from unnest(p_before) with ordinality u(t, n)
                   where not (p_op = 'delete' and u.t = any (p_tags))
                  union all
                  select p_target, 1000000 where p_op = 'add') x
           group by x.t) y
$function$;
