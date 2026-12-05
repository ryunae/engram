CREATE OR REPLACE FUNCTION manuscript.count(p_id bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select jsonb_build_object(
           'id', r.id, 'words', manuscript.words(r.body), 'chars', manuscript.chars(r.body),
           'total_words', x.words, 'total_chars', x.chars, 'docs', x.docs,
           'target', case when r.kind = 'project' then r.props -> 'draft_target' else r.props -> 'target_words' end,
           'chars_sp', manuscript.chars_sp(r.body), 'total_chars_sp', x.chars_sp,
           'target_chars', case when r.kind = 'note' then manuscript.target_chars(r.props, manuscript.episode_target(r.id)) end)
    from core.items r,
         lateral (select coalesce(sum(manuscript.words(i.body)), 0) as words, coalesce(sum(manuscript.chars(i.body)), 0) as chars,
                         coalesce(sum(manuscript.chars_sp(i.body)), 0) as chars_sp,
                         count(*) filter (where i.body <> '') as docs
                    from manuscript.tree(r.id) t join core.items i on i.id = t.id
                   where t.counted and i.kind = 'note') x
   where r.id = p_id
$function$;
