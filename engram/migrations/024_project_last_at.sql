-- 024: 프로젝트 목록 줄마다 last_at 을 더한다. 읽기 함수 core.project_list 만 다시 쓴다. 표, 트리거, 쓰기 함수는 그대로다.
-- last_at 은 그 프로젝트 행과 그 프로젝트에 든 항목(할 일·일정·노트·작업일지)의 가장 늦은 기록 시각이다.
-- 만든 때(items.occurred_at)와 바꾼 때(item_events.occurred_at)를 모두 본다. 봇이 스스로 말한 원문(said_by = 'bot')은 세지 않는다.
-- 화면의 「검토할 프로젝트」가 이 값으로 오래 손대지 않은 프로젝트를 고른다.
create or replace function core.project_list(p_subkind text default 'project', p_all boolean default false) returns jsonb
language sql stable as $$
  with s as not materialized (select * from core.state_at('infinity')),
  touch as (
    select coalesce(i.project_id, i.id) as pid, i.occurred_at as at, i.document_id
      from core.items i
     where i.kind = 'project' or i.project_id is not null
    union all
    select coalesce(i.project_id, i.id), e.occurred_at, e.document_id
      from core.item_events e join core.items i on i.id = e.item_id
     where i.kind = 'project' or i.project_id is not null),
  last as (
    select t.pid, max(t.at) as last_at
      from touch t left join core.documents d on d.id = t.document_id
     where d.said_by is distinct from 'bot'
     group by t.pid)
  select coalesce(jsonb_agg(to_jsonb(r) order by r.name, r.id), '[]') from (
    select c.*, l.last_at
      from (select p.id, p.title as name, i.subkind, i.type, p.status, core.stage_of(i.type, p.status) as stage, p.day as due,
                   count(t.id) filter (where t.status = 'todo') as todo,
                   count(t.id) filter (where t.status = 'blocked') as blocked,
                   count(t.id) filter (where t.status = 'done') as done,
                   count(t.id) filter (where t.status = 'cancelled') as cancelled
              from s p join core.items i on i.id = p.id
              left join s t on t.project_id = p.id and t.kind = 'task'
             where p.kind = 'project' and i.subkind = p_subkind
             group by p.id, p.title, i.subkind, i.type, p.status, p.day) c
      left join last l on l.pid = c.id) r
   where p_all or r.stage in ('계획중', '진행중')
$$;
