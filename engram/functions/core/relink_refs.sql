CREATE OR REPLACE FUNCTION core.relink_refs()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
begin
  if current_setting('engram.no_names', true) = 'on' or (tg_op = 'UPDATE' and new.title = old.title) then
    return null;
  end if;
  perform core.sync_mentions(i.id, i.body, new.created_by, now())
     from core.items i
    where i.id <> new.id
      and (strpos(i.body, '[[' || new.title) > 0 or (tg_op = 'UPDATE' and strpos(i.body, '[[' || old.title) > 0));
  return null;
end $function$;
