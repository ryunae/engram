-- 048: 046 의 work_board 에서 작업일지에 그 일의 제목을 싣는다. 보드는 300개까지라 그 밖 일의 글도 제목이 보이게(#4086).
-- 나머지는 046 과 같다.
-- counts: 그 저장소의 취소 아닌 모든 일을 단계로 센 다섯 칸(할 일 = ready·waiting, 진행 = doing·expired, 검토, 막힘, 끝남). 300개 상한이 없다.
-- changed: 일마다 마지막으로 바뀐 시각.
-- logs: 일마다 마지막 작업일지 하나를 새 것부터 30개.
create or replace function core.work_board(p_repo text) returns jsonb
language plpgsql as $$
declare v_ids bigint[];
begin
  perform set_config('TimeZone', core.tz(), true);
  v_ids := array(select s.id from core.state_at('infinity') s join core.items i on i.id = s.id
                  where s.kind = 'task' and s.status <> 'cancelled' and i.props ->> 'repo' = p_repo);
  return core.work_view(null, p_repo) || jsonb_build_object(
    'counts', (select jsonb_build_object(
                        'todo', count(*) filter (where t.stage in ('ready', 'waiting')),
                        'doing', count(*) filter (where t.stage in ('doing', 'expired')),
                        'review', count(*) filter (where t.stage = 'review'),
                        'blocked', count(*) filter (where t.stage = 'blocked'),
                        'done', count(*) filter (where t.stage = 'done'))
                 from core.work_tasks(v_ids) t),
    -- 일마다 마지막으로 바뀐 시각(변경 기록). 화면의 「새로 생긴 것」이 작업일지 없이 바뀐 일도 잡게 한다
    'changed', (select coalesce(jsonb_object_agg(e.item_id, e.at), '{}')
                  from (select item_id, max(occurred_at) as at from core.item_events where item_id = any (v_ids) group by item_id) e),
    'logs', (select coalesce(jsonb_agg(jsonb_build_object('task', y.task, 'title', y.task_title, 'at', y.at, 'text', y.text, 'by', y.by) order by y.at desc, y.nid desc), '[]')
               from (select * from (
                       select distinct on (t.id) t.id as task, ti.title as task_title, n.id as nid, n.occurred_at as at, n.title as text, n.created_by as by
                         from unnest(v_ids) as t(id)
                         join core.state_at('infinity') ti on ti.id = t.id   -- 지금 제목(이름을 바꾼 일도)
                         join core.links l on t.id in (l.from_id, l.to_id)
                         join core.state_at('infinity') n on n.id = case when l.from_id = t.id then l.to_id else l.from_id end
                        where n.kind = 'note' and n.status = 'active' and '작업일지' = any (n.tags)
                        order by t.id, n.occurred_at desc, n.id desc) z
                     order by z.at desc, z.nid desc limit 30) y));
end $$;
