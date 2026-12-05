CREATE OR REPLACE FUNCTION core.work_touch(p_self_host text, p_epoch integer, p_actor text, p_session text, p_ttl integer, p_end boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare n integer := 0;
begin
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  if p_ttl is not null and p_ttl not between 60 and 259200 then raise exception 'kb_reject:invalid_change'; end if;
  if coalesce(p_end, false) then
    update core.claims set until = least(until, now() + interval '600 seconds')
     where actor = p_actor and session = p_session and p_session <> '';
    get diagnostics n = row_count;
  else
    n := core.work_extend(p_actor, p_session, p_ttl);
  end if;
  return jsonb_build_object('touched', n);
end $function$;
