-- 030: 항목을 완전히 지우고, 항목의 옛 변경 기록을 지운다.
-- 상태, 날짜, 시각, 담당은 변경 기록에만 있어서(core.state_at) 기록을 지울 때는 값마다 마지막 줄을 남긴다.
alter table core.purges add column kind text not null default 'document' check (kind in ('document', 'item', 'history'));

-- 아무도 가리키지 않게 된 원문과 그 벡터를 지운다. 표식 engram.purge 는 부른 쪽이 켠다.
create function core.drop_unused_documents(p_docs bigint[]) returns integer
language plpgsql as $$
declare v_gone bigint[];
begin
  v_gone := array(select d from unnest(p_docs) d
                   where not exists (select 1 from core.items i where i.document_id = d)
                     and not exists (select 1 from core.item_events e where e.document_id = d));
  delete from search.embeddings where document_id = any (v_gone);
  delete from core.documents where id = any (v_gone);
  return cardinality(v_gone);
end $$;

-- 결과 {"item", "items", "moved", "inside", "counts", "applied"}, 지웠으면 "purge_id". p_contents 가 true 면 프로젝트 안의
-- 항목까지 지우고, false 면 안의 항목은 인박스로 옮긴다. p_inside 를 주면 안의 항목 수가 그와 다를 때 지우지 않는다
-- (확인하는 사이 봇이 넣은 일을 모르고 지우지 않게). 원문은 다른 항목이 쓰지 않을 때만 지운다.
create function core.purge_item(
  p_host text, p_epoch integer, p_actor text, p_item_id bigint, p_contents boolean, p_inside integer, p_reason text, p_apply boolean
) returns jsonb
language plpgsql as $$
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
end $$;

-- 옛 변경 기록을 지운다. p_item_id 가 없으면 모든 항목이고 그때는 p_before 가 있어야 한다. p_before 가 있으면 그보다 앞선 줄만 본다.
-- 상태, 날짜, 시각, 담당은 값마다 가장 늦은 줄을 남기고, 남는 줄에서도 그 값만 남긴다. 그래서 지금 값은 바뀌지 않는다.
-- 항목의 마지막 줄(최근 활동 시각)과 태어난 원문이 아닌 가장 새 원문을 가리키는 줄(가져오기가 판을 알아보는 곳)도 빈 줄로 남긴다.
-- 결과 {"items", "counts", "applied"}, 지운 것이 있으면 "purge_id".
create function core.clear_history(
  p_host text, p_epoch integer, p_actor text, p_item_id bigint, p_before timestamptz, p_reason text, p_apply boolean
) returns jsonb
language plpgsql as $$
declare
  v_items bigint[]; v_keep jsonb; v_keys jsonb; v_slim jsonb; e record; v_removed text[] := '{}'; v_trimmed integer := 0; v_kept integer := 0;
  v_docs bigint[] := '{}'; v_hit bigint[] := '{}'; v_counts jsonb; v_purge bigint; v_root bigint; v_doc_actor text; v_doc_said_by text;
