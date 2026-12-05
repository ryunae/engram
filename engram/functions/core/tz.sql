CREATE OR REPLACE FUNCTION core.tz()
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$ select 'Asia/Seoul' $function$;
