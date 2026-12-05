CREATE OR REPLACE FUNCTION manuscript.sheets(p_root bigint, p_from bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(jsonb_agg(jsonb_build_object(
           'id', i.id, 'title', i.title, 'version', i.version, 'role', i.props -> 'role',
           'summary', manuscript.first_line(i.body, 120), 'chars', manuscript.chars(i.body),
           'linked', (select jsonb_build_object('link', l.id, 'kind', l.kind) from core.links l
                       where l.from_id = p_from and l.to_id = i.id and l.kind in ('cast', 'setting', 'bookmark')
                       order by array_position(array['cast', 'setting', 'bookmark'], l.kind::text), l.id limit 1)) order by t.path), '[]')
    from manuscript.tree(p_root) t join core.items i on i.id = t.id join core.state_at('infinity') s on s.id = i.id
   where t.id <> p_root and i.kind = 'note' and manuscript.is_sheet(i.props) and coalesce(s.status, '') <> 'cancelled'
$function$;
