CREATE OR REPLACE FUNCTION core.who_type(p_subkind text)
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$ select case p_subkind when 'person' then '사람' when 'place' then '장소' end $function$;
