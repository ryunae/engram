CREATE OR REPLACE FUNCTION manuscript.chars(p text)
 RETURNS integer
 LANGUAGE sql
 IMMUTABLE
AS $function$ select length(regexp_replace(p, '\s', '', 'g')) $function$;
