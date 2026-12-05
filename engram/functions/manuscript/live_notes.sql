CREATE OR REPLACE FUNCTION manuscript.live_notes(p_root bigint)
 RETURNS TABLE(id bigint, path numeric[])
 LANGUAGE plpgsql
 STABLE
AS $function$
declare root core.items;
begin
  select * into root from core.items i where i.id = p_root;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if root.kind <> 'project' or (root.type is distinct from '원고' and root.type is distinct from manuscript.shelf_frame()) then
    raise exception 'kb_reject:not_manuscript';
  end if;
  return query
    with recursive t (id, path) as (
      select p_root, '{}'::numeric[]
      union all
      select l.from_id, t.path || coalesce(manuscript.n_of(l.props), 'infinity') || l.id::numeric
        from t join core.links l on l.to_id = t.id and l.kind = 'in'
               left join core.state_at('infinity') s on s.id = l.from_id
       where coalesce(s.status, '') <> 'cancelled')
    select t.id, t.path from t join core.items i on i.id = t.id
     where t.id <> p_root and i.kind = 'note' and i.type is not distinct from manuscript.note_frame();
end $function$;
