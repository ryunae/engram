CREATE OR REPLACE FUNCTION core.event_tz(p_tz text, p_repeat jsonb)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select case when p_tz is null then '{}'::jsonb
    else jsonb_build_object('tz', p_tz)
         || case when p_repeat ? 'until' then jsonb_build_object('until_utc',
              to_char((((p_repeat ->> 'until')::date + 1)::timestamp at time zone p_tz) at time zone 'UTC' - interval '1 second',
                      'YYYYMMDD"T"HH24MISS"Z"'))
            else '{}' end end
$function$;
