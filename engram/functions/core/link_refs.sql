CREATE OR REPLACE FUNCTION core.link_refs(p_ids bigint[], p_hide text[])
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 바깥으로 보낼 본문의 [[#번호]] 가 가리키는 항목: 번호, 제목, 사람·장소인지(who), 가려야 하는지(hidden).
  -- hidden 은 가릴 태그(p_hide)가 항목, 그 프로젝트, 영역 중 하나에라도 붙은 것이다(core.area_hidden).
  -- 없는 번호는 빠진다. 보내는 쪽은 빠진 번호와 가린 항목의 제목을 싣지 않는다.
  select coalesce(jsonb_agg(jsonb_build_object(
           'id', i.id, 'title', i.title,
           'who', i.kind = 'project' and i.subkind = any (core.who_kinds()),
           'hidden', i.tags && p_hide or core.area_hidden(i.id, p_hide)) order by i.id), '[]'::jsonb)
    from core.items i
   where i.id = any (p_ids)
$function$;
