-- 나눌 노트 고르기(2026-12-26). 별의 아래 별 밖 노트(core.star_own) 가운데 p_pick 의 번호(ids)·틀(types)·태그(tags) 중 하나라도 맞는 것.
-- p_pick 의 모양은 core.star_pick_ok 가 본다. 별 밖의 번호는 고르지 않는다(그사이 다른 별로 간 노트는 빠진다).
CREATE OR REPLACE FUNCTION core.star_pick(p_star bigint, p_pick jsonb)
 RETURNS SETOF bigint
 LANGUAGE sql
 STABLE
AS $function$
  select o.id from core.star_own(p_star) o(id) join core.items i on i.id = o.id
   where o.id in (select (e.v #>> '{}')::bigint from jsonb_array_elements(coalesce(p_pick -> 'ids', '[]')) e(v) where jsonb_typeof(e.v) = 'number')
      or i.type in (select e.v #>> '{}' from jsonb_array_elements(coalesce(p_pick -> 'types', '[]')) e(v) where jsonb_typeof(e.v) = 'string')
      or coalesce(i.tags, '{}') && array(select e.v #>> '{}' from jsonb_array_elements(coalesce(p_pick -> 'tags', '[]')) e(v)
                                          where jsonb_typeof(e.v) = 'string')
$function$;
