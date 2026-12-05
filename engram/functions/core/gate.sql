CREATE OR REPLACE FUNCTION core.gate(p_self_host text, p_epoch integer)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  perform set_config('core.gated', txid_current()::text, true);
end $function$;
