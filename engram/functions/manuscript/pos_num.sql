CREATE OR REPLACE FUNCTION manuscript.pos_num(p jsonb)
 RETURNS numeric
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select case when jsonb_typeof(p) = 'number' and round((p #>> '{}')::numeric) > 0 then round((p #>> '{}')::numeric) end
$function$;
