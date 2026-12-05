CREATE OR REPLACE FUNCTION kb.bump_epoch(p_new_primary_host text)
 RETURNS integer
 LANGUAGE sql
AS $function$
  update kb.meta
     set epoch = epoch + 1, primary_host = p_new_primary_host, updated_at = now()
   where singleton
  returning epoch;
$function$;
