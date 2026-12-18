CREATE OR REPLACE FUNCTION core.member_ids(p_id bigint)
 RETURNS SETOF bigint
 LANGUAGE sql
 STABLE
AS $function$
  -- 큰 영역은 자식 영역 것까지 모은다(core.area_scope). 프로젝트의 하위 프로젝트는 따라가지 않는다.
  -- area_scope 는 `select * from` 으로 부른다. `select core.area_scope(..)` 는 인라인되지 않아 1,000줄로 짐작되고,
  -- 대시보드가 줄마다 부를 때 items 를 통째로 훑는다(D-7878, 시험 areas_speed 가 계획으로 본다).
  select i.id from core.items i where i.project_id in (select * from core.area_scope(p_id))
  union
  select l.from_id from core.links l join core.items i on i.id = l.from_id
   where l.to_id in (select * from core.area_scope(p_id)) and l.kind = 'area' and i.kind <> 'project'
  union
  select i.id from core.links l join core.items a on a.id = l.to_id and a.subkind = 'area'
    join core.items i on i.project_id = l.from_id
   where l.to_id in (select * from core.area_scope(p_id)) and l.kind in ('area', 'parent')
  union
  select l.from_id from core.links l where l.to_id = p_id and l.kind = 'with'
$function$;
