CREATE OR REPLACE FUNCTION core.ref_pick(p_ids bigint[])
 RETURNS bigint[]
 LANGUAGE sql
 STABLE
AS $function$
  -- [[이름]] 에 맞는 글이 여럿일 때 그 안에 프로젝트가 하나면 프로젝트만 남긴다. 아니면 그대로 준다.
  -- 저장할 때(ref_target)와 미리보기·누르기(name_find exact)가 같이 쓴다.
  select case when cardinality(p_ids) > 1 and cardinality(pj.ids) = 1 then pj.ids else p_ids end
    from (select array_agg(id) as ids from core.items where id = any(p_ids) and kind = 'project') pj
$function$;
