CREATE OR REPLACE FUNCTION manuscript.is_sheet(p_props jsonb)
 RETURNS boolean
 LANGUAGE sql
 IMMUTABLE
AS $function$ select coalesce(p_props ->> 'role', '') in ('character', 'place', 'item', 'lore') $function$;
