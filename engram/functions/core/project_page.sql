CREATE OR REPLACE FUNCTION core.project_page(p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare v jsonb; v_ids bigint[] := array(select core.member_ids(p_id));
  -- 큰 영역의 일이 어느 작은 영역 것인지(id → 이름). 자식 영역이 없으면 빈 묶음이다
  v_sub jsonb := (select coalesce(jsonb_object_agg(m.id, c.title), '{}')
                    from core.area_scope(p_id) a(id) join core.items c on c.id = a.id and a.id <> p_id
                    cross join lateral core.member_ids(a.id) m(id));
begin
  perform set_config('TimeZone', core.tz(), true);
  with s as not materialized (select * from core.state_at('infinity'))
  select jsonb_build_object(
    'project', jsonb_build_object(
      'id', p.id, 'name', p.title, 'subkind', i.subkind, 'type', i.type, 'status', p.status,
      'stage', core.stage_of(i.type, p.status), 'due', p.day, 'summary', p.body, 'props', i.props, 'version', p.version,
      'areas', core.areas_of(p.id),
      'aliases', (select coalesce(jsonb_agg(a.alias order by a.alias), '[]') from core.aliases a
                   where a.item_id = p.id and core.norm_name(a.alias) <> core.norm_name(p.title)),
      'parent', (select jsonb_build_object('id', q.id, 'name', q.title, 'subkind', q.subkind)
                   from core.links l join core.items q on q.id = l.to_id where l.from_id = p.id and l.kind = 'parent'),
      'children', (select coalesce(jsonb_agg(jsonb_build_object('id', q.id, 'name', q.title, 'subkind', qi.subkind, 'status', q.status,
                                                                'stage', core.stage_of(qi.type, q.status))
                                                  -- 자식 영역은 남은 일 수를 같이 싣는다(큰 영역 머리의 「작은 영역」 줄)
                                                  || case when qi.subkind = 'area' then jsonb_build_object('open',
                                                       (select count(*) from core.member_ids(q.id) m(id) join s t on t.id = m.id
                                                         where t.kind = 'task' and t.status in ('todo', 'blocked'))) else '{}' end
                                                  order by q.title, q.id), '[]')
                     from (select distinct x.from_id from core.links x where x.to_id = p.id and x.kind in ('parent', 'area')) l
                     join s q on q.id = l.from_id join core.items qi on qi.id = q.id
                    where q.kind = 'project')),
    'notes', (select coalesce(jsonb_agg(to_jsonb(n) || jsonb_build_object('said_by', d.said_by) order by n.occurred_at desc, n.id desc), '[]')
                from s n left join core.documents d on d.id = n.document_id
               where n.kind = 'note' and n.status = 'active' and n.id = any (v_ids)),
    'journal', (select coalesce(jsonb_agg(to_jsonb(n) || jsonb_build_object('said_by', d.said_by) order by n.occurred_at desc, n.id desc), '[]')
                  from (select * from s n where n.kind = 'log' and n.status = 'active' and n.id = any (v_ids)
                         order by n.occurred_at desc, n.id desc limit 10) n
                  left join core.documents d on d.id = n.document_id),
    'events', (select coalesce(jsonb_agg(to_jsonb(n) order by n.day desc, n.id desc), '[]')
                 from (select * from s n where n.kind = 'event' and n.status = 'active' and n.id = any (v_ids)
                        order by n.day desc, n.id desc limit 50) n),
    'links', core.links_of(p.id))
    || (select jsonb_object_agg(st, '[]'::jsonb) from unnest(core.statuses('task', null)) st)
    || coalesce((select jsonb_object_agg(g.status, g.items) from (
                   select t.status, jsonb_agg(to_jsonb(t) || jsonb_strip_nulls(jsonb_build_object('sub_area', v_sub -> t.id::text))
                                              order by t.day nulls last, t.id) as items
                     from s t where t.kind = 'task' and t.id = any (v_ids) group by t.status) g), '{}')
    into v
    from s p join core.items i on i.id = p.id
   where p.id = p_id and p.kind = 'project';
  if v is null then raise exception 'kb_reject:not_found'; end if;
  return v;
end $function$;
