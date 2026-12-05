CREATE OR REPLACE FUNCTION core.check_event_range(p_id bigint)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
declare a record;
begin
  select s.day, s.end_day, s.starts_at, s.ends_at into a from core.state_at('infinity') s where s.id = p_id and s.kind = 'event';
  if not found then return; end if;
  if a.end_day < a.day
     or (coalesce(a.end_day, a.day) = a.day and a.starts_at is not null and a.ends_at is not null and a.ends_at <= a.starts_at) then
    raise exception 'kb_reject:invalid_event_range';
  end if;
end $function$;
