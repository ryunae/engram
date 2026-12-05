CREATE OR REPLACE FUNCTION kb.set_read_only(p_on boolean)
 RETURNS void
 LANGUAGE sql
AS $function$
  update kb.meta set read_only = p_on, updated_at = now() where singleton;
$function$;
