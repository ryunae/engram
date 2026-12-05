CREATE OR REPLACE FUNCTION manuscript.first_line(p_body text, p_max integer)
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select left(btrim(split_part(ltrim(coalesce(p_body, ''), E' \t\r\n'), E'\n', 1), E' \t\r'), p_max)
$function$;
