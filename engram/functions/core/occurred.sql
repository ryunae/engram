CREATE OR REPLACE FUNCTION core.occurred(p text)
 RETURNS timestamp with time zone
 LANGUAGE plpgsql
AS $function$
declare t timestamptz;
begin
  if p is null then return now(); end if;
  if p !~ '^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}(:\d{2}(\.\d{1,6})?)?(Z|[+-]\d{2}(:?\d{2})?)$' then
    raise exception 'kb_reject:invalid_occurred_at';
  end if;
  begin
    t := p::timestamptz;
  exception when datetime_field_overflow or invalid_datetime_format then
    raise exception 'kb_reject:invalid_occurred_at';
  end;
  if t > now() + interval '5 minutes' then raise exception 'kb_reject:future_occurred_at'; end if;
  return least(t, now());
end $function$;
