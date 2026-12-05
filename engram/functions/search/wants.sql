CREATE OR REPLACE FUNCTION search.wants(p_term text)
 RETURNS text[]
 LANGUAGE sql
 IMMUTABLE
AS $function$
  with t as (select lower(normalize(p_term, NFC)) as term)
  select coalesce(array_agg(want order by k), '{}')
    from (select want, min(k) as k
            from (select term as want, array[0, 0, 0] as k from t
                  union all
                  select w, array[1, -length(w), n::integer]
                    from t, regexp_split_to_table(t.term, '[' || search.spaces() || ']+') with ordinality s(w, n)
                   where w <> '') a
           group by want) b
$function$;
