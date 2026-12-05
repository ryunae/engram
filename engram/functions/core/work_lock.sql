CREATE OR REPLACE FUNCTION core.work_lock(p_actor text, p_session text)
 RETURNS void
 LANGUAGE sql
AS $function$ select pg_advisory_xact_lock(hashtext('core.claims:' || p_actor || '/' || p_session)) $function$;
