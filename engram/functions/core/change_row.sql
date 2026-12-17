CREATE OR REPLACE FUNCTION core.change_row(p_ord integer, p_id bigint, p_version integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select case p_ord
    when 0 then (select jsonb_build_object('type', 'document', 'received_at', d.received_at, 'occurred_at', d.occurred_at,
                                           'actor', d.actor, 'document_id', d.id, 'said_by', d.said_by, 'text', left(d.text, 301))
                   from core.documents d where d.id = p_id)
    when 1 then (select jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                           'actor', e.actor, 'item_id', e.item_id, 'kind', i.kind, 'title', i.title,
                                           'version', e.version, 'document_id', e.document_id, 'said_by', d.said_by,
                                           'project', case when pj.id is not null then jsonb_build_object('id', pj.id, 'title', pj.title) end,
                                           'changes', (e.changes_slim - 'project_id')
                                             || jsonb_strip_nulls(jsonb_build_object('body', left(e.changes ->> 'body', 301)))
                                             || case when e.changes_slim ? 'project_id' then jsonb_build_object('project',
                                                  (select p.title from core.items p where p.id = (e.changes_slim ->> 'project_id')::bigint))
                                                else '{}' end)
                   from core.item_events e join core.items i on i.id = e.item_id
                   left join core.documents d on d.id = e.document_id
                   left join core.items pj on pj.id = i.project_id
                  where e.item_id = p_id and e.version = p_version)
    when 2 then (select jsonb_build_object('type', 'purge', 'received_at', x.purged_at, 'occurred_at', x.purged_at,
                                           'actor', x.document_actor, 'said_by', x.document_said_by, 'purged_by', x.actor,
                                           'document_id', x.document_id, 'items', cardinality(x.item_ids), 'reason', x.reason,
                                           'purge_id', x.id)
                         || case when x.kind = 'document' then '{}'::jsonb else jsonb_build_object('what', x.kind) end
                   from core.purges x where x.id = p_id)
    when 3 then (select jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                           'actor', e.actor, 'item_id', e.from_id, 'kind', i.kind, 'title', i.title,
                                           'version', i.version, 'document_id', null, 'said_by', null,
                                           'project', case when pj.id is not null then jsonb_build_object('id', pj.id, 'title', pj.title) end,
                                           'changes', jsonb_build_object(case e.op when 'add' then 'area' else 'area_removed' end, a.title))
                   from core.link_events e join core.items i on i.id = e.from_id join core.items a on a.id = e.to_id
                   left join core.items pj on pj.id = i.project_id
                  where e.link_id = p_id and e.op = case p_version when 1 then 'add' else 'remove' end)
  end
$function$;
