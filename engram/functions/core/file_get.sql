CREATE OR REPLACE FUNCTION core.file_get(p_id bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select jsonb_build_object('id', id, 'name', name, 'mime', mime, 'bytes', octet_length(bytes), 'hex', encode(bytes, 'hex'))
    from core.files where id = p_id
$function$;
