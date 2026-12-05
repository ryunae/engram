CREATE OR REPLACE FUNCTION core.stage_of(p_type text, p_status text)
 RETURNS text
 LANGUAGE sql
 STABLE
AS $function$ select stage from core.type_statuses(p_type) where value = p_status $function$;
