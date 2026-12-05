CREATE OR REPLACE FUNCTION manuscript.books()
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  return jsonb_build_object('items', (
    with b as materialized (
      select p.id, p.title, p.props, manuscript.episode_target(p.id) as target
        from core.items p where p.kind = 'project' and p.type = '원고'),
    n as materialized (
      select b.id as book, i.id, i.title, coalesce(i.props ->> 'scene_status', '') as scene_status,
             coalesce(i.props ->> 'role', '') = 'episode' as episode,
             coalesce(i.props ->> 'role', '') in ('episode', 'scene') as writing,
             manuscript.chars_sp(i.body) as chars_sp, manuscript.target_chars(i.props, b.target) as target,
             (select max(e.received_at) from core.item_events e where e.item_id = i.id) as edited_at
        from b, lateral manuscript.tree(b.id) t join core.items i on i.id = t.id
       where t.counted and i.kind = 'note')
    select coalesce(jsonb_agg(jsonb_build_object(
             'id', b.id, 'name', b.title, 'notes', b.props -> 'notes',
             'episodes', a.episodes, 'episodes_full', a.episodes_full, 'total_chars_sp', a.total_chars_sp,
             'by_status', st.by_status, 'edited_at', a.edited_at, 'edited', last.edited)
             order by a.edited_at desc nulls last, b.id desc), '[]')
      from b,
           lateral (select count(*) filter (where n.episode) as episodes,
                           count(*) filter (where n.episode and n.chars_sp >= n.target) as episodes_full,
                           coalesce(sum(n.chars_sp), 0) as total_chars_sp, max(n.edited_at) as edited_at
                      from n where n.book = b.id) a,
           lateral (select coalesce(jsonb_object_agg(x.scene_status, x.c), '{}') as by_status
                      from (select n.scene_status, count(*) as c from n where n.book = b.id and n.writing group by 1) x) st,
           lateral (select (select jsonb_build_object('id', n.id, 'title', n.title) from n
                             where n.book = b.id and n.edited_at is not null
                             order by n.edited_at desc, n.id desc limit 1) as edited) last));
end $function$;
