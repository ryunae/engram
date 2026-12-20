CREATE OR REPLACE FUNCTION core.note_tree(p_owner text DEFAULT NULL::text, p_who text DEFAULT NULL::text, p_day date DEFAULT NULL::date)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 노트 화면 왼쪽 나무의 재료(2026-12-20, 노트 1-1). 가지의 수는 그 가지를 눌렀을 때 core.note_list 가 주는 수와 같게 센다.
  -- p_who: 비면 내 글(남긴 이름표가 p_owner), 'bot' 은 그 밖 전부, 'all' 은 가르지 않는다. p_owner 가 없으면 가르지 않는다.
  -- 태그와 고정은 숨긴 노트(봇용·업무·회고, 그날 노트)까지 센다(태그로 거르면 그것들도 나온다). 나머지는 기본 목록에 보이는 것만 센다.
  -- 중첩 태그(노트 3-1): tags 는 윗가지까지 센다(core.tag_paths). `요리/메인` 노트 하나면 `요리` 1, `요리/메인` 1 이고, `요리` 를 단 노트가 없어도 `요리` 줄이 선다.
  -- 영역은 core.member_ids(큰 영역은 자식 영역 것까지), 프로젝트는 사는 곳(project_id)이다. 노트가 없는 영역·프로젝트는 싣지 않는다.
  -- 서랍은 노트가 사는 곳이라 비어 있어도 싣는다(보관한 빈 서랍은 뺀다). 그 서랍을 둔 영역과 그 큰 영역도 노트가 없어도 싣는다.
  -- today 는 p_day(없으면 오늘)의 그날 노트다. 누가 썼든 싣는다. recent 는 최근 연 노트 7개다(core.recent_list, 쓴 사람을 가르지 않는다).
  with active as materialized (
    select a.id, a.title, a.tags, a.created_by, i.project_id, i.type, d.source_key,
           a.tags && array['봇용', '업무', '회고'] or coalesce(d.source_key like 'daily:%', false) as hidden
      from core.state_at('infinity') a join core.items i on i.id = a.id
      left join core.documents d on d.id = i.document_id
     where a.kind = 'note' and a.status = 'active' and i.type is distinct from '원고 글'),
  mine as materialized (
    select * from active a
     where p_owner is null or p_who is not distinct from 'all'
        or case when p_who = 'bot' then a.created_by <> p_owner else a.created_by = p_owner end),
  shown as materialized (select * from mine where not hidden),
  homes as materialized (
    select p.id, p.title as name, p.subkind, count(s.id) as n,
           (select coalesce(jsonb_agg(l.to_id order by l.to_id), '[]') from core.links l
              join core.items b on b.id = l.to_id and b.subkind = 'area'
             where l.from_id = p.id and l.kind in ('area', 'parent')) as areas
      from core.items p left join shown s on s.project_id = p.id
     where p.kind = 'project' and p.subkind is distinct from 'area'
     group by p.id
    having count(s.id) > 0 or (p.subkind = 'drawer' and not core.area_shelved(p.id, p.type))),
  areas as materialized (
    select a.id, a.title as name,
           (select l.to_id from core.links l join core.items b on b.id = l.to_id and b.subkind = 'area'
             where l.from_id = a.id and l.kind = 'parent' order by l.id limit 1) as parent_id,
           (select count(*) from shown s where s.id in (select * from core.member_ids(a.id))) as n,
           exists (select 1 from homes h where h.subkind = 'drawer' and h.areas @> to_jsonb(a.id)) as holds
      from core.items a where a.kind = 'project' and a.subkind = 'area')
  select jsonb_build_object(
    'total', (select count(*) from shown),
    'bot', case when p_owner is not null then (select count(*) from active a where not a.hidden and a.created_by <> p_owner) end,
    'pinned', (select count(*) from mine m where core.tag_paths(m.tags) @> array['고정']),
    'loose', (select count(*) from shown s where s.project_id is null
                and not exists (select 1 from core.links l where l.from_id = s.id and l.kind = 'area')),
    'areas', (select coalesce(jsonb_agg(to_jsonb(a) - 'holds' order by a.name, a.id), '[]') from areas a
               where a.n > 0 or a.holds or exists (select 1 from areas c where c.parent_id = a.id and c.holds)),
    'projects', (select coalesce(jsonb_agg(to_jsonb(h) order by h.name, h.id), '[]') from homes h),
    'types', (select coalesce(jsonb_agg(to_jsonb(t) order by t.n desc, t.name), '[]')
                from (select s.type as name, count(*) as n from shown s where s.type is not null group by s.type) t),
    'tags', (select coalesce(jsonb_agg(to_jsonb(t) order by t.n desc, t.tag), '[]')
               from (select u.tag, count(*) as n from mine m, unnest(core.tag_paths(m.tags)) u(tag) where u.tag <> '고정' group by u.tag) t),
    'today', (select coalesce(jsonb_agg(jsonb_build_object('id', a.id, 'title', a.title) order by a.type, a.id), '[]')
                from active a
               where starts_with(a.source_key, 'daily:' || to_char(coalesce(p_day, (now() at time zone core.tz())::date), 'YYYY-MM-DD') || ':')),
    'recent', (select coalesce(jsonb_agg(r.v order by r.o), '[]')
                 from (select v, o from jsonb_array_elements(core.recent_list()) with ordinality e(v, o)
                        where v ->> 'kind' = 'note' order by o limit 7) r))
$function$;
