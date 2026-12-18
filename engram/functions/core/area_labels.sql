CREATE OR REPLACE FUNCTION core.area_labels(p_ids bigint[], p_hide text[])
 RETURNS TABLE(id bigint, area_path text)
 LANGUAGE sql
 STABLE
AS $function$
  -- 항목마다 영역 이름표 「큰 › 작은」. 둘이면 쉼표로 잇고, 영역이 없는 항목은 줄이 없다.
  -- 가릴 태그(p_hide)가 붙은 영역은 빼고, 큰 영역이 가려지면 그 자식 영역도 뺀다.
  select u.id, string_agg(case when a.v -> 'parent' = 'null'::jsonb then a.v ->> 'name'
                               else (a.v #>> '{parent,name}') || ' › ' || (a.v ->> 'name') end, ', ' order by a.n)
    from unnest(p_ids) u(id)
    cross join lateral jsonb_array_elements(core.areas_of(u.id)) with ordinality a(v, n)
   where not exists (select 1 from core.items h
                      where h.id in ((a.v ->> 'id')::bigint, (a.v #>> '{parent,id}')::bigint) and h.tags && p_hide)
   group by u.id
$function$;
