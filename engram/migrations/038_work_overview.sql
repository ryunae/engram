-- 개발 조망 화면(/dev)이 DB 에서 읽는 것. 줄은 저장소 행과 경로가 있는 행이고, 일과 줄을 잇는 일은 상태 화면이 한다.
-- DB 는 저장소의 원격 주소를 모른다.
create function core.work_overview() returns jsonb
language plpgsql as $$
declare v_lanes bigint[]; v_ids bigint[];
begin
  perform set_config('TimeZone', core.tz(), true);
  v_lanes := array(select i.id from core.items i
                    where i.kind = 'project' and (i.subkind = 'repo' or coalesce(i.props ->> 'dev_path', '') <> ''));
  -- ponytail: 최신 1,000개까지만 읽는다. 저장소의 열린 일이 그보다 많아지면 옛 일이 줄에서 빠진다.
  v_ids := array(select s.id from core.state_at('infinity') s join core.items i on i.id = s.id
                  where s.kind = 'task' and s.status in ('todo', 'blocked')
                    and (i.props ? 'repo' or i.project_id = any (v_lanes))
                  order by s.id desc limit 1000);
  return jsonb_build_object(
    'lanes', (select coalesce(jsonb_agg(jsonb_build_object(
                       'id', p.id, 'title', p.title, 'subkind', i.subkind, 'status', p.status, 'dev_path', i.props ->> 'dev_path')
                     order by p.title, p.id), '[]')
                from core.state_at('infinity') p join core.items i on i.id = p.id
               where p.id = any (v_lanes)),
    'tasks', (select coalesce(jsonb_agg(to_jsonb(t) order by t.id), '[]') from core.work_tasks(v_ids) t),
    'logs', (select coalesce(jsonb_agg(x order by x.at desc), '[]') from (
               select n.title, n.occurred_at as at, i.props ->> 'repo' as repo, i.project_id
                 from core.state_at('infinity') n
                 join core.links l on n.id in (l.from_id, l.to_id)
                 join core.items i on i.id = case when l.from_id = n.id then l.to_id else l.from_id end
                where n.kind = 'note' and n.status = 'active' and '작업일지' = any (n.tags) and i.kind = 'task'
                  and n.occurred_at >= date_trunc('day', now()) - interval '1 day'
                order by n.occurred_at desc, n.id desc limit 200) x));
end $$;
