CREATE OR REPLACE FUNCTION core.area_scope(p_id bigint)
 RETURNS SETOF bigint
 LANGUAGE sql
 STABLE
AS $function$
  -- 영역이 보는 묶음: 자기와, 자기가 영역이면 parent 로 이어진 자식 영역. 영역은 두 단계까지라 한 번만 내려간다.
  -- 영역이 아니면 자식 찾기가 첫 행에서 빈손으로 끝난다(대시보드가 줄마다 부른다).
  select p_id
  union
  select l.from_id from core.items p join core.links l on l.to_id = p.id and l.kind = 'parent'
    join core.items c on c.id = l.from_id and c.subkind = 'area'
   where p.id = p_id and p.subkind = 'area'
$function$;
