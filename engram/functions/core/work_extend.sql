CREATE OR REPLACE FUNCTION core.work_extend(p_actor text, p_session text, p_ttl integer)
 RETURNS integer
 LANGUAGE plpgsql
AS $function$
declare n integer;
begin
  update core.claims set ttl_seconds = coalesce(p_ttl, ttl_seconds), until = now() + make_interval(secs => coalesce(p_ttl, ttl_seconds))
   where actor = p_actor and session = p_session and (p_session <> '' or until > now());
  get diagnostics n = row_count;
  return n;
end $function$;
