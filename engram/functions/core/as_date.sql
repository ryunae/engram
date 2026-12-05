CREATE OR REPLACE FUNCTION core.as_date(p text)
 RETURNS date
 LANGUAGE plpgsql
AS $function$
begin
  if p ~ '^\d{4}-\d{2}-\d{2}$' then return p::date; end if;
  return null;
exception when datetime_field_overflow or invalid_datetime_format then
  return null;
end $function$;
