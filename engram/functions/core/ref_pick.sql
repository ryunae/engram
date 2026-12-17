CREATE OR REPLACE FUNCTION core.ref_pick(p_ids bigint[])
 RETURNS bigint[]
 LANGUAGE sql
 STABLE
AS $function$
  -- [[이름]] 에 맞는 글이 여럿일 때: 프로젝트와 노트가 같은 이름이고 노트가 하나면 그 노트만,
  -- 노트가 없고 프로젝트가 하나면 그 프로젝트만 남긴다. 아니면 그대로 준다(노트가 둘 이상이면 못 고른다).
  -- 저장할 때(ref_target)와 미리보기·누르기(name_find exact)가 같이 쓴다.
  select case when cardinality(p_ids) > 1 and k.projects is not null and cardinality(k.notes) = 1 then k.notes
              when cardinality(p_ids) > 1 and k.notes is null and cardinality(k.projects) = 1 then k.projects
              else p_ids end
    from (select array_agg(id) filter (where kind = 'note') as notes, array_agg(id) filter (where kind = 'project') as projects
            from core.items where id = any(p_ids)) k
$function$;
