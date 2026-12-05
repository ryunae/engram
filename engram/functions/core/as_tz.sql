CREATE OR REPLACE FUNCTION core.as_tz(p text)
 RETURNS text
 LANGUAGE sql
 STABLE
AS $function$
  select n.name from pg_timezone_names n
   where p ~ '^[A-Za-z_]+(/[A-Za-z0-9_+-]+){1,2}$' and n.name = p
$function$;
