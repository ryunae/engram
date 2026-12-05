CREATE OR REPLACE FUNCTION core.purge_document(p_host text, p_epoch integer, p_actor text, p_document_id bigint, p_reason text, p_apply boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare v_items bigint[]; v_entangled jsonb; v_counts jsonb; v_purge bigint; v_doc_actor text; v_doc_said_by text;
begin
  if p_apply then
    -- ponytail: 같은 연결을 나눈 두 원문을 함께 지울 때 행 수를 겹쳐 세지 않게 지우기를 잠금 하나로 줄 세운다. 쓰기는 이 잠금을 잡지 않는다. 지우기가 잦아지면 원문별 잠금으로 바꾼다.
    perform pg_advisory_xact_lock(hashtext('core.purge'));
    perform kb.assert_writable(p_host, p_epoch);
    if not (select purge_open from kb.meta where singleton) then raise exception 'kb_reject:purge_closed'; end if;
  end if;
  if not exists (select 1 from core.documents where id = p_document_id) then raise exception 'kb_reject:not_found'; end if;

  v_items := array(select id from core.items where document_id = p_document_id order by id);
  if p_apply then
    -- 원문과 그 항목을 잠근 뒤에 얽힘과 행 수를 센다. 먼저 커밋된 행은 아래에서 보이고, 새로 가리키려는 행은
    -- 외래키 검사에서 이 트랜잭션을 기다렸다가 실패한다. 같은 원문을 먼저 지운 요청이 있었으면 여기서 0행이다.
    select actor, said_by into v_doc_actor, v_doc_said_by from core.documents where id = p_document_id for update;
    if not found then raise exception 'kb_reject:not_found'; end if;
    perform 1 from core.items where id = any (v_items) for update;
  end if;
  select coalesce(jsonb_agg(jsonb_build_object('item_id', x.item_id, 'why', x.why) order by x.item_id, x.why), '[]')
    into v_entangled
    from (select e.item_id, 'event_on_other_item' as why from core.item_events e
           where e.document_id = p_document_id and e.item_id <> all (v_items)
          union
          select i.id, 'project_of' from core.items i
           where i.project_id = any (v_items) and i.id <> all (v_items)
          union
          select l.from_id, 'parent_of' from core.links l
           where l.kind = 'parent' and l.to_id = any (v_items) and l.from_id <> all (v_items)
          union
          select l.from_id, 'area_of' from core.links l
           where l.kind = 'area' and l.to_id = any (v_items) and l.from_id <> all (v_items)) x;
  v_counts := jsonb_build_object(
    'items', cardinality(v_items),
    'item_events', (select count(*) from core.item_events where item_id = any (v_items)),
    'links', (select count(*) from core.links where from_id = any (v_items) or to_id = any (v_items)),
    'link_events', (select count(*) from core.link_events where from_id = any (v_items) or to_id = any (v_items)),
    'aliases', (select count(*) from core.aliases where item_id = any (v_items)),
    'alias_events', (select count(*) from core.alias_events where item_id = any (v_items)),
    'embeddings', (select count(*) from search.embeddings where document_id = p_document_id));

  if p_apply then
    if v_entangled <> '[]' then raise exception 'kb_reject:purge_entangled'; end if;
    perform set_config('engram.purge', txid_current()::text, true);
    delete from search.embeddings where document_id = p_document_id;
    delete from core.link_events where from_id = any (v_items) or to_id = any (v_items);
    delete from core.links where from_id = any (v_items) or to_id = any (v_items);
    delete from core.alias_events where item_id = any (v_items);
    delete from core.aliases where item_id = any (v_items);
    delete from core.item_events where item_id = any (v_items);
    delete from core.items where id = any (v_items);
    delete from core.documents where id = p_document_id;
    -- 부른 쪽 트랜잭션의 나머지는 다시 막는다.
    perform set_config('engram.purge', '', true);
    insert into core.purges (document_id, document_actor, document_said_by, item_ids, counts, actor, reason)
    values (p_document_id, v_doc_actor, v_doc_said_by, v_items, v_counts, p_actor, p_reason)
    returning id into v_purge;
  end if;
  return jsonb_build_object('document_id', p_document_id, 'items', to_jsonb(v_items), 'counts', v_counts,
                            'entangled', v_entangled, 'applied', p_apply)
         || case when p_apply then jsonb_build_object('purge_id', v_purge) else '{}' end;
end $function$;
