-- 작업판 시작 요약에 그 저장소 프로젝트의 「알아 둘 것」을 붙인다. 세션이 시작할 때 정리해 둔 노트가 있다는 것을 알게 하려는 것이다.
-- 프로젝트는 일을 만들 때와 같이 그 저장소 일이 가장 최근에 쓴 프로젝트다. 살아 있는 지식 노트 가운데 최근 12개의 번호와 제목만 준다.
create or replace function core.work_start(p_actor text, p_session text, p_repo text, p_limit integer) returns jsonb
language plpgsql as $$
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
      'notes', (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title) order by x.id), '[]') from (
                  select s.id, s.title from core.state_at('infinity') s
                   where s.project_id = v_project and s.kind = 'note' and s.status = 'active' and '지식' = any (s.tags)
                   order by s.id desc limit 12) x)));
end $$;
