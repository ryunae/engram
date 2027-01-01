-- 받은 태그에 그 틀의 늘 붙는 태그(core.types.tags) 가운데 빠진 것을 뒤에 더한 것. 틀이 없거나 정한 태그가 없으면 그대로다.
CREATE OR REPLACE FUNCTION core.with_type_tags(p_type text, p_tags jsonb)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(p_tags, '[]') || coalesce((
    select jsonb_agg(u.tag order by u.n)
      from core.types t, unnest(t.tags) with ordinality u(tag, n)
     where t.name = p_type and not coalesce(p_tags, '[]') ? u.tag), '[]')
$function$;
