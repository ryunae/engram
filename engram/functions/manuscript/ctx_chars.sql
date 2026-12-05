CREATE OR REPLACE FUNCTION manuscript.ctx_chars(p_items jsonb)
 RETURNS integer
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select coalesce(sum(length(coalesce(x ->> 'title', '')) + length(coalesce(x ->> 'text', '')) + length(coalesce(x ->> 'tail', ''))
                      + length(coalesce(x ->> 'synopsis', '')) + length(coalesce(x ->> 'notes', ''))), 0)::integer
    from jsonb_array_elements(p_items) x
$function$;
