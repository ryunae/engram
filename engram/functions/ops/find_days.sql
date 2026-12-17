CREATE OR REPLACE FUNCTION ops.find_days(p_days integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select jsonb_build_object('days', p_days, 'rows', coalesce(jsonb_agg(d order by d.day desc), '[]'))
    from (select to_char((at at time zone core.tz())::date, 'YYYY-MM-DD') as day,
                 count(*) as n,
                 round(percentile_cont(0.5) within group (order by ms))::int as p50,
                 round(percentile_cont(0.95) within group (order by ms))::int as p95,
                 round(percentile_cont(0.5) within group (order by rank_ms))::int as rank_p50
            from ops.find_times
           where at >= ((now() at time zone core.tz())::date - (p_days - 1))::timestamp at time zone core.tz()
           group by 1) d;
$function$;
