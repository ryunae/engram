CREATE OR REPLACE FUNCTION core.pref_set(p_self_host text, p_epoch integer, p_actor text, p_name text, p_value jsonb)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform core.gate(p_self_host, p_epoch);
  insert into core.prefs (name, value) values (p_name, p_value)
  on conflict (name) do update set value = excluded.value, updated_at = now();
end $function$;
