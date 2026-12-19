CREATE OR REPLACE FUNCTION search.note_text(p_title text, p_body text)
 RETURNS text
 LANGUAGE sql
 STABLE
AS $function$
  -- 본문 뒤에 첨부(PDF·그림)에서 뽑은 글을 붙인다(search.attached_text). 첨부 글이 새로 뽑히면 이 글의 md5 가 달라져 벡터가 다시 만들어진다
  select p_title || E'\n\n' || p_body || search.attached_text(p_body)
$function$;
