CREATE OR REPLACE FUNCTION manuscript.children(p_parent bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare par core.items; v_book numeric;
begin
  select * into par from core.items where id = p_parent;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_book := manuscript.episode_target(p_parent);
  return jsonb_build_object(
    'parent', jsonb_build_object('id', par.id, 'kind', par.kind, 'title', par.title, 'version', par.version),
    'items', (select coalesce(jsonb_agg(jsonb_build_object(
                'id', i.id, 'link', k.link, 'n', k.n, 'pos', k.pos, 'title', i.title, 'version', i.version, 'status', s.status,
                'role', i.props -> 'role', 'synopsis', i.props -> 'synopsis', 'label', i.props -> 'label',
                'scene_status', i.props -> 'scene_status', 'include', i.props -> 'include',
                'words', manuscript.words(i.body), 'target', i.props -> 'target_words',
                'kids', (select count(*) from core.links l where l.to_id = i.id and l.kind = 'in'),
                'chars_sp', manuscript.chars_sp(i.body), 'episode_no', i.props -> 'episode_no',
                'target_chars', manuscript.target_chars(i.props, v_book)) order by k.pos), '[]')
                from manuscript.kids(p_parent) k join core.items i on i.id = k.id
                join core.state_at('infinity') s on s.id = i.id));
end $function$;
