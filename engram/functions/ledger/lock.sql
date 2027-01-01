CREATE OR REPLACE FUNCTION ledger.lock(p_self_host text, p_epoch integer, p_actor text, p_month date)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk  smallint := ledger.book_id();
  m0  date := date_trunc('month', p_month)::date;
  chk jsonb;
  s   jsonb;
begin
  -- 달을 잠근다. ledger.lock_check 가 ok 여야 한다. 잠근 달의 거래는 트리거가 지킨다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if p_month is null then raise exception 'kb_reject:invalid_change'; end if;
  -- 같은 달을 두 번 잠그거나, 잠그는 동안 그 달에 거래가 들어오지 않게 장부 단위로 줄을 세운다
  perform pg_advisory_xact_lock(hashtext('ledger.lock'), bk);
  if ledger.locked(bk, m0) then raise exception 'kb_reject:already_locked'; end if;
  chk := ledger.lock_check(m0);
  if not (chk ->> 'ok')::boolean then raise exception 'kb_reject:lock_blocked'; end if;
  s := ledger.month_sum(bk, m0);
  insert into ledger.periods (book_id, month, status, locked_at, locked_by, txn_count, turnover, checksum)
  values (bk, m0, 'locked', now(), p_actor, (s ->> 'txn_count')::integer, (s ->> 'turnover')::bigint, s ->> 'checksum')
  on conflict (book_id, month) do update
     set status = 'locked', locked_at = now(), locked_by = p_actor, txn_count = excluded.txn_count,
         turnover = excluded.turnover, checksum = excluded.checksum;
  insert into ledger.period_events (book_id, month, action, actor, txn_count, checksum)
  values (bk, m0, 'lock', p_actor, (s ->> 'txn_count')::integer, s ->> 'checksum');
  return jsonb_build_object('month', to_char(m0, 'YYYY-MM'), 'status', 'locked') || s;
end $function$;
