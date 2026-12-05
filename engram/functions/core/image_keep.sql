CREATE OR REPLACE FUNCTION core.image_keep()
 RETURNS interval
 LANGUAGE sql
 IMMUTABLE
AS $function$ select interval '7 days' $function$;
