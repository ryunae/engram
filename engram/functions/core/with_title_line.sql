CREATE OR REPLACE FUNCTION core.with_title_line(p_body text, p_title text)
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$
  -- 본문의 첫 줄을 「# 제목」으로 바꾼 본문. 제목의 줄바꿈은 빈칸 하나가 된다. 둘째 줄부터는 그대로다.
  select '# ' || btrim(regexp_replace(coalesce(p_title, ''), E'[\\s]*[\r\n]+[\\s]*', ' ', 'g'))
         || case when strpos(p_body, E'\n') > 0 then substr(p_body, strpos(p_body, E'\n')) else '' end
$function$;
