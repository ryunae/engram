CREATE OR REPLACE FUNCTION manuscript.shelf_frame()
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$ select '자료집'::text $function$;
