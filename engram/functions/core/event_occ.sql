CREATE OR REPLACE FUNCTION core.event_occ(p_day date, p_end date, p_repeat jsonb, p_start date, p_on date)
 RETURNS jsonb
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select case when p_repeat is null then core.event_on(p_day, p_end, p_on)
    else jsonb_build_object('day', p_start, 'first', p_day, 'repeat', p_repeat)
         || case when p_end > p_day then core.event_on(p_start, p_start + (p_end - p_day), p_on) else '{}' end end
$function$;
