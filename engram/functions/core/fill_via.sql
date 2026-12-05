CREATE OR REPLACE FUNCTION core.fill_via()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
declare v jsonb := nullif(current_setting('engram.via', true), '')::jsonb;
begin
  if v is null then new.via := 'direct';
  else
    new.via := 'gateway';
    new.via_agent_id := v ->> 'agent_id';
    new.via_id_source := v ->> 'id_source';
    new.on_behalf_of := v ->> 'on_behalf_of';
  end if;
  return new;
end $function$;
