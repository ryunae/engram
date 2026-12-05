CREATE OR REPLACE FUNCTION core.as_time(p text)
 RETURNS time without time zone
 LANGUAGE plpgsql
AS $function$
begin
  if p ~ '^\d{2}:\d{2}(:\d{2})?$' then return p::time; end if;
  return null;
exception when datetime_field_overflow or invalid_datetime_format then
  return null;
end $function$;
