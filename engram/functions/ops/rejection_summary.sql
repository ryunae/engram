CREATE OR REPLACE FUNCTION ops.rejection_summary(p_days integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  with r as (select * from ops.rejections where at >= now() - make_interval(days => p_days))
  select jsonb_build_object(
    'days', p_days,
    'total', (select count(*) from r),
    'by', (select coalesce(jsonb_agg(jsonb_build_object('reason', reason, 'actor', actor, 'n', n) order by n desc, reason, actor), '[]')
             from (select reason, actor, count(*) as n from r group by reason, actor) g),
    'recent', (select coalesce(jsonb_agg(jsonb_build_object('at', to_char(at at time zone core.tz(), 'YYYY-MM-DD"T"HH24:MI:SS'),
                                                             'actor', actor, 'method', method, 'path', path,
                                                             'status', status, 'reason', reason, 'rule', rule) order by at desc, id desc), '[]')
                 from (select * from r order by at desc, id desc limit 20) x)
  );
$function$;
