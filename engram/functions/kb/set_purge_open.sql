CREATE OR REPLACE FUNCTION kb.set_purge_open(p_host text, p_epoch integer, p_open boolean)
 RETURNS boolean
 LANGUAGE plpgsql
AS $function$
begin
  perform kb.assert_writable(p_host, p_epoch);
  update kb.meta set purge_open = p_open, updated_at = now() where singleton;
  return p_open;
end $function$;
