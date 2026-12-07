CREATE OR REPLACE FUNCTION core.who_kinds()
 RETURNS text[]
 LANGUAGE sql
 IMMUTABLE
AS $function$ select array['person', 'place'] $function$;
