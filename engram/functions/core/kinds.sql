CREATE OR REPLACE FUNCTION core.kinds()
 RETURNS text[]
 LANGUAGE sql
 IMMUTABLE
AS $function$ select array['task', 'event', 'note', 'project', 'log'] $function$;
