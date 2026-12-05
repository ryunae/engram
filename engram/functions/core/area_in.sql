CREATE OR REPLACE FUNCTION core.area_in(p jsonb)
 RETURNS bigint
 LANGUAGE sql
 STABLE
AS $function$
  select i.id from core.items i
   where i.subkind = 'area' and not (p ? 'project' and p ? 'project_id')
     and i.id = case when jsonb_typeof(p -> 'project_id') = 'number' and p ->> 'project_id' ~ '^[0-9]{1,18}$' then (p ->> 'project_id')::bigint
                     when jsonb_typeof(p -> 'project') = 'string' then (core.resolve_project(p ->> 'project') ->> 'id')::bigint end
$function$;
