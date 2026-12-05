CREATE OR REPLACE FUNCTION core.stages()
 RETURNS text[]
 LANGUAGE sql
 IMMUTABLE
AS $function$ select array['계획중', '진행중', '완료', '보류', '보관'] $function$;
