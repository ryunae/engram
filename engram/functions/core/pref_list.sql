CREATE OR REPLACE FUNCTION core.pref_list()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(jsonb_object_agg(name, value), '{}') from core.prefs
$function$;
