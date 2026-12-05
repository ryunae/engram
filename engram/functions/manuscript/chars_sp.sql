CREATE OR REPLACE FUNCTION manuscript.chars_sp(p text)
 RETURNS integer
 LANGUAGE sql
 IMMUTABLE
AS $function$ select length(regexp_replace(p, '[\n\r]', '', 'g')) $function$;
