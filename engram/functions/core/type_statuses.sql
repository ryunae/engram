CREATE OR REPLACE FUNCTION core.type_statuses(p_type text)
 RETURNS TABLE(value text, stage text, n bigint)
 LANGUAGE sql
 STABLE
AS $function$
  select s ->> 'value', s ->> 'stage', x.n from core.types t, jsonb_array_elements(t.statuses) with ordinality x(s, n)
   where t.name = p_type
  union all
  select g, g, y.n from unnest(core.stages()) with ordinality y(g, n)
   where not exists (select 1 from core.types t where t.name = p_type and t.statuses <> '[]')
$function$;
