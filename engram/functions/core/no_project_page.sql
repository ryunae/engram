CREATE OR REPLACE FUNCTION core.no_project_page()
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  closed_rows constant integer := 50;
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with t as materialized (select s.id, s.status from core.state_at('infinity') s where s.kind = 'task' and s.project is null
                                  and not exists (select 1 from core.links l where l.from_id = s.id and l.kind = 'area')
                                  and s.id not in (select i.id from core.items i where i.kind = 'task' and core.work_props(i.props))),
         ids as (select id from t where status in ('todo', 'blocked')
                 union all (select id from t where status = 'done' order by id desc limit closed_rows)
                 union all (select id from t where status = 'cancelled' order by id desc limit closed_rows))
    select jsonb_build_object('project', null,
                              'done_total', (select count(*) from t where t.status = 'done'),
                              'cancelled_total', (select count(*) from t where t.status = 'cancelled'))
        || (select jsonb_object_agg(st, '[]'::jsonb) from unnest(core.statuses('task', null)) st)
        || coalesce((select jsonb_object_agg(g.status, g.items) from (
                       select x.status, jsonb_agg(to_jsonb(x) order by x.day nulls last, x.id) as items
                         from core.state_at('infinity') x where x.id in (select id from ids) group by x.status) g), '{}'));
end $function$;
