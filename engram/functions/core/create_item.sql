CREATE OR REPLACE FUNCTION core.create_item(p_doc bigint, p_actor text, p_occ timestamp with time zone, p_it jsonb)
 RETURNS bigint
 LANGUAGE plpgsql
AS $function$
declare
  v_kind text := case when jsonb_typeof(p_it) = 'object' then p_it ->> 'kind' end;
  v_sub text := p_it ->> 'subkind';
  -- 사람과 장소는 틀을 주지 않으면 제 틀(사람, 장소)을 쓴다. 상태가 활성, 보관 둘이다.
  v_type text := coalesce(p_it ->> 'type', case when v_kind = 'project' then core.who_type(v_sub) end);
  v_init jsonb; v_id bigint;
begin
  perform core.assert_gated();
  -- 틀로 검사한 쓰기가 커밋할 때까지 그 틀의 put_type 을 기다리게 한다(put_type 의 update 와 부딪힘).
  perform 1 from core.types where name = v_type for share;
  if not coalesce(v_kind = any (core.kinds()), false)
     or (case when v_kind = 'project' then not coalesce(v_sub = any (core.subkinds()), false) else v_sub is not null end)
     or (v_type is not null and not exists (select 1 from core.types t where t.name = v_type and t.kind = v_kind
                                             and (t.subkinds = '{}' or v_sub = any (t.subkinds))))
     or jsonb_typeof(coalesce(p_it -> 'aliases', '[]')) <> 'array'
     or exists (select 1 from jsonb_array_elements(case when jsonb_typeof(p_it -> 'aliases') = 'array' then p_it -> 'aliases' end) a
                 where jsonb_typeof(a) <> 'string')
     or jsonb_typeof(coalesce(p_it -> 'raw_frontmatter', 'null')) not in ('object', 'null')
     or jsonb_typeof(coalesce(p_it -> 'source_path', 'null')) not in ('string', 'null') then
    raise exception 'kb_reject:invalid_change';
  end if;
  v_init := core.normalize(v_kind, v_type, p_it - array['kind', 'subkind', 'type', 'aliases', 'raw_frontmatter', 'source_path']);
  -- 봇 기록 태그(작업일지, 결정기록, 개선루프)를 단 노트는 작업일지(log)로 넣는다. 옛 봇 프롬프트가 노트로 보내도
  -- 노트 목록, 검색에 섞이지 않는다. 노트는 사람이 다시 읽을 글만 남는다.
  if v_kind = 'note' and v_type is null and coalesce(v_init -> 'tags' ?| array['작업일지', '결정기록', '개선루프'], false) then
    v_kind := 'log';
  end if;
  -- 틀 없는 노트는 본문 첫 줄 「# 제목」이 제목이다. 제목과 본문이 따로 와도 본문을 따른다(제목만 오면 그대로).
  -- 작업일지 노트는 첫 줄이 제목인 따로 규칙이라 뺀다.
  if v_kind = 'note' and v_type is null and core.title_line(v_init ->> 'body') is not null
     and not coalesce(v_init -> 'tags' ? '작업일지', false) then
    v_init := v_init || jsonb_build_object('title', core.title_line(v_init ->> 'body'));
  end if;
  if not v_init ? 'title' or (v_kind = 'event' and not v_init ? 'day') then
    raise exception 'kb_reject:invalid_change';
  end if;
  v_init := jsonb_build_object('body', '', 'tags', '[]'::jsonb, 'status', (core.statuses(v_kind, v_type))[1],
              'day', case when v_kind in ('note', 'log') then to_jsonb((p_occ at time zone core.tz())::date) else 'null' end)
            || case when v_kind = 'project' then '{}' else '{"project_id": null}' end::jsonb
            || case when v_kind = 'event' then '{"starts_at": null, "ends_at": null}' else '{}' end::jsonb
            || case when v_type is not null and not v_init ? 'props' then jsonb_build_object('props', core.validate_props(v_type, '{}'))
                    else '{}' end
            || v_init;
  -- 본문 없이 온 항목은 틀의 본문 틀로 채운다(core.set_type_body). 날은 항목의 날, 없으면 만든 날이다.
  if v_type is not null and coalesce(v_init ->> 'body', '') = '' then
    v_init := v_init || coalesce((
      select jsonb_build_object('body', b)
        from core.type_body(v_type, v_init ->> 'title',
               coalesce((v_init ->> 'day')::date, (p_occ at time zone core.tz())::date), p_occ) b
       where b <> ''), '{}');
  end if;
  -- 틀에 늘 붙는 태그(core.types.tags)는 보낸 태그에 없어도 붙는다.
  if v_type is not null then
    v_init := v_init || jsonb_build_object('tags', core.with_type_tags(v_type, v_init -> 'tags'));
  end if;
  insert into core.items (kind, subkind, type, document_id, title, body, project_id, tags, props, raw_frontmatter, source_path,
                          archived_date, original_folder, recyclable, return_target, created_by, occurred_at)
  select v_kind, v_sub, v_type, p_doc, r.title, r.body, r.project_id, r.tags, coalesce(r.props, '{}'),
         nullif(p_it -> 'raw_frontmatter', 'null'), p_it ->> 'source_path',
         r.archived_date, r.original_folder, r.recyclable, r.return_target, p_actor, p_occ
    from jsonb_populate_record(null::core.items, v_init) r
  returning id into v_id;
  insert into core.item_events (item_id, version, actor, document_id, occurred_at, changes)
  values (v_id, 1, p_actor, p_doc, p_occ, v_init);
  if v_kind = 'project' then perform core.claim_alias(v_id, v_init ->> 'title', p_actor); end if;
  perform core.claim_alias(v_id, a, p_actor) from jsonb_array_elements_text(coalesce(p_it -> 'aliases', '[]')) a;
  perform core.sync_mentions(v_id, v_init ->> 'body', p_actor, p_occ);
  if v_kind = 'event' then perform core.check_event_range(v_id); end if;
  return v_id;
end $function$;
