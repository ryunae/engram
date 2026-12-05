CREATE OR REPLACE FUNCTION ledger.entity_list()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(jsonb_agg(to_jsonb(e) - 'id' order by e.id), '[]') from ledger.entities e
$function$;
