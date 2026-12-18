CREATE OR REPLACE FUNCTION core.areas_of(p_id bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(jsonb_agg(jsonb_build_object('id', w.id, 'name', w.name, 'link_id', w.link_id, 'via', w.via,
                                     'parent', (select jsonb_build_object('id', b.id, 'name', b.title) from core.links l
                                                  join core.items b on b.id = l.to_id and b.subkind = 'area'
                                                 where l.from_id = w.id and l.kind = 'parent')) order by w.name, w.id), '[]')
    from (select distinct on (a.id) a.id, a.title as name, x.link_id, x.via
            from (select l.to_id as id, l.id as link_id, null::text as via, 0 as ord from core.links l
                   where l.from_id = p_id and l.kind = 'area'
                  union all
                  select i.project_id, null, null, 1 from core.items i where i.id = p_id
                  union all
                  select l.to_id, null, null, 1 from core.links l where l.from_id = p_id and l.kind = 'parent'
                  union all
                  select l.to_id, null, p.title, 2 from core.items i join core.items p on p.id = i.project_id
                    join core.links l on l.from_id = p.id and l.kind in ('area', 'parent')
                   where i.id = p_id) x
            join core.items a on a.id = x.id and a.subkind = 'area'
           order by a.id, x.ord) w
$function$;
