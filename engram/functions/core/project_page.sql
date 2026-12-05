CREATE OR REPLACE FUNCTION core.project_page(p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare v jsonb; v_ids bigint[] := array(select core.member_ids(p_id));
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
                                                                'stage', core.stage_of(qi.type, q.status)) order by q.title, q.id), '[]')
                     from (select distinct x.from_id from core.links x where x.to_id = p.id and x.kind in ('parent', 'area')) l
                     join s q on q.id = l.from_id join core.items qi on qi.id = q.id
                    where q.kind = 'project')),
    'notes', (select coalesce(jsonb_agg(to_jsonb(n) || jsonb_build_object('said_by', d.said_by) order by n.occurred_at desc, n.id desc), '[]')
                from s n left join core.documents d on d.id = n.document_id
               where n.kind = 'note' and n.status = 'active' and n.id = any (v_ids) and not '작업일지' = any (n.tags)),
    'journal', (select coalesce(jsonb_agg(to_jsonb(n) || jsonb_build_object('said_by', d.said_by) order by n.occurred_at desc, n.id desc), '[]')
                  from (select * from s n where n.kind = 'note' and n.status = 'active' and n.id = any (v_ids) and '작업일지' = any (n.tags)
                         order by n.occurred_at desc, n.id desc limit 10) n
                  left join core.documents d on d.id = n.document_id),
    'events', (select coalesce(jsonb_agg(to_jsonb(n) order by n.day desc, n.id desc), '[]')
                 from (select * from s n where n.kind = 'event' and n.status = 'active' and n.id = any (v_ids)
                        order by n.day desc, n.id desc limit 50) n),
    'links', core.links_of(p.id))
    || (select jsonb_object_agg(st, '[]'::jsonb) from unnest(core.statuses('task', null)) st)
    || coalesce((select jsonb_object_agg(g.status, g.items) from (
                   select t.status, jsonb_agg(to_jsonb(t) order by t.day nulls last, t.id) as items
                     from s t where t.kind = 'task' and t.id = any (v_ids) group by t.status) g), '{}')
    into v
    from s p join core.items i on i.id = p.id
   where p.id = p_id and p.kind = 'project';
  if v is null then raise exception 'kb_reject:not_found'; end if;
  return v;
end $function$;
