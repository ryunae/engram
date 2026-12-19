CREATE OR REPLACE FUNCTION core.memory_list(p_limit integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 기억 화면(/memory)이 읽는 목록. 휴지통에 들지 않은 틀 「기억」 노트를 확인 안 된 제안(오래된 것부터) 다음 확인된 것(최근 것부터)으로.
  -- 줄마다 틀 칸, 남긴 쪽(by), 영역, 프로젝트 이름(project, 없으면 null), 대체 연결 양쪽(supersedes: 이 기억이 대체한 것, superseded_by: 이 기억을 대체한 것),
  -- 다른 봇에게 안 나가는지(hidden, core.memory_hidden), 제안이면 비슷한 기억(like, core.memory_like 를 남긴 봇 눈으로)을 준다.
  -- 주인 화면 전용이다. 바깥 문에는 열지 않는다. total 은 휴지통 밖 기억 전부의 수다.
  with live as materialized (
    select a.id, a.version, a.title, a.body, a.tags, i.props, i.created_by as by, a.occurred_at, i.project_id,
           not ('확인필요' = any (a.tags)) as confirmed
      from core.items i join core.state_at('infinity') a on a.id = i.id
     where i.type = '기억' and a.kind = 'note' and a.status is distinct from 'cancelled'),
  picked as (
    select *, row_number() over (order by confirmed, case when not confirmed then occurred_at end, occurred_at desc, id desc) as n
      from live
     order by n
     limit least(greatest(coalesce(p_limit, 200), 1), 1000))
  select jsonb_build_object(
    'total', (select count(*) from live),
    'items', (select coalesce(jsonb_agg(jsonb_build_object(
                'id', p.id, 'version', p.version, 'title', p.title, 'body', p.body, 'tags', p.tags, 'props', p.props,
                'by', p.by, 'occurred_at', p.occurred_at, 'confirmed', p.confirmed,
                'areas', core.areas_of(p.id),
                'project', (select j.title from core.items j where j.id = p.project_id),
                'hidden', core.memory_hidden(p.id),
                'supersedes', (select coalesce(jsonb_agg(jsonb_build_object('id', o.id, 'title', o.title) order by o.id), '[]')
                                 from core.links l join core.items o on o.id = l.to_id
                                where l.from_id = p.id and l.kind = 'supersedes'),
                'superseded_by', (select coalesce(jsonb_agg(jsonb_build_object('id', w.id, 'title', w.title) order by w.id), '[]')
                                    from core.links l join core.items w on w.id = l.from_id
                                   where l.to_id = p.id and l.kind = 'supersedes'),
                'like', case when p.confirmed then '[]'::jsonb
                             else core.memory_like(p.title || ' ' || coalesce(p.body, ''), p.by, array[p.id]) end)
              order by p.n), '[]')
                from picked p))
$function$;
