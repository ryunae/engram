CREATE OR REPLACE FUNCTION core.event_on(p_day date, p_end date, p_on date)
 RETURNS jsonb
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select case when p_end > p_day then
    jsonb_build_object('end_day', p_end, 'on', p_on, 'nth', p_on - p_day + 1, 'of', p_end - p_day + 1)
  else '{}' end
$function$;
