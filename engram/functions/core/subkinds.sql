CREATE OR REPLACE FUNCTION core.subkinds()
 RETURNS text[]
 LANGUAGE sql
 IMMUTABLE
AS $function$ select array['project', 'area', 'client', 'repo', 'person', 'place', 'drawer'] $function$;
