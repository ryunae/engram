CREATE OR REPLACE FUNCTION core.today(p_changes_limit integer DEFAULT 200)
 RETURNS jsonb
 LANGUAGE sql
AS $function$ select core.day_view((now() at time zone core.tz())::date, p_changes_limit) $function$;
