CREATE OR REPLACE FUNCTION search.note_text(p_title text, p_body text)
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select p_title || E'\n\n' || p_body
$function$;
