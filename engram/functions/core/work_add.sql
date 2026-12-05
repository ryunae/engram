CREATE OR REPLACE FUNCTION core.work_add(p_self_host text, p_epoch integer, p_actor text, p_session text, p_items jsonb, p_key text, p_text text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare v_items jsonb; v_out jsonb; v_keys jsonb := '{}'; r record; a jsonb; v_to bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  perform set_config('TimeZone', core.tz(), true);
  if jsonb_typeof(p_items) is distinct from 'array' or jsonb_array_length(p_items) not between 1 and 100
     or exists (select 1 from jsonb_array_elements(p_items) x where jsonb_typeof(x) <> 'object') then
    raise exception 'kb_reject:invalid_change';
  end if;
  select jsonb_agg(jsonb_strip_nulls(jsonb_build_object('kind', 'task', 'title', x -> 'title', 'body', x -> 'body', 'project_id', x -> 'project_id'))
                   || jsonb_build_object('props', jsonb_strip_nulls(jsonb_build_object('repo', x -> 'repo', 'for', x -> 'for', 'ref', x -> 'ref')))
                   order by n)
    into v_items from jsonb_array_elements(p_items) with ordinality t (x, n);
  v_out := core.capture(p_self_host, p_epoch, p_actor, coalesce(p_key, gen_random_uuid()::text), 'bot',
                        coalesce(nullif(btrim(p_text, E' \t\r\n'), ''), (select string_agg(x ->> 'title', E'\n') from jsonb_array_elements(p_items) x)),
                        v_items, null);
  select coalesce(jsonb_object_agg(t.x ->> 'key', v_out -> 'items' -> (t.n::integer - 1) -> 'id') filter (where t.x ? 'key'), '{}')
    into v_keys from jsonb_array_elements(p_items) with ordinality t (x, n);
  if not (v_out -> 'replayed')::boolean then
    for r in select t.x, (v_out -> 'items' -> (t.n::integer - 1) ->> 'id')::bigint as id
               from jsonb_array_elements(p_items) with ordinality t (x, n) loop
      if jsonb_typeof(coalesce(r.x -> 'after', '[]')) <> 'array' then raise exception 'kb_reject:invalid_change'; end if;
      for a in select value from jsonb_array_elements(coalesce(r.x -> 'after', '[]')) loop
        v_to := case when jsonb_typeof(a) = 'string' then (v_keys ->> (a #>> '{}'))::bigint
                     when jsonb_typeof(a) = 'number' and a #>> '{}' ~ '^[0-9]{1,18}$' then (a #>> '{}')::bigint end;
        if v_to is null then raise exception 'kb_reject:invalid_change'; end if;
        perform core.add_link(p_self_host, p_epoch, p_actor, r.id, v_to, 'depends_on', '{}', null);
      end loop;
    end loop;
    perform core.work_extend(p_actor, p_session, null);
  end if;
  return jsonb_build_object('document_id', v_out -> 'document_id', 'replayed', v_out -> 'replayed',
    'items', (select jsonb_agg(jsonb_build_object('key', t.x -> 'key', 'id', v_out -> 'items' -> (t.n::integer - 1) -> 'id') order by t.n)
                from jsonb_array_elements(p_items) with ordinality t (x, n)));
end $function$;