begin
  if p_item_id is null and p_before is null then raise exception 'kb_reject:invalid_change'; end if;
  if p_apply then
    perform pg_advisory_xact_lock(hashtext('core.purge'));
    perform core.gate(p_host, p_epoch);
    if not (select purge_open from kb.meta where singleton) then raise exception 'kb_reject:purge_closed'; end if;
  end if;
  if p_item_id is not null and not exists (select 1 from core.items where id = p_item_id) then raise exception 'kb_reject:not_found'; end if;
  v_items := array(select id from core.items where p_item_id is null or id = p_item_id order by id);
  if p_apply then perform 1 from core.items where id = any (v_items) for update; end if;

  select coalesce(jsonb_object_agg(x.at, x.keys), '{}') into v_keep
    from (select l.item_id || ':' || l.version as at, coalesce(jsonb_agg(l.key) filter (where l.key is not null), '[]') as keys
            from (select distinct on (i.item_id, k.key) i.item_id, i.version, k.key
                    from core.item_events i
                    cross join unnest(array['status', 'day', 'starts_at', 'ends_at', 'assignee']) as k(key)
                   where i.item_id = any (v_items) and i.changes_slim ? k.key
                   order by i.item_id, k.key, i.occurred_at desc, i.version desc) l
           group by l.item_id, l.version
          union
          select f.item_id || ':' || f.version, '[]'::jsonb
            from (select distinct on (i.item_id) i.item_id, i.version from core.item_events i
                   where i.item_id = any (v_items) order by i.item_id, i.occurred_at desc, i.version desc) f
          union
          select f.item_id || ':' || f.version, '[]'::jsonb
            from (select distinct on (i.item_id) i.item_id, i.version from core.item_events i join core.items t on t.id = i.item_id
                   where i.item_id = any (v_items) and i.document_id is distinct from t.document_id and i.document_id is not null
                   order by i.item_id, i.document_id desc) f) x;

  for e in select * from core.item_events
            where item_id = any (v_items) and (p_before is null or occurred_at < p_before)
            order by item_id, version loop
    v_keys := v_keep -> (e.item_id || ':' || e.version);
    if v_keys is null then
      v_removed := v_removed || (e.item_id || ':' || e.version);
      v_hit := v_hit || e.item_id;
      if e.document_id is not null then v_docs := v_docs || e.document_id; end if;
    else
      v_kept := v_kept + 1;
      select coalesce(jsonb_object_agg(k, e.changes -> k), '{}') into v_slim from jsonb_array_elements_text(v_keys) k;
      if v_slim <> e.changes then
        v_trimmed := v_trimmed + 1;
        v_hit := v_hit || e.item_id;
        if p_apply then
          perform set_config('engram.purge', txid_current()::text, true);
          delete from core.item_events where item_id = e.item_id and version = e.version;
          perform set_config('engram.purge', '', true);
          insert into core.item_events (item_id, version, actor, document_id, received_at, occurred_at, changes)
          values (e.item_id, e.version, e.actor, e.document_id, e.received_at, e.occurred_at, v_slim);
        end if;
      end if;
    end if;
  end loop;

  v_docs := array(select distinct d from unnest(v_docs) d);
  v_counts := jsonb_build_object(
    'items', (select count(distinct h) from unnest(v_hit) h), 'item_events', cardinality(v_removed), 'trimmed', v_trimmed, 'kept', v_kept,
    'documents', (select count(*) from unnest(v_docs) d
                   where not exists (select 1 from core.items i where i.document_id = d)
                     and not exists (select 1 from core.item_events x where x.document_id = d and not (x.item_id || ':' || x.version = any (v_removed)))));

  if p_apply and (cardinality(v_removed) > 0 or v_trimmed > 0) then
    perform set_config('engram.purge', txid_current()::text, true);
    delete from core.item_events x where x.item_id || ':' || x.version = any (v_removed);
    perform core.drop_unused_documents(v_docs);
    perform set_config('engram.purge', '', true);
    select i.document_id, d.actor, d.said_by into v_root, v_doc_actor, v_doc_said_by
      from core.items i join core.documents d on d.id = i.document_id where i.id = p_item_id;
    insert into core.purges (kind, document_id, document_actor, document_said_by, item_ids, counts, actor, reason)
    values ('history', coalesce(v_root, 0), coalesce(v_doc_actor, p_actor), coalesce(v_doc_said_by, 'user'),
            array(select distinct h from unnest(v_hit) h order by h), v_counts, p_actor, p_reason)
    returning id into v_purge;
  end if;
  return jsonb_build_object('items', (v_counts ->> 'items')::integer, 'counts', v_counts, 'applied', p_apply)
         || case when v_purge is not null then jsonb_build_object('purge_id', v_purge) else '{}' end;
end $$;

create or replace function core.change_row(p_ord integer, p_id bigint, p_version integer) returns jsonb
language sql stable as $$
  select case p_ord
    when 0 then (select jsonb_build_object('type', 'document', 'received_at', d.received_at, 'occurred_at', d.occurred_at,
                                           'actor', d.actor, 'document_id', d.id, 'said_by', d.said_by, 'text', left(d.text, 301))
                   from core.documents d where d.id = p_id)
    when 1 then (select jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                           'actor', e.actor, 'item_id', e.item_id, 'kind', i.kind, 'title', i.title,
                                           'version', e.version, 'document_id', e.document_id, 'said_by', d.said_by,
                                           'changes', (e.changes_slim - 'project_id')
                                             || jsonb_strip_nulls(jsonb_build_object('body', left(e.changes ->> 'body', 301)))
                                             || case when e.changes_slim ? 'project_id' then jsonb_build_object('project',
                                                  (select p.title from core.items p where p.id = (e.changes_slim ->> 'project_id')::bigint))
                                                else '{}' end)
                   from core.item_events e join core.items i on i.id = e.item_id
                   left join core.documents d on d.id = e.document_id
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
                                           'changes', jsonb_build_object(case e.op when 'add' then 'area' else 'area_removed' end, a.title))
                   from core.link_events e join core.items i on i.id = e.from_id join core.items a on a.id = e.to_id
                  where e.link_id = p_id and e.op = case p_version when 1 then 'add' else 'remove' end)
  end
$$;
