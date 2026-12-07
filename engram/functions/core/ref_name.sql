CREATE OR REPLACE FUNCTION core.ref_name(p_ref text)
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$
  -- [[이름#절]] 의 이름. 화면(mdhtml wiki_key)과 같은 규칙이다
  select btrim(split_part(normalize(p_ref, NFC), '#', 1))
$function$;
