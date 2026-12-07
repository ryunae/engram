CREATE OR REPLACE FUNCTION core.with_of(p_id bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(jsonb_agg(jsonb_build_object('id', w.id, 'name', w.title, 'subkind', w.subkind, 'link_id', l.id)
                            order by w.title collate "C", w.id), '[]')
    from core.links l join core.items w on w.id = l.to_id
   where l.from_id = p_id and l.kind = 'with'
$function$;
