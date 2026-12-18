CREATE OR REPLACE FUNCTION core.area_nest_ok(p_id bigint, p_sub text, p_parent bigint)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  -- 영역은 두 단계까지다. p_id 가 종류 p_sub 로 부모 p_parent 밑에 있어도 되는지 본다.
  -- 영역이면: 영역끼리 area 연결이 없고, 부모가 있으면 그 부모는 맨 위 영역이며, 그때 자기에게 자식 영역이 없다.
  -- 영역이 아니면: 자식 영역이 없다(영역이 프로젝트 밑에 서지 않게).
  select case when p_sub = 'area' then
      not exists (select 1 from core.links l where l.from_id = p_id and l.kind = 'area')
      and (p_parent is null or (
        exists (select 1 from core.items where id = p_parent and subkind = 'area')
        and not exists (select 1 from core.links l join core.items a on a.id = l.to_id and a.subkind = 'area'
                         where l.from_id = p_parent and l.kind = 'parent')
        and not exists (select 1 from core.links l join core.items c on c.id = l.from_id and c.subkind = 'area'
                         where l.to_id = p_id and l.kind = 'parent')))
    else not exists (select 1 from core.links l join core.items c on c.id = l.from_id and c.subkind = 'area'
                      where l.to_id = p_id and l.kind = 'parent')
  end
$function$;
