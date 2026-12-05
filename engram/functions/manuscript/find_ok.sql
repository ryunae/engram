CREATE OR REPLACE FUNCTION manuscript.find_ok(p_find text)
 RETURNS void
 LANGUAGE plpgsql
 IMMUTABLE
AS $function$
begin
  if p_find is null or char_length(p_find) not between 1 and 100 or btrim(p_find, E' \t') = '' or p_find ~ '[\n\r]' then
    raise exception 'kb_reject:invalid_change';
  end if;
end $function$;
