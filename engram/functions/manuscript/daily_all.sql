CREATE OR REPLACE FUNCTION manuscript.daily_all(p_days integer)
 RETURNS jsonb
 LANGUAGE sql
AS $function$
  select jsonb_build_object('items', coalesce(jsonb_agg(manuscript.daily(p.id, p_days) - 'notes' order by p.id), '[]'))
    from core.items p where p.kind = 'project' and p.type = '원고'
$function$;
