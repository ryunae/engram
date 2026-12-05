CREATE OR REPLACE FUNCTION ledger.txn_fields(p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  d   date;
  t   time;
  cpi bigint;
begin
  -- 거래 머리 칸을 살펴 정리한다. 틀린 꼴은 invalid_change
  if jsonb_typeof(p) <> 'object' or (p ->> 'date') !~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}$' then raise exception 'kb_reject:invalid_change'; end if;
  begin
    d := (p ->> 'date')::date;
    if p ? 'time' and p -> 'time' <> 'null' then
      if (p ->> 'time') !~ '^[0-9]{2}:[0-9]{2}(:[0-9]{2})?$' then raise exception 'kb_reject:invalid_change'; end if;
      t := (p ->> 'time')::time;
    end if;
  exception when datetime_field_overflow or invalid_datetime_format then
    raise exception 'kb_reject:invalid_change';
  end;
  if d not between '2000-01-01' and '2099-12-31' then raise exception 'kb_reject:invalid_change'; end if;
  if coalesce(length(p ->> 'memo'), 0) > 500 or coalesce(length(p ->> 'counterparty'), 0) > 200 then
    raise exception 'kb_reject:invalid_change';
  end if;
  if coalesce(p ->> 'review', 'confirmed') not in ('confirmed', 'needs_review') then raise exception 'kb_reject:invalid_change'; end if;
  if p ? 'counterparty_item' and p -> 'counterparty_item' <> 'null' then
    if (p ->> 'counterparty_item') !~ '^[0-9]{1,18}$' then raise exception 'kb_reject:invalid_change'; end if;
    cpi := (p ->> 'counterparty_item')::bigint;
    if not exists (select 1 from core.items where id = cpi) then raise exception 'kb_reject:not_found'; end if;
  end if;
  return jsonb_build_object('date', d, 'time', t, 'memo', coalesce(p ->> 'memo', ''), 'counterparty', coalesce(p ->> 'counterparty', ''),
                            'counterparty_item', cpi, 'review', coalesce(p ->> 'review', 'confirmed'));
end $function$;
