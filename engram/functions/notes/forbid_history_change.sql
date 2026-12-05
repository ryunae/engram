CREATE OR REPLACE FUNCTION notes.forbid_history_change()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
begin
  raise exception 'kb_reject:history_append_only';
end $function$;
