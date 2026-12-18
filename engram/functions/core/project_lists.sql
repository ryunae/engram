CREATE OR REPLACE FUNCTION core.project_lists(p_subkinds text[], p_all boolean DEFAULT false)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  with s as not materialized (select * from core.state_at('infinity')),
  touch as (
    select coalesce(i.project_id, i.id) as pid, i.occurred_at as at, i.document_id
      from core.items i
     where i.kind = 'project' or i.project_id is not null
    union all
    select coalesce(i.project_id, i.id), e.occurred_at, e.document_id
      from core.item_events e join core.items i on i.id = e.item_id
     where i.kind = 'project' or i.project_id is not null
    union all
    -- 사람, 장소는 일이 사는 곳이 아니라 이어진 곳이다. 잇거나 본문에서 언급한 때가 마지막 기록이다
    select l.to_id, l.occurred_at, null
      from core.links l join core.items w on w.id = l.to_id
     where l.kind in ('with', 'mention') and w.subkind = any (core.who_kinds())),
  last as (
    select t.pid, max(t.at) as last_at
      from touch t left join core.documents d on d.id = t.document_id
     where d.said_by is distinct from 'bot'
     group by t.pid),
  listed as (
    select c.*, l.last_at,
           -- 영역 줄의 큰 영역(영역 탭 들여쓰기, 칩의 「큰 › 작은」). 영역이 아닌 줄에는 칸을 싣지 않는다(grouped)
           case when c.subkind = 'area' then
             (select b.id from core.links x join core.items b on b.id = x.to_id and b.subkind = 'area'
               where x.from_id = c.id and x.kind = 'parent') end as parent_id
      from (select p.id, p.title as name, i.subkind, i.type, i.props, p.status, core.stage_of(i.type, p.status) as stage, p.day as due,
                   count(t.id) filter (where t.status = 'todo') as todo,
                   count(t.id) filter (where t.status = 'blocked') as blocked,
                   count(t.id) filter (where t.status = 'done') as done,
                   count(t.id) filter (where t.status = 'cancelled') as cancelled
              from s p join core.items i on i.id = p.id
              left join lateral core.member_ids(p.id) m(id) on true
              left join s t on t.id = m.id and t.kind = 'task'
             where p.kind = 'project' and i.subkind = any(p_subkinds)
             group by p.id, p.title, i.subkind, i.type, i.props, p.status, p.day) c
      left join last l on l.pid = c.id),
  grouped as (
    select r.subkind, jsonb_agg(to_jsonb(r) - case when r.subkind = 'area' then '' else 'parent_id' end order by r.name, r.id) as rows
      from listed r
     where p_all or r.stage in ('계획중', '진행중')
     group by r.subkind)
  select coalesce(jsonb_object_agg(k.subkind, coalesce(g.rows, '[]')), '{}')
    from (select distinct u.subkind from unnest(p_subkinds) u(subkind) where u.subkind is not null) k
    left join grouped g on g.subkind = k.subkind
$function$;
