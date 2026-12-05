CREATE OR REPLACE FUNCTION core.file_refs()
 RETURNS SETOF bigint
 LANGUAGE sql
 STABLE
AS $function$
  -- core.image_refs 와 같다. 본문에 like·~ 를 걸면 pgroonga 색인이 받아 `/file/` 을 놓친다. 함수 호출만 쓴다
  select distinct m[1]::bigint
    from core.items i cross join lateral regexp_matches(i.body, '/file/([0-9]{1,18})(?![0-9])', 'g') m
$function$;
