CREATE OR REPLACE FUNCTION core.put_type(p_self_host text, p_epoch integer, p_actor text, p_name text, p_kind text, p_subkinds text[], p_statuses jsonb, p_props jsonb, p_expected_version integer)
 RETURNS integer
 LANGUAGE plpgsql
AS $function$
declare v integer; v_subs text[] := coalesce(p_subkinds, '{}');
begin
  perform core.gate(p_self_host, p_epoch);
  -- jsonb_array_elements 는 배열이 아니면 오류를 내므로 모양 검사를 앞 단계로 떼어 둔다.
  if not coalesce(p_kind = any (core.kinds()), false) or coalesce(p_name, '') = ''
     or not v_subs <@ (case when p_kind = 'project' then core.subkinds() else '{}' end)
     or jsonb_typeof(p_statuses) is distinct from 'array' or jsonb_typeof(p_props) is distinct from 'array'
     or (p_kind <> 'project' and p_statuses <> '[]')
     or exists (select 1 from core.types where name = p_name and kind <> p_kind) then
    raise exception 'kb_reject:invalid_type';
  end if;
  if exists (select 1 from jsonb_array_elements(p_statuses) s
              where jsonb_typeof(s -> 'value') is distinct from 'string' or s ->> 'value' = ''
                 or not coalesce(s ->> 'stage' = any (core.stages()), false))
     or exists (select 1 from jsonb_array_elements(p_props) p
                 where jsonb_typeof(p -> 'name') is distinct from 'string' or p ->> 'name' = ''
                    or coalesce(p ->> 'format' not in ('text', 'date', 'number', 'select', 'multiselect', 'url', 'ref', 'check'), true)
                    or jsonb_typeof(coalesce(p -> 'aliases', '[]')) <> 'array'
                    or jsonb_typeof(coalesce(p -> 'required', 'false')) <> 'boolean'
                    or jsonb_typeof(coalesce(p -> 'options', 'null')) not in ('array', 'null')
                    or jsonb_typeof(coalesce(p -> 'ref_kind', 'null')) not in ('string', 'null')) then
    raise exception 'kb_reject:invalid_type';
  end if;
  if (select count(distinct s ->> 'value') <> count(*) from jsonb_array_elements(p_statuses) s)
     or (select count(distinct n) <> count(*) from jsonb_array_elements(p_props) p,
           lateral (select p ->> 'name' union all select jsonb_array_elements_text(coalesce(p -> 'aliases', '[]'))) x(n))
     or exists (select 1 from jsonb_array_elements(p_props) p,
                  jsonb_array_elements(coalesce(p -> 'aliases', '[]') || coalesce(nullif(p -> 'options', 'null'), '[]')) x
                 where jsonb_typeof(x) <> 'string')
     or exists (select 1 from jsonb_array_elements(p_props) p where p ->> 'ref_kind' <> all (core.kinds())) then
    raise exception 'kb_reject:invalid_type';
  end if;

  select version into v from core.types where name = p_name and subkinds = v_subs and statuses = p_statuses and props = p_props;
  if found then return v; end if;
  if p_expected_version is null then
    insert into core.types (name, kind, subkinds, statuses, props, updated_by)
    values (p_name, p_kind, v_subs, p_statuses, p_props, p_actor)
    on conflict (name) do nothing
    returning version into v;
  else
    update core.types set subkinds = v_subs, statuses = p_statuses, props = p_props, version = version + 1,
                          updated_by = p_actor, updated_at = now()
     where name = p_name and version = p_expected_version
    returning version into v;
  end if;
  if v is null then raise exception 'kb_reject:version_conflict'; end if;
  if exists (select 1 from core.items i join core.state_at('infinity') s on s.id = i.id
              where i.type = p_name
                and not (coalesce(v_subs = '{}' or i.subkind = any (v_subs), false)
                         and coalesce(s.status = any (core.statuses(i.kind, p_name)), false))) then
    raise exception 'kb_reject:type_in_use';
  end if;
  begin
    perform case when i.kind = 'project' then core.validate_project_props(p_name, i.props) else core.validate_props(p_name, i.props) end
       from core.items i where i.type = p_name;
  exception when raise_exception then
    raise exception 'kb_reject:type_in_use';
  end;
  insert into core.type_events (name, version, actor, definition)
  values (p_name, v, p_actor, jsonb_build_object('kind', p_kind, 'subkinds', v_subs, 'statuses', p_statuses, 'props', p_props));
  return v;
end $function$;
