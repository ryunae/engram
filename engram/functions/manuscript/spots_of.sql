CREATE OR REPLACE FUNCTION manuscript.spots_of(p_holder bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select jsonb_build_object('holder', p_holder, 'spots', coalesce(jsonb_object_agg(t.item::text, jsonb_build_array(t.x, t.y)), '{}'))
    from manuscript.spots t join manuscript.kids(p_holder) k on k.id = t.item where t.holder = p_holder
$function$;
