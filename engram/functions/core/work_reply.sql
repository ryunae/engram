CREATE OR REPLACE FUNCTION core.work_reply(p_id bigint, p_doc bigint, p_extra jsonb)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select jsonb_build_object('item', to_jsonb(t), 'document_id', p_doc) || p_extra from core.work_tasks(array[p_id]) t
$function$;
