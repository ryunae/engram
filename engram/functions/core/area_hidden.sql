CREATE OR REPLACE FUNCTION core.area_hidden(p_id bigint, p_hide text[])
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  -- 바깥 문(remote)에서 가릴 항목인가. 가릴 태그(p_hide)가 항목 자신, 그 프로젝트, 붙은 영역(core.areas_of: 직접,
  -- 프로젝트를 거친 것), 그 영역의 큰 영역 중 하나에라도 붙으면 참이다. 영역을 물으면 그 영역이나 큰 영역이 가려졌는지다.
  -- 원격 읽기(todos·agenda·find·item)와 영역 이름표(area_labels)·area= 풀기(area_pick)가 모두 이 판정 하나를 쓴다.
  -- p_hide 가 비면(맥 안 읽기) 늘 거짓이다.
  -- 후보 번호마다 태그를 번호로 읽는다(스칼라 부분 질의). 태그로 항목 표를 훑어 후보와 잇는 모양은 부를 때마다
  -- 항목 전체를 읽어, 바깥 찾기가 줄마다 부르면 10초를 넘겼다(D-8301)
  select cardinality(p_hide) > 0 and exists (
    select 1 from (select p_id
                   union all
                   select i.project_id from core.items i where i.id = p_id
                   union all
                   select x.id from jsonb_array_elements(core.areas_of(p_id)) a(v)
                     cross join lateral (values ((a.v ->> 'id')::bigint), ((a.v #>> '{parent,id}')::bigint)) x(id)) c(id)
     where (select h.tags from core.items h where h.id = c.id) && p_hide)
$function$;
