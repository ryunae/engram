CREATE OR REPLACE FUNCTION core.title_line(p_body text)
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$
  -- 노트 본문의 첫 줄이 「# 제목」이면 그 제목. 아니면 null. 틀 없는 노트는 이 줄이 곧 노트 제목이다(core.create_item, core.update_item).
  -- 첫 줄만 본다. #는 하나, 뒤에 빈칸이 있어야 한다. 끝의 닫는 #(「# 제목 #」)는 뺀다. 화면의 제목 그리기(mdhtml)와 같은 모양이다.
  select nullif(btrim(regexp_replace(m[1], '[ \t]+#+$', ''), E' \t'), '')
    from regexp_match(split_part(coalesce(p_body, ''), E'\n', 1), E'^#[ \t]+(.*?)[ \t\r]*$') m
$function$;
