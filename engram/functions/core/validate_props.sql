CREATE OR REPLACE FUNCTION core.validate_props(p_type text, p_props jsonb)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select case when (select kind from core.types where name = p_type) = 'task' then core.validate_task_props(p_type, p_props)
              else core.props_against(p_type, p_props) end
$function$;
