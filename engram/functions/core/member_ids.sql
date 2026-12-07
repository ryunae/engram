CREATE OR REPLACE FUNCTION core.member_ids(p_id bigint)
 RETURNS SETOF bigint
 LANGUAGE sql
 STABLE
AS $function$
  select i.id from core.items i where i.project_id = p_id
  union
  select l.from_id from core.links l join core.items i on i.id = l.from_id
   where l.to_id = p_id and l.kind = 'area' and i.kind <> 'project'
  union
  select i.id from core.links l join core.items a on a.id = l.to_id and a.subkind = 'area'
    join core.items i on i.project_id = l.from_id
   where l.to_id = p_id and l.kind in ('area', 'parent')
  union
  select l.from_id from core.links l where l.to_id = p_id and l.kind = 'with'
$function$;
