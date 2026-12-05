CREATE OR REPLACE FUNCTION core.statuses(p_kind text, p_type text)
 RETURNS text[]
 LANGUAGE sql
 STABLE
AS $function$
  select case p_kind
    when 'task' then array['todo', 'blocked', 'done', 'cancelled']
    when 'project' then array(select value from core.type_statuses(p_type) order by n)
    else array['active', 'cancelled'] end
$function$;
