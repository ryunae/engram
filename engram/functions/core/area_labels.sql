CREATE OR REPLACE FUNCTION core.area_labels(p_ids bigint[], p_hide text[])
 RETURNS TABLE(id bigint, area_path text)
 LANGUAGE sql
 STABLE
AS $function$
  -- 항목마다 영역 이름표 「큰 › 작은」. 둘이면 쉼표로 잇고, 영역이 없는 항목은 줄이 없다.
  -- 가린 영역(core.area_hidden: 가릴 태그가 붙은 영역과 큰 영역이 가려진 작은 영역)은 뺀다.
  select u.id, string_agg(case when a.v -> 'parent' = 'null'::jsonb then a.v ->> 'name'
                               else (a.v #>> '{parent,name}') || ' › ' || (a.v ->> 'name') end, ', ' order by a.n)
    from unnest(p_ids) u(id)
    cross join lateral jsonb_array_elements(core.areas_of(u.id)) with ordinality a(v, n)
   where not core.area_hidden((a.v ->> 'id')::bigint, p_hide)
   group by u.id
$function$;
