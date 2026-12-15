CREATE OR REPLACE FUNCTION core.links_of(p_id bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select jsonb_build_object('out', coalesce(jsonb_agg(x.v order by x.kind, x.id) filter (where x.out), '[]'),
                            'in', coalesce(jsonb_agg(x.v order by x.kind, x.id) filter (where not x.out), '[]'))
    from (select l.id, l.kind, l.from_id = p_id as out,
                 jsonb_build_object('id', l.id, 'kind', l.kind, 'props', l.props,
                                    'label', case when l.from_id = p_id then k.label else k.inverse_label end,
                                    'item', jsonb_build_object('id', i.id, 'kind', i.kind, 'title', i.title, 'status', i.status,
                                                                -- 본문의 [[별칭]]·[[옛 제목]] 도 화면에서 링크가 되게(item.rs wiki_targets)
                                                                'aliases', (select coalesce(jsonb_agg(a.alias order by a.alias collate "C"), '[]')
                                                                              from core.aliases a where a.item_id = i.id)))
                 -- 들어오는 연결은 상대 본문에서 이 항목을 부르는 블록들(백링크 문맥, 앞 3곳)과 모든 곳의 수. 그런 곳이 없으면 둘 다 없다
                 || case when l.to_id = p_id then coalesce(
                      (select jsonb_build_object('ctx', r -> 'blocks', 'ctx_count', r -> 'count')
                         from core.ref_blocks(i.body, p_id, me.names) r where r is not null), '{}')
                      -- 백링크 줄에 적는 상대 항목의 날짜. 날짜가 없는 항목에는 칸도 없다
                      || case when i.day is not null then jsonb_build_object('day', i.day) else '{}' end else '{}' end as v
            from (select array(select x from (select title from core.items where id = p_id
                                               union all select alias from core.aliases where item_id = p_id) n(x)
                                where x is not null and x <> '') as names) me
            cross join core.links l join core.link_kinds k on k.name = l.kind
            join core.state_at('infinity') i on i.id = case when l.from_id = p_id then l.to_id else l.from_id end
           where p_id in (l.from_id, l.to_id) and not (l.kind in ('area', 'with') and l.to_id = p_id)
             -- 작업일지는 그 일의 작업일지 칸에 나온다. 연결(백링크)에는 넣지 않는다
             and not (i.kind = 'log' and l.to_id = p_id)) x
$function$;
