CREATE OR REPLACE FUNCTION agent.assign_set(p_self_host text, p_epoch integer, p_actor text, p_module text, p_engine text, p_model text, p_effort text, p_fallback boolean, p_cap integer, p_labels text[])
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare m agent.models;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_engine is null or p_engine not in ('off', 'grok', 'claude', 'gemini') then raise exception 'kb_reject:invalid_change'; end if;
  if p_engine not in ('claude', 'gemini') and (p_model is not null or p_effort is not null or p_fallback) then
    raise exception 'kb_reject:invalid_change';
  end if;
  if p_fallback and p_cap is null then raise exception 'kb_reject:invalid_change'; end if;
  if p_effort is not null and p_model is null then raise exception 'kb_reject:invalid_change'; end if;
  if p_model is not null then
    select * into m from agent.models where engine = p_engine and slug = p_model;
    if not found then raise exception 'kb_reject:unknown_model'; end if;
    if p_effort is not null and not p_effort = any(m.efforts) then raise exception 'kb_reject:invalid_change'; end if;
  end if;
  insert into agent.assign as a (module, engine, model, effort, fallback, month_cap_usd, labels, updated_by)
  values (p_module, p_engine, p_model, p_effort, p_fallback, p_cap, coalesce(p_labels, '{}'), p_actor)
  on conflict (module) do update
     set engine = excluded.engine, model = excluded.model, effort = excluded.effort, fallback = excluded.fallback,
         month_cap_usd = excluded.month_cap_usd, labels = excluded.labels, updated_by = excluded.updated_by, updated_at = now();
  return agent.assign_list(array[p_module]) -> 0;
end $function$;
