CREATE OR REPLACE FUNCTION core.create_project(p_self_host text, p_epoch integer, p_actor text, p_name text, p_subkind text, p_type text, p_status text, p_due text, p_summary text, p_aliases jsonb, p_parent bigint, p_props jsonb, p_raw_frontmatter jsonb, p_source_path text, p_archive jsonb, p_source_key text, p_occurred_at text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_it jsonb := jsonb_build_object('kind', 'project', 'subkind', p_subkind, 'type', p_type, 'title', p_name, 'status', p_status,
                  'day', p_due, 'body', p_summary, 'aliases', p_aliases, 'parent', p_parent, 'props', p_props,
                  'raw_frontmatter', p_raw_frontmatter, 'source_path', p_source_path);
  v_occ timestamptz; v_sha text; v_doc bigint; v_old text; v_id bigint; v_replayed boolean := false;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if coalesce(p_source_key, '') = '' or jsonb_typeof(coalesce(p_archive, '{}')) <> 'object'
     or coalesce(p_archive, '{}') - array['archived_date', 'original_folder', 'recyclable', 'return_target'] <> '{}' then
    raise exception 'kb_reject:invalid_change';
  end if;
  v_it := v_it || coalesce(p_archive, '{}');
  v_occ := core.occurred(p_occurred_at);
  v_sha := core.payload_sha(v_it, p_occurred_at);

  insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at)
  values (p_actor, p_source_key, v_sha, 'user', coalesce(p_name, ''), v_occ)
  on conflict (actor, source_key) do nothing
  returning id into v_doc;

  if v_doc is null then
    select id, payload_sha256 into v_doc, v_old from core.documents where actor = p_actor and source_key = p_source_key;
    if v_old <> v_sha then raise exception 'kb_reject:source_key_reused'; end if;
    v_replayed := true;
    select id into v_id from core.items where document_id = v_doc;
  else
    v_id := core.create_item(v_doc, p_actor, v_occ,
              (select jsonb_object_agg(key, value) from jsonb_each(v_it - 'parent') where value <> 'null'));
    if p_parent is not null then
      perform core.add_link(p_self_host, p_epoch, p_actor, v_id, p_parent, 'parent', '{}', p_occurred_at);
    end if;
  end if;
  return jsonb_build_object('document_id', v_doc, 'replayed', v_replayed, 'project', core.project_page(v_id) -> 'project');
end $function$;
