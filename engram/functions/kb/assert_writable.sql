CREATE OR REPLACE FUNCTION kb.assert_writable(p_self_host text, p_epoch integer)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
declare m kb.meta;
begin
  select * into m from kb.meta where singleton for share;
  if not found then raise exception 'kb_reject:meta_missing'; end if;
  if m.primary_host <> p_self_host then raise exception 'kb_reject:host_mismatch'; end if;
  if m.epoch <> p_epoch then raise exception 'kb_reject:epoch_mismatch'; end if;
  if m.read_only then raise exception 'kb_reject:read_only'; end if;
end $function$;
