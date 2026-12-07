CREATE OR REPLACE FUNCTION core.capture(p_self_host text, p_epoch integer, p_actor text, p_source_key text, p_said_by text, p_text text, p_items jsonb, p_occurred_at text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_occ timestamptz; v_sha text; v_doc bigint; v_old text; v_replayed boolean := false; r record;
  v_area bigint; v_areas bigint[]; v_with bigint[]; v_id bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if jsonb_typeof(p_items) is distinct from 'array' or jsonb_array_length(p_items) = 0 then
    raise exception 'kb_reject:invalid_change';
  end if;
  if exists (select 1 from jsonb_array_elements(p_items) x where x ->> 'kind' = 'project') then
    raise exception 'kb_reject:project_via_capture';
  end if;
  v_occ := core.occurred(p_occurred_at);
  v_sha := core.payload_sha(jsonb_build_object('said_by', p_said_by, 'text', p_text, 'items', p_items), p_occurred_at);

  insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at)
  values (p_actor, p_source_key, v_sha, p_said_by, p_text, v_occ)
  on conflict (actor, source_key) do nothing
  returning id into v_doc;

  if v_doc is null then
    select id, payload_sha256 into v_doc, v_old from core.documents where actor = p_actor and source_key = p_source_key;
    if v_old <> v_sha then raise exception 'kb_reject:source_key_reused'; end if;
    v_replayed := true;
  else
    for r in select value as it from jsonb_array_elements(p_items) loop
      if jsonb_typeof(r.it) <> 'object' then raise exception 'kb_reject:invalid_change'; end if;
      -- 영역은 사는 곳이 아니다. 프로젝트 칸에 영역이 와도 영역 연결이 된다.
      v_area := core.area_in(r.it);
      v_areas := core.area_ids(r.it);
      -- 사람과 장소는 사는 곳이 아니라 with 연결이다. 모르는 이름은 만들지 않고 거절한다(unknown_with).
      v_with := core.with_ids(r.it);
      v_id := core.create_item(v_doc, p_actor, v_occ,
                r.it - case when v_area is null then array['areas', 'with'] else array['areas', 'with', 'project', 'project_id'] end);
      perform core.add_link(p_self_host, p_epoch, p_actor, v_id, x.area, 'area', '{}', p_occurred_at)
         from (select distinct a as area from unnest(v_areas || v_area) a where a is not null) x;
      perform core.add_link(p_self_host, p_epoch, p_actor, v_id, x.who, 'with', '{}', p_occurred_at)
         from (select distinct w as who from unnest(v_with) w) x;
    end loop;
  end if;

  return (select jsonb_build_object('document_id', v_doc, 'replayed', v_replayed,
                   'items', coalesce(jsonb_agg(to_jsonb(s) order by s.id), '[]'))
            from core.state_at('infinity') s where s.document_id = v_doc);
end $function$;
