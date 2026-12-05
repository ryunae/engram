CREATE OR REPLACE FUNCTION core.work_frame()
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$ select '작업'::text $function$;
