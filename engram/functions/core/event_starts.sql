CREATE OR REPLACE FUNCTION core.event_starts(p_day date, p_repeat jsonb, p_from date, p_to date)
 RETURNS SETOF date
 LANGUAGE sql
 IMMUTABLE
AS $function$
  with r as (
    select p_repeat ->> 'every' as every, coalesce((p_repeat ->> 'interval')::integer, 1) as n,
           (p_repeat ->> 'count')::integer as cnt, coalesce(p_repeat -> 'days', '[]') as days,
           least(p_to, coalesce((p_repeat ->> 'until')::date, p_to)) as hi,
           extract(isodow from p_day)::integer as dow),
  c as (
    select p_day as d where p_repeat is null
    union all
    select p_day + k * r.n from r, generate_series(0, (r.hi - p_day) / r.n) k where r.every = 'day'
    union all
    select p_day + k from r, generate_series(0, r.hi - p_day) k
     where r.every = 'week' and ((k + r.dow - 1) / 7) % r.n = 0
       and case when r.days = '[]' then k % 7 = 0 else r.days @> to_jsonb((k + r.dow - 1) % 7 + 1) end
    union all
    select m.d from r, generate_series(0, (r.hi - p_day) / 28 / r.n + 1) k,
           lateral (select (p_day + make_interval(months => k * r.n))::date as d) m
     where r.every = 'month' and extract(day from m.d) = extract(day from p_day)
    union all
    select y.d from r, generate_series(0, (r.hi - p_day) / 365 / r.n + 1) k,
           lateral (select (p_day + make_interval(years => k * r.n))::date as d) y
     where r.every = 'year' and extract(day from y.d) = extract(day from p_day)),
  o as (select c.d, row_number() over (order by c.d) as i from c)
  select o.d from o, r
   where o.d between p_from and r.hi and (r.cnt is null or o.i <= r.cnt)
     and not coalesce(p_repeat -> 'skip', '[]') @> to_jsonb(o.d)
   order by o.d
$function$;
