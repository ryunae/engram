CREATE OR REPLACE FUNCTION core.assert_gated()
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  if current_setting('core.gated', true) is distinct from txid_current()::text then raise exception 'kb_reject:ungated_write'; end if;
end $function$;
