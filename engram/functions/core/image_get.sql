CREATE OR REPLACE FUNCTION core.image_get(p_id bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select jsonb_build_object('id', id, 'mime', mime, 'hex', encode(bytes, 'hex')) from core.images where id = p_id
$function$;
