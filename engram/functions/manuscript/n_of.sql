CREATE OR REPLACE FUNCTION manuscript.n_of(p_props jsonb)
 RETURNS numeric
 LANGUAGE sql
 IMMUTABLE
AS $function$ select case when jsonb_typeof(p_props -> 'n') = 'number' then (p_props ->> 'n')::numeric end $function$;
