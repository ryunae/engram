CREATE OR REPLACE FUNCTION core.repo_project_pick(p_repo text)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 저장소(owner/name)의 프로젝트와 고른 길. {id, name, by}. 없으면 null.
  -- by = field: 주인이 프로젝트의 칸 「저장소」에 적어 둔 것(정본). 둘 이상이 같은 저장소를 적었으면 먼저 만든 프로젝트.
  --            서랍은 할 일을 못 받으니 저장소의 프로젝트가 못 된다(칸에 적혀 있어도 건너뛴다).
  -- by = task: 칸에 없을 때의 추론. 그 저장소에서 가장 최근에 만든, 취소되지 않은 일의 프로젝트. 새 일 하나로 바뀔 수 있다.
  select coalesce(
    (select jsonb_build_object('id', p.id, 'name', p.title, 'by', 'field') from core.items p
      where p.kind = 'project' and p.subkind is distinct from 'drawer' and p.props -> '저장소' ? lower(p_repo)
      order by p.id limit 1),
    (select jsonb_build_object('id', p.id, 'name', p.title, 'by', 'task') from core.items i join core.items p on p.id = i.project_id
      where i.kind = 'task' and i.props ->> 'repo' = nullif(p_repo, '')
        and (select e.changes_slim ->> 'status' from core.item_events e
              where e.item_id = i.id and e.changes_slim ? 'status'
              order by e.occurred_at desc, e.version desc limit 1) is distinct from 'cancelled'
      order by i.id desc limit 1))
$function$;
