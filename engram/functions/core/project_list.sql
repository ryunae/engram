CREATE OR REPLACE FUNCTION core.project_list(p_subkind text DEFAULT 'project'::text, p_all boolean DEFAULT false)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(core.project_lists(array[p_subkind], p_all) -> p_subkind, '[]')
$function$;
