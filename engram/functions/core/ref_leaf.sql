CREATE OR REPLACE FUNCTION core.ref_leaf(p_name text)
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$
  -- 옵시디언 폴더 경로 링크([[자료/책장/이름]], [[../업체/이름]])의 마지막 조각. 경로가 없으면 null.
  -- 이름 그대로 찾지 못할 때만 이 조각으로 찾는다(화면 mdhtml wiki_find 와 같은 규칙)
  select case when strpos(p_name, '/') > 0 then nullif(btrim(regexp_replace(p_name, '^.*/', '')), '') end
$function$;
