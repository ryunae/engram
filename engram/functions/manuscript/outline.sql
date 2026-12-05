CREATE OR REPLACE FUNCTION manuscript.outline(p_root bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare root core.items; v_book numeric;
begin
  perform set_config('TimeZone', core.tz(), true);
  select * into root from core.items where id = p_root;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if root.kind <> 'project' or root.type is null or root.type not in ('원고', manuscript.shelf_frame()) then raise exception 'kb_reject:not_manuscript'; end if;
  v_book := manuscript.episode_target(p_root);
  return jsonb_build_object(
    'root', jsonb_build_object('id', root.id, 'title', root.title, 'version', root.version),
    'items', (select coalesce(jsonb_agg(jsonb_build_object(
                'id', i.id, 'parent', t.parent, 'depth', t.depth, 'pos', t.pos, 'title', i.title, 'version', i.version, 'status', s.status,
                'role', i.props -> 'role', 'synopsis', i.props -> 'synopsis', 'scene_status', i.props -> 'scene_status',
                'label', i.props -> 'label', 'include', i.props -> 'include', 'pov', i.props -> 'pov', 'place', i.props -> 'place',
                'episode_no', i.props -> 'episode_no', 'chars_sp', manuscript.chars_sp(i.body),
                'target_chars', manuscript.target_chars(i.props, v_book), 'published_at', i.props -> 'published_at',
                'kids', (select count(*) from core.links l where l.to_id = i.id and l.kind = 'in'),
                'counted', t.counted,
                'edited_at', (select max(e.received_at) from core.item_events e where e.item_id = i.id),
                'cast', (select coalesce(jsonb_agg(l.to_id order by l.id), '[]') from core.links l
                          where l.from_id = i.id and l.kind = 'cast'),
                'setting', (select coalesce(jsonb_agg(l.to_id order by l.id), '[]') from core.links l
                             where l.from_id = i.id and l.kind = 'setting')) order by t.path), '[]')
                from (select x.*, row_number() over (partition by x.parent order by x.path) as pos
                        from manuscript.tree(p_root) x where x.id <> p_root) t
                join core.items i on i.id = t.id
                join core.state_at('infinity') s on s.id = i.id));
end $function$;
