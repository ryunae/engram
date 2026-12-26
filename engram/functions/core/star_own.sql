-- 별의 아래 별 밖 노트(나누기 기준과 나눌 것을 고르는 몫, 2026-12-26). core.star_page 의 notes_own 과 같이 센다:
-- 그 별에 바로 붙은(core.star_direct) 살아 있는 노트 가운데 원고 글이 아니고 아래 별(parent 로 이어진 영역) 어디에도 없는 것.
CREATE OR REPLACE FUNCTION core.star_own(p_star bigint)
 RETURNS SETOF bigint
 LANGUAGE sql
 STABLE
AS $function$
  with d as materialized (select * from core.star_direct(array(select x from core.area_scope(p_star) x)))
  select x.item from (select distinct item from d where star = p_star) x
    join core.items i on i.id = x.item
    join core.state_at('infinity') t on t.id = x.item
   where t.kind = 'note' and t.status = 'active' and i.type is distinct from '원고 글'
     and not exists (select 1 from d c where c.item = x.item and c.star <> p_star)
$function$;
