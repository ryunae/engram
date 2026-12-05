CREATE OR REPLACE FUNCTION core.purge_item(p_host text, p_epoch integer, p_actor text, p_item_id bigint, p_contents boolean, p_inside integer, p_reason text, p_apply boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_root core.items; v_items bigint[]; v_moved bigint[]; v_inside integer; v_docs bigint[]; v_counts jsonb; v_purge bigint;
  v_doc_actor text; v_doc_said_by text; m record;
begin
  if p_apply then
    perform pg_advisory_xact_lock(hashtext('core.purge'));
    perform core.gate(p_host, p_epoch);
    if not (select purge_open from kb.meta where singleton) then raise exception 'kb_reject:purge_closed'; end if;
    select * into v_root from core.items where id = p_item_id for update;
  else
    select * into v_root from core.items where id = p_item_id;
  end if;
  if not found then raise exception 'kb_reject:not_found'; end if;

  if p_apply then perform 1 from core.items where project_id = p_item_id for update; end if;
  select count(*) into v_inside from core.items where project_id = p_item_id;
  if p_apply and p_contents and p_inside is not null and p_inside <> v_inside then raise exception 'kb_reject:purge_changed'; end if;
  v_items := array[p_item_id] || case when p_contents then array(select id from core.items where project_id = p_item_id order by id)
                                      else '{}'::bigint[] end;
  v_moved := array(select id from core.items where project_id = p_item_id and id <> all (v_items) order by id);

  v_docs := array(select distinct x.d from (select document_id as d from core.items where id = any (v_items)
                                            union select document_id from core.item_events
                                                   where item_id = any (v_items) and document_id is not null) x);
  v_counts := jsonb_build_object(
    'items', cardinality(v_items),
    'item_events', (select count(*) from core.item_events where item_id = any (v_items)),
    'links', (select count(*) from core.links where from_id = any (v_items) or to_id = any (v_items)),
    'link_events', (select count(*) from core.link_events where from_id = any (v_items) or to_id = any (v_items)),
    'aliases', (select count(*) from core.aliases where item_id = any (v_items)),
    'alias_events', (select count(*) from core.alias_events where item_id = any (v_items)),
    'documents', (select count(*) from unnest(v_docs) d
                   where not exists (select 1 from core.items i where i.document_id = d and i.id <> all (v_items))
                     and not exists (select 1 from core.item_events e where e.document_id = d and e.item_id <> all (v_items))),
    'embeddings', (select count(*) from search.embeddings s where s.document_id = any (v_docs)
                     and not exists (select 1 from core.items i where i.document_id = s.document_id and i.id <> all (v_items))
                     and not exists (select 1 from core.item_events e where e.document_id = s.document_id and e.item_id <> all (v_items))));

  if p_apply then
    for m in select id, version from core.items where id = any (v_moved) order by id loop
      perform core.update_item(p_host, p_epoch, p_actor, m.id, m.version, '{"project_id": null}'::jsonb, null, null, null);
    end loop;
    select actor, said_by into v_doc_actor, v_doc_said_by from core.documents where id = v_root.document_id;
    perform set_config('engram.purge', txid_current()::text, true);
    delete from core.link_events where from_id = any (v_items) or to_id = any (v_items);
    delete from core.links where from_id = any (v_items) or to_id = any (v_items);
    delete from core.alias_events where item_id = any (v_items);
    delete from core.aliases where item_id = any (v_items);
    delete from core.item_events where item_id = any (v_items);
    delete from core.items where id = any (v_items);
    perform core.drop_unused_documents(v_docs);
    perform set_config('engram.purge', '', true);
    insert into core.purges (kind, document_id, document_actor, document_said_by, item_ids, counts, actor, reason)
    values ('item', v_root.document_id, v_doc_actor, v_doc_said_by, v_items, v_counts, p_actor, p_reason)
    returning id into v_purge;
  end if;
  return jsonb_build_object('item', jsonb_build_object('id', v_root.id, 'kind', v_root.kind, 'subkind', v_root.subkind, 'title', v_root.title),
                            'items', to_jsonb(v_items), 'moved', to_jsonb(v_moved), 'inside', v_inside,
                            'counts', v_counts, 'applied', p_apply)
         || case when p_apply then jsonb_build_object('purge_id', v_purge) else '{}' end;
end $function$;
