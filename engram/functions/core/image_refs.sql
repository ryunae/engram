CREATE OR REPLACE FUNCTION core.image_refs()
 RETURNS SETOF bigint
 LANGUAGE sql
 STABLE
AS $function$
  select distinct m[1]::bigint
    from core.items i cross join lateral regexp_matches(i.body, '/img/([0-9]{1,18})(?![0-9])', 'g') m
$function$;
