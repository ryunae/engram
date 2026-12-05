CREATE OR REPLACE FUNCTION core.validate_task_props(p_type text, p_props jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  v_own jsonb := coalesce((select props from core.types where name = p_type), '[]');
  v_work jsonb := (select props from core.types where name = core.work_frame());
  v_rest jsonb; v_mine jsonb;
begin
  if jsonb_typeof(p_props) is distinct from 'object' then raise exception 'kb_reject:invalid_props'; end if;
  select coalesce(jsonb_object_agg(e.key, e.value), '{}') into v_rest from jsonb_each(p_props) e
   where exists (select 1 from jsonb_array_elements(v_work) w where w ->> 'name' = e.key)
     and not exists (select 1 from jsonb_array_elements(v_own) o where o ->> 'name' = e.key or coalesce(o -> 'aliases', '[]') ? e.key);
  v_mine := core.props_against(p_type, p_props - array(select jsonb_object_keys(v_rest)));
  v_rest := core.props_against(core.work_frame(), v_rest);
  -- GitHub 은 대소문자를 가리지 않으므로 비교하는 값은 소문자로 맞춘다.
  if v_rest ? 'repo' then
    if v_rest ->> 'repo' !~ '^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$' then raise exception 'kb_reject:invalid_props'; end if;
    v_rest := v_rest || jsonb_build_object('repo', lower(v_rest ->> 'repo'));
  end if;
  return v_mine || v_rest;
end $function$;
