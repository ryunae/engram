CREATE OR REPLACE FUNCTION core.work_now(p_owner text DEFAULT NULL::text)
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
                             and exists (select 1 from (select e.occurred_at, e.actor, d.said_by from core.item_events e
                                                          left join core.documents d on d.id = e.document_id
                                                         where e.item_id = s.id and e.changes ? 'status'
                                                         order by e.occurred_at desc, e.version desc limit 1) l
                                          -- 사람(소유자 이름표, 또는 사용자 말이 붙은 바꿈)이 닫은 완료는 증거 없음이 아니다.
                                          where l.occurred_at >= now() - interval '14 days'
                                            and l.actor is distinct from p_owner and l.said_by is distinct from 'user'))));
  return (
    with t as materialized (select * from core.work_tasks(v_ids))
    select jsonb_build_object(
      'now', (select coalesce(jsonb_agg(to_jsonb(x) order by x.until, x.id), '[]') from t x where x.live),
      'check', (select coalesce(jsonb_agg(to_jsonb(x) order by x.stage, x.id), '[]') from t x
                 where x.stage in ('blocked', 'review', 'expired', 'done'))));
end $function$;
