CREATE OR REPLACE FUNCTION core.protected_tags()
 RETURNS text[]
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select array['메모', '회고', '지식', '작업일지', '확인필요', '봇용', '업무', '민감', '인박스']
$function$;
