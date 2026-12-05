CREATE OR REPLACE FUNCTION manuscript.library(p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare it core.items; root core.items; v_from bigint;
begin
  select * into it from core.items where id = p_id;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if it.kind not in ('note', 'project') then raise exception 'kb_reject:not_manuscript'; end if;
  with recursive up (id) as (select p_id union all select l.to_id from core.links l join up on l.from_id = up.id and l.kind = 'in')
  select i.* into root from up u join core.items i on i.id = u.id
   where not exists (select 1 from core.links l where l.from_id = u.id and l.kind = 'in');
  v_from := case when it.kind = 'note' then p_id end;
  if root.kind <> 'project' then
    return jsonb_build_object('id', p_id, 'book', null, 'libraries', '[]'::jsonb, 'local', '[]'::jsonb);
  end if;
  return jsonb_build_object(
    'id', p_id,
    'book', jsonb_build_object('id', root.id, 'title', root.title, 'type', root.type),
    'libraries', (select coalesce(jsonb_agg(jsonb_build_object(
                           'id', b.id, 'title', b.title, 'version', b.version, 'link', l.id,
                           'books', (select coalesce(jsonb_agg(jsonb_build_object('id', o.id, 'title', o.title) order by o.id), '[]')
                                       from core.links ol join core.items o on o.id = ol.from_id
                                      where ol.to_id = b.id and ol.kind = 'bookmark' and o.kind = 'project' and o.id <> root.id),
                           'sheets', manuscript.sheets(b.id, v_from)) order by l.id), '[]')
                    from core.links l join core.items b on b.id = l.to_id
                   where l.from_id = root.id and l.kind = 'bookmark' and b.kind = 'project'
                     and b.type is not distinct from manuscript.shelf_frame()),
    'local', case when root.type is not distinct from manuscript.shelf_frame() then '[]'::jsonb else manuscript.sheets(root.id, v_from) end);
end $function$;
