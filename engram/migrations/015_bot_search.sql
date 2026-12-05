create or replace function search.find_items(p_query text, p_limit integer)
returns table (item_id bigint, document_id bigint, title text, document_text text, score double precision)
language plpgsql stable as $$
declare
  raw text := btrim(p_query);
  cleaned text := btrim(regexp_replace(raw, '[?"]', '', 'g'));
  q text;
  n integer := least(greatest(coalesce(p_limit, 200), 1), 200);
begin
  if raw is null or raw = '' or cleaned is null or cleaned = '' then
    raise exception 'kb_reject:empty_query';
  end if;
  q := pgroonga_query_escape(cleaned);
  return query execute $sql$
    with hit as (
      select d.id as document_id, d.text as document_text,
             pgroonga_score(d.tableoid, d.ctid)::double precision as score
        from core.documents d
       where d.text &@~ $1
    ),
    linked as (
      select h.document_id, h.document_text, h.score, i.id as item_id, i.title
        from hit h
        join core.items i on i.document_id = h.document_id
      union
      select h.document_id, h.document_text, h.score, i.id, i.title
        from hit h
        join core.item_events e on e.document_id = h.document_id
        join core.items i on i.id = e.item_id
       where e.document_id is not null
    ),
    picked as (
      select l.document_id
        from linked l
       group by l.document_id
       order by max(l.score) desc, l.document_id desc
       limit $2
    )
    select l.item_id, l.document_id, l.title, l.document_text, l.score
      from linked l
      join picked p on p.document_id = l.document_id
     order by l.score desc, l.document_id desc, l.item_id
  $sql$ using q, n;
end $$;

create or replace function core.update_item(
  p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_expected_version integer, p_changes jsonb,
  p_occurred_at text, p_source_key text, p_text text
) returns jsonb
language plpgsql as $$
declare
  it core.items; v_type text; v_sub text; v_req jsonb; v_occ timestamptz; v_sha text; v_old text; v_doc bigint; v_eff jsonb;
  v_new integer; v_replayed boolean := false; v_noop boolean := false; v_item jsonb;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  select * into it from core.items where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_type := case when p_changes ? 'type' then p_changes ->> 'type' else it.type end;
  v_sub := case when p_changes ? 'subkind' then p_changes ->> 'subkind' else it.subkind end;
  perform 1 from core.types where name = v_type for share;
  v_req := core.normalize(it.kind, v_type, p_changes);
  v_occ := core.occurred(p_occurred_at);
  if v_type is distinct from it.type or v_sub is distinct from it.subkind then
    if v_type is not null and not exists (select 1 from core.types t where t.name = v_type and (t.subkinds = '{}' or v_sub = any (t.subkinds))) then
      raise exception 'kb_reject:invalid_change';
    end if;
    if not v_req ? 'props' then v_req := v_req || jsonb_build_object('props', core.validate_props(v_type, it.props)); end if;
    perform core.status_stage(v_type, case
      when v_req ? 'status' and not exists (select 1 from core.item_events e
                                            where e.item_id = p_id and e.changes ? 'status' and e.occurred_at > v_occ)
        then v_req ->> 'status'
      else (select status from core.state_at('infinity') where id = p_id) end);
  end if;
  if v_occ < it.occurred_at then raise exception 'kb_reject:before_creation'; end if;

  if p_source_key is not null then
    v_sha := core.payload_sha(jsonb_build_object('item_id', p_id, 'changes', p_changes, 'text', p_text), p_occurred_at);
    select payload_sha256 into v_old from core.documents where actor = p_actor and source_key = p_source_key;
    if found and v_old <> v_sha then raise exception 'kb_reject:source_key_reused'; end if;
    v_replayed := found;
  end if;

  if not v_replayed then
    select coalesce(jsonb_object_agg(c.key, c.value), '{}') into v_eff
      from jsonb_each(v_req) c, core.state_at(v_occ + interval '1 microsecond') a
     where a.id = p_id and (to_jsonb(it) || to_jsonb(a)) -> c.key is distinct from c.value;
    v_noop := v_eff = '{}';
  end if;

  if not v_replayed and not v_noop then
    update core.items i
       set (title, body, project_id, tags, props, archived_date, original_folder, recyclable, return_target, subkind, type) =
           (select n.title, n.body, n.project_id, n.tags, n.props, n.archived_date, n.original_folder, n.recyclable, n.return_target,
                   n.subkind, n.type
              from jsonb_populate_record(it, v_eff) n),
           version = i.version + 1
     where i.id = p_id and i.version = p_expected_version
    returning i.version into v_new;
    if v_new is null then raise exception 'kb_reject:version_conflict'; end if;
    if it.kind = 'project' and v_eff ? 'title' then perform core.claim_alias(p_id, v_eff ->> 'title', p_actor); end if;
    if v_eff ? 'body' then perform core.sync_mentions(p_id, v_eff ->> 'body', p_actor, v_occ); end if;
    if p_source_key is not null then
      insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at)
      values (p_actor, p_source_key, v_sha, 'user', p_text, v_occ)
      on conflict (actor, source_key) do nothing
      returning id into v_doc;
      if v_doc is null then raise exception 'kb_reject:source_key_reused'; end if;
    end if;
    insert into core.item_events (item_id, version, actor, document_id, occurred_at, changes)
    values (p_id, v_new, p_actor, v_doc, v_occ, v_eff);
  elsif not v_replayed and p_source_key is not null and p_text is not null and btrim(p_text) <> '' then
    update core.items i set version = i.version + 1
     where i.id = p_id and i.version = p_expected_version
    returning i.version into v_new;
    if v_new is null then raise exception 'kb_reject:version_conflict'; end if;
    insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at)
    values (p_actor, p_source_key, v_sha, 'user', p_text, v_occ)
    on conflict (actor, source_key) do nothing
    returning id into v_doc;
    if v_doc is null then raise exception 'kb_reject:source_key_reused'; end if;
    insert into core.item_events (item_id, version, actor, document_id, occurred_at, changes)
    values (p_id, v_new, p_actor, v_doc, v_occ, '{}');
    v_noop := false;
  end if;

  v_item := core.item(p_id);
  return jsonb_build_object('item', v_item, 'replayed', v_replayed, 'noop', v_noop,
           'superseded', coalesce((select jsonb_agg(c.key order by c.key) from jsonb_each(v_req) c
                                    where v_item -> c.key is distinct from c.value), '[]'));
end $$;
