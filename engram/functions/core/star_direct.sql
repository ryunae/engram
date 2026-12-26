-- 별(영역)마다 바로 붙은 항목(새 화면 별자리, 2026-12-26). core.member_ids 와 같은 길이되 아래 별 것은 싣지 않는다:
-- 그 별에 사는 것(project_id), 영역 연결(links kind area, 프로젝트 빼고), 그 별에 이어진 프로젝트에 사는 것(아래 별은 빼고),
-- 사람·장소 연결(with). 큰 별의 몫(아래 별 것까지)은 부르는 쪽이 parent 연결로 올려 센다.
CREATE OR REPLACE FUNCTION core.star_direct(p_ids bigint[])
 RETURNS TABLE(star bigint, item bigint)
 LANGUAGE sql
 STABLE
AS $function$
  select i.project_id, i.id from core.items i where i.project_id = any (p_ids)
  union
  select l.to_id, l.from_id from core.links l join core.items i on i.id = l.from_id
   where l.kind = 'area' and l.to_id = any (p_ids) and i.kind <> 'project'
  union
  select l.to_id, i.id from core.links l join core.items p on p.id = l.from_id and p.subkind is distinct from 'area'
    join core.items i on i.project_id = p.id
   where l.kind in ('area', 'parent') and l.to_id = any (p_ids)
  union
  select l.to_id, l.from_id from core.links l where l.kind = 'with' and l.to_id = any (p_ids)
$function$;
