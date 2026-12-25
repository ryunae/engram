CREATE OR REPLACE FUNCTION core.clear_history(p_host text, p_epoch integer, p_actor text, p_item_id bigint, p_before timestamp with time zone, p_reason text, p_apply boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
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
                    cross join unnest(array['status', 'day', 'starts_at', 'ends_at', 'assignee', 'end_day', 'repeat', 'tz']) as k(key)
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
          -- 다시 넣는 줄도 지우기 표시 안에서 넣는다(core.memory_confirm 이 주인 아닌 상태 바꾸기로 보지 않게). 묶음 번호도 그대로다
          insert into core.item_events (item_id, version, actor, document_id, received_at, occurred_at, changes, set_id)
          values (e.item_id, e.version, e.actor, e.document_id, e.received_at, e.occurred_at, v_slim, e.set_id);
          perform set_config('engram.purge', '', true);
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
end $function$;
