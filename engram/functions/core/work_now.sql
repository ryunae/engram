CREATE OR REPLACE FUNCTION core.work_now()
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare v_ids bigint[];
begin
  perform set_config('TimeZone', core.tz(), true);
  v_ids := array(select s.id from core.state_at('infinity') s join core.items i on i.id = s.id
                  where s.kind = 'task'
                    and ((s.status = 'blocked' and (s.assignee is not null or i.props ? 'blocked_on'))
                         or (s.status = 'todo' and (s.assignee is not null or i.props ? 'pr'))
                         or (s.status = 'done' and s.assignee is not null and coalesce(i.props ->> 'evidence', '') = ''
                             and (select max(e.occurred_at) from core.item_events e where e.item_id = s.id and e.changes ? 'status')
                                 >= now() - interval '14 days')));
  return (
    with t as materialized (select * from core.work_tasks(v_ids))
    select jsonb_build_object(
      'now', (select coalesce(jsonb_agg(to_jsonb(x) order by x.until, x.id), '[]') from t x where x.live),
      'check', (select coalesce(jsonb_agg(to_jsonb(x) order by x.stage, x.id), '[]') from t x
                 where x.stage in ('blocked', 'review', 'expired', 'done'))));
end $function$;
