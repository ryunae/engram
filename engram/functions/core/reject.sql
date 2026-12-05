CREATE OR REPLACE FUNCTION core.reject()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
begin
  if tg_op = 'DELETE' and tg_table_schema = 'core' and tg_table_name <> 'purges'
     and current_setting('engram.purge', true) = txid_current()::text
     and (select purge_open from kb.meta where singleton) then
    return old;
  end if;
  raise exception 'kb_reject:%', tg_argv[0];
end $function$;
