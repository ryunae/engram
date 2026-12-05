CREATE OR REPLACE FUNCTION ops.note_rejection(p_self_host text, p_epoch integer, p_actor text, p_method text, p_path text, p_status integer, p_reason text, p_rule text)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  delete from ops.rejections where at < now() - interval '90 days';
  insert into ops.rejections (actor, method, path, status, reason, rule)
  values (p_actor, p_method, p_path, p_status, p_reason, p_rule);
end $function$;
