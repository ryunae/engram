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
                 -- 들어오는 연결은 상대 본문에서 이 항목을 부르는 줄(백링크 문맥). 그런 줄이 없으면 ctx 가 없다
                 || case when l.to_id = p_id then coalesce(
                      (select jsonb_build_object('ctx', c) from core.ref_line(i.body, p_id, me.names) c where c is not null), '{}') else '{}' end as v
            from (select array(select x from (select title from core.items where id = p_id
                                               union all select alias from core.aliases where item_id = p_id) n(x)
                                where x is not null and x <> '') as names) me
            cross join core.links l join core.link_kinds k on k.name = l.kind
            join core.state_at('infinity') i on i.id = case when l.from_id = p_id then l.to_id else l.from_id end
           where p_id in (l.from_id, l.to_id) and not (l.kind in ('area', 'with') and l.to_id = p_id)
             -- 작업일지는 그 일의 작업일지 칸에 나온다. 연결(백링크)에는 넣지 않는다
             and not (i.kind = 'log' and l.to_id = p_id)) x
$function$;
