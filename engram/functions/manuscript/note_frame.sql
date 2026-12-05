CREATE OR REPLACE FUNCTION manuscript.note_frame()
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$ select '원고 글'::text $function$;
