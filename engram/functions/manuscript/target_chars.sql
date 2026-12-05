CREATE OR REPLACE FUNCTION manuscript.target_chars(p_props jsonb, p_book numeric)
 RETURNS numeric
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select coalesce(manuscript.pos_num(p_props -> 'target_chars'), case when p_props ->> 'role' = 'episode' then p_book end)
$function$;
