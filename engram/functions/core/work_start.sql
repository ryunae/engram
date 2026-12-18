CREATE OR REPLACE FUNCTION core.work_start(p_actor text, p_session text, p_repo text, p_limit integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_repo text := nullif(p_repo, '');
  v_lim integer := least(greatest(coalesce(p_limit, 8), 1), 50);
  v_ids bigint[];
  v_project bigint;
begin
  perform set_config('TimeZone', core.tz(), true);
  v_ids := array(select i.id from core.items i
                  where i.kind = 'task' and (i.props ->> 'repo' = v_repo or i.props ->> 'for' = p_actor)
                 union
                 select c.item_id from core.claims c join core.items i on i.id = c.item_id
                  where c.actor = p_actor and (v_repo is null or i.props ->> 'repo' is null));
  v_project := (select i.project_id from core.items i
                 where i.kind = 'task' and i.props ->> 'repo' = v_repo and i.project_id is not null
                 order by i.id desc limit 1);
  return (
    with t as materialized (select * from core.work_tasks(v_ids))
    select jsonb_build_object(
      'mine', (select coalesce(jsonb_agg(to_jsonb(x) order by x.id), '[]') from (
                 select * from t where assignee = p_actor and stage not in ('done', 'cancelled') order by id limit v_lim) x),
      'assigned', (select coalesce(jsonb_agg(to_jsonb(x) order by x.id), '[]') from (
                     select * from t where props ->> 'for' = p_actor and assignee is distinct from p_actor
                                       and stage not in ('done', 'cancelled') order by id limit v_lim) x),
      'ready', (select coalesce(jsonb_agg(to_jsonb(x) order by x.id), '[]') from (
                  select * from t where stage in ('ready', 'expired') and cardinality(waiting) = 0 and assignee is distinct from p_actor
                                    and coalesce(props ->> 'for', p_actor) = p_actor order by id limit v_lim) x),
      'check', (select coalesce(jsonb_agg(to_jsonb(x) order by x.id), '[]') from (
                  select * from t where stage in ('blocked', 'review') and props ->> 'repo' = v_repo
                   order by id limit v_lim) x),
      -- days: 마지막으로 고친 날부터 오늘까지 며칠(2026-12-17). 봇이 낡은 지식 노트를 의심하게 시작 요약에 붙인다
      'notes', (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title, 'days',
                  current_date - (select max(e.occurred_at) from core.item_events e where e.item_id = x.id)::date) order by x.id), '[]') from (
                  select s.id, s.title from core.state_at('infinity') s
                   where s.project_id = v_project and s.kind = 'note' and s.status = 'active' and '지식' = any (s.tags)
                     -- 확인 안 된 제안, 바깥에서 받은 글, 대체된 기억은 싣지 않는다(core.memory_hidden)
                     and not core.memory_hidden(s.id)
                   order by s.id desc limit 12) x),
      -- 14일 넘게 안 움직인 열린 일 수(2026-12-18). 일과 그 작업일지의 마지막 기록 시각으로 본다. 닫지는 않는다
      'stale', (select count(*) from t
                 where t.status not in ('done', 'cancelled')
                   and greatest((select max(e.occurred_at) from core.item_events e where e.item_id = t.id),
                                (select max(e.occurred_at) from core.links l
                                   join core.items n on n.id = case when l.from_id = t.id then l.to_id else l.from_id end
                                   join core.item_events e on e.item_id = n.id
                                  where t.id in (l.from_id, l.to_id) and n.kind = 'log'))
                       < now() - interval '14 days')));
end $function$;
